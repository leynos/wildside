# Migrate Wildside from OrthoConfig v0.8.0 to v0.12.0

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE (the repair code head `81a7eaf` and the warning head `bb35cd4`
passed the hosted build's lint stages and the full coverage suite; later heads
add the successful-run stream assertion, the default log filter, and
documentation corrections)

Branch: `issue-653-migrate-from-ortho-config-v0-8-0-to-v0-12-0`

Roadmap item: none. This closes issue #653 and carries forward the remaining
acceptance criteria of issue #563 (v0.8.0 to v0.10.0, still open).

## Purpose / big picture

Wildside loads a small amount of configuration through the [`ortho_config`]
crate. The `er-snapshots` binary derives its command-line parser from the
crate, and `ExampleDataSettings` composes a defaults layer, discovered
configuration files, and an `EXAMPLE_DATA_`-prefixed environment layer. The
backend also depends on `pg-embed-setup-unpriv`, which pulls a second, older
`ortho_config` copy that Wildside does not own.

At the start of the migration the repository declared `ortho_config = "0.8.0"`.
Upstream has published v0.12.0 with several behaviour changes that a consumer
must review: explicit configuration selectors fail closed, sibling nested
environment keys deep-merge, an explicit command-line value wins even when it
equals the default, boolean flags accept `--flag=false`, and the typed
subcommand and documentation-metadata APIs gained bounds and fields.

After this change a maintainer can run the same binaries and observe the same
configuration precedence and diagnostics, but on the v0.12.0 release, with
regression tests that pin the new release's contracts. The imported upstream
guides record exactly what changed between v0.8.0 and v0.12.0.

## Constraints

- Keep `backend/Cargo.toml` on a caret requirement (`"0.12.0"`), consistent
  with repository dependency policy.
- Preserve the existing feature selection. `ortho_config` keeps its default
  features (`serde_json`, `toml`); do not disable defaults.
- Do not change Wildside's public API, public CLI flags, exit statuses,
  stdout/stderr contracts, or localization output.
- Do not edit anything under `docs/ortho-config/` after import; the imported
  upstream files must stay byte-for-byte identical to the upstream commit.
- Do not change `pg-embed-setup-unpriv` or its transitive `ortho_config`
  0.5.0 copy. Record the dependency chain rather than upgrading an unrelated
  test fixture dependency.
- Do not change the dated nightly pin unless a gate proves it necessary.
  Upstream's declared floor is Rust 1.89.0 and the repository pin is newer.
- Keep tests hermetic: no new process-environment or working-directory
  mutation. Exercise injected `MapEnv` sources or child processes.
- Follow `AGENTS.md` file-size, documentation, lint, and test rules.
- Implementation is authorized by issue #653 and the user's instruction to
  deliver a tested migration PR.

## Tolerances (exception triggers)

Comparison base: `git diff --stat` against commit `560472a` on branch
`issue-653-migrate-from-ortho-config-v0-8-0-to-v0-12-0`. ExecPlan files
(`docs/execplans/*.md`) are excluded from every budget.

- Files: more than 18 non-ExecPlan files changed requires escalation.
  Expected: `example_data/config.rs`, three test support files,
  `bin/er_snapshots.rs`, `backend/Cargo.toml`, `Cargo.lock`, five imported
  docs, one provenance doc, `docs/contents.md`, three living guides, and this
  plan. Escalated on 2026-12-08: the delivered diff changes 35 non-ExecPlan
  files, seventeen above the trigger: the design decision also updates
  `docs/wildside-backend-architecture.md` as a fourth living guide, the
  module-size gate required splitting the discovery tests into
  `config_discovery_tests.rs`, the visibility fixes add `backend/src/main.rs`,
  `backend/src/main_log_filter_tests.rs`, and `.github/workflows/ci.yml`, and
  the link-preserving layout moves the pre-existing users' guide (D15).
- Code: more than 700 net lines requires escalation. The production changes
  are small; the bulk is relocated and new test code.
- Configuration: more than 200 net lines requires escalation. Mostly the
  lockfile and one manifest line.
- Documentation: more than 8,000 net lines requires escalation. Five upstream
  documents are imported verbatim and are not authorial prose; without them the
  budget is 300 net lines.
- Dependencies: any new direct dependency, or a change to
  `pg-embed-setup-unpriv`, requires escalation.
- Architecture: any change to the hexagonal boundaries in
  `docs/wildside-backend-architecture.md` requires escalation.
- Iterations: if the same focused test still fails after five fix attempts,
  stop and record the blocker in `Decision log`.
- Time: if a milestone runs longer than four hours of active work, stop and
  report progress.
- Ambiguity: if the upstream guides and the shipped crate disagree, trust the
  shipped crate and record the discrepancy.

## Risks

- Risk: v0.12.0 changes discovery so a stale
  `EXAMPLE_DATA_CONFIG_PATH` fails the load where v0.8.0 silently fell back.
  Severity: medium. Likelihood: medium. Mitigation: inject an empty `MapEnv` in
  unit tests and add a regression test proving the fail-closed behaviour.
- Risk: `CsvEnv` now deep-merges siblings, which could change how
  `EXAMPLE_DATA_*` variables nest. Severity: medium. Likelihood: low.
  Mitigation: test sibling merge and scalar/object conflict through
  `CsvEnv::with_source`.
- Risk: the derive's CLI precedence changed, so a restated default may now
  win. Severity: low. Likelihood: high (this is the intended fix). Mitigation:
  pin the behaviour with an injected-source regression test.
- Risk: the locked graph pulls new transitive crates or versions.
  Severity: low. Likelihood: medium. Mitigation: use targeted
  `cargo update -p`, inspect `cargo tree`, and run the canonical gates.
- Risk: imported documents fail repository Markdown gates. Severity: low.
  Likelihood: low. Mitigation: verify with the exact `mdtablefix` flags and
  `make markdownlint`; do not rewrite upstream text.

## Progress

- [x] (2026-12-07 23:15Z) Reconnaissance: branch renamed, session linked on
      issue #653, upstream tag and commit resolved, five docs fetched with
      matching SHA-256.
- [x] (2026-12-07 23:20Z) Baseline evidence recorded on commit `560472a`:
      local check-fmt, exact-commit CI lint, and the hosted coverage test
      inventory (`2794 passed, 4 skipped`, same toolchain and feature set).
- [x] (2026-12-08 00:00Z) `EP-M1` Imported the five upstream documents with
      matching SHA-256, added the provenance record, and indexed them.
- [x] (2026-12-08 00:20Z) `EP-M2` Raised the requirement to 0.12.0,
      regenerated the lockfile, and adapted the loader. The migration spans
      `7ab94ed` and the follow-up revisions `6809006` (Clippy), `4457ebb`
      (required-value default), and `a6af96d` (shared provider and expanded
      tests).
- [x] (2026-12-08 00:20Z) `EP-M3` Added the migration regression tests and
      the injected-source fixtures. Committed with `EP-M2`.
- [x] (2026-12-08 00:30Z) `EP-M4` Updated the developers' guide, the backend
      architecture decision record, the users' guide, and the provenance
      index. Committed as `2b422b8` and included in the docs import.
- [x] (2026-12-08 01:01Z) `EP-M5` Hosted CI `47956561053` passed `coverage`
      on the then-current code head `a6af96d` with
      `2815 tests run: 2815 passed, 4 skipped` (2794 baseline plus 21 new),
      including the coverage ratchet. The same head passed audit, Rust build,
      fmt, Clippy, Whitaker, and architecture lint in the `build` job. An
      earlier run, `47950822149`, passed `coverage` on `4457ebb` with 2812
      tests before the CodeRabbit-driven revisions. CodeScene is clean; local
      `check-fmt`, spelling, Nixie, `make audit`, and `cs delta` pass. The
      local focused build was stopped after 98 minutes without a compiler
      slot.
- [x] (2026-12-08 00:10Z) `77db0e6` raised `serde_json` to 1.0.157 after the
      hosted audit surfaced two post-baseline advisories.
- [x] (2026-12-08 00:20Z) `6809006` returned a small `OrthoResult` from the
      environment test helper after Clippy's `result_large_err`.
- [x] (2026-12-08 00:26Z) `4457ebb` added the `skip_svg` default after the
      coverage suite found the v0.12 required-value break.
- [x] (2026-12-08 00:30Z) `2bdcb79` recorded the coverage and local evidence
      in this plan.
- [x] (2026-12-08 00:42Z) `a6af96d` shared `env_provider(source)` between
      production and tests, expanded the module docs, added the property and
      child-process tests, and recorded the migration-guide entry.
- [x] (2026-12-08 00:28Z) `EP-M6` Pushed the branch and opened draft PR #664,
      linked to this Lody session.
- [x] (2026-12-08 02:30Z) Assessment round: CodeRabbit returned substantive
      findings on both the ExecPlan and original-issue assessments. Corrected
      the discovery documentation, added the executable success test, pinned
      the optional-discovery-error contract with two regression tests,
      narrowed the hermetic-test claim, and recorded the applicability rows
      for required-value diagnostics, nested `cli(...)` keys, vector append
      ordering, and subcommand bounds (D15-D17).
- [x] (2026-12-08 03:10Z) The first hosted run for the repair head exposed a
      `-D dead-code` error from the full support module and the Whitaker
      400-line module limit. The executable test now declares a minimal
      support view, and the discovery tests moved to
      `config_discovery_tests.rs`.
- [x] (2026-12-08 03:28Z) Hosted CI `47975824837` passed all jobs on
      `81a7eaf`: the build job (audit, Rust build, fmt, Clippy, Whitaker,
      compile-fail tests, artefacts), coverage
      (`2825 tests run: 2825 passed, 4 skipped` in 726.7 s, ratchet
      satisfied), and the pagination image.
- [x] (2026-12-09 17:45Z) Observable-skip round: every cluster-skip branch
      now reports `SKIP-TEST-CLUSTER` through `skip_marker`, the policy is a
      testable `apply_generation_policy`, a recorded cluster failure drives
      the real no-SVG path, the fatal policy is covered by a panic test, and
      the `EmbeddedPostgres` Display prefix is asserted. CI runs the suite
      with `SKIP_TEST_CLUSTER=0`; the unavailable-cluster path is covered by
      the recorded output tests.
- [x] (2026-12-09 14:47Z) Hosted CI `48322687896` passed every job on
      `5325bf4`; coverage ran `2838 tests: 2838 passed, 4 skipped` in 665.1 s.
- [x] (2026-12-09 14:30Z) Testing pre-merge error: extracted
      `classify_generation_failure` as a pure classification and covered its
      four outcomes (success, cluster skip, cluster fatal, other), rewrote the
      skip regression to drive that classifier, and removed the silent local
      pass so the SVG precedence case requires `merman-cli`.
- [x] (2026-12-09 12:02Z) Hosted CI `48293652030` passed every job on
      `4bb7f95`; coverage ran `2834 tests: 2834 passed, 4 skipped` in 659.0 s.
- [x] (2026-12-09 11:45Z) Added `run_generations` with injected generation
      closures and a regression test proving a first-run cluster skip prevents
      the SVG run. Confirmed the `main-required-checks` ruleset requires only
      the `build` status; the separate `dependabot-automerge` startup failure
      is not a required check.
- [x] (2026-12-09 11:15Z) Propagated the first-run cluster skip out of
      `assert_no_svg_generation` so the SVG run does not start, and named the
      remaining `config_test_support.rs` helpers in the developers' guide.
- [x] (2026-12-09 11:00Z) CodeScene Large Method: split the executable
      generation test into `assert_no_svg_generation` and
      `assert_svg_generation` helpers, leaving a five-line test body.
- [x] (2026-12-09 10:50Z) Fresh review round: applied the missing-renderer
      and cluster-skip policies to the second executable run, corrected the
      D15 file count to 35, limited the provenance verbatim claim to the five
      guides and named the redirect stubs, corrected the project-dotfile
      wording, and added the configuration-loader internals subsection to the
      developers' guide. Recorded the inverse lock evidence for `serde_json`.
- [x] (2026-12-09 07:35Z) Feature comparison for the four changed warned
      paths: `cargo tree -e features` reports identical enabled features in
      the baseline and current trees for `anyhow` (default, std),
      `pin-project-lite` (default), `rustix` (alloc, default, fs, process,
      std, termios, time), and `unsafe-libyaml` (default). The workspace builds
      for the host Linux target, and the lock diff adds no target-specific
      dependency, so the target set is unchanged.
- [x] (2026-12-09 06:05Z) Warned-dependency comparison: reverse dependency
      closures were compared for all 21 distinct warned crates. Four crates
      change ancestors because `ortho_config` moves from 0.8.0 to 0.12.0
      (`anyhow`, `rustix`, `unsafe-libyaml`, and the yanked
      `pin-project-lite`, which also gains `dirs` 7, the 0.12 macros, and
      `ortho_l10n` parents). The warned crate versions are identical and all
      were already present in the baseline graph; no warned crate or advisory
      is newly introduced, and the yanked crate carries no advisory. The
      first comparison script missed the lockfile's trailing commas and
      reported no changes; the corrected comparison is recorded here. The
      blank-value mutation experiment was stopped after the shared compiler
      admission queue held it without a slot; the implementation reasoning
      and the passing empty/whitespace cases are recorded instead.
- [x] (2026-12-09 04:55Z) Fourth follow-up round: asserted the rendered
      `parse_error` value and the absence of the diagnostic for unset, blank,
      and valid values, and reproduced the pre-fix audit failure by running
      `cargo audit --file` against the `77db0e6^` lock (serde_json 1.0.150
      reports RUSTSEC-2026-0649 and RUSTSEC-2026-0650).
- [x] (2026-12-09 04:35Z) Third follow-up round: restored the local fragment
      headings while keeping the anchored upstream section links, included the
      `RUST_LOG` parse error in the diagnostic, and recorded the lock evidence
      that `ortho_config` 0.12.0 depends on the single resolved
      `serde_json` 1.0.157.
- [x] (2026-12-09 04:06Z) Hosted CI `48222911867` passed every job on
      `0c27911`; coverage ran `2833 tests: 2833 passed, 4 skipped` in 719.3 s,
      including both sequential executable generations and the
      malformed-`RUST_LOG` diagnostic.
- [x] (2026-12-09 03:35Z) Second follow-up round: linked the stub sections to
      the anchored upstream URLs, extracted `report_invalid_rust_log` and
      tested its diagnostic, reduced the filter test to one case-struct
      argument for Clippy and CodeScene, and made the SVG precedence test
      require a rendered SVG. The two cluster-bootstrapping tests were later
      merged into one sequential test after concurrent bootstraps failed.
- [x] (2026-12-09 03:15Z) Follow-up review round: added fragment headings to
      the redirect stubs, corrected the users' guide destination in the
      provenance table, reported a malformed `RUST_LOG` at error level, and
      added the process-level `--skip-svg=false` precedence test.
- [x] (2026-12-09 02:45Z) Completed the link-preserving mirror: the imported
      guides live under `docs/ortho-config/docs/`, and ten redirect stubs at
      the referenced unimported paths point at the pinned upstream commit, so
      every relative link resolves without editing the imported text.
- [x] (2026-12-09 01:20Z) The date-boundary audit gate found the zod
      exception expired on 2026-12-08. Re-checked the npm registry (zod 3.x
      still at 3.25.76) and renewed it for 30 days. The deepmerge entry was
      removed: its advisory, GHSA-gcqx-w48m-w2h4, was withdrawn on 16 November
      2026. `make audit` passes locally without it.
- [x] (2026-12-08 22:33Z) Hosted CI `48173511781` passed every job on
      `691b4f5`; coverage ran `2832 tests: 2832 passed, 4 skipped` in 651.0 s,
      including all six log-filter cases (unset, empty, whitespace,
      trimmed-info, error-only, malformed).
- [x] (2026-12-08 22:45Z) Pre-merge reconciliation: rewrote the log-filter
      tests as a parameterized `rstest` over unset, empty, blank, trimmed-info,
      error-only, and malformed values, and made `log_filter` fall back to the
      default on a malformed value. Narrowed the executable stderr oracle,
      corrected the architecture note and the injected-discovery guidance,
      documented the explicit `SKIP_TEST_CLUSTER=0` lane, and moved the
      imported guides to the link-preserving `docs/ortho-config/` layout.
- [x] (2026-12-08 16:40Z) Hosted CI `48105145906` passed every job on
      `0669fbb`; coverage ran `2828 tests: 2828 passed, 4 skipped` in 677.4 s,
      with `SKIP_TEST_CLUSTER=0` explicit in the coverage lane, both
      log-filter tests passing, and the executable success case passing in
      0.764 s.
- [x] (2026-12-08 16:20Z) Default-filter round: `log_filter` keeps the
      ERROR-only default while enabling `backend::example_data=warn`, with two
      subscriber-level tests; the coverage lane now sets `SKIP_TEST_CLUSTER=0`
      explicitly. Corrected the status line and the final-head description.
- [x] (2026-12-08 15:55Z) Reconciliation pass: corrected the stale ExecPlan
      statements (dependency tense, `uppercase(true)`, selector-test location,
      code-head naming, local gate status) and added the successful-run
      stderr assertion to the executable test.
- [x] (2026-12-08 15:28Z) Hosted CI `48089021441` passed every job on the
      warning head `bb35cd4`; coverage ran `2826 tests: 2826 passed, 4
      skipped` in 649.9 s, including the deferred-failure warning regression
      and the executable success case. This run predates the explicit
      embedded-cluster setting, so its effective `SKIP_TEST_CLUSTER` value is
      not independently established. The explicit-setting run `48105145906`
      (below) is the acceptance evidence for the executable success case.
- [x] (2026-12-08 14:55Z) Resolved the follow-up assessment's #563 finding by
      logging each deferred optional-discovery failure as a warning, without
      changing which candidate wins. Added
      `a_deferred_automatic_candidate_failure_is_logged` and corrected the
      users' guide's XDG, Windows and home candidate details.
- [x] (2026-12-08 12:30Z) Local gates on the repair head `81a7eaf`: rustdoc,
      Clippy, the backend Whitaker run, the remaining lint stages, nextest
      (`2825 passed, 4 skipped`), and the frontend, workflow-contract, script,
      and action-lint suites passed. The root-workspace Whitaker and
      compile-fail runs were stopped by the two-hour background cap while
      queued; both pass in hosted CI on the same code.

### Baseline evidence

- Commit: `560472a1e1f37509b2723124c16e8425c1836b15`.
- Compiler: `rustc 1.101.0-nightly (92b5b8c87 2026-10-29)`.
- `make check-fmt`: passed; `mdtablefix` reported 136 files unchanged,
  `cargo fmt`, Biome, and Ruff all reported no changes.
- Baseline lint/format on the exact commit: CI run `47467864265` reports
  success for the Rust build, `cargo fmt`, Clippy, Whitaker, architecture lint,
  Markdown lint, spelling, Nixie, Python format and lint, and the workflow
  linters. The local baseline lint wave was cancelled after the shared compiler
  queue failed to drain (D9); the migrated gates run locally.
- Baseline lock graph:
  `backend 0.1.0 -> ortho_config 0.8.0 -> ortho_config_macros 0.8.0`;
  `pg-embed-setup-unpriv 0.5.1 -> ortho_config 0.5.0 -> ortho_config_macros 0.5.0`.
- Baseline test inventory: hosted coverage run `47467864246` on the exact
  baseline commit, job `coverage-upload`, ran the Rust suite with the CI
  feature set (`example-data metrics test-support`) and reported
  `2794 tests run: 2794 passed, 4 skipped` in 729.9 s. A second hosted run on a
  nearby branch (`47742455891`, head `bf1e483d`) reported the same counts. This
  is the authoritative baseline inventory; the local `make test` wave is
  redundant and is cancelled once the local lint gate completes, because the
  shared compiler queue makes a second full test wave disproportionately
  expensive.

## Surprises & discoveries

- Observation: the only transitive `ortho_config` 0.5.0 is owned by
  `pg-embed-setup-unpriv` 0.5.1. Evidence: `Cargo.lock` package block and
  `backend/Cargo.toml`. Impact: leave it; no release of that crate yet requires
  `ortho_config` ^0.12.0 (0.8.0 requires ^0.11.0), so a single resolved version
  is not achievable within scope.
- Observation: the repository already imported a prior users' guide and no
  migration guides. Evidence: `ls docs`. Impact: overwrite the users' guide and
  add four historical guides; the final layout mirrors the upstream repository
  under `docs/ortho-config/`, keeping the guides in `docs/` and adding redirect
  stubs for referenced unimported documents so every relative link resolves
  without rewriting the text.
- Observation: `make check-fmt` and `make lint` can exit 0 while a sub-check
  fails. Evidence: repository memory and prior plans. Impact: inspect the
  captured logs, not just exit codes.
- Observation: the delegated `scrutineer` baseline run stalled after
  `make check-fmt` without starting `make lint`, and was stopped. Evidence: the
  gate log was complete, no lint log existed, and the agent remained in
  `running` with no child process. Impact: the main session runs the remaining
  baseline gates sequentially; this is the only gate run for this candidate, so
  no parallel-gate rule is broken.
- Observation: the local focused build sat behind hundreds of shared compiler
  requests for over twenty minutes, so the branch was pushed and draft PR #664
  opened while the local gate stayed queued. Hosted CI then validates the same
  candidate in parallel. Impact: local validation continues when the queue
  admits it; hosted results are not a substitute for the local gates.
- Observation: `cs delta` reported one introduced Code Duplication finding in
  the two mirror-image alias-precedence tests. Impact: the cases were folded
  into one `rstest` table (`a007df5`), and a rerun of the local delta is clean.
- Observation: the first hosted CI run failed `make audit` on
  RUSTSEC-2026-0649 and RUSTSEC-2026-0650, both published on 2026-12-06 after
  the baseline run and both fixed in `serde_json` 1.0.157. Impact: the lock was
  raised to 1.0.157 (`77db0e6`); a local `make audit` rerun is green.
- Observation: the second hosted CI run failed Clippy with `result_large_err`
  on the test helper returning `figment::Error`. Impact: the helper now returns
  the crate's `OrthoResult<Value>` (`6809006`), whose `Arc`-backed error keeps
  the result small.
- Observation: the coverage run (2812 tests: 2794 baseline plus 18 new) failed
  three `er-snapshots` tests with `OrthoError::MissingRequiredValues` for
  `skip_svg`. v0.12 treats a non-`Option` field without a configured default as
  required, while the v0.8 derive defaulted a bare `bool` to false. Impact: the
  field now carries `#[ortho_config(default = false)]`, preserving the previous
  observable default and satisfying the required-value schema.
- Observation: CodeRabbit's pre-merge checks on the final head flagged the
  duplicated provider chain, thin module documentation, a missing
  public-boundary CLI test, missing property tests, and an unsignposted
  migration-guide entry. Impact: the provider builder is now shared by
  production and tests, the module docs were expanded, a child-process CLI test
  and two `proptest` blocks were added, and
  `docs/backend-v0-2-0-migration-guide.md` records the selector and
  `er-snapshots` changes.
- Observation: the first hosted run for the assessment-repair head failed the
  `Rust build` step with `-D dead-code` on `format_postgres_error`, because
  `er_snapshots_cli.rs` pulled in the full shared support module while calling
  only its environment reader and cluster-skip policy. Impact: the test now
  declares a minimal `support` view that includes exactly those two helpers.
- Observation: the next hosted run passed coverage, including the new
  executable success case, but the Whitaker lint failed `module-max-lines`:
  `config_tests.rs` had grown to 428 lines against the 400-line limit. Impact:
  the discovery and selector cases moved to `config_discovery_tests.rs`, which
  keeps every module under the limit and adds the twentieth non-ExecPlan file
  recorded in D15.

## Decision log

- D1. Decision: import the five upstream documents into a mirror of the
  upstream repository at `docs/ortho-config/`, with the guides under
  `docs/ortho-config/docs/` and redirect stubs for referenced unimported
  documents. Rationale: the mirror keeps provenance obvious and avoids
  colliding with Wildside guides, while every upstream-relative link resolves
  without changing a byte of the imported text. The stubs point at the pinned
  upstream commit. Date/Author: 2026-12-07, amended 2026-12-09, agent.
- D2. Decision: leave `pg-embed-setup-unpriv` and its `ortho_config` 0.5.0
  copy untouched. Rationale: it is a dev/test fixture dependency outside this
  migration's control; upgrading it is a separate, riskier change and no
  release yet targets ^0.12.0. Date/Author: 2026-12-07, agent.
- D3. Decision: isolate `ExampleDataSettings` discovery tests with an injected
  `MapEnv` rather than mutating the process environment. Rationale: the
  repository forbids process-wide environment mutation in tests and v0.12.0
  provides `ConfigDiscoveryBuilder::env_source`. Date/Author: 2026-12-07, agent.
- D4. Decision: mirror the derived loader's cross-layer Serde-alias handling
  in the manual `ExampleDataSettings` merge. Rationale: without it a lower
  layer using `user_count` and a higher layer using `count` produce duplicate
  spellings that Serde rejects; the v0.12.0 derived loader now supersedes the
  lower spelling. Date/Author: 2026-12-07, agent.
- D5. Decision: no MSRV or nightly change. Rationale: the pinned nightly is
  newer than upstream's 1.89.0 floor and the locked graph is tested on it.
  Date/Author: 2026-12-07, agent.
- D6. Decision: run the baseline `make lint` and `make test` in the main
  session after the scrutineer stalled. Rationale: the gate had produced no
  lint log for several minutes and no child process existed; leaving it running
  would block all work. The main session's run is the only active gate for this
  candidate. Date/Author: 2026-12-07, agent.
- D7. Decision: replace the bespoke `CsvEnv::map(uppercase_env_key)` with the
  v0.12.0 `CsvEnv::uppercase(true)` builder. Rationale: it preserves ASCII
  upper-casing before the `__` split while making the provider replayable, so
  the environment layer itself can be injected in tests. The derive already
  uses this exact provider shape. Date/Author: 2026-12-07, agent.
- D8. Decision: use the hosted coverage run on the exact baseline commit
  (`47467864246`) as the baseline test inventory. Rationale: the hosted run
  executes the same locked graph, feature set, and pinned toolchain and reports
  `2794 passed, 4 skipped`; a local duplicate would consume another full
  compiler-queue wave without adding evidence. The migrated local run still
  supplies the after inventory. Date/Author: 2026-12-07, agent.
- D9. Decision: cancel the local baseline `make lint` and `make test` wave and
  rely on the exact-commit CI run `47467864265` for baseline lint evidence.
  Rationale: the shared compiler queue held the local build behind hundreds of
  foreign requests for over half an hour with no sign of draining, while the CI
  run already proves every lint stage green on the same commit and pinned
  toolchain. The local check-fmt run passed. The migrated gates are still run
  locally and in full. Date/Author: 2026-12-07, agent.
- D10. Decision: publish the migration as a draft PR before the local focused
  build is admitted. Rationale: the shared compiler pool was held by hundreds
  of foreign requests, while hosted CI runs the same compile, lint, and test
  commands on the pinned toolchain. The draft state keeps the candidate
  non-final until the local gates also pass. Date/Author: 2026-12-08, agent.
- D11. Decision: parameterize the two alias-precedence tests into one `rstest`
  table after CodeScene reported their duplicated structure. Rationale: the
  behaviour and case coverage are unchanged, and a focused refactor is
  preferable to suppressing the finding. Date/Author: 2026-12-08, agent.
- D12. Decision: raise the locked `serde_json` to 1.0.157 in this PR rather
  than ignoring the advisories. Rationale: the audit gate fails closed on the
  two advisories, 1.0.157 is the documented fix, and the update is compatible
  with the migration. Inverse lock evidence: 35 packages depend on the single
  resolved `serde_json`, including `ortho_config` 0.12.0, its macros, and
  `backend`; the pre-fix lock resolves 1.0.150, for which `cargo audit --file`
  reports RUSTSEC-2026-0649 and RUSTSEC-2026-0650. Date/Author: 2026-12-08,
  agent.
- D13. Decision: add `#[ortho_config(default = false)]` to the `er-snapshots`
  `skip_svg` field. Rationale: v0.12 reports a non-`Option` field without a
  configured default as a missing required value; the explicit default
  preserves the v0.8 observable behaviour of an omitted boolean being false.
  Date/Author: 2026-12-08, agent.
- D14. Decision: share `env_provider(source)` between production and tests and
  add `proptest` properties for key casing and layer sequences. Rationale:
  CodeRabbit showed the duplicated builder made the provider tests vacuous; the
  generated cases exercise the invariants without replacing the named `rstest`
  cases. Date/Author: 2026-12-08, agent.
- D15. Decision: accept the seventeen-file escalation over the 18-file
  tolerance. Rationale: the design decision in
  `docs/wildside-backend-architecture.md` is required by `AGENTS.md` and is a
  fourth living guide; the repository's 400-line module limit requires the
  discovery tests to live in their own `config_discovery_tests.rs`; the
  visibility fixes touch `backend/src/main.rs`,
  `backend/src/main_log_filter_tests.rs`, and `.github/workflows/ci.yml`; and
  the link-preserving layout moves the pre-existing users' guide into
  `docs/ortho-config/`. The delivered 35 non-ExecPlan files are the documented
  scope rather than drift. Date/Author: 2026-12-08, agent.
- D16. Decision: keep v0.12.0's deferred optional-discovery-error contract,
  pin it with regression tests, and make each deferred failure visible by
  logging it as a warning. Rationale: the shipped 0.12.0 API documents that
  optional errors are withheld when a later candidate loads, and the
  pre-migration code behaved identically; failing the load would change a
  public behaviour beyond the migration. Logging the deferred error satisfies
  #563's "failures must stay visible" requirement without discarding the
  winning layer. The tests pin skip-on-later-success, report-when-nothing-
  loads, and the warning itself. Date/Author: 2026-12-08, agent.
- D17. Decision: answer the assessment findings with code and documentation,
  not with a waiver: correct the discovery locations in the users' guide, add
  an executable success test that checks exit status, stdout and written files
  against the binary's embedded cluster, narrow the hermetic-test claim to the
  sanctioned ambient reads, and record the missing applicability rows.
  Rationale: each finding identified a real gap in evidence or documentation;
  none required changing a public contract. Date/Author: 2026-12-08, agent.
- D18. Decision: keep the application's ERROR-only default log level and add
  configuration-loader warnings explicitly, rather than raising the global
  default. Rationale: `EnvFilter::from_default_env()` defaults to ERROR when
  `RUST_LOG` is unset, which filtered the deferred-discovery warning out.
  `log_filter` now supplies `error,backend::example_data=warn` in that case and
  honours any explicit `RUST_LOG`, including a restrictive one; two
  subscriber-level tests assert both outcomes. The coverage lane also sets
  `SKIP_TEST_CLUSTER=0`, so the embedded-cluster opt-out is explicitly falsy in
  the acceptance run. Date/Author: 2026-12-08, agent.
- D19. Decision: make composition a query and reporting a boundary concern.
  `compose_layers` now returns the optional-candidate failures with the layers,
  and `load_with_sources` logs them; the `count`/`user_count` supersession and
  the environment-provider builder live in the `alias` and `env` submodules.
  Rationale: the 2026-12-09 review asked for the deferred reporting to leave
  `compose_layers` and for the helpers to be separated, and a pure composition
  is easier to reason about and test. The skip policy likewise writes through
  an injected writer so both generation helpers and their tests share one
  reporter. Date/Author: 2026-12-09, agent.

## Outcomes & retrospective

The backend now requires `ortho_config = "0.12.0"`, and the lockfile resolves
`ortho_config` and `ortho_config_macros` at that release. The transitive
`ortho_config` 0.5.0 remains only through `pg-embed-setup-unpriv` 0.5.1, which
is outside this repository's control. `ExampleDataSettings` keeps its defaults
< files < environment precedence and its configuration-path/dotfile discovery
contract, while the manual loader now applies the derived loader's cross-layer
Serde-alias rule. The `er-snapshots` command keeps its CLI flags, gains the
v0.10.0 explicit-value and `--flag=false` behaviour, and now declares the
`skip_svg` default that v0.12's required-value schema needs.

The first hosted coverage run on `6809006` exercised 2812 tests (2794 baseline
plus the first 18 new cases) and surfaced the only behavioural break: an omitted
`skip_svg` was reported as a missing required value. That is fixed and covered
by the defaults-layer test. The assessment-repair head `81a7eaf` passed the
whole suite: `2825 tests run: 2825 passed, 4 skipped` in 726.7 s, with the
coverage ratchet satisfied. The deferred-failure warning adds one more
regression case; the warning head `bb35cd4` passed hosted coverage with
`2826 tests run: 2826 passed, 4 skipped` in 649.9 s (run `48089021441`), and
the assessed head `9590f82` passed with the same counts in 657.0 s (run
`48095418875`). The extra cases are the three discovery-error regressions
(skip-on-success, report-when-empty, and the warning), the isolated
registry-accessor test, the executable success test, and the six cluster-skip
policy cases compiled into that binary. The default-filter change adds two
subscriber-level tests; the head `0669fbb` passed hosted coverage with
`2828 tests run: 2828 passed, 4 skipped` in 677.4 s (run `48105145906`), with
`SKIP_TEST_CLUSTER=0` explicit in the coverage lane and the executable success
case passing in 0.764 s. The pre-merge reconciliation replaces the two
log-filter tests with six parameterized cases and the process-level SVG
precedence case; the warning head `bb35cd4` and the six-case head `691b4f5`
passed hosted coverage with 2826 and 2832 tests respectively. The
classification head `5325bf4` passed with
`2838 tests run: 2838 passed, 4 skipped` in 665.1 s (run `48322687896`),
including the pure skip classifier, the first-run skip regression, and the
combined executable generation test. The latest validated head `c8d5eb8` passed
with `2842 tests run: 2842 passed, 4 skipped` in 655.0 s (run `48458525934`),
including the skip-reporter, deliberate-unavailable-cluster, and
CodeScene-dedup changes. Hosted CI passed audit, Rust build, fmt, Clippy,
Whitaker, the compile-fail tests, and the remaining artefact steps in the
`build` job for each head. The four skips are unchanged from the baseline:
`pg_embedded_smoke::pg_embedded_cluster_starts` (opt-in via
`RUN_PG_EMBEDDED=1`) and the three `backend/src/outbound/cache` `live_*` tests
that require `redis-server`. As earlier heads show, `4457ebb` passed coverage
with 2812 tests before the CodeRabbit-driven revisions, and `a6af96d` passed
with 2815. Locally, on the repair head `81a7eaf`, `make check-fmt`,
`make spelling`, `make markdownlint`, `make nixie`, `make audit`, and
`cs delta` pass; rustdoc, Clippy, the backend-scoped Whitaker invocation, the
remaining lint stages, nextest (`2825 passed, 4 skipped`), and the non-Rust
suites passed. The root-workspace Whitaker and local compile-fail runs were
stopped by the two-hour background cap while queued for a compile slot; both
are green in hosted CI on the same code. Every migration-guide section is
accounted for in the applicability matrix above. Windows path shapes and the
`extends` depth limit are not applicable: the repository names no
Windows-specific configuration paths, does not use `extends`, and runs CI on
Linux only.

Resolved dependency graph before the change:

```plaintext
backend 0.1.0
`-- ortho_config 0.8.0
    `-- ortho_config_macros 0.8.0
pg-embed-setup-unpriv 0.5.1
`-- ortho_config 0.5.0
    `-- ortho_config_macros 0.5.0
```

Resolved dependency graph after the change:

```plaintext
backend 0.1.0
`-- ortho_config 0.12.0
    |-- ortho_config_macros 0.12.0
    `-- ortho_l10n 0.12.0
pg-embed-setup-unpriv 0.5.1
`-- ortho_config 0.5.0
    `-- ortho_config_macros 0.5.0
```

## Context and orientation

Base revision inspected: `560472a` on `main`; this branch was created from it.
Compiler: `rustc 1.101.0-nightly (92b5b8c87 2026-10-29)` selected by
`rust-toolchain.toml` (`nightly-2026-10-31`). Workspace: Cargo virtual
workspace with members `backend`, `backend/crates/pagination`,
`crates/example-data`, and `tools/architecture-lint`.

OrthoConfig usage:

- `backend/src/bin/er_snapshots.rs` derives `OrthoConfig` for `CliArgs`
  (`prefix = "ER_SNAPSHOTS"`, `output_dir` with a default expression,
  `skip_svg` with `cli_long = "skip-svg"`) and loads through
  `CliArgs::load_from_iter(env::args_os())`. This is the only derive.
- `backend/src/example_data/config.rs` implements `OrthoConfig` by hand. It
  composes a defaults layer with `sanitize_value`, discovered file layers with
  `ConfigDiscovery::builder("example_data")` using `EXAMPLE_DATA_CONFIG_PATH`
  and `.example_data.toml`, and an environment layer from
  `CsvEnv::prefixed("EXAMPLE_DATA_").uppercase(true).split("__")`. Layers merge
  through `MergeComposer`, `merge_value`, and
  `serde_json::from_value(...).into_ortho_merge_json()`.
- `backend/src/main.rs` calls `ExampleDataSettings::load()` behind the
  `example-data` feature.
- There are no localizers, Fluent catalogues, `DocMetadata`/`AgentContext`
  literals, typed subcommand loaders, `cargo-orthohelp` usage, or
  `figment::Jail` tests in this repository.

Feature combinations exercised by CI and `make test`:
`cargo nextest --workspace --all-targets --all-features`, plus the pagination
feature matrix (`example-data metrics test-support`). The repository gates are
`make check-fmt`, `make lint`, `make test`, and `make markdownlint` /
`make nixie` for documentation.

The upstream tag was resolved from `leynos/ortho-config` as annotated tag object
`33317381aeab22b4639aa1733658b1c23e2baa2a`, peeling to commit
`00d273c3bf3fa0b8009195c67be354df907c4a41`. Files and SHA-256:

- `docs/users-guide.md` ->
  `cf9bfb6f8d1b51a6153cca43d1c3b11d1ce9078a62e1163e7d889772bd5e7eaf`
- `docs/v0-9-0-migration-guide.md` ->
  `c174c424f91c055201d6a8ec644b0a3b2c7aa681ffbd052d9d6152d78eb2f49d`
- `docs/v0-10-0-migration-guide.md` ->
  `b5331aa6cfcc07b3dcd188c620db98d0a1a1f13b0c8ef96d88913d701bca25bf`
- `docs/v0-11-0-migration-guide.md` ->
  `b19d19d05c644829585e5e78f7972d7d68487ff35501695890ea4fddad5f98da`
- `docs/v0-12-0-migration-guide.md` ->
  `1df1d8a62835f0208af65ea88121fb4c6a8a2c174bfe1e8a679077a9d77447e1`

Budget survey: this is a dependency migration, not a feature. Comparable
completed plans (`docs/execplans/issue-446-...`,
`docs/execplans/adopt-rstest-bdd-v0-5-0.md`) changed one manifest, one
lockfile, a handful of sources, and added focused tests, well under 500 net
code lines. The imported documentation is large but mechanical, so it carries
its own larger budget.

## Conformance basis

Upstream sources: `leynos/ortho-config` tag `v0.12.0` (commit `00d273c3...`),
its `CHANGELOG.md`, and the five imported guides. Governing repository
documents: `AGENTS.md`, `docs/documentation-style-guide.md`,
`docs/developers-guide.md`, and `docs/wildside-backend-architecture.md`.

Named requirements and gaps:

- `REQ-dep-012`: every Wildside-owned OrthoConfig requirement resolves to a
  v0.12.0 package.
- `REQ-preserve-precedence`: defaults < files < environment < explicit CLI,
  with an explicit CLI value winning even when it equals the default.
- `REQ-discovery-fail-closed`: a non-empty explicit selector must fail the
  load when it cannot be read, even if an automatic candidate loads.
- `REQ-hermetic-tests`: tests do not mutate ambient process state; child
  processes receive an explicitly built environment. Ambient reads go through
  the sanctioned `support::process_env` composition point: runner-provided
  variables forwarded to child processes, and `default_registry_path`, the
  registry-path accessor's documented working-directory fallback, which its own
  test asserts against that resolver. Every in-process environment and
  discovery input elsewhere is injected.
- `REQ-doc-provenance`: imported guides are byte-identical and traceable.
- `GAP-transitive-050`: a second `ortho_config` 0.5.0 remains through
  `pg-embed-setup-unpriv`; record and justify.

### Migration-guide applicability

Every section of the four intervening guides is accounted for:

- v0.9.0: dependency versions (apply); failed discovery outcomes (apply; the
  composed-layer path already partitions required and optional errors, and
  v0.12.0 makes selectors required); hermetic discovery tests (apply);
  everything else is inapplicable (no YAML feature, no `extends` snapshots, no
  subcommand docs, no localization, no aliases, no telemetry or agent-context
  consumer).
- v0.10.0: dependency versions (apply); explicit CLI values win (apply; new
  `er-snapshots` regression test); boolean `--flag=false` (apply; new test);
  injected environment sources (apply). Profiles, stacked scopes,
  `cli_default_as_absent`, agent metadata, the Cargo helper, and `ortho_l10n`
  are not adopted because no application need or existing code requires them.
- v0.11.0: dependency versions (apply); test process-mutation retirement
  (apply; the new tests use `MapEnv`); single injected environment (apply).
  Documentation-IR `renderer`, `AgentCommand`, bridge metrics, and
  `ortho_config_test_helpers` are not used.
- v0.12.0: dependency versions (apply); nested environment keys (apply; new
  provider tests); CLI/key precedence (apply); explicit selectors fail closed
  (apply; new tests); required-value diagnostics (apply; `skip_svg` gained an
  explicit `false` default after the coverage suite reported it as missing);
  discovery error deferral (apply; the `a_malformed_automatic_candidate_*`
  tests pin the upstream first-wins contract, and each deferred failure is
  logged as a warning to satisfy #563's visibility requirement without changing
  which candidate wins); nested `cli(...)` keys (apply only for `cli_long` on
  `skip_svg`; no renamed long flags or value-name overrides); vector append
  ordering (inapplicable: no configuration field is a vector); typed subcommand
  bounds and `RequiredConfigSchema` (inapplicable: no subcommands); metadata
  construction, roff helpers, generated documentation, and Windows path shapes
  are not used, and the repository's CI is Linux-only. The `extends` depth
  limit cannot be reached because Wildside does not use `extends`.

Trace links:

```plaintext
REQ-dep-012 -> EP-M2 -> Cargo.lock and backend/Cargo.toml
REQ-preserve-precedence -> EP-M3 -> example_data config tests, er_snapshots tests
REQ-discovery-fail-closed -> EP-M3 -> discovery selector tests
REQ-hermetic-tests -> EP-M2/EP-M3 -> MapEnv-injected tests
REQ-doc-provenance -> EP-M1 -> docs/ortho-config-doc-provenance.md
GAP-transitive-050 -> EP-M2 -> ExecPlan dependency record
```

## Verification plan

### Abstract model

Configuration is an ordered list of layers `L0 < L1 < ... < Ln`, each a partial
JSON object. Loading merges each layer over the accumulated object in order;
the final object deserializes into `ExampleDataSettings` or `CliArgs`. Explicit
CLI values are a layer above environment and files. Discovery produces zero or
more file layers plus zero or more errors. An explicit selector contributes a
required candidate; automatic candidates are optional.

### Invariants and lemmas

- `INV-precedence`: for every field supplied by several layers, the value from
  the highest layer survives; unset fields keep lower-layer values.
- `INV-explicit-cli`: a CLI argument equal to the configured default still
  overrides environment and file values.
- `INV-selector-required`: a non-empty explicit selector that names a missing
  or unreadable file yields an error even when a valid automatic candidate
  exists; an empty selector selects nothing.
- `INV-alias`: when an alias and the canonical spelling appear in different
  layers, the higher layer's value wins and the merged object contains one
  spelling.
- `INV-null`: a `null` in a higher layer clears an `Option` field.
- `INV-nested-env`: sibling `PREFIX_A__B` and `PREFIX_A__C` merge under `a`;
  `PREFIX_A` plus `PREFIX_A__B` is an error.
- `INV-hermetic`: tests that depend on environment or discovery use injected
  sources; no test calls `std::env::set_var` or changes the working directory.
  Ambient reads are limited to the sanctioned `support::process_env`
  composition point: runner variables forwarded into child processes, and the
  registry-path accessor's built-in working-directory fallback, isolated in
  `the_registry_accessor_falls_back_to_the_working_directory` and asserted
  against the same resolver.

### Axioms (trusted, not verified here)

- `AXIOM-ortho-api`: the public API and documented semantics of
  `ortho_config` 0.12.0 are as published; this plan verifies Wildside's use of
  that interface, not the library internals.
- `AXIOM-cargo`: Cargo resolves caret requirements to the requested release
  when the lockfile is updated with `--precise`.
- `AXIOM-fs`: a temporary directory created by the test harness is writable
  and isolated.

### Methods per obligation

- Obligation `INV-precedence`, `INV-explicit-cli`, `INV-alias`, `INV-null`.
  Method: `rstest` parameterized unit tests over explicit layer lists and
  injected `MapEnv` sources. Rationale: the domain is a finite set of named
  precedence partitions. Artefact: tests in
  `backend/src/example_data/config_tests.rs`,
  `backend/src/example_data/config_discovery_tests.rs`,
  `backend/src/example_data/config_env_tests.rs`, and
  `backend/src/bin/er_snapshots.rs`. Evidence: the alias tests fail if
  `supersede_count_spelling` is removed and pass after it is restored; a
  companion test pins that the raw `merge_value` leaves both spellings, so the
  reason for the helper is explicit. Non-vacuity: each test supplies at least
  one value per competing layer and asserts the winning value; a mutation that
  reverses layer order or drops the CLI layer must fail.
- Obligation `INV-selector-required`.
  Method: `rstest` cases with a temporary directory containing a valid dotfile
  and a selector naming a missing file. Rationale: a small finite truth table.
  Artefact: `config_discovery_tests.rs`. Evidence: the v0.12.0 fail-closed case
  errors; the empty-selector case loads. Non-vacuity: the automatic candidate
  is proven loadable in the same fixture, so a fallback implementation would
  incorrectly succeed.
- Obligation `INV-nested-env`.
  Method: provider-level tests through `CsvEnv::with_source(MapEnv)` and
  `Figment::extract::<Value>()`. Rationale: the observable is the provider's
  produced dictionary. Artefact: `config_env_tests.rs`. Evidence: sibling keys
  merge; scalar/object conflict errors. Non-vacuity: both keys are present and
  the success case checks both leaves.
- Obligation `INV-hermetic`.
  Method: code inspection plus the existing environment-policy contract test
  and clippy `disallowed_methods`. Rationale: the repository already enforces
  this mechanically. Artefact: `backend/tests/environment_policy_contract.rs`
  and `clippy.toml`. Evidence: no new prohibited calls; the lint gate passes.
- Documentation provenance.
  Method: `sha256sum` comparison against the recorded digests. Artefact:
  `docs/ortho-config-doc-provenance.md`. Evidence: every digest matches.

### Formal verification decision

Model checking and formal proof are not proportionate. The change is a
dependency migration over finite layer orderings; parameterized tests over each
precedence boundary give adequate evidence. No unsafe code, arithmetic
invariant, or concurrent protocol is introduced.

### Suggested BDD features

No new BDD feature is warranted: the affected behaviour is library loading
rather than a user-facing workflow. The existing `rstest-bdd` suites cover the
application workflows that consume `ExampleDataSettings`; the focused unit
tests above cover the configuration contract.

## Plan of work

### `EP-M1` Import the upstream documentation and provenance

Copy the five verified files from the `/tmp` staging directory into
`docs/ortho-config/docs/` under their upstream names (`users-guide.md` and
`v0-{9,10,11,12}-0-migration-guide.md`). Add redirect stubs for the referenced
unimported paths. Recompute SHA-256 from the destination and compare. Create
`docs/ortho-config-doc-provenance.md` recording the upstream repository, tag
object, peeled commit, original path, destination path, digest, and how
upstream-relative links map (they point at `leynos/ortho-config` at the same
commit; imported files only resolve links to the other imported files). Add the
imported documents to `docs/contents.md` under a new "Configuration library"
section. Verify `mdtablefix` and `make markdownlint` do not rewrite them.

### `EP-M2` Bump the dependency and restore compilation

Change `backend/Cargo.toml` to `ortho_config = "0.12.0"`. Run
`cargo update -p ortho_config@0.8.0 --precise 0.12.0` and
`cargo update -p ortho_config_macros@0.8.0 --precise 0.12.0` (or let Cargo
resolve the new graph, then confirm the resolved versions with
`cargo tree -i ortho_config`). Compile the workspace with the repository flags.
If a source break appears, apply the smallest documented change. Confirm
`pg-embed-setup-unpriv` still resolves `ortho_config` 0.5.0 and record it.

### `EP-M3` Add migration regression tests

In `backend/src/example_data/config.rs`:

1. Split `load_with_provider` into `load_with_sources`, which takes both the
   value provider and a `SharedEnvSource`, so tests pass an injected `MapEnv`
   pinned to a temp directory.
2. Move the tests into four files under `backend/src/example_data/`:
   `config_test_support.rs` (shared fixtures), `config_tests.rs` (precedence,
   aliases, nulls), `config_discovery_tests.rs` (discovery and selectors), and
   `config_env_tests.rs` (`CsvEnv` behaviour). This keeps every file below the
   400-line limit.
3. Add `rstest` cases for defaults, file override, environment override, and
   explicit precedence, using a temporary `.example_data.toml` or a
   `EXAMPLE_DATA_CONFIG_PATH` selector.
4. Add fail-closed selector cases (missing explicit file with a valid
   automatic candidate; empty selector loads).
5. Add Serde alias, null reset, and cross-layer alias tests.
6. Add `CsvEnv::with_source` sibling-merge and scalar/object-conflict tests,
   and a production-provider round-trip case.

In `backend/src/bin/er_snapshots.rs`, add a `#[cfg(test)]` module that loads
`CliArgs` through `load_from_iter_with_sources` with `MapEnv`:

1. Defaults apply when nothing is supplied.
2. An environment value applies when the flag is omitted.
3. An explicit `--output-dir` equal to the default wins over the environment.
4. `--skip-svg` sets the flag; `--skip-svg=false` clears a configured `true`.

### `EP-M4` Update living documentation

Add the OrthoConfig v0.12.0 entry and the migration notes to
`docs/developers-guide.md` where dependency and configuration practices are
described, and cross-reference the provenance record. Keep the imported files
untouched. Record the before/after dependency graph and compiler identity in
this plan.

### `EP-M5` Validation

Run, in order, from the worktree root with `set -o pipefail` and `tee` logs:
`make check-fmt`, `make lint`, `make test`, `make markdownlint`, `make nixie`.
Compare the test inventory with the baseline and explain every difference.
Request `coderabbit review --agent` after the deterministic gates pass, and
resolve every actionable finding.

### `EP-M6` Delivery

Commit each milestone separately, push over SSH, open a draft PR titled with
`(#653)`, state `Closes #653`, include the Lody session link under
`## References`, then run the `pr-babysitting` workflow to equilibrium and
merge when authorized.

## Milestones and plateaus

- `EP-M1`: imported docs verified. Requirements: `REQ-doc-provenance`.
  Acceptance: digest table matches; Markdown gates pass. Recovery: re-fetch
  from the commit and re-copy. Remaining: dependency bump.
- `EP-M2`: workspace builds on 0.12.0. Requirements: `REQ-dep-012`,
  `GAP-transitive-050`. Acceptance: `cargo metadata` resolves 0.12.0 for the
  direct requirement and 0.5.0 only under `pg-embed-setup-unpriv`. Recovery:
  revert the manifest and lockfile. Remaining: regression tests.
- `EP-M3`: migration contracts pinned. Requirements: `REQ-preserve-precedence`,
  `REQ-discovery-fail-closed`, `REQ-hermetic-tests`. Acceptance: focused tests
  pass; existing suites unchanged. Recovery: revert the test commit.
- `EP-M4`/`EP-M5`: documentation and all gates green. Acceptance: gate logs.
- `EP-M6`: PR merged.

Compatibility decision: none required. The affected surfaces are
application-internal and no external consumer depends on Wildside's config
loading API. Persisted formats are unchanged.

## Concrete steps

Working directory: repository root
`/home/leynos/.lody/repos/github---leynos---wildside/worktrees/9aed7802-d0ca-471f-8dcf-4d22cb0f6684`.

```plaintext
Red: cargo nextest run -p backend -E 'test(example_data::config)' \
  -> new tests fail for the intended reason
Green: cargo nextest run -p backend -E 'test(example_data::config)' \
  -> all pass on v0.12.0
Refactor: make check-fmt && make lint && make test
```

Gate order and logs:

```plaintext
make check-fmt   | tee /tmp/issue653-check-fmt.out
make lint        | tee /tmp/issue653-lint.out
make test        | tee /tmp/issue653-test.out
make markdownlint| tee /tmp/issue653-markdownlint.out
make nixie       | tee /tmp/issue653-nixie.out
```

Inspect each log for sub-check failures even when Make exits 0.

## Validation and acceptance

A maintainer can run `make test` and observe the existing suite plus the new
regression tests passing. The new tests demonstrate:

- an environment value applies when the CLI omits the flag;
- an explicit CLI value equal to the default wins;
- a missing explicit selector fails while a valid automatic candidate exists;
- an empty selector selects nothing;
- an alias and canonical spelling across layers resolve to the higher layer;
- a null higher layer clears an option;
- nested environment siblings merge and scalar/object conflicts error;
- a malformed automatic candidate defers to a later candidate that loads, is
  reported when nothing else loads, and its deferred failure is logged as a
  warning;
- the executable exits successfully on a real generation run, reports the
  written Mermaid path on stdout, writes the snapshot file, and emits no
  failure diagnostics on stderr;
- the same executable test also runs with a true environment value and an
  explicit `--skip-svg=false`, and renders the SVG, proving the flag outranks
  the environment at the process boundary;
- the default log filter renders the deferred-discovery warning and reports a
  malformed `RUST_LOG` at error level, while an explicit restrictive `RUST_LOG`
  replaces the default and hides it.

Dependency acceptance: parsing `Cargo.lock` shows the backend edge to
`ortho_config 0.12.0` and the only `ortho_config 0.5.0` edge from
`pg-embed-setup-unpriv 0.5.1`.

Observed local evidence on 2026-12-08 on the repair head `81a7eaf`:
`make check-fmt` passed (142 Markdown files unchanged, Rust/Biome/Ruff clean);
`make spelling`, `make markdownlint`, and `make nixie` passed; `make audit`
passed with 0 vulnerabilities and 45 allowed warnings; `cs delta <base> <head>`
reported no findings. The local Rust gates ran on the shared admission queue:
`cargo doc` passed, Clippy passed, the backend-scoped Whitaker invocation
passed, the architecture, frontend, specification, Python, Makefile, and action
lint stages passed, and nextest ran `2825 tests: 2825 passed, 4 skipped` in
1172.0 s. The non-Rust suites also passed: 676 workflow-contract tests (1
skipped), 142 script tests (13 skipped), 14 action-lint tests, and the frontend
and workspace suites. Two commands were stopped by the harness's two-hour
background limit while still queued for a compile slot: the root-workspace
Whitaker invocation and the local compile-fail `cargo test`. The hosted `build`
job ran both to completion green on the same code, so the local gap is limited
to those two redundant runs.

## Idempotence and recovery

All edits are file replacements or targeted attribute changes; re-running a
step is safe. The lockfile can be regenerated from the manifest. If a gate
fails, fix forward and re-run the same log path. No destructive operation is
planned.

## Artefacts and notes

Reconnaissance hashes are recorded in `Context and orientation`. Baseline gate
logs are `/tmp/baseline-653-{check-fmt,lint,test}.out`; migrated logs use
`/tmp/issue653-*.out`.

## Interfaces and dependencies

Authorized dependency change: `ortho_config` from `0.8.0` to `0.12.0` in
`backend/Cargo.toml`, with its matching `ortho_config_macros` 0.12.0
transitive. No API is added to Wildside. The test-only helpers use
`ortho_config::{MapEnv, SharedEnvSource, SharedScanEnvSource, EnvSource}` and
`ortho_config::declarative::supersede_alias_spellings`; all are public in
v0.12.0.

## Revision note

- 2026-12-07: Initial plan created from reconnaissance of `560472a` and the
  v0.12.0 release. Remaining work: execute `EP-M1` to `EP-M6`.
- 2026-12-08: Recorded the delivered migration (decisions D1-D14) and the
  follow-up revisions: `77db0e6` (audit advisories), `6809006` (Clippy),
  `4457ebb` (required-value default), `2bdcb79` (validation evidence), and
  `a6af96d` (shared provider, module docs, property and child-process tests,
  migration-guide entry). The validation scope is hosted CI for the Rust lint
  and test gates, local `check-fmt`/spelling/Nixie/audit/CodeScene checks, and
  a local Rust test wave that was starved by the shared compiler admission.
- 2026-12-08 (assessment repairs): Both hosted assessments returned findings.
  Corrected the discovery locations in the users' guide; added the executable
  success test and two optional-discovery-error regression tests; narrowed
  `REQ-hermetic-tests` and `INV-hermetic` to the sanctioned ambient reads;
  recorded the file-budget escalation and the missing applicability rows
  (D15-D17). The first hosted run for that head found the dead-code and
  module-size gate failures; the executable test now declares a minimal support
  view, and the discovery tests live in `config_discovery_tests.rs`. Hosted CI
  `47975824837` then passed every job on `81a7eaf`, with 2825 passed and 4
  skipped. The local gates then passed: rustdoc, Clippy, backend Whitaker, the
  remaining lint stages, nextest (2825 passed, 4 skipped), and the non-Rust
  suites. The root-workspace Whitaker and compile-fail runs were stopped by the
  two-hour background cap while queued; both are green in hosted CI on the same
  code.
- 2026-12-08 (follow-up assessment): Corrected the discovery-location details
  in the users' guide and resolved #563's visibility requirement by logging
  each deferred optional-discovery failure as a warning, with a `tracing-test`
  regression. Hosted CI `48089021441` passed every job on `bb35cd4`, with 2826
  passed and 4 skipped; that run predates the explicit cluster-skip setting,
  and run `48105145906` is the explicit acceptance evidence.
- 2026-12-08 (reconciliation pass): Corrected the stale dependency, provider,
  selector-test, code-head, and local-gate statements in this plan, and added
  the successful-run stderr contract assertion to the executable test.
- 2026-12-08 (default-filter pass): The application now supplies
  `error,backend::example_data=warn` when `RUST_LOG` is unset, so the
  deferred-discovery warning survives the default filter; two subscriber-level
  tests cover the default and an explicitly restrictive filter. The coverage
  lane sets `SKIP_TEST_CLUSTER=0` explicitly. Hosted CI `48105145906` passed
  every job on `0669fbb`, with 2828 passed and 4 skipped.
- 2026-12-08 (pre-merge reconciliation): The log-filter tests became a
  parameterized `rstest` covering blank, trimmed, error-only, and malformed
  values, with a `try_new` fallback. The executable stderr oracle narrowed to
  `Error:` lines, and the architecture, injected-discovery, cluster-skip, and
  imported-guide layout documentation were corrected. Hosted CI `48173511781`
  passed every job on `691b4f5`, with 2832 passed and 4 skipped.
- 2026-12-09 (audit renewal): The zod array-exhaustion exception expired on
  2026-12-08; it was renewed for 30 days after re-checking that no patched 3.x
  release exists. The deepmerge exception was removed because its advisory was
  withdrawn. This is prerequisite work for the audit gate.
- 2026-12-09 (link mirror): Moved the imported guides to
  `docs/ortho-config/docs/` and added redirect stubs for the referenced
  unimported ADRs, cargo-orthohelp guides, developers' guide, changelog,
  README, localization README, and example directory. The five digests are
  unchanged.
- 2026-12-09 (follow-up review): Added the four fragment anchors to the
  redirect stubs, fixed the users' guide provenance destination, reported
  malformed `RUST_LOG` values at error level, and added the process-level
  explicit-false SVG precedence test.
- 2026-12-09 (second follow-up): Anchored the stub section links, tested the
  malformed-`RUST_LOG` diagnostic through the real subscriber, restructured the
  filter cases to satisfy Clippy's argument limit and CodeScene, and required
  the rendered SVG in the precedence test.
- 2026-12-09 (sequential executable test): The two cluster-bootstrapping tests
  were merged into one sequential test after concurrent `TestCluster::new()`
  calls could not start PostgreSQL. Hosted CI `48222911867` passed with 2833
  tests.
- 2026-12-09 (third follow-up): Restored the stub headings that the fragment
  links target, kept the anchored upstream section links, and added the parse
  error to the malformed-`RUST_LOG` diagnostic. The lock shows `ortho_config`
  0.12.0 depends on `serde_json`, resolved once at 1.0.157, which is the
  release that clears RUSTSEC-2026-0649 and RUSTSEC-2026-0650.
- 2026-12-09 (fourth follow-up): The diagnostic test now parses the JSON
  event and asserts the `parse_error` and `rust_log` values, and the case table
  asserts that valid and blank inputs emit no fallback diagnostic. The pre-fix
  lock at `77db0e6^` reports RUSTSEC-2026-0649 and RUSTSEC-2026-0650 under
  `cargo audit`, establishing why `serde_json` 1.0.157 is required.
- 2026-12-09 (warned dependencies): Compared the reverse dependency closures
  of every warned crate between the baseline and current lockfiles. Four crates
  change ancestors through the `ortho_config` 0.8.0 to 0.12.0 move (`anyhow`,
  `rustix`, `unsafe-libyaml`, and the yanked `pin-project-lite`), while every
  warned crate keeps its version and none is newly introduced. The blank-value
  mutation run did not obtain a compiler slot and was stopped, so it is
  recorded as unavailable rather than passed.
- 2026-12-09 (warned features): `cargo tree -e features` over the baseline
  and current trees shows identical enabled feature sets on all four warned
  crates whose paths changed; only parent versions and the new `ortho_l10n`
  parents differ. No changed reachability or impact is established.
- 2026-12-09 (fresh review): Fixed the five findings from the resumed review:
  the second-run renderer and cluster-skip policies, the D15 count, the
  provenance stub distinction, the project-dotfile wording, and the missing
  configuration-loader internals documentation.
- 2026-12-09 (CodeScene): Split the generation test into two helpers to clear
  the Large Method threshold.
- 2026-12-09 (skip propagation): `assert_no_svg_generation` reports a cluster
  skip to its caller, and the developers' guide names the remaining hermetic
  fixtures.
- 2026-12-09 (skip regression): The generation control flow is injectable and
  covered by a no-cluster test; the ruleset requires only `build`.
- 2026-12-09 (final run): Hosted CI `48293652030` passed on `4bb7f95` with
  2834 tests, including the skip regression.
- 2026-12-09 (skip classification): The first-run cluster-skip decision is a
  pure, tested classifier; the SVG precedence case requires the renderer. The
  `main` logging wiring remains covered at helper level only.
- 2026-12-09 (classification run): Hosted CI `48322687896` passed with 2838
  tests, including the four classification cases.
- 2026-12-09 (observable skip): The skip branches print the suite marker, the
  classifier and policy are unit-tested, and the binary's error prefix is
  pinned. The CLI suite runs with `SKIP_TEST_CLUSTER=0` in CI; the
  unavailable-cluster path is covered with recorded output.
- 2026-12-09 (head label): The local gate results are labelled as validation
  of the repair head `81a7eaf` in the Progress entry, the final summary, and
  the observed local evidence paragraph, so the 2,825-test local run cannot be
  read as covering later heads.
- 2026-12-09 (observable-skip run): Hosted coverage `48364824394` on `5ade037`
  passed `2841 tests: 2841 passed, 4 skipped` in 653.3 s, including the marker,
  fatal-policy, and Display-prefix tests. The run's `build` job was superseded
  by the next head's run, so this result is coverage evidence only.
- 2026-12-09 (reviewer follow-up): The 17:46 follow-up asked for the skip
  reporter to be exercised through the generation paths, a run against a
  deliberately unavailable cluster, the deferred-error reporting moved out of
  `compose_layers`, the alias and environment-provider helpers separated, and
  the `serde_json` minimum re-established. The skip policy now writes through
  an injected writer that both generation helpers and the tests share, so the
  marker content is asserted on both paths. `compose_layers` returns the
  deferred failures and `load_with_sources` reports them, and the new `alias`
  and `env` submodules own their helpers. The advisory database records
  `patched = [">= 1.0.157"]` for RUSTSEC-2026-0649 and RUSTSEC-2026-0650, which
  establishes 1.0.157 as the minimum patched release.
- 2026-12-10 (deliberate unavailable cluster): The built CLI suite was run
  directly with `SKIP_TEST_CLUSTER=1` and
  `PG_EMBEDDED_WORKER=/nonexistent/pg_worker`, so cluster setup failed for a
  known reason. All 16 tests passed, and the generation test emitted
  `SKIP-TEST-CLUSTER: ... embedded postgres setup failed ...` before returning
  success. With `SKIP_TEST_CLUSTER=0` the same generation test panicked at
  `cluster_skip.rs:38` with
  `Test cluster setup failed: … Set SKIP_TEST_CLUSTER=1 to skip.` and exited
  101, confirming the fatal policy.
- 2026-12-10 (CodeScene dedup): The `a7ea274` CodeScene delta failed its
  advisory gate on Code Duplication between the two live generation wrappers
  (score 9.39). They are now one `assert_live_generation(dir, LiveCase)` helper
  with a two-case enum; `cs review backend/tests/er_snapshots_cli.rs` reports
  10.0 with no findings.
