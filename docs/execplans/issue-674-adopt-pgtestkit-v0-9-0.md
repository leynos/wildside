# Adopt pgtestkit v0.9.0 as the embedded-PostgreSQL harness

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch: `issue-674-adopt-pgtestkit-v0-9-0`

Issue: [#674](https://github.com/leynos/wildside/issues/674). Lody session:
[404f15a6-8a3f-4d69-9c64-c66051add782](https://lody.ai/leynos/sessions/404f15a6-8a3f-4d69-9c64-c66051add782).

## Purpose / big picture

Wildside's integration tests and its `er-snapshots` binary boot an embedded
PostgreSQL server through `pg-embed-setup-unpriv` 0.5.1. That release predates
in-library process-exit shutdown, per-cluster data directories, durable
password reuse, `postgresql_archive` 0.22 extraction, locked template creation
and bounded shared-cluster retry. The repository therefore carries local
workarounds: a `libc::atexit` postmaster kill, a cross-process `flock`, a
`postmaster.pid` parser, stale-password repair, a UTC time-zone repair probe,
template-provisioning retries, and a `SKIP_TEST_CLUSTER` escape hatch that lets
cluster start-up failures masquerade as skipped tests.

`pgtestkit` v0.9.0 is the renamed successor package from the same project.
After this change a maintainer can run the same embedded-PostgreSQL suites
against `pgtestkit` 0.9.0 with a matching `pg_worker`, with the local
workarounds deleted, with a failing cluster start-up failing the affected
tests, with a single `ortho_config` 0.12.0 in the lockfile, and with the
`er-snapshots` binary still generating snapshots from migrations. The work also
records measured before-and-after evidence and candid upstream findings in a
post-adoption postmortem.

## Context and orientation

This repository is a Rust backend (`backend/`) with a hexagonal architecture
enforced by `tools/architecture-lint`. Embedded-PostgreSQL support lives in:

- `backend/Cargo.toml`, `Cargo.lock` — the library dependency and transitive
  graph.
- `backend/src/er_snapshots.rs` — production snapshot generator; calls
  `TestCluster::new()` from a normal dependency.
- `backend/tests/support/` — shared test harness:
  - `entrypoint.rs` — the `declare_test_support!` macro that wires support
    modules into each test binary.
  - `atexit_cleanup.rs` — shared-cluster wrapper with a file lock, retry loop,
    `libc::atexit` cleanup and UTC repair.
  - `stable_cluster_env.rs` — password resolution, password-state repair and
    `flock`/`postmaster.pid` helpers.
  - `password_state.rs`, `password_state_fixture.rs`,
    `password_state_paths_tests.rs`, `password_state_tests.rs` — password-state
    helpers, fixtures and unit tests.
  - `postgres_timezone.rs`, with `backend/tests/postgres_timezone_tests.rs` —
    UTC
    probe and bundled-zone hard-link repair.
  - `embedded_postgres.rs` — Diesel migration template creation, retry loop,
    `provision_template_database`, `drop_users_table`,
    `setup_apalis_storage`.
  - `cluster_skip.rs`, `er_snapshots_skip.rs` — skip policy and CLI policy.
- 30+ integration test files under `backend/tests/` and nested BDD support
  files that import `pg_embedded_setup_unpriv::TemporaryDatabase` or call the
  support helpers.
- `Makefile` — `PG_EMBED_SETUP_UNPRIV_VERSION`, `PG_WORKER_PATH`,
  `prepare-pg-worker`, `test-rust` environment.
- `.config/nextest.toml` — `pg-embed` test group (`max-threads = 1`, 30-binary
  override with `threads-required = 4`).
- `.github/workflows/ci.yml`, `.github/workflows/coverage-main.yml`,
  `.github/workflows/mutation-testing.yml` — worker installation, binary-cache
  warming, test environment.
- `tests/workflow_contracts/` — Python contract tests that pin workflow and
  Makefile behaviour, especially `tool_installation_test.py`,
  `embedded_postgres_env_test.py` and `mutation_testing_test.py`.
- `backend/tests/environment_policy_contract.rs` and its submodules — policy
  tests over environment seams and Makefile/`.cargo/config.toml` directives.
- `tools/architecture-lint/src/lib.rs` — forbidden dependencies for domain and
  inbound layers include the old crate root.
- Living documentation: `docs/developers-guide.md`,
  `docs/wildside-testing-guide.md`, `docs/wildside-backend-architecture.md`,
  `docs/adrs/adr-0002-environment-seam-taxonomy.md`,
  `docs/backend-sample-data-design.md`, `docs/contents.md`, `AGENTS.md`, plus
  the old vendored guides and the mutex proposal under `docs/`. Completed
  ExecPlans under `docs/execplans/` are historical and stay unchanged.

Upstream references, already verified during reconnaissance:

- `pgtestkit` 0.9.0 is published on crates.io with checksum
  `be1bf85a822b7a7798c052977ab1936f4a7c945784401cb2a168e02ef46bd5b0`.
- Tag `v0.9.0` resolves to commit
  `30f421f5ffa9647fd730bff33cf708223d4b7815`; the published crate source is
  byte-identical to that checkout's `src/`.
- Release archive `pgtestkit-x86_64-unknown-linux-gnu-v0.9.0.tgz` has SHA-256
  `75e9ceb43cde77e3eacffc6c10a7bee465716851a39e031b84e253ff35b7fe10` and
  contains both `pgtestkit` and `pg_worker`.
- A verified checkout is available at `/tmp/pgtestkit-upstream-src` at commit
  `30f421f5ffa9647fd730bff33cf708223d4b7815`.

Baseline recorded before implementation:

- Repository revision `7671ae960be0134dfb7d49170691dad972797953` on `main`.
- `backend/Cargo.toml` depends on `pg-embed-setup-unpriv` 0.5.1 (normal
  dependency), direct `postgresql_embedded` 0.20.2 and dev-dependency `libc`
  0.2. `Cargo.lock` has two `ortho_config` copies (0.5.0 and 0.12.0),
  `postgresql_embedded` 0.20.2 and `postgresql_archive` 0.20.2, and `smallvec`
  1.15.1.
- `make prepare-pg-worker` pins `pg-embed-setup-unpriv@0.5.2` while the library
  is 0.5.1; worker/library drift is issue #482.
- Host: Rocky Linux 10, 24 cores, 125 GiB RAM, nightly-2026-10-31
  (`rustc 1.101.0-nightly`), `cargo-nextest 0.9.133`, `cargo-binstall 1.19.1`.
  Compile admission is shared and may queue Rust builds.
- Baseline CI coverage run `49652428142`: `Generate Rust coverage` took
  21m39s (21:32:12–21:53:51); the `coverage-upload` job took 22m25s. PR #659
  reported nextest wall time about 671 s, with roughly 600 s spent in the serial
  `pg-embed` group.
- Existing local `~/.cache/pg-embedded/binaries/16.10.0` extraction was made
  by the old archive path and lacks `share/timezone/UTC` and `UCT`; fresh
  extraction must be verified with `postgresql_archive` 0.22.

Budget survey: no comparable prior embedded-PostgreSQL adoption ExecPlan exists
in `docs/execplans/`. PR #659 (closed) touched the same harness surface and is
useful evidence for scope, while issue #653's plan gives the current repository
plan format and shows how generated upstream documentation is excluded from
authorial budgets. The initial budgets in `Tolerances` reflect the ~36 code
files named by the issue, the 33 skip-policy files, the harness module
deletions, the workflow/contract updates and the living documentation.

## Constraints

- Hard invariant `INV-1` (dependency identity): the workspace resolves
  `pgtestkit` 0.9.0 only; no `pg-embed-setup-unpriv` dependency, package,
  binary name or lockfile entry remains. `pgtestkit` uses a SemVer caret
  requirement (`"0.9.0"`).
- Hard invariant `INV-2` (fail-closed tests): a cluster set-up failure fails
  the affected test. `SKIP_TEST_CLUSTER` and the skip plumbing are deleted from
  live code, configuration and documentation. No environment variable or helper
  converts a set-up failure into a pass or skip.
- Hard invariant `INV-3` (worker alignment): every cluster lifecycle has a
  `pg_worker` sibling from the same `pgtestkit` installation. The Makefile
  derives the `pgtestkit` version from `Cargo.lock` (no second hand-maintained
  version constant), verifies `pgtestkit --version` against it, and requires an
  executable sibling `pg_worker`; it fails rather than using an unchecked
  worker found only on `PATH`. `pg_worker` 0.9.0 has no version query, so the
  recipe cannot detect a worker from another release placed beside a matching
  setup binary (upstream issue #522); this limitation is documented in the
  testing guide, developers' guide and postmortem.
- Hard invariant `INV-4` (PostgreSQL pin): `PG_VERSION_REQ` stays `=16.10.0`
  through `.cargo/config.toml`; CI and mutation testing keep the 16.10.0 pin.
- Hard invariant `INV-5` (no environment mutation): no process-environment
  mutation is introduced. The environment-seam contract tests and ADR-0002
  continue to govern ambient reads. Runner-composed environment is retained;
  explicit/injected configuration is used where it naturally applies.
- Hard invariant `INV-6` (boundaries): `pgtestkit` remains forbidden in domain
  and inbound layers by `tools/architecture-lint`; test harness code stays in
  orchestration/test support. No domain persistence-port redesign.
- Hard invariant `INV-7` (template invariant): template-based database
  isolation keyed by the `hash_directory` digest of `backend/migrations`
  continues to work through the library's locked
  `ClusterHandle::ensure_template_exists` and
  `temporary_database_from_template` APIs, with drop-on-failure and without
  local retry loops or mutexes.
- Hard invariant `INV-8` (cleanup): interrupted and repeated runs leave no
  orphaned postmaster and no unusable data directory. Library shutdown hooks,
  per-cluster data directories and the orphan watcher replace the local
  `atexit`, `flock`, `postmaster.pid`, password-repair and UTC-repair code.
  Those mechanisms are deleted, not retained as compatibility shims.
- Hard invariant `INV-9` (async boundary): until upstream issue #515 lands,
  blocking database/template helpers are called from async tests only through
  one shared `spawn_blocking` helper in test support.
- Hard invariant `INV-10` (er-snapshots): `er-snapshots` continues to work in
  production. An explicit decision records whether `pgtestkit` remains a normal
  dependency of the production binary and library.
- Hard invariant `INV-11` (vendored docs): the two generated upstream guides
  are imported from the exact commit with the repository's
  `vendor_tagged_guides_cli.py`, retain generated provenance, are not edited by
  hand, and are reproducible. Repository-specific guidance stays in separate
  documents.
- Constraints from `AGENTS.md`: files under 400 lines, en-GB-oxendict prose,
  Markdown wrapped at 80 columns (code fences 120), custom assertion messages,
  no `allow` attributes, no production `.expect()`, structured errors, commit
  after each logical change and run all gates before milestone pushes. Use the
  shared Cargo cache and never bypass compile admission.
- Scope exclusions: no PostgreSQL major-version change; no frontend,
  infrastructure or Helm changes; no redesign of domain persistence ports; do
  not extend `scripts/warm-pg-embedded-cache.sh` (replacement is #675); earlier
  ExecPlans stay unchanged as historical records.

## Tolerances (exception triggers)

Budgets compare against commit `7671ae960be0134dfb7d49170691dad972797953`.
`docs/execplans/*.md`, generated upstream guides under `docs/pgtestkit-*.md`,
and `Cargo.lock` are excluded from authorial code/document budgets and reported
separately.

- Files: more than 100 non-ExecPlan files changed requires escalation.
  Expected: about 40 Rust/test-support/test files, 6 workflow/Makefile/config
  and contract files, 3 manifest/lock files, 10–15 repository-owned docs and 2
  generated guides plus provenance.
- Code: more than 4,000 lines changed (additions plus deletions) requires
  escalation. Most of the change is deletion of local harness and skip plumbing
  plus mechanical crate-path and test-setup updates; new code should be small.
- Configuration: more than 1,000 changed lines excluding `Cargo.lock` requires
  escalation. This includes Makefile, workflows, nextest config and Python
  contract tests.
- Documentation: more than 1,500 net lines of repository-authored prose
  requires escalation, excluding the generated upstream guides and the
  postmortem (which is expected to be substantial).
- Dependencies: adding a direct dependency other than `pgtestkit = "0.9.0"` or
  failing to remove `pg-embed-setup-unpriv`, `libc`, and unused direct
  dependencies requires escalation. Resolver-selected transitive version
  changes are recorded, not treated as escalation unless they require a new
  toolchain.
- Architecture: any change to hexagonal boundaries or to the normal-dependency
  decision for `er-snapshots` beyond what ADR-0008 records requires escalation.
- Iterations: if the same focused test still fails after five substantive fix
  attempts, pause and record the blocker and attempted evidence in
  `Decision log`.
- Time: if active work on one milestone exceeds six hours, or any gate is
  blocked on host compile-admission health for over an hour with no progress,
  record status and reassess. The user's instruction removes any wall-clock
  deadline for the overall task.
- Ambiguity: if upstream documentation and the published crate disagree, trust
  the published crate and record the discrepancy in the postmortem and, where
  actionable, an upstream issue.

## Risks

- Risk: `pgtestkit` 0.9.0 requires `pg_worker` for every lifecycle, including
  the `er-snapshots` CLI and every test binary; missing worker provisioning
  turns passing tests into failures. Mitigation: Makefile fail-closed
  provisioning, mutation-workflow provisioning, negative tests for missing
  worker, and clear diagnostics.
- Risk: removing `SKIP_TEST_CLUSTER` exposes tests whose cluster setup had been
  silently skipped in some environments (for example `er_snapshots_cli` child
  environment or BDD worlds). Mitigation: run every affected binary, fix
  forwarding of `PG_VERSION_REQ` and worker env to child processes, and verify
  the PostgreSQL tests ran by test count.
- Risk: the new shared cluster's per-process data directories and orphan
  watcher could change concurrency and cleanup behaviour under nextest.
  Mitigation: measure the `pg-embed` group with the re-evaluated nextest
  configuration, inspect processes and `/var/tmp/pg-embed-*`, and test
  interrupted runs.
- Risk: `Cargo.lock` resolves a dependency that needs a newer Rust than the
  dated nightly pin (for example the upstream `smallvec` release-candidate
  issue). Mitigation: inspect the resolved graph after update, keep the pin,
  and choose a compatible resolution without changing toolchain unless a gate
  proves it necessary.
- Risk: `er_snapshots_cli` clears the child environment and may not pass the
  variables the 0.9.0 library needs. Mitigation: explicitly forward the pinned
  version, password, worker and cache variables required for reproducibility;
  keep the test hermetic.
- Risk: `POSTGRESQL_RELEASES_URL`, `POSTGRESQL_VERSION` and `PG_PASSWORD` may
  be retained by CI but unused by `pgtestkit` 0.9.0 at runtime. Mitigation:
  verify what each library actually reads, keep what the warm-cache script and
  environment-policy contract require, update documentation honestly, and
  record leftover redundancy as debt rather than silently deleting unrelated
  infrastructure.
- Risk: the hidden `pgtestkit::test_support::hash_directory` module may be
  considered an undocumented API. Mitigation: continue using the library helper
  (documented in the users' guide and already relied upon) rather than
  reimplementing the digest; note upstream #525 and avoid introducing new
  hidden API dependencies.
- Risk: vendored docs may fail Markdown gates or contain links that need
  repository-specific handling. Mitigation: use the vendoring tool, do not hand
  edit generated files, verify reproducibility, and run
  `make check-fmt-markdown`, `make markdownlint` and `make nixie`.
- Risk: concurrent agents and compile admission slow Rust gates. Mitigation:
  sequence gates through `scrutineer` where appropriate, use log files under
  `/tmp`, and report `build-limits-status` per instructions if unhealthy.

## Progress

- [x] (2026-12-17) Prerequisites verified: crates.io checksum, release tag
  commit `30f421f5ffa9647fd730bff33cf708223d4b7815`, source equivalence,
  release archive digest and contents, branch/session/issue link, baseline
  revision and CI timings recorded.
- [x] (2026-12-17) Step 2 assessment completed: inventory of harness,
  skip-policy, Makefile/workflow, contract-test, architecture-lint and
  documentation sites mapped to documented `pgtestkit` 0.9.0 capabilities; a
  harness site assessment table is recorded under `## Harness assessment`.
- [x] (2026-12-17) Milestone 1 (`EP-M1`): vendored upstream guides and
  provenance, retired the two superseded guides and the mutex proposal, and
  updated `docs/contents.md` (committed in `5980fdb`).
- [x] (2026-12-18) Milestone 2 (`EP-M2`): replaced dependency with
  `pgtestkit = "0.9.0"`, regenerated `Cargo.lock`, renamed crate/binary paths,
  updated Makefile and CI for pgtestkit/pg_worker provisioning and version
  alignment, and verified the workspace compiles with `-D warnings`
  (`cargo check --locked --workspace --all-targets --all-features` exit 0).
  `make prepare-pg-worker` installed and re-verified the version-matched 0.9.0
  `pgtestkit` setup binary and its sibling `pg_worker`. Committed in `9572f83`
  (test suites still to run).
- [x] (2026-12-18) Milestone 3 (`EP-M3`): migrated runtime and test harness to
  the library's shared cluster/template APIs; deleted every mandatory-removal
  mechanism and all `SKIP_TEST_CLUSTER` skip plumbing; added the shared async
  `run_blocking_postgres` helper; made all affected tests fail closed. Verified
  with `cargo check --locked --workspace --all-targets --all-features`, a
  72-test focused nextest run, and the full 266-test `pg-embed` group (266
  passed, including the real Diesel UTC test).
- [x] (2026-12-18) Milestone 4 (`EP-M4`): updated architecture lint and its
  regression cases, workflow/environment contract tests, nextest grouping
  (measured: `max-threads = 4` kept, legacy `NEXTEST_TEST_THREADS=1` Makefile
  default removed), ADR-0008/ADR-0002, developers' guide, testing guide,
  provenance and live docs; recorded the `er-snapshots` normal-dependency
  decision; retired the mutex proposal. Added the adoption postmortem and
  postmortem measurement record.
- [x] (2026-12-18) Milestone 5 (`EP-M5`): verification — cold/warm cache, UTC
  via Diesel, missing worker and setup-binary version drift, concurrency,
  cleanup, and full repository gates. Evidence: `make check-fmt` (157 files
  unchanged, 124 Python files formatted), `make markdownlint` (158 files, 0
  errors), `make nixie` (all diagrams validated), `make spelling` (typos gate
  clean), `make lint` (doc, clippy, both Whitaker invocations with
  `smallvec 2.0.0-beta.4`, architecture, frontend, specs, Python, Makefile,
  actions all green), and `make test` exit 0: nextest `1732 passed, 4 skipped`
  in 323.471 s; all four compile-fail binaries passed (`198.47 s`, `433.00 s`,
  `3932.40 s`, `140.82 s`); frontend `7 files, 92 tests`; workflow contracts
  `674 passed, 4 skipped` in 60.37 s; scripts `142 passed, 13 skipped` in 9.40
  s; lint-actions `14 passed` in 5.95 s. A SIGKILL interruption probe confirmed
  the orphan watcher stopped the postmaster and exited, no leftover process or
  `postmaster.pid` remained, and restarting the same `PG_EMBED_ROOT` passed.
  Privileged/root and non-Linux modes remain unverified as recorded in the
  postmortem.
- [ ] Milestone 6 (`EP-M6`): performance comparison, postmortem, upstream and
  related issue updates, draft PR, CodeRabbit remediation, CI equilibrium and
  merge. Postmortem, local performance measurements and full local gates are
  complete; hosted CI timing, issue updates, PR, review and merge remain.

## Surprises & discoveries

- (2026-12-17) The local binary cache `16.10.0` extraction predates
  `postgresql_archive` 0.22 and lacks `share/timezone/UTC`/`UCT`. The new
  library relies on archive extraction and tests the time zone; a fresh cache
  check is required before trusting warm-cache results.
- (2026-12-18) The Redis integration tests keep their own independent
  `SKIP_REDIS_TESTS` policy and were restored unchanged after a broad
  skip-policy sweep accidentally removed their guards; only the embedded
  PostgreSQL cluster-skip policy is removed.
- (2026-12-18) `pg_embed_isolation` passed against a fresh
  `PG_BINARY_CACHE_DIR` extraction (`4 passed`, including
  `shared_cluster_accepts_the_utc_timezone` and
  `temporary_databases_are_isolated_from_template`); no PostgreSQL process was
  left behind. A missing `PG_EMBEDDED_WORKER` failed the same test with a panic
  naming the worker path (no skip). With an isolated `HOME`, a drifted
  `pgtestkit` (`0.8.0`) made `make prepare-pg-worker` exit non-zero without
  copying a worker.
- (2026-12-18) Focused PostgreSQL suites passed against the fresh cache and a
  fresh `PG_EMBED_ROOT` (`72 passed, 0 failed` in 14.150 s across 11 binaries:
  `er_snapshots_cli`, Diesel repositories, `ports_behaviour`,
  `route_queue_apalis_bdd`, `users_list_pagination_bdd`, `pg_embed_isolation`
  and support linkage tests). The `er-snapshots` CLI generated a Mermaid
  snapshot from a live embedded database, and `pg_embed_isolation` included a
  real Diesel `SET TIME ZONE 'UTC'` check. Compiling the test targets took
  4m05s under shared compile admission; the test wall time excludes that.
- (2026-12-18) `make prepare-pg-worker` with the pinned release installed both
  `pgtestkit` and `pg_worker` via fail-closed `cargo binstall`; a second run
  reused the version-matched `pgtestkit` and its executable sibling `pg_worker`
  without downloading. The local `pg_worker` that was on `PATH` before adoption
  was replaced by the matching archive binary.
- (2026-12-17) `pgtestkit::fixtures::shared_cluster_handle()` registers its own
  process-exit shutdown hook before leaking the guard, and retries transient
  failures with its own bounded policy; the local wrapper's lock, retry,
  `atexit`, password and UTC steps are all redundant.
- (2026-12-17) `ensure_template_exists` is implemented on `ClusterHandle` and
  holds a per-template lock with drop-on-failure; the local mutex and retry
  loop around template creation are redundant.
- (2026-12-17) `pg_worker` has no `--version` flag in 0.9.0 (upstream #522), so
  version alignment must check the sibling `pgtestkit --version` and presence
  of the co-installed `pg_worker`, not a worker version flag.
- (2026-12-17) The mutation-testing workflow's comment claims the worker is
  only needed for root bootstrap on GitHub-hosted runners. In 0.9.0 every
  lifecycle operation requires `pg_worker`, so that lane must provision it.
- (2026-12-17) `er_snapshots_cli.rs` clears the child environment and currently
  forwards only `PG_PASSWORD`, `PG_EMBEDDED_WORKER` and
  `POSTGRESQL_RELEASES_URL`; `PG_VERSION_REQ` must be forwarded (or set
  explicitly) so the child does not resolve an unpinned PostgreSQL release.
- (2026-12-17) The upstream 0.9.0 users' guide still documents a
  `SKIP-TEST-CLUSTER`-prefixed panic for first-run failures and invalid
  `PG_TEST_BACKEND`. The repository's own skip policy is removed everywhere;
  behaviour observed from `pgtestkit` itself will be recorded during
  verification, and the upstream wording is noted for the postmortem.
- (2026-12-17) `.github/workflows/mutation-testing.yml` sets
  `POSTGRESQL_VERSION==16.10.0` (a double `=` producing `=16.10.0`), and
  `POSTGRESQL_RELEASES_URL` is used by the cache-warming script; `pgtestkit`
  reads `PG_VERSION_REQ` from Cargo configuration. Keep the warm script
  unchanged for #675, and keep the pin through `.cargo/config.toml`.
- (2026-12-18) The legacy Makefile default `NEXTEST_TEST_THREADS ?= 1`
  overrode the nextest test group for every local `make test`: the full 265-test
  `pg-embed` group took 1090.8 s serialized at `max-threads = 1` and 272.2 s at
  `max-threads = 4` on the same warm cache. With pgtestkit's per-cluster data
  directories, the whole-run cap was a stale workaround; it was removed so
  callers can still override the cap while the group limit applies by default.
- (2026-12-18) A direct compiled-test-binary run does not inherit
  `.cargo/config.toml`'s `PG_VERSION_REQ`; omitting it resolved PostgreSQL
  19.0.0 (15.8 s cold, 119 MiB cache) instead of the repository's 16.10.0 pin.
  The 16.10.0 cold extraction measured 1.78–2.77 s and 35 MiB cache/root. The
  postmortem records the environment caveat.
- (2026-12-18) `smallvec` 2.0.0-rc.2 appears through `ortho_config` 0.12.0's
  `yaml` feature → `serde-saphyr` 0.0.6; upstream issue #523 records the MSRV
  (Rust 1.100) effect. The workspace nightly 1.101 compiled it, but `make lint`
  failed in Whitaker: its Dylint toolchain `nightly-2026-05-28` (rustc 1.98)
  reported `smallvec@2.0.0-rc.2 requires rustc 1.100`. Pinning `smallvec`
  2.0.0-beta.4 (`rust-version = "1.86"`) with
  `cargo update -p smallvec@2.0.0-rc.2 --precise 2.0.0-beta.4` resolved the
  gate; no toolchain change was needed.
- (2026-12-18) The fresh 16.10.0 extraction from `postgresql_archive` 0.22 has
  no `share/timezone/UTC` or `UCT` directory, yet both the raw `postgres` and
  Diesel `SET TIME ZONE 'UTC'` checks pass; a fresh-cache test is stronger
  evidence than inspecting that directory.
- (2026-12-19) The earlier belief that the retired harness could not run on
  Rocky Linux 10 was wrong: issue #420 root-caused the failure to stale
  cross-project `/var/tmp/pg-embed-1000` state. With that state moved aside,
  the baseline revision completed `make test` twice (`2842 passed, 4 skipped` in
  `1294.436 s` and `1251.318 s` nextest). The new suite's 1732 cases run in
  `282.117 s`; 1080 old support-module copies and 63 other retired harness
  cases were removed while 33 cases were added, so whole-suite wall times are
  not a like-for-like comparison. The postmortem now records the cleared
  baseline, the serialized `pg-embed` group comparison (`1114.697 s` old sum
  versus `1090.787 s` new at `max-threads = 1`), and the four-way bound result.

## Decision log

- D1 (2026-12-17): Keep `pgtestkit` as a normal dependency of `backend`
  because `backend::er_snapshots` and the `er-snapshots` binary are production
  library/binary surfaces that start an embedded cluster; the harness stays
  forbidden from domain and inbound layers. Record this as ADR-0008 and link it
  from the architecture document and postmortem.
- D2 (2026-12-17): Delete `backend/tests/support/atexit_cleanup.rs` and all
  its dependencies (`stable_cluster_env.rs`, `password_state*`,
  `postgres_timezone*`) and call `pgtestkit::fixtures::shared_cluster_handle()`
  directly in tests instead of keeping a renamed wrapper. Rationale: every
  behaviour in the wrapper is either provided by 0.9.0 or is a mandatory
  removal; a wrapper would be compatibility theatre.
- D3 (2026-12-17): Keep `embedded_postgres.rs` as the repository's migration
  template and Apalis setup helper, but implement template creation through
  `ClusterHandle::ensure_template_exists` plus
  `temporary_database_from_template`, deleting the local mutex, retry loop and
  manual existence/create/drop logic. Keep `hash_directory` from
  `pgtestkit::test_support` as the digest source because it is the documented
  guide approach and replacing it would duplicate library logic; record
  upstream #525.
- D4 (2026-12-17): Introduce one shared async test helper in test support that
  runs blocking database/template closures via `tokio::task::spawn_blocking`,
  and route the async pagination BDD test through it. Link the helper to
  upstream #515 in code comments and the postmortem.
- D5 (2026-12-17): Make the Makefile derive `PGTESTKIT_VERSION` from
  `Cargo.lock`, verify `pgtestkit --version` and a sibling `pg_worker`, install
  the pinned package via fail-closed `cargo binstall`, and fail closed rather
  than using an unchecked PATH worker. Update the workflow contract tests to
  pin this shape.
- D6 (2026-12-17): Keep runner-composed `PG_*` environment and
  `.cargo/config.toml` defaults; do not re-architect test support to explicit
  configuration in this adoption. The API assessment/migration of #434 is
  recorded and coordinated, but the repository's existing environment seam
  policy remains intact.
- D7 (2026-12-17): Retain `POSTGRESQL_RELEASES_URL` and related CI variables
  where the warm-cache script and contract tests require them; document which
  are or are not read by pgtestkit 0.9.0 at runtime, and record any redundancy
  as retained debt. Forward `PG_VERSION_REQ` to the `er-snapshots` child.
- D8 (2026-12-17): Deleted
  `docs/pg-embed-setup-unpriv-mutex-enhancement-proposal.md`; it was
  unreferenced outside historical ExecPlans, and `pgtestkit` 0.9.0's
  per-cluster directories and internal locking supersede the proposal.
  Historical ExecPlans were left untouched.
- D9 (2026-12-18): Nextest `pg-embed` group keeps `max-threads = 4` and no
  `threads-required` override. Local measurements confirmed the choice: `265`
  tests took `272.153 s` at `max-threads = 4` versus `1090.787 s` at
  `max-threads = 1` (approximately 4.0×), with 266 tests passing in `290.544 s`
  after the Diesel UTC test was added. Peak PostgreSQL RSS was 184.4 MiB at
  four-way concurrency and no orphans or lock failures were observed. After the
  review round added `er_snapshots_cli`, the final 31-binary, 268-test group
  passed in `278.285 s` (sampler `280.729 s`; peak tree RSS 291.5 MiB, peak
  PostgreSQL RSS 184.3 MiB, 16 PostgreSQL processes).
- D10 (2026-12-18): Removed the Makefile's legacy `NEXTEST_TEST_THREADS ?= 1`
  default rather than carrying it forward. It serialized all suites locally and
  made the `pg-embed` group limit ineffective; the Makefile now passes
  `NEXTEST_TEST_THREADS` only when a caller supplies it, preserving an explicit
  override. CI already invoked nextest without this variable.
- D11 (2026-12-18): Kept the `pg_embed_isolation` UTC test alongside a new
  real `Diesel` `PgConnection` `SET TIME ZONE 'UTC'` test, so the fresh-cache
  guarantee is checked through both the raw client and the repository's
  persistence client. Added architecture-lint regression cases proving
  `pgtestkit` is rejected in domain and inbound modules.
- D12 (2026-12-18): Pinned `smallvec` 2.0.0-beta.4 in `Cargo.lock` instead of
  the resolver-selected 2.0.0-rc.2. Whitaker's `nightly-2026-05-28` (rustc
  1.98) gate toolchain rejected rc.2's `rust-version = "1.100"`; beta.4
  declares 1.86 and satisfies `serde-saphyr`'s requirement. Recorded upstream
  #523 rather than changing repository or gate toolchain pins.
- D13 (2026-12-18): Made the mutation-testing workflow call
  `make prepare-pg-worker` and export `target/pg_worker`, instead of keeping a
  second handwritten binstall command. This reuses the lockfile-derived
  `pgtestkit --version` check and executable-sibling worker check in every lane.
- D14 (2026-12-19): Corrected the pre-adoption performance baseline after
  issue #420's root cause (stale cross-project `/var/tmp/pg-embed-1000` state)
  was cleared; the retired harness then completed the full local suite. The
  postmortem now records both the whole-suite runs and the serialized
  `pg-embed` group sum, with the removed duplicated support tests and
  concurrency differences disclosed. The audit prerequisite for current `main`
  was landed separately as PR #678 so this branch's review diff stays focused.

## Harness assessment

The inventory below maps the current harness surface to documented `pgtestkit`
0.9.0 capabilities. Each site is classified as direct migration, adaptation,
blocked/retained, or intentionally unchanged.

| Surface                                                      | Current owner / behaviour                                                                              | pgtestkit 0.9.0 capability                                                                                | Classification                                                                          |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| `backend/src/er_snapshots.rs`                                | `TestCluster::new()`, `temporary_database`, migrations then snapshot                                   | `TestCluster::new`, `TemporaryDatabase`, `Deregister`                                                     | Direct crate-path migration; keep normal dependency (ADR-0008)                          |
| `backend/tests/support/atexit_cleanup.rs`                    | file lock, retry, `atexit` kill, UTC repair, shared handle                                             | `fixtures::shared_cluster_handle` with shutdown hook, bounded retry, per-cluster data dir, orphan watcher | Delete; call library fixture directly                                                   |
| `stable_cluster_env.rs`, `password_state*`                   | password resolution, `.pgpass`/data-dir repair, `flock`, `postmaster.pid`                              | library password reuse/stale-file removal, per-cluster data dir, worker partial-dir recovery              | Delete; upstream gaps #517/#518 recorded                                                |
| `postgres_timezone.rs` + tests                               | UTC probe and `UCT` hard-link repair                                                                   | `postgresql_archive` 0.22 extraction; library time-zone regression                                        | Delete; add/retain a UTC-with-Diesel check                                              |
| `embedded_postgres.rs` template provisioning                 | local mutex, exists/create/migrate, retry loop                                                         | `ensure_template_exists` (per-name lock, drop-on-failure), `temporary_database_from_template`             | Adapt; delete retry/mutex/manual create                                                 |
| `embedded_postgres.rs` / tests using `TemporaryDatabase`     | 29 test files import guard                                                                             | `pgtestkit::TemporaryDatabase`                                                                            | Direct crate-path migration                                                             |
| `cluster_skip.rs`, `er_snapshots_skip.rs`, all skip branches | `SKIP_TEST_CLUSTER` turns setup failure into skip                                                      | No equivalent; fail closed                                                                                | Delete policy, all guards, workflow/docs references                                     |
| Async pagination test                                        | blocking bootstrap/provision/drop inside `spawn_blocking` manually                                     | blocking helpers still blocking until #515; async API exists but task requires one shared helper          | Adapt through one shared `spawn_blocking` helper                                        |
| `pg_worker` provisioning                                     | Makefile probes 0.5.2 manifest; PATH fallback warning; absent in mutation lane                         | release archive contains `pgtestkit` + `pg_worker`; `binstall` installs both                              | Adapt Makefile; add mutation-lane provisioning; version check via `pgtestkit --version` |
| Settings                                                     | runner env (`PG_*`, `POSTGRESQL_*`), `.cargo/config.toml`; no env mutation                             | ambient `*New` plus `*_with_env`, `MapEnv`, `TestBootstrapConfig`                                         | Retain runner-composed env; record #434 options                                         |
| Privilege mode                                               | library root/unprivileged; tests run unprivileged locally; CI non-root                                 | worker handles both; preflight rung available                                                             | Verify supported mode; document root not exercised where unavailable                    |
| Caches                                                       | warm script downloads Theseus archives; `PG_BINARY_CACHE_DIR`; stale `target/pg-embed-*` cleanup in CI | same archive/cache layout; `pgtestkit` release archive                                                    | Keep script (not extended, #675); verify fresh extraction and cleanup                   |
| Nextest grouping                                             | `max-threads = 1` + 30-binary `threads-required = 4`                                                   | per-cluster data dirs permit concurrent clusters                                                          | Re-evaluate with measurements; likely `max-threads = 4`                                 |

## Conformance basis

Upstream artefacts and revisions:

- Issue #674 acceptance criteria (all items) and prerequisites, surveyed at
  repository `7671ae960be0134dfb7d49170691dad972797953` on 2026-12-17.
- `pgtestkit` crates.io 0.9.0, checksum
  `be1bf85a822b7a7798c052977ab1936f4a7c945784401cb2a168e02ef46bd5b0`.
- Upstream tag `v0.9.0`, commit
  `30f421f5ffa9647fd730bff33cf708223d4b7815` (users' guide,
  v0-6-0/v0-7-0/v0-8-0/v0-9-0 migration guides, release archive).
- Agent-helper-scripts `vendor_tagged_guides_cli.py` at recorded revision
  (recorded in provenance once the import runs).
- Repository ADR-0002 (environment seam taxonomy), ADR-0008 (new decision for
  `er-snapshots` dependency), `docs/documentation-style-guide.md`, `AGENTS.md`.

Trace links (requirement -> milestone -> evidence):

- `REQ-1` vendor docs -> `EP-M1` -> provenance record, reproducibility digest,
  docs gates.
- `REQ-2` dependency/rename/lockfile -> `EP-M2` -> `Cargo.toml`, `Cargo.lock`,
  `cargo tree` single `ortho_config` 0.12.0.
- `REQ-3` mandatory removals + fail-closed tests + async helper -> `EP-M3` ->
  deleted files, `rg` scan, test failures on missing worker, full PG suites
  with counts.
- `REQ-4` worker provisioning/version alignment/mutation lane -> `EP-M2`,
  `EP-M4` -> Makefile recipe, workflow contract tests, `make prepare-pg-worker`
  probes.
- `REQ-5` lint/contract/docs/nextest/er-snapshots decision -> `EP-M4` -> gates,
  ADR-0008, measured nextest config.
- `REQ-6` verification + performance + postmortem + issue updates -> `EP-M5`,
  `EP-M6` -> logs, measurements,
  `docs/postmortems/pgtestkit-v0-9-0-adoption.md`, upstream issues, draft PR
  and merge.

## Verification plan

Invariants, obligations, methods and discharge evidence:

- `INV-1` dependency identity: check `Cargo.toml` and `Cargo.lock` contain no
  `pg-embed-setup-unpriv`; run `cargo tree -i ortho_config` (expect only
  0.12.0) and `cargo tree -p pgtestkit` at the locked version. Non-vacuity: a
  deliberately un-migrated manifest or stale lock entry fails the grep/tree
  check.
- `INV-2` fail-closed tests: remove all skip policy code and environment
  references; run a negative check with `PG_EMBEDDED_WORKER` unset or an
  invalid path against a representative PostgreSQL test and a BDD/fixture test
  and observe failure (non-zero, panic/error naming the worker/setup), not a
  skip. Run the full PostgreSQL suites and record test counts from nextest
  output proving tests executed.
- `INV-3` worker alignment: workflow contract tests assert Makefile probes
  `pgtestkit --version` against the lock-derived version and a sibling
  `pg_worker`; run `make prepare-pg-worker` with a valid installed `pgtestkit`
  and sibling `pg_worker` and inspect target copy; simulate version
  mismatch/missing worker in a temporary install path or by an injected fake
  tool and verify failure (without using an isolated Cargo cache).
  `pgtestkit --version` output is the version witness.
- `INV-4` PostgreSQL pin: environment policy contract tests assert
  `.cargo/config.toml` `PG_VERSION_REQ = "=16.10.0"`; cold-cache test log shows
  16.10.0 download/extraction; CI workflow contract tests assert mutations and
  coverage preserve the pin.
- `INV-5` no environment mutation: existing `environment_policy_*` tests and
  `clippy.toml` disallowed methods pass; review diff shows no `std::env::set_*`
  or unsafe env writes.
- `INV-6` architecture bounds: `make lint-architecture` passes after renaming
  the forbidden crate root to `pgtestkit`; add/retain a lint unit/BDD case
  showing domain/inbound imports of `pgtestkit` are rejected (negative control).
- `INV-7` template isolation: run `pg_embed_isolation` and template-consuming
  tests; assert two temporary databases are isolated and share the digest-named
  template; simulate concurrent callers via the existing read-path/BDD suites
  and nextest concurrency; inspect that template provisioning uses the library
  lock with no local retry code.
- `INV-8` cleanup: run interrupted/repeated cluster sequences (terminate a
  test process mid-cluster and rerun; inspect no orphan `postgres` process and
  that new data dirs work), check `/var/tmp/pg-embed-*` after runs. For faster
  deterministic coverage, assert the code path no longer registers `atexit` and
  relies on library shutdown hooks; record manual interruption evidence and any
  residual limits.
- `INV-9` async boundary: source review plus a focused test of the shared
  helper; run the async pagination BDD binary under `actix_rt` and confirm it
  passes without nested-runtime panics. Add a scan/assertion if practical to
  prevent async tests calling blocking helpers directly.
- `INV-10` er-snapshots: run `er_snapshots_cli` and `er_snapshots_bdd`
  binaries; verify the CLI child receives the required environment and passes
  with a migrated real cluster. ADR-0008 records the normal-dependency decision.
- `INV-11` docs: rerun vendoring into a temporary output dir and compare
  digests with committed generated files; run `make check-fmt-markdown`,
  `make markdownlint`, `make nixie` (if any Mermaid changed) and link checks.
  Do not hand-edit generated files.
- Behavioural failure paths: missing worker, setup-binary version drift, cold
  cache, fresh extraction with UTC + Diesel `SET TIME ZONE 'UTC'`, concurrent
  tests, interrupted cleanup. Privilege mode: exercise unprivileged mode on
  this host; record whether root mode is feasible/supported and what remains
  unverified.
- Performance obligations: measure cold/warm bootstrap, focused/vs full PG
  suite wall time and concurrency, peak RSS/disk/leftovers, and CI lane time
  using equivalent commands and record methodology, repetitions, variability
  and raw numbers. Non-vacuity: compare against baseline revision/run and
  include at least one workload where the library/process count differs; report
  any regression rather than hiding it. The retired harness's earlier local
  failure was later root-caused in issue #420 to stale cross-project
  `/var/tmp/pg-embed-1000` state, not Rocky Linux 10; after that state was
  moved aside, the baseline recorded `2842 passed, 4 skipped` in `1251.318 s`
  nextest and a `1114.7 s` serialized `pg-embed` group-duration sum. The
  postmortem compares that baseline with the new harness and `max-threads = 4`
  results, discloses the different test membership (1080 old support-module
  cases and 63 other retired cases removed; 33 added) and concurrency, and
  reports the hosted baseline separately with its limitations recorded.

Axioms and residual gaps: third-party `pgtestkit`/`postgresql_embedded`/
`postgresql_archive` documented behaviour is treated as an axiom; its real
boundary is exercised by tests using a live cluster. The CI runner's hardware
and hosted lane timing are external variables; comparisons separate local
measurements from CI evidence and disclose unmeasured platforms (for example
root-mode execution and non-Linux platforms).

## Plan of work

1. `EP-M1` Documentation import: run the vendoring tool from the verified
   upstream checkout, inspect generated provenance/links, add a repository
   provenance record with tool revision/invocation and source digests, retire
   old vendored guides, and update the documentation index.
2. `EP-M2` Dependency and naming: switch `backend/Cargo.toml` to
   `pgtestkit = "0.9.0"`, remove `pg_embed_setup_unpriv`, `postgresql_embedded`,
   `libc` and unused `color-eyre` if no remaining user, regenerate
   `Cargo.lock`, rename crate/binary references in source, tests, lint,
   Makefile, workflows, scripts, contract tests and living docs. Rework
   Makefile worker provisioning and CI/mutation worker provisioning with
   version checks.
3. `EP-M3` Harness migration: delete mandatory-removal files and skip policy,
   replace `bootstrap_shared_cluster` with `fixtures::shared_cluster_handle`,
   adapt `embedded_postgres.rs` to `ensure_template_exists` +
   `temporary_database_from_template`, add the shared async `spawn_blocking`
   helper, remove all `setup_error`/`skip_reason`/skip branches and ensure
   setup failures fail tests, migrate `er_snapshots` and all call sites to
   `pgtestkit` APIs, and remove `SKIP_TEST_CLUSTER` from live docs/config.
4. `EP-M4` Contracts, docs and grouping: update architecture lint forbidden
   names/tests, environment/workflow contract tests, `Makefile`/workflow
   contract expectations, nextest config (measure concurrency and record), ADR
   updates/new ADR, developers' guide, testing guide, architecture/sample-data
   docs, mutex proposal disposition, and index links to vendored guides.
5. `EP-M5` Verification: run focused tests before broad gates, fresh-cache UTC
   Diesel test, failure/cleanup/concurrency checks, full repository gates
   sequentially (format, lint, tests, Markdown, scripts, workflows), capturing
   logs under `/tmp`; record PostgreSQL test counts.
6. `EP-M6` Performance, postmortem and delivery: benchmark before/after
   representative workloads, write the postmortem with evidence and upstream
   links, update related issues, commit checkpoints with `[skip ci]`, run full
   gates on milestones, run `coderabbit review --agent` after milestones and
   address findings, push via SSH with clean env, open draft PR titled
   `Adopt pgtestkit v0.9.0 (#674)` with `Closes #674` and a `## References`
   section linking the Lody session, then `$pr-babysitting merge` until merged
   or an intractable impasse.

## Milestones and plateaus

- `EP-M1` plateau: generated guides and provenance committed; old guides
  removed; docs index updated; docs gates green. Recovery: if the vendoring
  tool fails, stop and record the invocation/revision; do not hand-copy.
- `EP-M2` plateau: workspace compiles with `pgtestkit` 0.9.0 and lockfile is
  clean; old crate name absent from live config; Makefile can provision worker.
  This is not yet a working test suite; commit as a checkpoint.
- `EP-M3` plateau: all mandatory removals and skip policy deleted; all tests
  compile and run in their migrated form; fail-closed and template isolation
  pass. Commit checkpoints per coherent group; gates before milestone CI.
- `EP-M4` plateau: all contract/lint/docs/nextest updates pass their focused
  gates; `er-snapshots` decision recorded. Run full gates before milestone
  CI/review.
- `EP-M5` plateau: verification evidence captured and no unaddressed failures.
- `EP-M6` plateau: postmortem and measurements complete, issues updated, PR
  merged after CodeRabbit equilibrium.

## Concrete steps

From the repository root on branch `issue-674-adopt-pgtestkit-v0-9-0`:

1. Vendor docs using
   `uv run --script <agent-helper-scripts>/scripts/vendor_tagged_guides_cli.py`
   with the arguments recorded in `docs/pgtestkit-v0-9-0-provenance.md`; verify
   source HEAD is `30f421f5...`, record revision/invocation/digests, and rerun
   to a temporary output directory to confirm reproducibility.
2. Edit `backend/Cargo.toml`; run `cargo update`/`cargo generate-lockfile`
   as needed with the shared cache; check `cargo tree` for `ortho_config` and
   `pg_embed_setup_unpriv`.
3. Perform crate/binary renames and harness deletions/migrations; use focused
   `cargo check`/`cargo nextest` commands with logs in `/tmp`; keep files under
   400 lines and add diagnostics to assertions.
4. Update Makefile and workflows; run Python workflow contract tests with the
   repository's pinned `uv` environment and update expectations.
5. Run repository gates sequentially via `scrutineer` or directly as
   appropriate: `make check-fmt`, `make lint`, `make test`, Markdown/nixie
   targets, spelling if docs changed. Keep detailed logs and record any
   `build-limits-status` output required by instructions.
6. Capture performance before/after with identical commands on this host and
   compare with baseline CI timings; record raw data.
7. Write the postmortem, update related issues, commit, push, open the draft
   PR, request CodeRabbit review, and iterate to merge.

## Validation and acceptance

Acceptance is the issue #674 checklist: `pgtestkit` 0.9.0 pinned/verified with
no old dependency; both upstream guides vendored from the exact commit with
provenance and valid links and old guides retired; repository-specific scope
and harness assessment documented; agreed sites use documented APIs; every
cluster lifecycle is provisioned with `pg_worker`, with `pgtestkit --version`
checked against the lockfile and the worker checked as an executable sibling
(worker-version drift remains limited by upstream #522); all mandatory removals
and `SKIP_TEST_CLUSTER` deleted from the repository's live content (historical
ExecPlans stay as records); behavioural/resource invariants preserved;
`er-snapshots` decision recorded and binary works; nextest grouping
re-evaluated against measurements; all applicable gates pass with PostgreSQL
tests proven to have run; representative performance measurements recorded with
limitations; superseded dependencies/workarounds removed; postmortem covers
documentation, performance, API flexibility and ergonomics; actionable upstream
findings linked; related issues closed/updated/sequenced; no undocumented
workaround or material unresolved regression concealed.

Observable checks include: `make check-fmt`, `make lint`, `make test` (or their
repository-defined equivalents and logs), workflow contract pytest suites,
architecture lint tests, `make markdownlint`, `make nixie` where relevant,
`make spelling` if applicable, `make prepare-pg-worker`, focused
`cargo nextest` runs with counts, cold/warm cache tests, and a successful
`er-snapshots` BDD/CLI run.

## Idempotence and recovery

- Vendoring is re-runnable to a temporary directory for verification; do not
  rerun over already-vendored files after hand edits (never hand edit them).
- `make prepare-pg-worker` is idempotent: it verifies the installed `pgtestkit`
  version and executable sibling `pg_worker`, and reinstalls only when missing
  or mismatched, copying the worker into `target/pg_worker`.
- Deleting test harness files is safe once all call sites are migrated and
  `cargo check --all-targets --all-features` succeeds; use git commits as
  rollback points.
- Embedded cluster state lives in per-process/per-cluster data directories and
  the library's orphan watcher; if a stale process is found, inspect and stop
  only processes created by this work, never other agents' processes.
- If compile admission is unhealthy, report `build-limits-status` and continue
  non-Rust work; do not bypass admission or kill other builds.

## Artefacts and notes

- ExecPlan: `docs/execplans/issue-674-adopt-pgtestkit-v0-9-0.md`.
- Postmortem: `docs/postmortems/pgtestkit-v0-9-0-adoption.md`.
- Provenance: `docs/pgtestkit-v0-9-0-provenance.md`.
- ADR: `docs/adrs/adr-0008-embedded-postgres-harness-as-a-normal-dependency.md`.
- Logs: `/tmp/<action>-<project>-<branch>.out` per user guidance.
- Upstream verified checkout: `/tmp/pgtestkit-upstream-src` (commit
  `30f421f5ffa9647fd730bff33cf708223d4b7815`).

## Interfaces and dependencies

- New direct dependency: `pgtestkit = "0.9.0"` (caret). Removed: direct
  `pg-embed-setup-unpriv`/`pg_embedded_setup_unpriv`, direct
  `postgresql_embedded` 0.20.2, dev `libc = "0.2"`, and `color-eyre` if it has
  no remaining user after harness deletion. Keep `postgres`, `diesel`,
  `diesel_migrations`, `tokio`, `sqlx`, `apalis-*` as used by tests/domain.
- Library API surface used: `pgtestkit::TestCluster` (`new`,
  `temporary_database`), `pgtestkit::TemporaryDatabase`,
  `pgtestkit::BootstrapResult`/`BootstrapError`,
  `pgtestkit::fixtures::shared_cluster_handle`,
  `ClusterHandle::ensure_template_exists`,
  `ClusterHandle::temporary_database_from_template`,
  `pgtestkit::test_support::hash_directory` (documented in guide, hidden
  module; upstream #525).
- CLI/tool surface: test/runtime cluster setup binary is `pgtestkit`; worker is
  `pg_worker`; cache/data layouts and `PG_*` environment names unchanged.

## Outcomes & retrospective

The implementation delivered the issue #674 scope on the adoption branch:

- `pgtestkit` 0.9.0 is the direct harness dependency; the old
  `pg-embed-setup-unpriv` package, direct `postgresql_embedded` dependency and
  `libc` dev-dependency are gone, and `Cargo.lock` resolves one `ortho_config`
  0.12.0. `smallvec` 2.0.0-rc.2 was replaced with 2.0.0-beta.4 in the lockfile
  to keep the Whitaker Dylint gate's `nightly-2026-05-28` (rustc 1.98)
  toolchain compatible; upstream #523 tracks the resolver/MSRV issue.
- The upstream users' and v0.9.0 migration guides were vendored from tag
  `v0.9.0` with recorded provenance, and the superseded guides and mutex
  proposal were retired.
- The local shutdown, lock, password-repair, timezone-repair, template-retry
  and `SKIP_TEST_CLUSTER` mechanisms were deleted. Tests use the library's
  shared handle, template API and temporary database guards, with one shared
  async `spawn_blocking` wrapper for blocking helpers.
- Every cluster lifecycle is provisioned through `make prepare-pg-worker`
  (including the mutation workflow) with a lockfile-matched `pgtestkit` setup
  binary and its executable sibling `pg_worker`; the worker itself has no
  version query in 0.9.0, so worker-version drift remains an upstream
  limitation (issue #522). The architecture lint forbids `pgtestkit` in domain
  and inbound layers; `er-snapshots` keeps the normal-dependency decision
  recorded in ADR-0008.
- The postmortem records local verification, measured performance and its
  limitations, documentation/API findings, and upstream recommendations.
- Local final gates passed end to end: `make check-fmt`, `make markdownlint`,
  `make nixie`, `make spelling`, `make lint`, and `make test` (exit 0, full
  nextest 1732 passed/4 skipped in 323.471 s, four compile-fail binaries, and
  frontend/workflow-contract/script/lint-actions suites). A real SIGKILL
  interruption probe confirmed the orphan watcher stops the postmaster, leaves
  no process or `postmaster.pid`, and that restarting the same `PG_EMBED_ROOT`
  succeeds.

Lessons learned:

- The documented `pgtestkit` APIs covered the repository's cluster and template
  lifecycle; the remaining local glue was principally the single async
  `spawn_blocking` wrapper and converting template migration errors into
  `BootstrapError`.
- `shared_cluster_handle()` is process-local, so nextest concurrency must be
  explicit. The measured `max-threads = 4` bound for the `pg-embed` group was
  about four times faster than serializing the same tests and kept cleanup
  observable.
- Compatibility with the repository's primary nightly toolchain does not prove
  compatibility with every gate toolchain: Cargo's resolver selected `smallvec`
  2.0.0-rc.2 (Rust 1.100), which Whitaker's dated nightly (rustc 1.98)
  rejected; pinning the compatible 2.0.0-beta.4 resolved the gate without
  changing toolchain pins.
- The initial diagnosis of the retired harness's local failure was wrong:
  issue #420 was stale cross-project shared state, not a Rocky Linux 10
  incompatibility. After moving that state aside, the retired harness completed
  the full suite, allowing a real local baseline. The postmortem records that
  baseline, the different test membership, and the serialized and four-way
  concurrency comparisons rather than asserting that no baseline existed.

## Revision note

- 2026-12-17: Initial plan written after prerequisites and Step 2 harness
  assessment; implementation not yet started. The execplans approval gate is
  satisfied by the user's explicit instruction to deliver the adoption,
  verification, postmortem, PR and merge end to end, and the issue #674 scope.
- 2026-12-18: Recorded implementation milestones, gate findings, the `smallvec`
  lockfile pin, the mutation-lane provisioning decision, full local gate
  results, the SIGKILL interruption probe, and outcomes; draft PR, hosted CI,
  review and merge remain in progress.
- 2026-12-18: Resolved the first CodeRabbit review round: added
  `er_snapshots_cli` to the `pg-embed` group; corrected worker wording to
  describe the sibling-only check and upstream #522 drift limitation; recorded
  provenance errata for the immutable generated guides; made provenance
  verification commands portable with retrieval steps; and rewrote the testing
  guide's cleanup guidance to preserve setup-only clusters under
  `PG_EMBED_ROOT`. Deterministic gates were rerun after the repair and passed:
  `make check-fmt`, `make markdownlint` (158 files, 0 errors), `make nixie`,
  `make test-workflow-contracts` (`674 passed, 4 skipped`), `make lint`
  (GATE_EXIT=0, 6444 s cold), and `make test` exit 0 (nextest
  `1732 passed, 4 skipped` in `282.117 s`; compile-fail `2763.26 s`, `38.96 s`,
  `1893.78 s`, `47.66 s`; frontend `7 files, 92 tests`; `bun test` `170 tests`;
  workflow contracts `674 passed, 4 skipped` in `65.15 s`; scripts
  `142 passed, 13 skipped` in `9.35 s`; lint-actions `14 passed` in `6.18 s`).
  The final 31-binary `pg-embed` group benchmark passed 268 tests in
  `278.285 s` (sampler `280.729 s`; peak tree RSS 291.5 MiB, peak PostgreSQL
  RSS 184.3 MiB).
- 2026-12-19: Corrected the pre-adoption performance baseline after issue #420
  was root-caused to stale cross-project `/var/tmp/pg-embed-1000` state and
  cleared. The retired harness completed the full local suite
  (`2842 passed, 4 skipped` in `1251.318 s` nextest, repeat `1294.436 s`); the
  postmortem now compares that cleared baseline with the new suite, discloses
  the 1080 old support-module cases and 63 other retired cases removed (33
  added), and records the serialized `pg-embed` group sums. The audit
  prerequisite was placed in PR #678 on `main`, and this branch was rebased
  onto it.
