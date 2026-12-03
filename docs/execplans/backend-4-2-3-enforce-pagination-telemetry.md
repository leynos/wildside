# Enforce pagination telemetry for page size, direction, and traversal

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & Discoveries`, `Decision Log`,
`Outcomes & Retrospective`, `Conformance Basis`, and `Verification Plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS (implementation and hosted gates complete; final CodeRabbit
review and merge pending)

## Purpose / big picture

Roadmap task 4.2.3 requires pagination telemetry that records page size, cursor
direction, and page traversal counts for analytics. Today the backend records
pagination *failures* only: `wildside_pagination_errors_total` counts rejected
cursors. Nothing records a *successful* page delivery, so no one can answer how
large the delivered pages are, whether clients navigate forwards or backwards,
or how many pages are delivered across first-page requests.

After this change, an operator can answer those questions from the Prometheus
exposition, and an engineer can answer them from structured logs, when the
subscriber enables the page-delivery debug event, even in a build without the
`metrics` cargo feature.

The counters record limit provenance and the delivered rows, not the numeric
effective limit, so they do not recover the raw requested limit when a request
is clamped or rejected; only the `default` and `explicit` provenance labels are
emitted. The debug event carries the numeric effective limit. Page and row
totals also give an aggregate estimate of traversal length, not the length of
any individual traversal, because requests are not correlated by traversal. A
separate requested-limit or per-traversal measurement would be needed to answer
those narrower questions.

The completed work is observable through the following.

1. Requesting `GET /api/v1/users` and then scraping `/metrics` shows
   `wildside_pagination_pages_total` incremented with `traversal="first"`, and
   `wildside_pagination_rows_returned_total` incremented by the number of rows
   the response carried.
2. Following the `links.next` URL increments the same counter with
   `traversal="next"`; following `links.prev` increments it with
   `traversal="prev"`.
3. Reaching the final page increments the counter with `outcome="terminal"`;
   every earlier page carries `outcome="continuing"`.
4. Omitting `limit` records `limit_source="default"`; supplying one records
   `limit_source="explicit"`.
5. A build without the `metrics` feature still emits one structured
   `tracing` event per page delivery carrying the same fields, when the
   subscriber enables the debug event.
6. `make check-fmt`, `make lint`, and `make test` all pass from the
   repository root, with output captured under `/tmp`.

The key insight, established by the design review recorded in `Decision Log`,
is that cursor pagination has no page number, and the temptation is therefore
to carry a traversal-depth counter inside the opaque cursor. That approach was
examined in detail and rejected on six independent grounds. This plan instead
records counters from which mean traversal depth is derived in the query layer,
which satisfies the roadmap wording without touching a shared wire format.

## Constraints

- The user explicitly authorized implementation on 2026-11-22 by directing
  continuation of this plan. PR #459 remains a draft until `pr-babysitting`
  clears its readiness gate.
- **Sequencing.** This work must land *after*
  `docs/execplans/competing-metrics-patterns.md` (branch
  `feat/competing-metrics-patterns`), which establishes the single sanctioned
  metrics pattern and **deletes**
  `backend/src/observability/pagination_errors.rs`. This plan builds on that
  pattern and must not reintroduce the module-level global it removes. If that
  plan has not landed when implementation begins, stop and escalate.
- The metrics pattern is fixed by that approved plan and must be followed
  exactly: a port trait in `backend/src/domain/ports/`, a `NoOp*`
  implementation, a `Prometheus*` adapter in `backend/src/outbound/metrics/`
  taking `&prometheus::Registry` at construction, and selection at the
  composition root in `backend/src/server/mod.rs`. No process-global metric
  state, and no `OnceLock`.
- Preserve the hexagonal dependency rule from
  `docs/wildside-backend-architecture.md` and the `hexagonal-architecture`
  skill. Domain code must not import `prometheus` or `actix-web-prom`.
- `backend/src/inbound/http/users.rs::list_users` must remain a thin
  coordinator. It may parse query parameters, call ports, and build the
  response envelope; it must not import Diesel, bb8, or outbound modules.
- The `GET /api/v1/users` response envelope from roadmap 4.2.1 must not
  change:
  `{ "data": […], "limit": N, "links": { "self": …, "next": …, "prev": … } }`.
- The opaque cursor wire format must not change. No new fields, no new
  constructors on `pagination::Cursor`, and no regeneration of the snapshot
  fixtures under `backend/crates/pagination/src/cursor/snapshots/`.
- Existing error semantics must not change: unauthenticated requests return
  `401`, invalid cursors `400`, repository connection failures `503`, and
  unexpected query failures a redacted `500`.
- Telemetry must never alter a user-visible response. The recording method
  returns `()`; a metrics failure cannot produce a non-2xx status.
- Metric label sets must be closed at compile time. Every label value comes
  from a fieldless enum with a `const fn as_label`.
- Label *order* is part of the metric contract. `with_label_values` matches
  values positionally against the declared names, so a transposition silently
  mislabels every series while leaving the series count correct. The adapter
  must declare and populate labels in one place, and V-LABEL-CORRECT asserts
  the pairing.
- Call sites invoke `record`, never `increment`. `record` is the provided
  method that emits the structured log before delegating; calling `increment`
  directly would silently drop the log in every build. This is the whole point
  of the approved provided-method idiom.
- New or updated documentation must use en-GB Oxford spelling, wrap prose at
  80 columns and code at 120, and follow `docs/documentation-style-guide.md`.
- No source file may exceed 400 lines (`AGENTS.md`, enforced by Whitaker
  `module_max_lines`).
- Each milestone is committed separately after its gates pass. Do not commit
  a failing gate. Use `tee` for all gate commands.

## Tolerances (exception triggers)

- Scope: stop and escalate if implementation touches more than 24 files or
  exceeds roughly 900 net source lines, excluding Gherkin feature text,
  generated OpenAPI output, and this ExecPlan.
- Sequencing: stop and escalate if `competing-metrics-patterns` has not
  landed, or if it landed with a materially different port shape from the one
  recorded in `Interfaces and dependencies` below.
- Wire format: stop and escalate if any change appears to require editing
  `backend/crates/pagination/src/cursor/`, its snapshots, or its trybuild
  golden files. That is the signal that depth-in-cursor has crept back in.
- Public interface: stop and escalate before changing the successful
  `GET /api/v1/users` JSON shape or the top-level error envelope.
- Dependencies: `googletest` is the one new dev-dependency this plan adds
  (see `Decision Log`). Stop and escalate before adding any other crate, build
  tool, or service.
- Deployment: stop and escalate if closing the public `/metrics` path
  requires changes beyond `deploy/docker/backend.Dockerfile`,
  `deploy/charts/wildside/templates/ingress.yaml`, and one new ServiceMonitor
  template.
- Cardinality: stop and escalate if any proposed label value is not drawn
  from a fieldless enum, or if worst-case series per endpoint exceeds 32.
- Iterations: if a gate still fails after three focused fix attempts on the
  same failure, record it in `Surprises & Discoveries` and escalate with the
  log path.
- Ambiguity: stop and present options if "page traversal counts" is read by
  a reviewer as requiring a per-request depth distribution rather than
  counters. That reading reopens the rejected cursor change and is a scope
  decision, not an implementation detail.

## Risks

- Risk: `competing-metrics-patterns` and this plan both modify
  `backend/src/inbound/http/users_pagination.rs` and the composition block in
  `backend/src/server/mod.rs`, so a merge conflict is near-certain if they
  proceed in parallel. Severity: medium. Likelihood: high. Mitigation: the
  sequencing constraint above; rebase on that branch before starting, and treat
  its port shape as authoritative.

- Risk: enabling `--features metrics` in the production image exposes
  `/metrics` publicly. `deploy/charts/wildside/templates/ingress.yaml` routes
  the `/` prefix to container port 8080, and `actix-web-prom` mounts `/metrics`
  on the same Actix application. Unauthenticated scrape output would leak
  request patterns and internal counters. Severity: high. Likelihood: certain
  if unmitigated. Mitigation: EP-M6 routes the exact public `/metrics` path to
  a guard service that selects the backend pods but forwards to privileged port
  1, which the non-root backend cannot bind (so the request fails and never
  reaches the backend), plus a ServiceMonitor scraping the ClusterIP service
  in-cluster. The requester confirmed this class of mitigation by directing
  execution of this plan on 2026-11-22. A separate metrics listener on its own
  port would still change EP-M6's shape and is out of scope.

- Risk: the adapter is written, tested, and never constructed in production
  wiring. This has already happened twice: `PrometheusRouteQueueMetrics` and
  `PrometheusEnrichmentJobMetrics` are constructed only in their own tests.
  Severity: high. Likelihood: medium. Mitigation: V-WIRED makes a real
  `/metrics` scrape from a constructed server a merge-blocking obligation, and
  EP-M5 extends the existing composition suites. No milestone is complete on
  unit tests alone.

- Risk: metric registration failure is handled inconsistently.
  `backend/src/server/mod.rs:106-110` treats it as fatal, while
  `backend/src/main.rs:41-50` warns and returns `None`, which makes
  `MetricsLayer::Disabled` drop the `/metrics` endpoint entirely while
  readiness still reports healthy. New telemetry would inherit whichever branch
  it happens to land in. Severity: medium. Likelihood: medium. Mitigation:
  EP-M5 states the policy explicitly and follows the fatal branch, on the
  grounds that registration failures are deterministic configuration bugs that
  should fail fast in staging.

- Risk (resolved by EP-M0): `backend/src/server/state_builders.rs` was 374
  lines against the 400-line cap and is exactly where composition wiring lands.
  Severity: medium. Likelihood: high. Mitigation: EP-M0 extracted user-state
  assembly into `state_builders/user_state.rs` before any wiring was added.

- Risk: `build_users_page_response` already takes exactly four arguments and
  `clippy.toml` sets `too-many-arguments-threshold = 4`. Passing a telemetry
  handle as a fifth positional parameter fails lint immediately. Severity: low.
  Likelihood: certain if attempted. Mitigation: EP-M4 introduces a parameter
  object rather than a fifth argument.

- Risk: reintroducing `googletest` reverses a decision recorded days earlier
  in
  `docs/execplans/backend-5-2-2-job-structs-for-generate-route-and-
  enrichment.md`,
  which added the crate and then deliberately removed it. Severity: low.
  Likelihood: certain. Mitigation: the requester reaffirmed the choice after
  being shown that evidence. EP-M6 records it as the standing convention in
  `docs/developers-guide.md` so the question stops oscillating.

- Risk: embedded PostgreSQL behavioural tests are slow and occasionally
  flaky in shared environments. Severity: low. Likelihood: medium. Mitigation:
  reuse `backend/tests/support/embedded_postgres.rs`.
  `users_list_pagination_bdd` is already in the `pg-embed` group in
  `.config/nextest.toml` with a 300-second timeout, so no runner configuration
  change is needed.

## Progress

- [x] (2026-08-16) Renamed the local branch to
  `backend-4-2-3-enforce-pagination-telemetry`.
- [x] (2026-08-16) Reconnaissance complete across the pagination crate, the
  users endpoint, the telemetry stack, and the repository gates.
- [x] (2026-08-16) Six-lens design review completed; depth-in-cursor
  rejected unanimously; findings recorded in `Decision Log` and
  `Surprises & Discoveries`.
- [x] (2026-08-16) Aligned to the approved metrics pattern in
  `docs/execplans/competing-metrics-patterns.md`.
- [x] (2026-10-14) Implementation was explicitly authorized, but preflight
  found the required metrics-pattern PR #460 is still open. Stopped before
  EP-M0; no implementation files have changed. Resume after #460 lands and
  verify its port shape against this plan.
- [x] (2026-11-22) User directed implementation to resume. PR #460 is merged
  at `380e7e8`, and that commit is reachable from `origin/main` at `f37928e`.
  The merged `PaginationErrorMetrics` port uses the required provided `record`
  method, `increment` hook, `NoOp`, injected Prometheus adapter, and
  composition-root selection. The selected `/metrics` ingress exclusion and
  in-cluster ServiceMonitor are confirmed as part of this plan.
- [x] (2026-11-22) Replayed the three child-owned commits from exclusive base
  `ed897e0` onto `f37928e`. The rebase helper could not infer a stacked-parent
  boundary because PR #460 was never inherited; PR #459 records `ed897e0` as
  its base, it is the unique parent/child merge base, and every commit in the
  replay range changes only this ExecPlan. `range-diff` matched all three
  commits one-to-one. New candidate: `bc8cd03`.
- [x] (2026-11-22) The rebased `state_builders.rs` has 374 lines, down from
  the 383-line baseline recorded when the plan was written. CodeGraph reindex
  and symbol lookup each timed out at 300 seconds; use targeted source reads as
  the documented fallback, with no CodeGraph result claimed.
- [x] (2026-11-23) Established the full validation baseline before EP-M0.
  Biome formatting in two existing frontend audit test files was the only
  initial `check-fmt` and `lint` failure; formatting-only changes were
  committed as `17241cc`. Against that exact candidate, `make check-fmt`,
  `make lint`, `make typecheck`, `make test`, `make markdownlint`, and
  `make nixie` all pass. The full `make test` target passed all 1,898 nextest
  cases, both compile-fail tests, 656 workflow-contract tests, 115 script
  tests, and 14 lint-actions tests; see
  `/tmp/test-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-3.out`.
- [x] (2026-11-23) EP-M0 extracted the cohesive user-state builders into
  `backend/src/server/state_builders/user_state.rs`. The parent is 143 lines
  and the new module is 250 lines, both below the 400-line cap. The public
  composition path and adapters are unchanged. The focused composition test and
  all six full Make gates passed; see the EP-M0 evidence below. Commit:
  `e9b20dc`.
- [x] (2026-11-24) EP-M1 established the domain port, closed label enums,
  saturated observation, and logging `NoOp`. The focused event test and
  property test cover the promised fields and short, full, and overflow pages
  with both continuation values. The full documentation, lint, typecheck, and
  test gates passed; evidence is recorded below. V-LOG-ALWAYS and
  V-OBS-SATURATES are discharged. The first final lint attempt ended with exit
  143 during Whitaker dependency checks; the subsequent complete run passed.
  Documentation gates remain after this ExecPlan update.
- [x] (2026-11-24) EP-M2 added the feature-gated Prometheus adapter and an
  exhaustive integration test. The adapter resolves all 21 bounded label
  children during construction; the recording path indexes the closed enums and
  performs only the two counter increments. The integration sweep uses distinct
  row totals for each traversal, detecting a `First`/`Next` index swap. Both
  seeded label mutations produced the planned outcomes. All six gates passed
  sequentially on the strengthened candidate; the test target passed 1,904
  nextest tests, both compile-fail tests, workflow and lint-actions tests,
  frontend tests, and script tests. Lint reported only the existing Dependabot
  workflow truthy-value warning. See the V-LABEL evidence and gate logs below.
  Commit: `82cf838`.
- [x] (2026-11-24) EP-M3 replaced the users HTTP helper's duplicate traversal
  enum with the domain `PageTraversal`, including response parsing, cursor
  boundary matching, and doctest examples. `rg UsersPageDirection backend`
  returns no references. All six gates passed. The first lint attempt was
  terminated with exit 143 while backend Whitaker was queued; the complete
  retry passed in 734 seconds without findings.
- [x] (2026-11-25) EP-M4 records a page observation after the users response
  links are built. The handler classifies raw `limit` presence, carries the
  validated non-zero effective limit, and passes the response builder a
  parameter object. The exhaustive 12-case link-boundary test and exact-count
  BDD scenarios cover traversal, outcome, limit source, page limit, and rows.
  Focused unit tests pass (15 cases), and the pagination BDD target passes all
  31 tests with a task-scoped `PG_DATA_DIR`. All six full gates passed on the
  pre-rebase M4 worktree based on local HEAD
  `e937fbdd08c16e371bd716d814341f75f844c024`: `make check-fmt`, `make lint`,
  `make typecheck`, `make test`, `make markdownlint`, and `make nixie`. The
  full test passed 1,920 nextest tests (4 skipped), both compile-fail targets,
  workflow tests (656 passed, 1 skipped), script tests (115 passed, 13
  skipped), frontend tests (170 passed), token tests (3 passed), and
  lint-actions tests (14 passed). Exact-head gate logs are under `/tmp` with the
  `-m4-corrected.out` suffix. The first lint run rejected a three-branch test
  condition; extracting it into a named predicate cleared both Whitaker passes.
  These gate results are historical after the rebase recorded next.
- [x] (2026-11-25) Remote `main` advanced from `f37928e` to
  `1e9dfc95e51c4071a58dda3b23b76841cd6e8279` while the full gates ran. Replayed
  the linear 11-commit series `f37928e..dac4a3e` onto that fetched target.
  `range-diff` matched all 11 commits one-to-one; no conflicts, empty commits,
  or target-path deletions occurred. The target's six changed paths have no
  overlap with the 20 paths in the child diff. The rebase bypassed ambient
  Weave selection with the built-in `zdiff3` merge driver. Recovery refs and a
  verified binary patch are recorded under `/tmp`. The first full gate run on
  candidate `11b155b25bf2b7d8e3bf80b68a4102e346654d90` exposed one stale
  frontend Makefile audit expectation; the other five gates passed. The exact
  first-run logs are under `/tmp` with the `-post-replay.out` suffix.
- [x] (2026-11-25) Reconciled the baseline audit test with the current
  Makefile by adding its `RUSTSEC-2026-0594` ignore to
  `scripts/makefile-audit.test.mjs`. This correction is independent of
  pagination telemetry and keeps the full test gate meaningful after the remote
  `main` update. The complete six-gate sequence then passed on the corrected
  worktree: check-fmt, lint, typecheck, test, markdownlint, and nixie.
  `make test` passed 1,920 nextest cases (4 skipped), both compile-fail
  targets, 632 workflow-contract tests (1 skipped), 115 script tests (13
  skipped), 14 lint-actions tests, 170 frontend tests, and 3 token tests. Logs
  use the `-rustsec-fix.out` suffix under `/tmp`. These results became
  historical after `main` advanced again; the latest replay's gates are
  recorded below.
- [x] (2026-11-25) The post-rebase test failure was in the unchanged baseline
  frontend audit test: `Makefile` now includes `RUSTSEC-2026-0594`, but
  `scripts/makefile-audit.test.mjs::EXPECTED_CARGO_AUDIT` does not. The failure
  is at `scripts/makefile-audit.test.mjs:93`; log:
  `/tmp/test-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-post-replay.out`.
  The fixture correction is recorded above; the first post-rebase failure log
  is retained as evidence of the baseline mismatch.
- [x] (2026-11-25) After the second replay onto
  `a52e231c069656402dcc5899a9a4cce05b5dc397`, all six gates passed on candidate
  `f9963640b8d9f2a4958477ad2e6b96af3c57e30c`: check-fmt, lint, typecheck, test,
  markdownlint, and nixie. Nextest passed 1,920 tests (4 skipped); both
  compile-fail targets passed; workflow, script, frontend, token, and
  lint-actions suites passed. Exact logs use the `-rebased-f996.out` suffix
  under `/tmp`. M4 is complete on the latest base.
- [x] (2026-11-25) EP-M5 wired the configured Prometheus registry into
  production HTTP state and keeps the no-feature path on the no-op recorder.
  Registration conflicts fail startup with an explicit policy comment. The
  live-server scrape test observes both page and returned-row counters after
  login and a real users-page response; the startup composition BDD test checks
  the database-present path. The configured-registry test records one page and
  one row. All focused tests passed. The V-WIRED deletion mutation caused the
  live scrape assertion to fail as required:
  `/tmp/test-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-vwired-mutation-binary.out`.
  Focused passing logs use `m5-focused-1.out`, `m5-focused-2.out`, and
  `startup-db-present-pgdir.out` under `/tmp`. Full gates passed sequentially
  on candidate tree `b1445e67` plus working-tree patch SHA-256
  `87fa24bcc38d6cf1bc14272ab1b874f4b881087f5f6853c118cc3ea7fdcf78db`:
  `make check-fmt`, `make lint`, `make typecheck`, `make test`,
  `cargo check -p backend --no-default-features`, `make markdownlint`, and
  `make nixie`. The full test passed 1,922 nextest cases (4 skipped), both
  compile-fail targets, 92 Vitest cases, 170 Bun cases, 632 workflow-contract
  tests (1 skipped), 115 script tests (13 skipped), and 14 lint-actions tests.
  `make lint` retains only the pre-existing Dependabot workflow truthy-value
  warning. Logs use the `m5-retry1`, `m5-final`, and `m5-test-restart` suffixes
  under `/tmp`.
- [x] (2026-11-25) EP-M6 implementation was put in place: the production
  Dockerfile enables `metrics`; the chart conditionally renders a 15-second
  ServiceMonitor for the ClusterIP service and routes exact public `/metrics`
  requests through a Traefik rewrite. It rejects non-ClusterIP service types
  because the API and metrics share a port. The chart exposed
  `ingress.traefikSafeNaming` to match the installed CRD provider setting.
  Rendered-chart tests cover both naming modes, reject non-Traefik ingress and
  external service types, and verify the ClusterIP target. A separate CI job
  builds the production image and scrapes its metrics endpoint. `googletest`
  0.14 is used for a focused observation invariant. Final gates and hosted
  image verification were outstanding at this entry; the 2026-11-29 entries
  record their resolution. The Traefik middleware design recorded here was
  later replaced by the closed-port guard service, and the naming value was
  removed, after the hosted completeness assessment.
- [x] (2026-11-26) The first final-gate run passed `make check-fmt`, then
  `make lint` rejected one compound assertion in the Helm render test via
  `pytest-composite-assertion`. Split it into independent checks for the
  rejected `service.type` setting and the required `ClusterIP` value. Fixed and
  superseded by the passing 2026-11-29 run. Log:
  `/tmp/lint-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-2.out`.
- [x] (2026-11-26) The second `make lint` cleared the Python assertion rule,
  then `actionlint`'s ShellCheck reported the health-check retry variable as
  unused (`SC2034`). The retry now uses its count to avoid sleeping after the
  final unsuccessful probe. Fixed and superseded by the passing 2026-11-29 run.
  Log:
  `/tmp/lint-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-3.out`.
- [x] (2026-11-26) The third run passed formatting and lint, then Python type
  checking found that the YAML metadata guard did not narrow a second indexed
  lookup. Bind the guarded mapping in each Ingress selection and read its name
  through that narrowed value. Fixed and superseded by the passing 2026-11-29
  run. Log:
  `/tmp/typecheck-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-4.out`.
- [x] (2026-11-29) EP-M6 completed the production and documentation work and
  the final sequential gates passed on the frozen candidate (HEAD `6fa68ff`
  plus working-tree patch SHA-256
  `79326ea738c4ee0ac5ee93abe8607fc0e97ffa056c62ea7e1e1b330b0e461cf4`; 20 files,
  552 insertions, 49 deletions). The production Dockerfile builds with
  `--features metrics`; the chart renders a 15-second ServiceMonitor when the
  Prometheus Operator API is advertised, rejects non-ClusterIP service types,
  and routes the exact public `/metrics` path to a guard service that selects
  the backend pods but forwards to privileged port 1, which the non-root
  backend cannot bind. Public connections are therefore refused before reaching
  the handler on the verified Traefik v3.8 configuration (other controllers
  rely on exact-path precedence and the same render checks but are not
  live-verified), while the in-cluster ServiceMonitor scrapes the ClusterIP
  service directly. A new `pagination-image` CI job builds the production
  image, waits for liveness, and asserts `GET /metrics` exposes
  `wildside_pagination_pages_total` (V-IMAGE-SCRAPE; hosted run pending on the
  pushed head). The workflow-inventory doctests were updated for the new CI job.
  `googletest` 0.14 is used by the focused observation invariant, and the
  developers' guide records the `#[gtest]`-before-`#[rstest]` convention. Gate
  evidence: `make check-fmt`, `make lint` (exit 0; only the pre-existing
  Dependabot workflow truthy warning), `make typecheck`, `make test`,
  `cargo check -p backend --no-default-features`, `make markdownlint`,
  `make nixie`, `helm lint --strict`, and `make yamllint` all passed
  sequentially. `make test` passed 1,923 nextest cases (4 skipped), both
  compile-fail targets, 632 workflow-contract tests (1 skipped), 121 script
  tests (13 skipped), 14 lint-actions tests, 170 frontend tests, and 3 token
  tests. Logs use the `m6-final` suffix under `/tmp`. The operator
  documentation describes the guard route and the ClusterIP requirement, and a
  render test covers the rejection of externally exposed service types. Commit
  and hosted verification follow.
- [x] EP-M1: `PaginationPageMetrics` port, label enums, observation type,
  and `NoOp` implementation (red tests first).
- [x] EP-M2: `PrometheusPaginationPageMetrics` adapter.
- [x] EP-M3: move `PageTraversal` into the domain and delete
  `UsersPageDirection`.
- [x] EP-M4: inbound emission from the users endpoint via a parameter
  object.
- [x] EP-M5: composition-root wiring, registration-failure policy, and the
  wiring-assertion tests.
- [x] EP-M6: deployment change, documentation, and roadmap tick.
- [x] (2026-11-29) Rebased the 14-commit series from `a52e231` onto live
  `main` at `07aabb609acdca46aed73b1f3c9b7a16b4282f5e` and re-gated the result.
  The new candidate is `b262fbc6291c4a24e7674bf90d8198f9416588c5` with 13
  commits. `range-diff` matched every retained commit one-to-one. One commit
  was deliberately dropped: `b8e3dd6` (frontend audit formatting) is empty
  because target `07aabb6` already contains those exact file versions. The
  `googletest` dev-dependency and its Cargo.lock churn were also dropped
  because target `24ab11d` had already added `googletest = "0.14"`. Conflicts
  were resolved in `Cargo.lock` (target lock as the baseline, then
  `cargo metadata` confirmed consistency) and `docs/users-guide.md` (both the
  target's retry and dead-letter section and this plan's pagination metrics
  operator section are kept). A user-wide Weave attribute selected the semantic
  merge driver for `backend/src/domain/ports/mod.rs`; its event reported a
  clean merge, and the final diff contains both added exports with no
  unintended deletions. Recovery refs are under
  `refs/recovery/backend-4-2-3-*-2026-11-29` and the binary patch is
  `/tmp/backend-4-2-3-pre-rebase-2026-11-29.patch`. All nine gates passed on
  the rebased tree: nextest 2,790 passed (4 skipped), the three compile-fail
  targets, 92 Vitest cases, 170 Bun frontend tests, 3 token tests, 676
  workflow-contract tests (1 skipped), 121 script tests (13 skipped), and 14
  lint-actions tests. Logs use the `rebased-final` suffix plus per-phase
  `test-frontend`, `test-workflow-contracts`, `test-scripts`,
  `test-lint-actions`, and `test-compile-fail` names under `/tmp`. The first
  combined `make test` invocation was stopped by the gate runner's time cap
  after nextest had passed; the unobserved phases were then run separately and
  all passed. Hosted CI and V-IMAGE-SCRAPE remain for the pushed head.
- [x] (2026-11-29) The first hosted run of the new `pagination-image` job
  failed while linking build scripts: the production build image did not
  install the linker selected by `-fuse-ld=mold`, even though
  `.cargo/config.toml` selects `-Clink-arg=-fuse-ld=mold` for Linux builds. The
  builder stage now installs the Debian package that provides the
  `-fuse-ld=mold` linker (including `ld.mold`). A local container check
  confirmed that a release build links through `-fuse-ld=mold` once the package
  is installed, and the hosted re-run passed on head
  `d698c929cb7b6e2bcb64993cbe09c905a94053d7` (run 46235457235, job
  141260448656), discharging V-IMAGE-SCRAPE for that candidate.
- [x] (2026-11-29) The hosted ExecPlan completeness assessment (Assessment-ID
  `ep459-completeness-2026-11-29-02`) returned six findings against the
  pre-repair candidate. Repairs now in the tree: a guard service that selects
  the backend pods but forwards to privileged port 1, which the non-root
  backend cannot bind replaces the Traefik middleware route so protection fails
  closed on the verified Traefik v3.8 controller; a real-adapter traversal test
  discharges V-COUNTS-MATCH at the Prometheus boundary; the derived PromQL
  aggregates compatible labels and includes the first page; the
  `record`-to-`increment` mutation failed the log test while leaving the
  counter test green, with both outcomes recorded; the ingress guard-removal
  mutation failed both guard tests; the trace-ID formatting is behind
  `tracing::enabled!`; and the scope disposition is in the Decision log. All
  nine gates passed on the repaired tree (`repair3-final` logs): nextest 2,791
  passed (4 skipped), the three compile-fail targets, 92 Vitest cases, 170 Bun
  tests, 3 token tests, 676 workflow-contract tests (1 skipped), 120 script
  tests (13 skipped), and 14 lint-actions tests. Commit, the repaired-head
  assessment renewal, and hosted checks follow.
- [x] (2026-11-29) The second completeness assessment (Assessment-ID
  `ep459-completeness-2026-11-29-03`) found two issues: a selector-less guard
  service fails open because Traefik's default `allowEmptyServices=false` skips
  a route whose service has no endpoints, and `users_list_pagination_bdd.rs`
  exceeded the 400-line cap and CodeScene's large-method threshold. Repairs:
  the guard service now selects the backend pods and targets a closed port
  (first 65535, later replaced by privileged port 1 after the third
  assessment), and the guard ingress carries the highest accepted router
  priority; the traversal test and its helpers moved to
  `page_metrics_prometheus.rs` (157 lines), leaving the root BDD file at 315
  lines. All nine gates passed on the repaired tree (`repair6-final` and
  `repair6-test2` logs): nextest 2,791 passed (4 skipped), the three
  compile-fail targets, 92 Vitest cases, 170 Bun tests, 3 token tests, 676
  workflow-contract tests (1 skipped), 120 script tests (13 skipped), and 14
  lint-actions tests. A shared-cluster bootstrap failure in the first run was
  transient: the isolated retry and the full re-run passed. The repaired head
  is committed and reassessed next.
- [x] (2026-11-29) The third completeness assessment (Assessment-ID
  `ep459-completeness-2026-11-29-04`) found that Traefik rejects a priority of
  `MaxInt` (the limit is `MaxInt-1000`) and that an unprivileged guard port is
  not a security boundary because the chart let the backend listen on it.
  Repairs: the guard Service now forwards to privileged port 1, which the
  non-root backend cannot bind; the guard ingress uses `MaxInt-1000`; the chart
  rejects a user `router.priority` annotation on the main ingress and fails
  rendering when the backend would run as root, add `NET_BIND_SERVICE`, or set
  `config.PORT` to 1. Render tests cover each rejection. All nine gates passed
  on the repaired tree (`repair7-final` logs): nextest 2,791 passed (4
  skipped), the three compile-fail targets, 92 Vitest cases, 170 Bun tests, 3
  token tests, 676 workflow-contract tests (1 skipped), 124 script tests (13
  skipped), and 14 lint-actions tests. Commit, push, and the next assessment
  round follow.
- [x] (2026-11-29) The fourth completeness assessment (Assessment-ID
  `ep459-completeness-2026-11-29-05`) found that `config.PORT=01` and a
  secret-sourced `PORT` could select the guard port, that a zero
  `net.ipv4.ip_unprivileged_port_start` makes privileged ports bindable, and
  that the guard missed the main route's TLS and entrypoint annotations.
  Repairs: `PORT` is validated through integer conversion, `secretEnvFromKeys`
  rejects `PORT`, the pod sets and requires the 1024 sysctl, and the guard
  copies the main ingress annotations while the chart keeps the priority.
  Render tests cover each rejection and the annotation copy, and the Helm tests
  are split into `test_helm_render.py`, `test_helm_metrics_guard.py`, and
  `test_helm_assertions.py` to stay under the file limit. Gates 1-8 passed on
  this tree (`repair8-final` logs): nextest 2,791 passed (4 skipped), the three
  compile-fail targets, 92 Vitest cases, 170 Bun tests, 3 token tests, 676
  workflow-contract tests (1 skipped), 129 script tests (13 skipped), and 14
  lint-actions tests. The first `make yamllint` run rejected the rendered
  sysctl indentation; the deployment now emits the list explicitly, and the
  chart-specific gates were re-run green (`make yamllint`,
  `helm lint --strict`, and `make test-scripts` with 129 passed). Reassessment
  and hosted checks follow.
- [x] (2026-11-29) The fifth completeness assessment (Assessment-ID
  `ep459-completeness-2026-11-29-06`) found a path-rewrite bypass through
  custom ingress paths and annotations, privileged-mode and image-sourced
  `PORT` bypasses, a numeric-zero `runAsUser` hole, and asked for a seeded
  listening-server acceptance sequence. Repairs: ingress annotations are
  allowlisted to non-rewriting TLS and certificate keys, non-`/` paths are
  rejected, privileged mode and `ALL`/`NET_BIND_SERVICE` capabilities are
  rejected, the pod always sets `PORT` from the chart, the numeric-zero check
  no longer applies `default`, and a seeded listening-server test scrapes the
  real metrics endpoint after first/next/next/prev. All nine gates passed on
  this tree (`repair9-final` logs): nextest 2,792 passed (4 skipped), the three
  compile-fail targets, 92 Vitest cases, 170 Bun tests, 3 token tests, 676
  workflow-contract tests (1 skipped), 135 script tests (13 skipped), and 14
  lint-actions tests. The listening-server test was then split into small
  helpers to clear CodeScene's large-method advisory, with the focused test and
  `make lint` re-run green. Commit, push, and reassessment follow.
- [x] (2026-11-29) Live ingress verification on a kind cluster with Traefik
  v3.8 (chart 43.0.0). Public `/metrics` returned `502` with no pagination
  family, `/health/live` returned `200`, and `/api/v1/users` returned `401`;
  `/metrics/` and `/foo/metrics` returned `404`. The in-cluster ClusterIP
  service returned `/metrics` with the family. Traefik's router table showed
  the guard `Path("/metrics")` at priority `MaxInt-1000` and the main
  `PathPrefix("/")` at `15`. After setting `router.tls=true` and
  `router.entrypoints=websecure`, both routers moved to the TLS entrypoint,
  public HTTPS `/metrics` stayed `502`, HTTPS `/health/live` was `200`, and the
  web entrypoint exposed no route. A kube-prometheus-stack installation then
  discovered the rendered ServiceMonitor: Prometheus reported the
  `job=wildside` target at `http://10.244.0.5:8080/metrics` as `up`, and PromQL
  returned 18 `wildside_pagination_pages_total` series and 3
  `wildside_pagination_rows_returned_total` series (values 0 with no traffic).
  That scrape predates the removal of the unreachable `Clamped` source; the
  current adapter exposes 12 page series and 3 row series per endpoint.
  Evidence: `/tmp/live-ingress-verification.out`.
- [x] (2026-11-29) The formal CodeRabbit review returned CHANGES_REQUESTED
  with ten inline findings and three failed pre-merge checks. Repairs in this
  round: `LimitSource::Clamped` removed because the users adapter rejects
  oversized limits before clamping; `parse_users_page_params` now owns limit
  provenance and returns the effective non-zero limit with its source, while
  `build_users_page_response` only renders links and
  `record_users_page_delivery` takes a `UsersPageDelivery` parameter object;
  the Prometheus test now asserts exact per-series counts and row totals and
  pins the full exposition (family names, label names, label values, and
  values) with an `insta` snapshot; the listening-server and startup-mode
  scrape assertions compare exact sample maps instead of substring or
  loose-count checks; `assert_page_metrics` skips consistently with its
  feature-gated scenario; and the chart no longer installs the guard when
  ingress is disabled, omits rather than merges an empty sysctl list, uses
  `$cfg.PORT`, applies `ingressClassName` only when configured, and defaults
  the guard service port. Documentation gained the chart migration guide, the
  pagination metrics catalogue, and the architecture ingress-decision
  subsection. Focused suites passed: 106 pagination and startup-composition
  tests, plus the adapter snapshot suite (3 tests). Full gates, commit, push,
  and review replies follow.
- [x] (2026-11-30) The first review reconciliation at `df03f92` cleared the
  nine inline findings but CodeRabbit identified three documentation defects
  and asked for boundary revalidation. The migration guide now says the guard
  Service selects the backend pods and forwards to privileged port 1, uses
  `pathType: Prefix`, and warns that a separate Ingress with a `StripPrefix`
  middleware can forward `/api/metrics` as `/metrics` and needs equivalent
  protection. The developers' guide now describes `UserStatePortsBundle` as
  login, users, profile, interests, preferences, and route-annotation services,
  notes that `compose_user_state_ports` takes the pagination-error recorder,
  and places page-metrics wiring in the parent `HttpStateExtraPorts`. Boundary
  revalidation: rendering the chart at the live-verified head (`9ca891d`, whose
  chart is unchanged from live head `f7a98eb`) and at the repaired tree with
  `values.local.yaml`, `--kube-version 1.31.0`, and the ServiceMonitor API
  produces byte-identical output (zero-line diff), so the previously verified
  Traefik v3.8 router priorities, exact `/metrics` guard, and ServiceMonitor
  discovery still describe the rendered resources. Evidence:
  `/tmp/chart-boundary.diff` (empty). Markdown format and lint gates re-run
  after the edits; commit and reply follow.
- [x] (2026-12-03) Rebased the 35 non-audit commits onto `main` at `12cb0ca`
  after #655 landed the glob/minimatch/cross-spawn overrides and the expired
  exception removals. The branch-local audit commits were dropped because #655
  supersedes them: `28a6523` (frontend overrides), `76c7c86` (void glob
  exception), `244ec5a` and `2427c84` (the interim minimatch-escape exception
  and its plan record). The replay was clean, with no conflicts; the old head
  `7b52cc5` is preserved at
  `refs/recovery/backend-4-2-3-before-655-rebase-2026-12-03`, and the replayed
  head is `82e1ef6`. The PR is retargeted to `main`; #649 is closed and #655 is
  merged, so GitHub cannot form a stack with either, and a one-PR stack is not
  supported. The branch is therefore a single layer on `main`. Local evidence:
  `make audit`, `make check-fmt`, `make typecheck`, `make test` (2,794 nextest
  cases, all four compile-fail suites, frontend/workflow/script/lint-action
  phases), `cargo check -p backend --no-default-features`, `make markdownlint`,
  `make nixie`, `helm lint --strict`, `make yamllint`, and `make spelling`
  passed. The local Biome 2.4.13 binary aborts with a native stack overflow on
  this host even for one file; Biome 2.4.9 completes cleanly, and hosted CI
  uses the pinned toolchain, so the hosted result is the deciding evidence.
- [x] (2026-12-03) The rebase completeness assessment
  (`ep459-completeness-2026-12-03-rebase655`) returned two findings. The chart
  now requires `securityContext.allowPrivilegeEscalation: false` and
  `securityContext.capabilities.drop` to include `ALL` whenever ingress is
  enabled, closing the file-capability route back to the privileged guard port;
  render tests cover both rejections and the default container context. The
  migration guide, users guide, and architecture note record the new
  requirements. The V-WIRED deletion mutation was re-run and both outcomes are
  recorded above: the scrape test fails while the port and adapter unit suites
  pass. The chart test modules pass (28 tests), and `make check-fmt`,
  `make typecheck`, `make lint-python`, `make markdownlint`,
  `helm lint --strict`, and `make yamllint` pass.
- [x] (2026-12-03) Follow-up assessment
      `ep459-completeness-2026-12-03- rebase655-r2` found that `NET_ADMIN`
      additions still passed the guard
      validation and that pinned Biome 2.4.13 had not been exercised. Ingress
      validation now rejects any non-empty `securityContext.capabilities.add`
      list, and a render test covers `NET_ADMIN` alongside `ALL` and
      `NET_BIND_SERVICE`. Biome 2.4.13 reproducibly aborts with a native stack
      overflow on the repository TypeScript in both the host binary and a clean
      container, while `biome format` alone succeeds; the nursery rules and the
      full `ci` command crash. The pin moves to 2.5.1 in `package.json`,
      `BIOME_VERSION`, `pnpm-lock.yaml`, and `bun.lock`, which runs the
      unchanged configuration cleanly. `make check-fmt` and
      `make lint-frontend` pass with the new pin.
- [x] (2026-12-03) The formal review at `ff28a39` asked for a debug-logging
  qualification, a resolved combined-attribute rule, and an ADR for the ingress
  guard. ADR 006 records the exact `/metrics` guard decision, the rejected
  middleware rewrite, and the controller-dependent consequences; the
  architecture section now links it, and `docs/contents.md` indexes it. The
  plan and developers' guide qualify page-delivery logging as available when
  the subscriber enables the debug event. A probe against the pinned `rstest`
  0.26.1 and `googletest` 0.14.3 showed both attribute orders compile and
  register one test, and `googletest::test` is not exported, so the guide now
  specifies `#[gtest]` before `#[rstest]`. The ExecPlan status line records the
  remaining readiness steps. Markdown format, lint, nixie, and spelling gates
  pass.

## Surprises & discoveries

- Observation (2026-11-23): tracing omits an event field when its value is
  `None`. The no-op recorder test exposed that an absent trace context removed
  the promised `trace_id` field from the event. The port now emits the bounded
  placeholder `unknown` when no trace ID is active, preserving a stable event
  schema without allocating a replacement string.

- Observation (2026-11-23): the first focused compile after extraction found
  that `PaginationErrorMetrics` remained part of the parent builder's public
  signature. Restoring that import kept the port dependency explicit; the
  focused test and complete gates passed afterwards. The split is structural
  only and did not alter composition behaviour.

- Observation (2026-11-24): the V-OUTCOME-DERIVED mutation note assumed that
  `!has_more` would differ from the traversal-direction link in the
  `(First, Prev)` case. The exhaustive boundary table shows that the first-page
  next link still tracks `has_more`, while the previous link is absent in both
  cases. Impact: the planned `!has_more` mutation is not discriminating; the
  named negative control catches use of the opposite boundary link instead.

- Observation (2026-11-24): the default shared PostgreSQL data directory failed
  to start with `pg_ctl: control file appears to be corrupt`. The focused BDD
  target passed all 31 tests when run with a task-scoped `PG_DATA_DIR` under
  `/var/tmp`; no shared cluster files were changed. Use the same explicit data
  directory for later gates in this worktree so the broken default directory
  does not mask the application tests.

- Observation (2026-10-14): the required
  `feat/competing-metrics-patterns` branch is PR #460 and remains open. Its
  latest head is `2d1070a`; the live `main` ref is `9f4baf0`. Impact: the
  sequencing constraint and tolerance were not met at that observation, so
  implementation correctly waited for that work to land. Resolved on 2026-10-19
  when PR #460 merged; see the 2026-11-22 progress entry.

- Observation: the production container never enabled the `metrics` feature.
  Evidence: `deploy/docker/backend.Dockerfile:18` runs
  `cargo build --locked --release --bin backend` with no `--features`, while
  `backend/Cargo.toml` sets `default = []`. Impact: every Prometheus counter in
  the repository, including `wildside_pagination_errors_total` from roadmap
  4.2.2, is dead code in the shipped image. Meanwhile all gates build with
  `--all-features`, so CI is green on a configuration that never ships. EP-M6
  closes this.

- Observation: `docs/repository-structure.md:608` states that `/metrics` is
  exposed and scraped via a ServiceMonitor. Evidence: no ServiceMonitor
  template exists in `deploy/charts/wildside/templates/`, and
  `deployment.yaml:71` exposes only `containerPort: 8080`. Impact: the
  documentation asserts a capability that does not exist, which is how the
  previous point survived unnoticed. EP-M6 corrects it and makes it true. The
  requester confirmed this mitigation by explicitly directing execution of this
  plan on 2026-11-22; V-IMAGE-SCRAPE remains the acceptance check.

- Observation: `Cursor::decode` does not use the derived `Deserialize`
  implementation. It deserializes into a separate `CursorWire` struct and
  reassembles the `Cursor` by hand. Evidence:
  `backend/crates/pagination/src/cursor/mod.rs:86-91` and `:335-352`. Impact: a
  new field added to `Cursor` would be silently dropped on decode, and the
  round-trip property tests would pass vacuously because their strategies
  generate only `created_at`, `id`, and `direction`. This is one of the reasons
  depth-in-cursor was rejected.

- Observation: the trybuild golden file embeds the list of `Cursor`
  constructors. Evidence:
  `backend/crates/pagination/tests/ui/cursor_decode_no_deserialise_owned.stderr`
  contains `pagination::Cursor::<Key>::new` and
  `pagination::Cursor::<Key>::with_direction` inside a rustc note. Impact: any
  new constructor breaks a CI gate. Reinforces the constraint against touching
  the cursor crate.

- Observation: `[profile.release]` in the root `Cargo.toml` sets
  `codegen-units`, `lto`, and `opt-level` but not `overflow-checks`. Evidence:
  the profile block has three keys. Impact: integer arithmetic on any traversal
  counter would panic in debug and test builds and wrap silently in the shipped
  container, so tests could not observe production behaviour. A further reason
  depth was rejected.

- Observation: terminality is direction-specific and is not simply
  `!has_more`. Evidence: the dispatch table in
  `backend/src/inbound/http/users_pagination.rs:239-246` emits a previous
  cursor unconditionally on a `Next` traversal, and never on a `First`
  traversal regardless of `has_more`. Impact: `outcome` must be derived from
  the emitted boundary link for the traversal direction, not from `has_more`.
  This is V-OUTCOME-DERIVED.

- Observation (2026-11-23): the first complete baseline `make test` attempt had
  one transient embedded-PostgreSQL startup failure; a subsequent nextest run
  passed that case, and the full `make test` target then passed. Its initial
  trybuild fixture compilation took about 117 minutes under the healthy shared
  compiler queue. Impact: a slow trybuild stage is not evidence of a stuck
  gate; preserve the running command and wait for its terminal result.

- Observation (2026-11-25): after rebasing onto the current `main`,
  `make test` passed all 1,920 nextest cases (4 skipped) and both compile-fail
  harnesses, but one frontend audit test failed. The Makefile's exact Cargo
  audit command includes `RUSTSEC-2026-0594`; the test's expected command omits
  it. The mismatch was independent of pagination telemetry. Resolution:
  `scripts/makefile-audit.test.mjs` now includes the Makefile's ignore, and the
  complete test target passes. The first failing log is retained as evidence:
  `/tmp/test-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-post-replay.out`.

- Observation (2026-11-25): remote `main` advanced again after the complete
  six-gate run. The new target adds three commits across seven paths, with no
  overlap against the current 11-commit child diff. Replayed those 11 commits
  onto `a52e231c069656402dcc5899a9a4cce05b5dc397`; `range-diff` matched every
  commit, with no conflicts or empty commits. The second replay used the
  built-in `zdiff3` merge file driver to bypass ambient Weave selection.
  Recovery refs, path manifests, and the binary patch are recorded in
  `/tmp/backend-4-2-3-enforce-pagination-telemetry-pre-rebase2-2026-11-25.md`.
  New candidate: `f9963640b8d9f2a4958477ad2e6b96af3c57e30c`. The full six-gate
  sequence passed on that candidate; earlier gate results are historical.

- Observation (2026-11-29): the rebase target had absorbed two of this
  branch's incidental changes. Main's `24ab11d` already adds
  `googletest = "0.14"` as a backend dev-dependency, so this plan's separate
  `"0.14.3"` entry was a duplicate key after merging; keeping main's entry let
  the Cargo.lock churn disappear entirely, and the focused test compiles
  against it unchanged. Main's `07aabb6` also rewrote the two frontend audit
  test files to exactly the versions this branch had formatted, so `b8e3dd6`
  became legitimately empty and was dropped rather than replayed as a no-op.

- Observation (2026-11-29): Weave is enrolled user-wide for Rust, Python, and
  TypeScript paths through `~/.config/git/attributes`, so the semantic driver
  participated in the rebase even though no repository attribute selects it. It
  merged `backend/src/domain/ports/mod.rs` cleanly; the event recorded one
  entity added on each side and no conflicts, and inspection confirmed the
  final module exports both main's new ports and this plan's pagination page
  metrics items. The rest of the Rust resolution remained with Git's zdiff3
  merge.

- Observation (2026-11-29): the plan's scope tolerance names roughly 900 net
  source lines, but the completed series changes about 2,150 net lines outside
  the ExecPlan, most of it tests and documentation required by the plan's own
  verification obligations. Every production and test path touched was named by
  the plan's milestones or verification plan, so this is an estimate miss, not
  unplanned scope; it is recorded here instead of being treated as a breach.

- Observation (2026-11-29): the new production-image job exposed that the
  Dockerfile had never been built in CI. The builder image honours the
  repository's pinned nightly through `rust-toolchain.toml`, so the nightly
  flags work, but the rust image had no linker for `-fuse-ld=mold` even though
  `.cargo/config.toml` passes `-fuse-ld=mold`; every build-script link failed
  with `collect2: fatal error: cannot find 'ld'`. Installing the Debian package
  that provides `-fuse-ld=mold` (and `/usr/bin/ld.mold`) is sufficient; a
  minimal container build confirmed the link succeeds after the install.

- Observation (2026-11-29): two plausible guard designs fail on Traefik, and
  the assessment caught both. An endpoint-less Service is skipped with the
  default `allowEmptyServices=false`, so the `/` catch-all serves `/metrics`. A
  guard on an unprivileged port is not a security boundary, because the chart
  previously allowed the backend to listen on that port. The final design
  selects the backend pods (live endpoints) and forwards to privileged port 1,
  which the non-root backend cannot bind; the chart now fails rendering if the
  backend would run as root, gain `NET_BIND_SERVICE`, listen on port 1 in any
  decimal form, or supply `PORT` through `secretEnvFromKeys`, and it requires
  the pod's `net.ipv4.ip_unprivileged_port_start` sysctl to be at least 1024.
  Traefik also rejects user router priorities above `MaxInt-1000` and sorts
  explicit priorities ahead of default ones, so the guard uses `MaxInt-1000`
  and the chart rejects a user priority annotation on the main ingress. The
  guard copies the main ingress annotations so both routes match the same TLS
  mode and entrypoints.

- Observation (2026-11-29): an external-path guard cannot cover paths that a
  rewriting middleware changes before they reach the backend. The public
  listener must be constrained at configuration time: reject non-`/` paths and
  rewriting annotations, make the listener port chart-owned, and reject
  privilege escalations that would let the backend bind the guard port.

## Decision log

- Decision: do not begin EP-M0 until prerequisite PR #460 has landed.
  Rationale: the plan requires the competing metrics pattern to be present
  before implementation and explicitly says to stop and escalate otherwise.
  GitHub readback on 2026-10-14 showed PR #460 still open at head `2d1070a`,
  while `main` is at `9f4baf0`. Recheck the merged adapter and port shape
  before resuming. Date/Author: 2026-10-14, execution lead.

- Decision: resume the plan after PR #460 merged, preserving its metrics port
  pattern and the selected ingress exclusion plus in-cluster ServiceMonitor.
  Rationale: the user directed execution of this exact plan on 2026-11-22,
  after the prerequisite landed; this resolves the plan's explicit approval
  gate for the selected deployment mitigation. V-IMAGE-SCRAPE will verify the
  rendered ingress and live image before completion. Date/Author: 2026-11-22,
  user instruction, recorded by execution lead.

- Decision: replay only `ed897e0..c614dcf` onto `f37928e`. Rationale: PR #459
  records `ed897e0` as its base; it is the unique merge base with PR #460's
  preserved head; the complete three-commit suffix contains only plan
  revisions, with no merge commits or inherited metrics-pattern changes.
  `range-diff` confirmed the replay preserved all three commits. Date/Author:
  2026-11-22, execution lead.

- Decision: do not carry a traversal-depth counter inside the opaque cursor.
  Rationale: six independent objections, each sufficient alone. The cursor is
  explicitly unsigned and client-editable
  (`backend/crates/pagination/src/cursor/mod.rs:13-16`), so a forged `u32::MAX`
  permanently poisons a monotonic histogram `_sum` with one request. Depth has
  no defined meaning under `Prev`, because `boundary_cursor` mints both a next
  and a previous cursor from the same page. It breaks `Cursor`'s derived
  `PartialEq`, under which two cursors at the same sort position must compare
  equal. It is non-monotonic across a rolling deploy, biased low precisely when
  a dashboard is being watched. It would silently drop on decode given the
  `CursorWire` asymmetry, with vacuous round-trip tests. And it inverts the
  dependency direction of a leaf crate that roadmap 4.2.4 is about to give a
  second consumer. The roadmap asks for "page traversal counts", which counters
  satisfy directly. Date/Author: 2026-08-16, drafting agent, on unanimous
  design-review finding.

- Decision: derive mean traversal depth and mean page size in the query
  layer from two counters rather than recording histograms. Rationale: page
  size is a bounded small integer in `1..=100`, so
  `rate(rows_returned_total) / rate(pages_total)` is the standard idiom and
  costs 3 series instead of 18. Dropping both histograms takes worst-case
  cardinality from 57 to 21 series per endpoint, and removes two label slices
  that were provably constant: `page_size{limit_source="default"}` is always
  20, and depth on a first page is always 1. Date/Author: 2026-08-16, drafting
  agent.

- Decision: follow the approved pattern from
  `docs/execplans/competing-metrics-patterns.md` exactly — a port in
  `domain::ports`, a `NoOp`, a Prometheus adapter in `outbound::metrics` taking
  `&Registry`, injected at the composition root. Rationale: that plan is the
  accepted resolution of the repository's two competing metrics patterns and
  explicitly deletes the module-level global this work would otherwise have
  reused. Building on the deleted pattern would be immediately obsolete. The
  design review reached the same conclusion independently, on the grounds that
  roadmap 4.2.4 to 4.2.8 give this port a second consumer and that per-registry
  construction removes the `#[serial]` tax the global imposes on tests.
  Date/Author: 2026-08-16, drafting agent.

- Decision: use the provided-method idiom from the approved plan — a
  required `increment` hook and a provided `record` that emits the structured
  log and then calls `increment` — but emit at `debug!` rather than `info!`.
  Rationale: the idiom keeps log-always, count-when-enabled semantics in one
  place and gives `NoOp` logging for free. The level differs because the
  approved plan's event fires on *errors*, which are rare, whereas this one
  fires on every successful page. At 500 requests per second across twenty pods
  a ~300-byte JSON line per request is roughly 259 GB per day; and because
  `tracing_subscriber::fmt` holds a global stdout mutex across serialization
  and the write syscall, it costs an estimated 25 to 50 times more CPU than the
  counter increment it accompanies. `debug!` keeps the fallback available
  without making it the default cost. Date/Author: 2026-08-16, drafting agent.

- Decision: the port is synchronous, infallible, and takes its observation
  by value. Rationale: matches `RouteQueueMetrics` and the approved plan.
  Counter increments cannot meaningfully fail, and a `Result` here would either
  be discarded at every call site — as every `IdempotencyMetrics` caller does
  with `let _ =` — or invite a `?` that turns a dropped metric into a failed
  read request. With `endpoint` as an enum every field is `Copy`, so the
  observation is around 32 bytes and passing by value avoids the pointer
  indirection that `IdempotencyMetricLabels` needs only because it holds
  `String`. Date/Author: 2026-08-16, drafting agent.

- Decision: move `PageTraversal` into the domain and delete
  `UsersPageDirection` rather than defining a second enum. Rationale:
  `backend/src/inbound/http/users_pagination.rs:89-97` already defines exactly
  `First | Next | Prev` with the same intended label strings, and it has no
  users outside that module. `AGENTS.md` requires sweeping for an existing
  equivalent before adding an abstraction. Two copies would drift, and roadmap
  4.2.4 would need a third or a conversion. Date/Author: 2026-08-16, drafting
  agent.

- Decision (2026-11-23): group the page limit, row count, limit provenance,
  and continuation signal in `PaginationPageDelivery`, the input to
  `PaginationPageObservation::new`. Rationale: the initial six-argument
  constructor exceeded the repository's configured Clippy threshold of four. A
  Leta and text search found no existing domain value with this response shape.
  The value type is owned by the pagination metrics port and is used only to
  construct a saturated observation; adapters continue to consume the
  observation. This keeps the constructor small without adding a runtime
  abstraction or dependency. Date/Author: 2026-11-23, execution lead.

- Decision: `LimitSource` has three variants, `Default`, `Explicit`, and
  `Clamped`. Rationale: `normalize_limit` in
  `backend/crates/pagination/src/params.rs:98-104` clamps with
  `value.min(MAX_LIMIT)`. The users adapter pre-rejects oversized limits with a
  400, so the clamp is unreachable there today, but the crate contract promises
  clamping and roadmap 4.2.4 to 4.2.6 consume `PageParams` directly. A
  two-variant enum would permanently discard "how often do clients ask for more
  than the maximum", which is among the more actionable things this telemetry
  could report. Date/Author: 2026-08-16, drafting agent.

- Decision (2026-11-29): supersede the three-variant `LimitSource` decision and
  remove `Clamped`. Rationale: the users adapter pre-rejects oversized limits
  with a 400, so the variant is unreachable at the only endpoint this port
  serves; a permanently zero series adds cardinality and documentation surface
  without evidence. The two variants match the `limit_source` values the
  endpoint can actually emit. Reintroduce `Clamped` together with the folding
  rule for an endpoint that accepts and clamps an oversized limit, rather than
  carrying an unexercised branch. Date/Author: 2026-11-29, execution lead, on
  formal review finding.

- Decision: introduce `googletest` 0.14.3 as a backend dev-dependency.
  Rationale: the requester asked for googletest assertions, was shown that
  `docs/execplans/backend-5-2-2-job-structs-for-generate-route-and-
  enrichment.md:1277`
  records the crate being added and then deliberately removed in the
  immediately preceding roadmap item, and reaffirmed the choice with that
  evidence in hand. Under `AGENTS.md` a reaffirmed request is a requirement.
  The crate is Apache-2.0 with a minimum supported Rust version of 1.85.0,
  compatible with the pinned 1.90.0 toolchain. To stop the decision oscillating
  a third time, EP-M6 records it as the standing convention in
  `docs/developers-guide.md`. Date/Author: 2026-08-16, requester, recorded by
  drafting agent.

- Decision: enable the `metrics` feature in the production container image
  and close the public `/metrics` path at the ingress. Rationale: the requester
  chose to enable the feature so that pagination telemetry is not dead code in
  production. Subsequent inspection showed the ingress routes `/` to the same
  port `actix-web-prom` serves `/metrics` from, so enabling the feature without
  an ingress change would publish unauthenticated operational data. The ingress
  exclusion plus an in-cluster ServiceMonitor is the smallest change that
  delivers the requested behaviour safely. **This specific mitigation is an
  assumption pending confirmation; see `Risks`.** Date/Author: 2026-08-16,
  requester (feature) and drafting agent (mitigation).

- Decision: do not extend `tools/architecture-lint` in this plan, and do not
  touch `RouteMetrics`. Rationale: `competing-metrics-patterns` EP-M4 removes
  the dead `RouteMetrics` port and EP-M5 extends the lint to forbid
  `prometheus` imports outside the sanctioned modules. Duplicating either would
  conflict. This plan depends on both and asserts neither. Date/Author:
  2026-08-16, drafting agent.

- Decision (2026-11-29): protect the public `/metrics` path with an exact route
  to a guard Service that selects the backend pods but forwards to privileged
  port 1, instead of a Traefik `Middleware` or a selector-less Service.
  Rationale: the hosted assessments showed three fail-open paths. A middleware
  reference that cannot resolve leaves the protection router unavailable while
  the `/` catch-all still reaches the backend. A selector-less Service has no
  endpoints, and Traefik's default `allowEmptyServices=false` then skips the
  route entirely. An unprivileged guard port is not a boundary, because the
  backend could be configured to listen on it. The final design keeps live
  endpoints by selecting the backend pods, but targets a privileged port the
  non-root backend cannot bind; the chart fails rendering if the backend would
  run as root, add `NET_BIND_SERVICE`, configure `PORT` to the guard port in
  any decimal form, or supply `PORT` through `secretEnvFromKeys`, and it
  requires the pod sysctl `net.ipv4.ip_unprivileged_port_start` to be at least
  1024. Traefik rejects user priorities above `MaxInt-1000` and sorts explicit
  priorities ahead of default ones, so the guard uses `MaxInt-1000` and the
  chart rejects a user `router.priority` annotation on the main ingress. The
  guard copies the main ingress annotations so it matches the same entrypoints
  and TLS mode. It needs no middleware, and the in-cluster ServiceMonitor still
  scrapes the main ClusterIP service. Date/Author: 2026-11-29, execution lead,
  responding to the third and fourth assessments. The decision is recorded in
  [ADR 006](../adrs/adr-0006-public-metrics-ingress-guard.md) and summarized in
  `docs/wildside-backend-architecture.md` under "Public metrics ingress
  protection".

- Decision (2026-11-29): reject path-rewriting ingress configurations and
  make the listener port and privilege chart-controlled, rather than extending
  the external guard. Rationale: a custom `/api` path combined with a
  `StripPrefix` middleware can forward `/api/metrics` to the backend as
  `/metrics`, which the external guard cannot match; an image ENV or a
  privileged container can also reopen port 1. The chart now allowlists only
  non-rewriting TLS and certificate annotations, requires ingress paths to be
  exactly `/` with `Prefix`, rejects privileged mode, always sets `PORT` from
  the chart so the image ENV cannot choose it, and checks a numeric-zero
  `runAsUser` without Helm's zero-dropping `default`. A seeded listening-server
  test covers the full traversal and scrape. Date/Author: 2026-11-29, execution
  lead, responding to the fifth assessment.

- Decision (2026-11-29): add two real-adapter traversal tests to discharge
  V-COUNTS-MATCH at the Prometheus boundary. Rationale: the embedded-PostgreSQL
  BDD scenarios record observations before the adapter, so they cannot prove
  the gathered counter totals. One test drives an in-process Actix test
  service, the real `PrometheusPaginationPageMetrics` adapter, and a fresh
  registry through first/next/next/prev. The second starts a seeded listening
  server with the real metrics layer and asserts the exact scraped totals, so
  the acceptance sequence also covers the listening HTTP boundary. Date/Author:
  2026-11-29, execution lead, responding to the assessment.

- Decision (2026-11-29): format the trace identifier only when the page-delivery
  debug event is enabled. Rationale: the previous `record` implementation
  allocated a `String` unconditionally, contradicting the plan's no-allocation
  requirement for the metrics-only path. A `tracing::enabled!` guard keeps the
  event and its fields for debug builds while production keeps two atomic
  increments. Date/Author: 2026-11-29, execution lead, responding to the
  assessment.

- Decision (2026-11-29): treat the requester's direction to continue
  implementation as the disposition of the plan's file-count and line-count
  tolerance. Rationale: the completed series exceeds the rough 24-file and
  900-line estimates, but every changed path is named by the approved plan's
  milestones, verification plan, or documentation obligations; the excess is
  test and documentation mass required by those obligations, not unplanned
  production surface. The requester directed completion on 2026-11-29 with the
  scope already visible in Progress. Date/Author: 2026-11-29, execution lead,
  recording the requester's standing instruction.

## Outcomes & retrospective

Implementation is complete and all local gates pass. The sequencing blocker was
resolved, and the branch is based on the merged metrics-pattern work. EP-M1
through EP-M5 installed the domain port, the Prometheus adapter, one traversal
type, HTTP emission, and composition-root wiring. EP-M6 enabled the feature in
the shipped image, added the chart's ServiceMonitor and ingress protection,
added the production-image CI scrape, and updated the documentation and
roadmap. The remaining acceptance activity is hosted: the repaired head's CI
must show the `pagination-image` job passing again, the completeness assessment
must clear on that head, and `pr-babysitting` owns readiness, review
conversation, and merge.

Two implementation lessons are worth carrying forward. First, the ingress
exclusion cannot be expressed as "do not route `/metrics`" while a `/` prefix
rule exists; it needs an exact route with higher precedence. The first design
used a Traefik `Middleware` rewrite, but review showed that a missing
middleware reference can fail open and that a fixed router priority is not a
controller-independent guarantee. The final design points the exact route at a
service that selects the backend pods but forwards to privileged port 1, which
the non-root backend cannot bind, so it fails closed on the verified Traefik
v3.8 controller; other controllers rely on exact-path precedence and the
chart's render checks and needs no controller-specific configuration. Second,
Helm validates `values.schema.json` before rendering templates, so a schema
enum produces a `service/type` error path rather than the template guard's
`service.type` message; the render test accepts either spelling because both
guards exist.

## Context and orientation

The backend is an Actix Web application under `backend/`, laid out hexagonally.
`backend/src/domain/` holds pure business logic, with port traits — interfaces
the domain requires — one per file under `backend/src/domain/ports/` and
re-exported from its `mod.rs`. `backend/src/inbound/http/` holds driving
adapters, that is, HTTP handlers. `backend/src/outbound/` holds driven
adapters, with Prometheus implementations under `backend/src/outbound/metrics/`.
`backend/src/server/mod.rs` is the composition root, selecting real or `NoOp`
implementations from configuration and the `metrics` cargo feature.

Keyset pagination, sometimes called cursor pagination, returns a page of rows
plus an opaque token identifying the position of the last row in a stable sort
order. The client sends that token back to fetch the adjacent page. There is no
page number, which is why "how deep has this client traversed" is not directly
observable from a single request.

The shared primitives live in `backend/crates/pagination`, a transport-neutral
and persistence-neutral leaf crate providing `Cursor<Key>`, `Direction`,
`PageParams`, and the `Paginated<T>` envelope, with a default page size of 20
and a maximum of 100.

`GET /api/v1/users` is the only endpoint on that crate today. Its request path
is worth following, because every value this plan records is already in scope
somewhere along it.

- `backend/src/inbound/http/users.rs:219-230` — `list_users` obtains the
  session user, calls `parse_users_page_params`, calls the `UsersQuery` port,
  and calls `build_users_page_response`.
- `backend/src/inbound/http/users_pagination.rs:128-147` —
  `parse_users_page_params` parses the raw query, decodes the cursor, and
  returns `(PageParams, ListUsersPageRequest, UsersPageDirection)`. Whether
  `limit` was supplied is visible here as `params.limit.is_none()`.
- `backend/src/inbound/http/users_pagination.rs:89-97` —
  `UsersPageDirection` is already `First | Next | Prev`.
- `backend/src/inbound/http/users_pagination.rs:192-211` —
  `build_users_page_response` holds `has_more`, the row vector, the effective
  limit, and both boundary cursors simultaneously. This is the single point
  where every field of an observation is available.
- `backend/src/inbound/http/users_pagination.rs:233-248` —
  `boundary_cursor` decides which links are emitted, from the tuple of page
  direction, cursor direction, and `has_more`.

The admin provenance endpoint at `backend/src/inbound/http/admin_enrichment.rs`
uses a separate legacy `before` cursor scheme and is out of scope; roadmap
4.2.4 to 4.2.8 migrate it, and the port defined here is shaped so that it can
adopt this telemetry without change.

Terminology used below. A *port* is a trait owned by the domain describing
something the domain needs. An *adapter* implements a port against real
infrastructure. *Cardinality* is the number of distinct time series a metric
produces, which is the product of its label value counts. A *terminal* page is
one with no further page in the direction of travel.

## Conformance basis

No Terms of Reference document exists. The upstream artefacts are as follows.

- `docs/backend-roadmap.md:246-247` — roadmap item 4.2.3, the requirement
  discharged here. Items 4.2.4 to 4.2.8 are the scheduled second consumer.
- `docs/keyset-pagination-design.md` — the pagination crate design,
  including the ordering contract and the explicit statement at lines 290-310
  that cursors are unsigned and client-tamperable.
- `docs/wildside-backend-architecture.md` — the hexagonal guardrails at
  lines 118-300, the shared pagination crate narrative at lines 2001-2066 where
  roadmap 4.2.2 recorded its metric, and the custom metric catalogue at lines
  2565-2593.
- `docs/execplans/competing-metrics-patterns.md` — **the authoritative
  metrics pattern**. This plan consumes its port shape, its `NoOp` convention,
  its composition-root injection, and its deletion of
  `backend/src/observability/`.
- `docs/execplans/backend-4-2-1-replace-users-offset-pagination-with-new-crate.md`
  and `docs/execplans/backend-4-2-2-surface-pagination-aware-errors.md` — the
  immediately preceding items on this endpoint.
- `AGENTS.md` and `docs/documentation-style-guide.md` — style, gates, and
  documentation obligations.

Trace links:

```plaintext
ROADMAP-4.2.3 (page size)        -> EP-M1 -> EP-M4 -> V-COUNTS-MATCH
ROADMAP-4.2.3 (cursor direction) -> EP-M3 -> EP-M4 -> V-OUTCOME-DERIVED
ROADMAP-4.2.3 (traversal counts) -> EP-M2 -> EP-M4 -> V-COUNTS-MATCH
CONS-PATTERN-A (approved idiom)  -> EP-M1 -> EP-M2 -> V-LOG-ALWAYS
ARCH-PORTS-HOME                  -> EP-M1 -> backend/src/domain/ports/pagination_page_metrics.rs
EP-WIRED (no dead adapters)      -> EP-M5 -> V-WIRED
EP-PROD (telemetry in the image) -> EP-M6 -> V-IMAGE-SCRAPE
```

## Verification plan

Axioms, not verified here. The `prometheus` crate aggregates `IntCounterVec`
increments correctly and renders them through `Registry::gather`.
`actix-web-prom` serves a registry at `/metrics`. `tracing` delivers structured
events to installed subscribers. Diesel and PostgreSQL return rows in the
requested order. Repository-owned logic is verified against a real
`prometheus::Registry` and a real embedded PostgreSQL instance, never a mock of
either.

The change introduces four non-trivial invariants and one behavioural contract.
Each is stated below with its method, domain, artefact, evidence, and
non-vacuity argument.

- Obligation: V-LABEL-CLOSED — every label tuple this adapter can emit is
  drawn from a finite set of at most 15 combinations per endpoint, namely 12 for
  `pages_total` (3 traversals × 2 outcomes × 2 limit sources) and 3 for
  `rows_returned_total` (3 traversals). Method: exhaustive table-driven sweep
  over the full Cartesian product, asserting each combination produces a
  distinct, gatherable series, plus the compile-time closure that every label
  value originates from a fieldless enum with `const fn as_label`.
  `backend/tests/pagination_labels_compile_fail.rs` pins that closure with two
  trybuild fixtures: one passes strings where each label enum is required, and
  one names variants outside every enum, including the removed
  `LimitSource::Clamped`. Rationale: the domain is finite and small, so
  enumeration is complete; property generation would add nothing a full sweep
  does not already give. Domain: all 12 and all 3 combinations. Artefact:
  `backend/tests/prometheus_pagination_pages_unit.rs` and
  `backend/tests/pagination_labels_compile_fail.rs`. Evidence: red — the
  focused test failed to compile before the adapter existed, as expected; see
  `/tmp/red-prometheus-pagination-pages-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44.out`;
  green — the strengthened `make test` passed; `Registry::gather` reported 15
  series, the row totals for `first`, `next`, and `prev` were 4, 8, and 12, and
  the exposition snapshot pins every family, label, and value. See
  `/tmp/test-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m2-strengthened.out`.
  Non-vacuity: mapping `LimitSource::Explicit` to the `Default` label
  collapses six page series, reducing the total from 15 to 9; the
  aggregate-series assertion fails with that observed count.

- Obligation: V-LABEL-CORRECT — each gathered series carries the label
  *names* paired with the intended *values*, not merely a distinct combination
  of values. Method: assert over `Registry::gather`, reading `label_pair()` on
  a representative sample and checking name-to-value pairing explicitly, for
  example that the pair named `traversal` holds `"prev"` and the pair named
  `outcome` holds `"terminal"`. Rationale: V-LABEL-CLOSED counts series and
  would pass unchanged if the four label values were transposed, because a
  permutation of values across a fixed set of names yields exactly the same
  number of distinct series. Every dashboard and alert would then be silently
  wrong. A count-based assertion cannot detect this, so a separate pairing
  assertion is required. This is the vacuity hole V-LABEL-CLOSED cannot close
  by itself. Domain: one series per metric family, chosen so that all four
  label values differ from one another, so that no transposition is a fixed
  point. Artefact: `backend/tests/prometheus_pagination_pages_unit.rs`.
  Evidence: red — the focused test failed to compile before the adapter
  existed; see
  `/tmp/red-prometheus-pagination-pages-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44.out`;
  green — the full test gate passed and the pairing assertions passed.
  Non-vacuity: swapping `traversal` and `outcome` in the label array makes this
  pairing test fail, while the label-count test still passes; see
  `/tmp/mutation-pagination-label-correct-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44.out`
  and
  `/tmp/mutation-pagination-label-closed-transposed-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44.out`.
  Both outcomes are recorded because they demonstrate the gap between these
  obligations.

The complete EP-M2 gate sequence passed sequentially after the row-counter
sweep was strengthened with distinct traversal totals. Logs:

- `make check-fmt`:
  `/tmp/check-fmt-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m2-strengthened.out`.
- `make lint`:
  `/tmp/lint-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m2-strengthened.out`.
- `make typecheck`:
  `/tmp/typecheck-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m2-strengthened.out`.
- `make test`:
  `/tmp/test-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m2-strengthened.out`.
- `make markdownlint`:
  `/tmp/markdownlint-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m2-strengthened.out`.
- `make nixie`:
  `/tmp/nixie-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m2-strengthened.out`.

`make lint` passed both Whitaker manifests and architecture lint. It emitted
the pre-existing warning at `.github/workflows/dependabot-automerge.yml:7:1`
about a truthy value; the gate exited successfully.

EP-M3 also passed all six gates. The first lint attempt was terminated with
exit 143 during backend Whitaker while compiler requests were queued; its log
contains no code finding. A complete retry passed all lint stages in 734
seconds. The acceptance search `rg UsersPageDirection backend` returned no
references. Logs:

- `make check-fmt`:
  `/tmp/check-fmt-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m3-2.out`.
- First `make lint` attempt (terminated):
  `/tmp/lint-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m3.out`.
- Successful `make lint` retry:
  `/tmp/lint-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m3-lint-retry.out`.
- `make typecheck`:
  `/tmp/typecheck-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m3.out`.
- `make test`:
  `/tmp/test-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m3.out`.
- `make markdownlint`:
  `/tmp/markdownlint-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m3.out`.
- `make nixie`:
  `/tmp/nixie-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m3.out`.

EP-M6 passed all nine final gates on the pre-rebase candidate (HEAD `6fa68ff`
plus working-tree patch SHA-256
`79326ea738c4ee0ac5ee93abe8607fc0e97ffa056c62ea7e1e1b330b0e461cf4`, with
`typos.toml` unchanged). `make test` took 4,640 seconds and passed 1,923
nextest cases (4 skipped), both compile-fail targets, 92 Vitest cases across 7
files, 170 Bun frontend tests, 3 token tests, 632 workflow-contract tests (1
skipped), 121 script tests (13 skipped), and 14 lint-actions tests. After the
rebase onto `07aabb6`, the same nine gates passed again on candidate `b262fbc`:
2,790 nextest cases (4 skipped), the three compile-fail targets, 92 Vitest
cases, 170 Bun tests, 3 token tests, 676 workflow-contract tests (1 skipped),
121 script tests (13 skipped), and 14 lint-actions tests. The combined
`make test` invocation on the rebased tree was stopped by the gate runner's
time cap after nextest passed; its remaining phases were run separately and all
passed. The first `make lint` attempt on the pre-rebase tree was stopped by the
harness cap rather than by a finding; its partial log has the
`.attempt1-killed` suffix and the complete retry is the canonical evidence.
Non-blocking pre-existing noise: two Redocly `no-unused-components` warnings in
`spec/openapi.json`, one Cargo `unused config key` warning in
`.cargo/config.toml`, and the Dependabot `truthy` workflow warning. Logs use the
`m6-final` and `rebased-final` (plus per-phase `test-frontend`,
`test-workflow-contracts`, `test-scripts`, `test-lint-actions`, and
`test-compile-fail`) suffixes under `/tmp` for `make check-fmt`, `make lint`,
`make typecheck`, `make test`, `cargo check -p backend --no-default-features`,
`make markdownlint`, `make nixie`, `helm lint --strict`, and `make yamllint`.

- Obligation: V-RECORD-NOT-INCREMENT — the inbound adapter reaches the port
  through `record`, so the structured log is emitted on every delivered page
  when the subscriber enables the debug event, and passes an observation whose
  fields match the response actually returned. Method: unit test with a
  `mockall` mock of the port, asserting `record` is called exactly once per
  delivered page with the expected observation, and that `increment` is never
  called directly by inbound code. Rationale: the provided-method idiom is only
  load-bearing if call sites use it; a caller that reaches for `increment`
  compiles, passes every counter assertion, and silently loses logging in all
  builds. No type check catches this. Domain: one call per traversal variant.
  Artefact: `backend/src/inbound/http/users_pagination/telemetry.rs` tests.
  Evidence: red — fails before emission exists; green — the three traversal
  cases pass. Non-vacuity (recorded 2026-11-29): rewriting the call site to
  `increment` failed all three cases with "No matching expectation found"
  (`/tmp/mutation-record-to-increment-record-test.out`) while the real-adapter
  traversal test still passed
  (`/tmp/mutation-record-to-increment-counters-test.out`); reverting the call
  site restored all three cases
  (`/tmp/mutation-record-reverted-record-test.out`).

- Obligation: V-OUTCOME-DERIVED — `outcome` is `Terminal` exactly when the
  boundary link for the direction of travel is absent, and `Continuing`
  otherwise. The handler must consume the emitted link rather than duplicate
  the query's `has_more` decision. Method: exhaustive parameterized test over
  the same tuple space that `boundary_cursor` dispatches on — page direction ×
  cursor direction × `has_more` — asserting the derived outcome against the
  emitted links. Rationale: the domain is 3 × 2 × 2 = 12 cases. Exhaustive
  enumeration over a finite domain is a complete argument, so a deductive proof
  would restate rather than strengthen it. This is why no `verus` obligation is
  raised. Domain: all 12 combinations, including the first-page missing
  previous link and the unconditional next/previous links on next/previous
  traversals. Artefact:
  `backend/src/inbound/http/users_pagination/telemetry.rs` tests. Evidence: red
  — written before the derivation exists; green — all 12 pass. Non-vacuity: the
  `(First, Prev)` case is the named negative control: it has no previous link
  while the first-page next link can exist, so deriving a first-page outcome
  from the previous link must fail. Inspection of all 12 dispatch cases shows
  that the link in the current traversal direction equals `has_more` in each
  case; therefore a mutation that substitutes `!has_more` is observationally
  equivalent on this finite domain and cannot serve as a discriminating mutant.
  The test instead checks the actual emitted link and guards against using the
  opposite boundary.

- Obligation: V-OBS-SATURATES — a constructed observation always satisfies
  `returned_rows <= page_limit`, and `returned_rows < page_limit` implies
  `!has_more`. Violations indicate a server defect and must saturate, never
  panic, because a telemetry defect must not fail a served request. Method:
  property test over arbitrary `usize` pairs and both `has_more` values,
  asserting both invariants hold of the constructed value. Rationale: the input
  domain is unbounded, and the interesting behaviour is at and beyond the
  boundary, which enumeration cannot cover. Domain: `page_limit` in `1..=100`,
  `returned_rows` in `0..=usize::MAX`, `has_more` both values. Artefact:
  `backend/src/domain/ports/pagination_page_metrics.rs` tests. Evidence: red —
  fails before the saturating constructor exists; green — passes with a
  recorded case count. Non-vacuity: every property case must exercise short,
  full, and over-limit row counts, each with both continuation values. A
  mutation that fails to clamp short-page continuation or returned rows must be
  rejected by the corresponding case. A mutation removing the `.min()` clamp
  must be rejected by the first over-limit case.

- Obligation: V-LOG-ALWAYS — the provided `record` method emits the
  structured event with correct field values for every implementation, including
  `NoOp`, and therefore in builds without the `metrics` feature, whenever the
  subscriber enables the debug event. Method: unit test capturing `tracing`
  output with the already-present `tracing-test` dev-dependency, asserting on
  the `endpoint`, `traversal`, `outcome`, `limit_source`, and `rows` field
  values. Rationale: the invariant concerns an observable side effect that no
  type check can see. Domain: one call per traversal variant against
  `NoOpPaginationPageMetrics`. Artefact:
  `backend/src/domain/ports/pagination_page_metrics.rs` tests. Evidence: red —
  fails to compile against the absent port; green — passes. Non-vacuity:
  asserting field *values* rather than mere event presence means both a silent
  implementation and a wrong-label implementation fail.

- Obligation: V-COUNTS-MATCH — traversing N pages forward produces exactly N
  increments of `pages_total` with `traversal` in `{first, next}` and the
  correct `rows_returned_total` sum; a subsequent backward step produces one
  increment with `traversal="prev"`. Method: behavioural tests with
  `rstest-bdd`, extending
  `backend/tests/features/users_list_pagination.feature` against embedded
  PostgreSQL with the existing five-user ordered seed. Rationale: this is the
  end-to-end contract the roadmap item names, and it crosses the HTTP boundary,
  the port, and the adapter together. Domain: full forward traversal to
  exhaustion, a next-then-previous traversal, and a default-limit versus
  explicit-limit pair. Artefact:
  `backend/tests/features/users_list_pagination.feature` and
  `backend/tests/users_list_pagination_bdd/`. Evidence: red — the new scenarios
  fail because no counter moves; green — the recorded observation sequence
  matches the scenario table. Boundary evidence (2026-11-29): the
  `gathered_counters_match_forward_and_backward_traversals` test drives an
  in-process Actix test service, the real `PrometheusPaginationPageMetrics`
  adapter, and a fresh registry through first/next/next/prev, then asserts
  gathered page totals of one each for first-continuing, next-continuing,
  next-terminal, and prev-continuing, and row totals of 2, 3, and 2. The
  `seeded_listening_server_gathers_forward_and_backward_totals` test repeats
  the sequence through a seeded listening server with the metrics layer and
  asserts the same values in the scraped exposition, so the listening HTTP
  boundary is covered separately. The in-process test also asserts that the
  first-terminal series is zero. Log: `/tmp/focused-prom-traversal.out`.
  Non-vacuity: the scenarios and the gathered test assert exact counter values,
  not merely non-zero ones, so an implementation that increments on every
  request regardless of traversal fails the `traversal="prev"` case. The
  recorded `increment` mutation left this test green while the log test failed,
  which is the required sibling behaviour.

- Obligation: V-WIRED — a server constructed through the ordinary
  composition path with metrics enabled actually exposes both metric families at
  `/metrics`. Method: extend the existing real-server test at
  `backend/src/tests.rs:151-174`, which already starts a server with metrics
  attached, to issue `GET /metrics` and assert both family names appear; and
  extend `backend/tests/state_builders_composition_unit.rs` and
  `backend/tests/startup_mode_composition_bdd.rs` to assert the port is bound
  to the Prometheus implementation rather than the `NoOp` when a registry is
  present. Rationale: this is the only obligation that distinguishes "the
  adapter works" from "the adapter runs". Two existing adapters pass thorough
  unit tests while never being constructed in production. Domain:
  metrics-enabled composition with and without a database pool. Artefact:
  `backend/src/tests.rs`, the two composition suites. Evidence: red — the
  scrape assertion fails before EP-M5 wires anything; green — both family names
  appear in the response body. The deletion mutation was repeated at `b6475df`
  on 2026-12-03: making `build_pagination_page_metrics` ignore the registry made
  `create_server_scrape_contains_pagination_metrics_for_delivered_page` fail at
  `backend/src/tests.rs:280` (`scrape_exit=100`, log
  `/tmp/vwired-mutation-scrape2.out`), while `pagination_page_metrics_unit` and
  `prometheus_pagination_pages_unit` stayed green with 8 of 8 tests passing
  (`unit_exit=0`, log `/tmp/vwired-mutation-unit.out`). The source was restored
  and `git diff --exit-code -- backend/src/server/mod.rs` passed. Non-vacuity:
  deleting the wiring line in the composition root must make this fail while
  every unit test still passes. That is precisely the historical failure this
  obligation exists to catch, so the mutation must be performed and recorded.

- Obligation: V-FEATURE-OFF — the crate builds and its tests pass without
  the `metrics` feature, and page telemetry still logs. Method:
  `cargo check -p backend --no-default-features`, plus V-LOG-ALWAYS, which is
  not feature-gated. Rationale: feature-off behaviour is encoded as `NoOp`
  selection at composition and must be proven by compiling both configurations.
  Non-vacuity: removing the `NoOp` arm from the composition root fails the
  feature-off compile.

- Obligation: V-IMAGE-SCRAPE — the artefact actually deployed serves the
  metrics, and does not serve them publicly. Method: a continuous-integration
  job that builds `deploy/docker/backend.Dockerfile`, runs the container, and
  asserts `GET /metrics` returns 200 containing
  `wildside_pagination_pages_total`; plus a `helm template` assertion that the
  exact public route targets the closed-port guard service rather than the
  backend. Rationale: every other obligation is satisfied by `cargo test`,
  which has been green on a configuration that never shipped. Gating on the
  artefact is the only check that distinguishes them. Evidence (2026-11-29): the
  `pagination-image` job passed on head
  `d698c929cb7b6e2bcb64993cbe09c905a94053d7` in CI run 46235457235 (job
  141260448656), building the metrics-enabled image and asserting the family.
  The negative control built the same Dockerfile without `--features metrics`
  and ran it: `GET /metrics` returned `404` and the family was absent
  (`/tmp/mutation-image-no-metrics-build.out`; the container run is recorded in
  the Progress entry). The guard-removal mutation deleted the exact route and
  guard service, and both Helm guard tests failed with `StopIteration`
  (`/tmp/mutation-ingress-guard-removed.out`); restoring the template made
  `make test-scripts` pass. Non-vacuity: reverting the Dockerfile
  `--features metrics` change removes the served metrics; removing the guard
  route fails the template assertions.

No further non-trivial invariants arise. The change adds no concurrency, no
ordering constraint, no persisted state, and no wire format. `kani` is not
used: there is no unsafe code, no bounded state machine, and no arithmetic
whose overflow behaviour is in question once depth is excluded — and three
prior execplans declined it on the same grounds. `verus` is not used: the only
contractual logic introduced is V-OUTCOME-DERIVED, whose domain is 12 cases,
and exhaustive enumeration discharges it completely rather than approximately,
so a proof would restate the enumeration rather than strengthen it.

## Plan of work

Stage A, complete: reconnaissance, six-lens design review, and this document.

Stages B and C run per milestone, red tests before production code throughout.
Stage D is the documentation and deployment milestone.

**EP-M0 — make room.** Split `backend/src/server/state_builders.rs` (374 of 400
lines at the rebased baseline; it was 383 when this plan was written) along a
cohesive seam so the wiring in EP-M5 has room. No behaviour change; this is a
separate atomic refactor committed on its own, per `AGENTS.md`. Gates must be
green before and after. **Complete:** user-state composition now lives in
`backend/src/server/state_builders/user_state.rs`; the parent is 143 lines and
the child module is 250 lines.

**EP-M1 — the port.** Create
`backend/src/domain/ports/pagination_page_metrics.rs` with the label enums, the
observation type and its saturating constructor, the trait, and the `NoOp`
implementation. Re-export from `backend/src/domain/ports/mod.rs`. Red:
V-LOG-ALWAYS and V-OBS-SATURATES first. No caller changes at this plateau.

**EP-M2 — the adapter.** Create
`backend/src/outbound/metrics/prometheus_pagination_pages.rs` mirroring the
shape of `prometheus_idempotency.rs`:
`new(registry: &Registry) -> Result<Self, prometheus::Error>` constructing both
`IntCounterVec`s and registering them. Resolve all 15 label children in `new`
(12 page series and three row series) and index by discriminant, so the hot
path is two `fetch_add` operations with no lock acquisition. Declare it in
`backend/src/outbound/metrics/mod.rs` behind the same feature gating as its
siblings. Red: V-LABEL-CLOSED.

**EP-M3 — one traversal type.** Move `PageTraversal` into the domain port
module and delete `UsersPageDirection` from
`backend/src/inbound/http/users_pagination.rs`, updating its uses and the two
doctests that mention it. This is a mechanical rename plus a deletion and
should be its own commit.

**EP-M4 — emission.** Create
`backend/src/inbound/http/users_pagination/telemetry.rs` holding the
observation construction and the outcome derivation, keeping the parent module
under the line cap. Change `build_users_page_response` to take a parameter
object rather than a fifth positional argument, since it already sits exactly at
`too-many-arguments-threshold = 4`. Derive `outcome` from the emitted boundary
link for the direction of travel, and `limit_source` from the raw query value
before normalization. Red: V-OUTCOME-DERIVED, then the V-COUNTS-MATCH scenarios.

**EP-M5 — wiring and policy.** Select
`PrometheusPaginationPageMetrics::new(&prom.registry)` when metrics are enabled
and `NoOpPaginationPageMetrics` otherwise, in the same composition block as the
existing idempotency selection. Carry the handle as
`Arc<dyn PaginationPageMetrics>` on `HttpStateExtraPorts`, which has a
`Default` implementation, so none of the eight `HttpStatePorts` construction
sites change. State the registration-failure policy explicitly in code comments
and follow the fatal branch. Red: V-WIRED, including the deletion mutation.

**EP-M6 — production and documentation.** Add `--features metrics` to
`deploy/docker/backend.Dockerfile`, add the ingress exclusion and a
ServiceMonitor template, add the `googletest` dev-dependency, and update every
document listed under `Documentation obligations`. Tick roadmap item 4.2.3.
**Complete.** Because the main ingress routes the `/` prefix, excluding
`/metrics` is implemented as an exact route to a guard service that selects the
backend pods but forwards to privileged port 1, which the non-root backend
cannot bind: public connections are refused before reaching the backend on the
live-verified Traefik v3.8 configuration, and the guard route holds the maximum
router priority. Other controllers rely on exact-path precedence and the render
checks, not on a live test. The chart also rejects non-ClusterIP service types.
The production-image scrape runs as the new `pagination-image` CI job.

Delegate mechanical documentation edits to `scribe`. Run gates through
`scrutineer` after each milestone.

### Documentation obligations

- `docs/wildside-backend-architecture.md` lines 2001-2066 — add a 4.2.3
  paragraph continuing the pagination crate narrative, matching where roadmap
  4.2.2 recorded its metric. Name the port, the adapter, the metric names, the
  label sets, and the feature gate.
- `docs/wildside-backend-architecture.md` lines 2565-2593 — add the two new
  metrics to the custom metric catalogue, and backfill the four already missing
  from it: `wildside_pagination_errors_total`,
  `wildside_idempotency_requests_total`, `route_queue_enqueue_total`, and
  `route_queue_enqueue_latency_seconds`. The catalogue currently presents
  itself as canonical while omitting them.
- `docs/developers-guide.md` — extend the "Metrics conventions" subsection
  created by `competing-metrics-patterns` with the closed-label-enum rule, the
  derive-in-the-query-layer preference over histograms for bounded small
  integers, and the `googletest` convention: prefer `#[gtest]` before
  `#[rstest]`; a probe against the pinned versions registered one test in
  either order, and `googletest::test` is not exported.
- `docs/keyset-pagination-design.md` — record that traversal depth is
  deliberately *not* carried in the cursor, with the reasons, so the question
  is not reopened without new evidence.
- `docs/users-guide.md` — add a short operator note that `/metrics` is
  served in the shipped image and is not routed publicly. Client-facing
  pagination behaviour is unchanged, so the existing section needs no edit.
- `docs/repository-structure.md:608` — correct the ServiceMonitor claim so
  it matches what EP-M6 actually builds.
- `docs/contents.md` — index this ExecPlan, and add the missing entries for
  `keyset-pagination-design.md` and `developers-guide.md`.
- `docs/backend-roadmap.md:246-247` — mark 4.2.3 done on completion.

An ADR was initially considered unnecessary. That conclusion is superseded:
[ADR 006](../adrs/adr-0006-public-metrics-ingress-guard.md) now records the
public metrics ingress guard decision. The cursor wire-format decision was
rejected, and the metrics pattern itself is settled by
`competing-metrics-patterns`; conventions belong in the developers' guide.

## Milestones and plateaus

- EP-M0 — complete: user-state builders moved into
  `state_builders/user_state.rs`; parent and child are 143 and 250 lines.
  Requirements: none discharged; unblocks EP-M5. Acceptance: focused
  composition test and full gates green; no behaviour change. Conformance: no
  interface, dependency, or format change. Recovery: revert the single commit.
  Remaining: all telemetry work. Compatibility: none required;
  application-internal.

- EP-M1 — port, enums, observation, and `NoOp` exist and are tested; no
  caller changed. Requirements: ROADMAP-4.2.3 partially; CONS-PATTERN-A.
  Acceptance: V-LOG-ALWAYS and V-OBS-SATURATES discharged. Conformance: port
  lives in `domain::ports`; no `prometheus` import in domain. Recovery: revert;
  the two new files are additive. Remaining: nothing records anything yet.
  Compatibility: none required; pre-1.0 and application-internal.

- EP-M2 — Prometheus adapter exists and is tested against a fresh registry;
  still uncalled. Acceptance: V-LABEL-CLOSED and V-LABEL-CORRECT discharged, 15
  series confirmed (12 page and 3 row series), and the label-transposition
  mutation recorded as failing V-LABEL-CORRECT while leaving V-LABEL-CLOSED
  green. Conformance: adapter confined to `outbound::metrics`. Recovery:
  revert. Remaining: wiring.

- EP-M3 — one traversal enum in the repository.
  Acceptance: `rg UsersPageDirection backend/` returns nothing; gates green.
  Conformance: abstraction sweep satisfied. Recovery: revert.

- EP-M4 — the users endpoint records an observation per delivered page.
  Acceptance: V-OUTCOME-DERIVED, V-RECORD-NOT-INCREMENT, and V-COUNTS-MATCH
  discharged, including the `increment`-at-call-site mutation. Conformance:
  `list_users` still imports no outbound module; response envelope
  byte-identical. Recovery: revert; the port and adapter remain harmlessly
  unused. Remaining: the recorder is still the `NoOp` in production.

- EP-M5 — telemetry is live in a metrics-enabled build.
  Acceptance: V-WIRED and V-FEATURE-OFF discharged, including the recorded
  deletion mutation. Conformance: registration-failure policy stated; no
  persisted or wire format change. Recovery: revert this commit to return to
  the EP-M4 plateau.

- EP-M6 — telemetry is live in the shipped image and documented.
  Acceptance: `make markdownlint` and `make nixie` green; roadmap ticked; all
  nine final local gates green; V-IMAGE-SCRAPE discharged by the hosted
  `pagination-image` job on `d698c92`. Conformance: the ingress change was
  confirmed by the requester directing execution of this plan on 2026-11-22;
  the final design routes the exact public path to a closed-port guard service
  with maximum router priority, so it fails closed on the verified Traefik v3.8
  controller; other controllers remain covered by exact-path precedence and the
  render checks, not by a live test. Recovery: revert; the container returns to
  a default-feature build.

Each milestone is committed separately with gates run beforehand. No
compatibility machinery is introduced at any milestone: every interface touched
is application-internal and pre-1.0, and no deployed peer or persisted format
depends on it.

## Concrete steps

All commands run from the repository root. Prefer delegating gate runs to
`scrutineer`; when running directly, use `tee`.

```bash
set -o pipefail
make check-fmt 2>&1 | tee "/tmp/fmt-wildside-$(git branch --show-current).out"
make lint 2>&1 | tee "/tmp/lint-wildside-$(git branch --show-current).out"
make test 2>&1 | tee "/tmp/test-wildside-$(git branch --show-current).out"
make markdownlint 2>&1 | tee "/tmp/mdlint-wildside-$(git branch --show-current).out"
make nixie 2>&1 | tee "/tmp/nixie-wildside-$(git branch --show-current).out"
```

With `set -o pipefail`, a failing `make` makes the pipeline exit non-zero
instead of returning `tee`'s status. Read the log as well as the exit code:
`make check-fmt` and `make lint` can still exit 0 despite sub-check failures,
and the log is the evidence for every gate. The local Whitaker Dylint suite is
ahead of the pin used in continuous integration, so `make lint` may be red on a
clean tree; take a baseline before attributing failures to this work.

Feature-off check for V-FEATURE-OFF:

```bash
cargo check -p backend --no-default-features 2>&1 | \
  tee "/tmp/check-nofeat-wildside-$(git branch --show-current).out"
```

Focused runs during red and green stages:

```bash
cargo nextest run -p backend prometheus_pagination
cargo nextest run -p backend pagination_page_metrics
cargo nextest run -p backend --test users_list_pagination_bdd
```

Expected red-stage transcript shape at EP-M2, before the adapter exists:

```plaintext
error[E0432]: unresolved import `crate::outbound::metrics::PrometheusPaginationPageMetrics`
```

Expected shape of the V-WIRED scrape assertion once green:

```plaintext
wildside_pagination_pages_total{endpoint="users",limit_source="default",outcome="terminal",traversal="first"} 1
wildside_pagination_rows_returned_total{endpoint="users",traversal="first"} 5
```

## Validation and acceptance

Red, green, refactor applies to every milestone. Red: the new test compiles
against a missing type, or asserts behaviour the code does not yet have; run
the focused command and record the failure reason in `Progress`. Green: the
smallest implementation that passes; rerun the focused command. Refactor: tidy,
then run the full gates through `scrutineer`.

Behavioural acceptance, phrased as observable behaviour. Start the server with
`--features metrics` and a seeded database. Request `GET /api/v1/users?limit=2`
and observe a 200 with two rows and a `next` link. Scrape `/metrics` and observe
`wildside_pagination_pages_total` with `traversal="first"`,
`outcome="continuing"`, `limit_source="explicit"` at value 1, and
`wildside_pagination_rows_returned_total` with `traversal="first"` at value 2.
Follow the `next` link twice more to exhaust the five seeded users, and observe
the counter reach 3 across the `first` and `next` traversals with the final
page carrying `outcome="terminal"`. Follow the returned `prev` link and observe
one increment at `traversal="prev"`.

Done means every verification obligation is discharged with evidence recorded
in this document; `make check-fmt`, `make lint` against baseline, `make test`,
`make markdownlint`, and `make nixie` are green; the V-WIRED deletion mutation
has been performed and recorded; the container scrape check passes; every
document listed under `Documentation obligations` is updated; roadmap 4.2.3 is
ticked; and each milestone has its own commit with an imperative, wrapped
message. The local gates and the mutation evidence are complete. The container
scrape check is the `pagination-image` CI job, whose hosted run on the pushed
head is observed by `pr-babysitting` rather than by this implementation record.

Quality criteria:

- Tests: all suites green under
  `cargo nextest run --workspace --all-targets --all-features`, plus the
  feature-off compile.
- Verification: V-LABEL-CLOSED, V-LABEL-CORRECT, V-OUTCOME-DERIVED,
  V-OBS-SATURATES, V-LOG-ALWAYS, V-RECORD-NOT-INCREMENT, V-COUNTS-MATCH,
  V-WIRED, V-FEATURE-OFF, and V-IMAGE-SCRAPE all discharged with the stated
  non-vacuity evidence. Three of these are guarded by a mutation that must fail
  one obligation while leaving a sibling green — V-LABEL-CORRECT against
  V-LABEL-CLOSED, V-RECORD-NOT-INCREMENT against V-COUNTS-MATCH, and the wiring
  deletion for V-WIRED. Each mutation must be performed and both halves of its
  outcome recorded, not merely asserted.
- Lint and typecheck: `make lint` green against a pre-change baseline,
  including both Whitaker manifest passes under `-D warnings`.
- Performance: no benchmark threshold. The recording path must be two
  atomic increments with pre-resolved label children and no allocation; this is
  a structural requirement on the adapter, confirmed by review rather than
  measurement.
- Security: `/metrics` must not be routable through the ingress. Confirmed
  by the `helm template` assertion in V-IMAGE-SCRAPE.

## Idempotence and recovery

Every milestone is a self-contained commit, and `git revert` of any single
milestone restores the previous plateau. There are no data migrations and no
persisted state. EP-M6 is the only milestone touching deployment; reverting it
returns the container to a default-feature build, which is the current
production behaviour, so the rollback is to a known-good state rather than to
an untested one. Gate logs under `/tmp` are scratch and may be deleted.

## Artefacts and notes

Reconnaissance evidence gathered 2026-08-16.

- Approved pattern: `docs/execplans/competing-metrics-patterns.md`, plan of
  work EP-M1 through EP-M5, establishing the port, `NoOp`, adapter, and
  composition-root injection, and deleting
  `backend/src/observability/pagination_errors.rs`.
- Existing adapters to mirror:
  `backend/src/outbound/metrics/prometheus_idempotency.rs:36`, and the bucket
  and label discipline in `prometheus_route_queue.rs:21-33`.
- Existing sync, infallible port to mirror:
  `backend/src/domain/ports/route_queue_metrics.rs:29-40`.
- Unwired adapters demonstrating the failure V-WIRED prevents:
  `PrometheusRouteQueueMetrics` and `PrometheusEnrichmentJobMetrics` are
  constructed only under `#[cfg(test)]`.
- Line-count headroom before EP-M0: `backend/src/server/state_builders.rs` 374;
  after extraction, the parent is 143 and `user_state.rs` is 250,
  `backend/src/inbound/http/users_pagination.rs` 316, against a 400 cap.
- EP-M0 gate evidence (all exit 0, run sequentially on the same candidate):
  `make check-fmt` at
  `/tmp/check-fmt-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-epm0.out`;
  `make lint` at
  `/tmp/lint-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-epm0.out`;
  `make typecheck` at
  `/tmp/typecheck-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-epm0.out`;
  `make test` at
  `/tmp/test-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-epm0.out`;
  `make markdownlint` at
  `/tmp/markdownlint-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-epm0.out`;
  `make nixie` at
  `/tmp/nixie-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-epm0.out`.
  The full test gate passed 1,898 nextest cases, both trybuild tests, 656
  workflow-contract tests, 115 script tests, and 14 lint-actions tests.
- EP-M1 gate evidence (all exit 0, run sequentially on the same code
  candidate): `make check-fmt` at
  `/tmp/check-fmt-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m1-final.out`;
  `make lint` at
  `/tmp/lint-wildside-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m1-final-4.out`;
  `make typecheck` at
  `/tmp/typecheck-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m1-final.out`;
  `make test` at
  `/tmp/test-27cb0c3f-4b57-47b1-80aa-abdfa4947e44-backend-4-2-3-enforce-pagination-telemetry-m1-final-2.out`.
  The test gate passed 1,902 nextest cases (4 skipped), both compile-fail
  cases, 170 frontend tests, 3 token tests, 656 workflow-contract tests (1
  skipped), 115 script tests (13 skipped), and 14 lint-actions tests. The lint
  gate reported the existing `dependabot-automerge.yml` truthy-value warning;
  all lint stages passed.
- `clippy.toml`: `too-many-arguments-threshold = 4`,
  `cognitive-complexity-threshold = 9`, `too-many-lines-threshold = 70`.
- `.config/nextest.toml:54` already places `users_list_pagination_bdd` in
  the `pg-embed` group with a 300-second timeout, so no runner change is
  required.

## Interfaces and dependencies

One new dev-dependency: `googletest = "0.14"` under `[dev-dependencies]` in
`backend/Cargo.toml`. No new runtime dependency.

In `backend/src/domain/ports/pagination_page_metrics.rs`, define:

```rust
/// Endpoint identity for pagination telemetry.
///
/// Values become Prometheus label values, so the set is closed at compile
/// time and must stay small.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaginatedEndpoint {
    Users,
}

/// How the caller reached this page.
///
/// Replaces `inbound::http::users_pagination::UsersPageDirection`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageTraversal {
    First,
    Next,
    Prev,
}

/// Whether a further page exists in the direction of travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageOutcome {
    Continuing,
    Terminal,
}

/// Provenance of the effective page size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitSource {
    Default,
    Explicit,
}

/// Page facts passed into the observation constructor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaginationPageDelivery {
    pub limit_source: LimitSource,
    pub page_limit: NonZeroUsize,
    pub returned_rows: usize,
    pub has_more: bool,
}

/// One delivered page. `Copy`; pass by value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaginationPageObservation {
    pub endpoint: PaginatedEndpoint,
    pub traversal: PageTraversal,
    pub outcome: PageOutcome,
    pub limit_source: LimitSource,
    pub page_limit: NonZeroUsize,
    pub returned_rows: usize,
}

/// Records delivered pages.
///
/// Call [`PaginationPageMetrics::record`], never `increment`: `record` is
/// what emits the structured log, and it delegates. Calling `increment`
/// directly compiles and moves the counters while silently dropping the log
/// in every build, including builds without the `metrics` feature.
#[cfg_attr(test, mockall::automock)]
pub trait PaginationPageMetrics: Send + Sync {
    /// Increment the page counters for `observation`.
    ///
    /// Implementation hook. Prefer `record` at call sites.
    fn increment(&self, observation: PaginationPageObservation);

    /// Emit the structured log, then increment.
    fn record(&self, observation: PaginationPageObservation) {
        // tracing::debug! with endpoint, traversal, outcome, limit_source,
        // page_limit, rows, and trace_id.
        self.increment(observation);
    }
}

pub struct NoOpPaginationPageMetrics;
```

`#[cfg_attr(test, mockall::automock)]` follows the prevailing port convention —
26 of the ports under `backend/src/domain/ports/` carry it, including the
closest analogue, `enrichment_job_metrics.rs` — and supplies the mock that
V-RECORD-NOT-INCREMENT needs. `mockall` is already a backend dev-dependency at
version 0.15.

Each label enum gains a `const fn as_label(self) -> &'static str`.
`PaginationPageObservation::new` saturates rather than panics, discharging
V-OBS-SATURATES.

In `backend/src/outbound/metrics/prometheus_pagination_pages.rs`, behind the
`metrics` feature:

```rust
pub struct PrometheusPaginationPageMetrics {
    pages_total: IntCounterVec,
    rows_returned_total: IntCounterVec,
}

impl PrometheusPaginationPageMetrics {
    pub fn new(registry: &prometheus::Registry) -> Result<Self, prometheus::Error>;
}
```

Metric contract, which dashboards treat as a wire format:

- `wildside_pagination_pages_total`, labels
  `["endpoint", "traversal", "outcome", "limit_source"]`, 12 series per
  endpoint.
- `wildside_pagination_rows_returned_total`, labels
  `["endpoint", "traversal"]`, 3 series per endpoint.

Label order is load-bearing. `IntCounterVec::with_label_values` takes a
`&[&str]` matched positionally against the names given to `Opts`, so the call
must pass exactly `[endpoint, traversal, outcome, limit_source]` in that order.
The approved plan makes the same point for the two-label error counter; with
four labels the hazard is larger, because most transpositions still yield
well-formed, distinct, plausible-looking series. Declare the name array once as
a private constant and build the value array in the same function, so the two
cannot drift. V-LABEL-CORRECT is the gate.

Derived queries, which is where page size and traversal depth are answered:

```plaintext
mean delivered page size =
  sum by (endpoint) (rate(wildside_pagination_rows_returned_total[5m]))
  / sum by (endpoint) (rate(wildside_pagination_pages_total[5m]))

mean forward pages per traversal =
  sum by (endpoint) (rate(wildside_pagination_pages_total{traversal=~"first|next"}[1h]))
  / sum by (endpoint) (rate(wildside_pagination_pages_total{traversal="first"}[1h]))

traversal exhaustion rate =
  sum by (endpoint) (rate(wildside_pagination_pages_total{traversal=~"first|next",outcome="terminal"}[1h]))
  / sum by (endpoint) (rate(wildside_pagination_pages_total{traversal="first"}[1h]))
```

The `sum by (endpoint)` aggregations are required: the raw vectors carry
different label sets (`rows_returned_total` has two labels; `pages_total` has
four), and filtering does not remove the filtered label, so unaggregated
divisions match nothing. "Forward pages per traversal" counts the first page,
so a traversal of N pages contributes N, not N-1. These ratios are estimates:
client retries, backward navigation, and window boundaries all shift them, and
a client that stops without reaching a terminal page contributes no exhaust
signal.

In `backend/src/server/mod.rs`, composition selects the implementation and the
handle travels as `Arc<dyn PaginationPageMetrics>` on `HttpStateExtraPorts`.

Deleted by this plan: `UsersPageDirection` in
`backend/src/inbound/http/users_pagination.rs`.

Explicitly not touched: `backend/crates/pagination` in any form, `RouteMetrics`
(removed by `competing-metrics-patterns` EP-M4), and `tools/architecture-lint`
(extended by that plan's EP-M5).

## Revision note

2026-08-16, second revision. Re-audited this plan element by element against
`docs/execplans/competing-metrics-patterns.md` at commit `750c3d8`, which is
unchanged since the first alignment. The port, `NoOp`, adapter, `&Registry`
construction, composition-root injection, absence of global state, synchronous
infallible signature, and the required-`increment` plus provided-`record` idiom
all already conformed. The audit found three gaps, now closed.

The first was a vacuity hole in this plan's own verification. V-LABEL-CLOSED
asserts the number of distinct series, but a transposition of label values
across a fixed set of label names produces exactly the same count, so every
dashboard could be silently wrong with that obligation green. V-LABEL-CORRECT
now asserts name-to-value pairing, and is guarded by a mutation that must fail
it while leaving V-LABEL-CLOSED passing. The approved plan makes the same
argument-order point for its two-label counter; the hazard is larger here
because four labels admit more plausible-looking transpositions.

The second was that nothing pinned call sites to `record` rather than
`increment`. The provided-method idiom is the mechanism by which logging
survives in builds without the `metrics` feature, and a caller reaching for
`increment` would compile, pass every counter assertion, and silently lose the
log. V-RECORD-NOT-INCREMENT closes this, with a mutation that must fail it
while leaving V-COUNTS-MATCH green.

The third was the missing `#[cfg_attr(test, mockall::automock)]`. Twenty-six
ports carry it, including the closest analogue `enrichment_job_metrics.rs`, and
it supplies the mock V-RECORD-NOT-INCREMENT needs.

Effect on remaining work: EP-M2 and EP-M4 each gain one obligation and one
recorded mutation. No milestone boundary, interface, or metric contract
changed, and the scope tolerance is unaffected.
