# Postmortem: pgtestkit v0.9.0 adoption

This postmortem records the adoption of `pgtestkit` 0.9.0 as Wildside's
embedded-PostgreSQL test harness, replacing `pg-embed-setup-unpriv` 0.5.1 and
`postgresql_embedded` 0.20.2 (issue #674). It covers the implementation
outcome, documentation and API findings, measured performance, and the upstream
follow-up work. Baseline revision: `7671ae9`; adoption branch:
`issue-674-adopt-pgtestkit-v0-9-0`.

Version note (2026-12-23): the branch now ships `pgtestkit` 0.9.1 (crates.io
checksum `a0e2146f1d2713adade4e4b5a48afdfd24f661a797d946d46b3300432870d009`), a
patch release that removes YAML configuration support and with it
`serde-saphyr` and `smallvec` 2.x, so the 0.9.0 `smallvec` pin is gone. It also
repairs stale binary-cache entries that lack time-zone files and refuses an
unrecoverable stale installation directory. The 0.9.0 measurements and evidence
below remain as a historical record of the original adoption.

## Executive summary

- The adoption removed the local shutdown, lock, password-repair, timezone,
  template-retry, and skip-policy harness (eleven support and test modules) and
  now uses `pgtestkit`'s shared handle, template API, temporary database
  guards, per-cluster data directories, and worker lifecycle.
- The crate rename and API migration were straightforward; the harder work was
  keeping the repository's fail-closed, no-environment-mutation policies while
  provisioning `pgtestkit` and its sibling `pg_worker` in every lane. The setup
  binary's version is checked against `Cargo.lock`; `pg_worker` has no version
  query, so that check is sibling-based and worker-version drift remains
  possible (upstream #522).
- The measured `pgtestkit` suite is four times faster at `max-threads = 4`
  (272.2 s for 265 tests) than serialized (`1090.8 s` for the same 265 tests).
  A local pre-adoption baseline was captured after moving aside the stale
  cross-project `/var/tmp/pg-embed-1000` state identified in issue #420: the
  retired harness then passed the full suite (`2842 passed, 4 skipped` in
  `1251.3 s` nextest) and its serialized `pg-embed` group summed to `1114.7 s`
  for 1309 cases, of which 1126 were duplicated support-module tests. A legacy
  Makefile default that serialized every test process
  (`NEXTEST_TEST_THREADS=1`) was removed so the `pg-embed` group bound can take
  effect locally. The old and new runs differ in membership and concurrency, so
  this is not a matched equivalent-workload benchmark; that requirement remains
  an explicitly recorded unverified limitation.
- The library's public API expresses the repository's requirements well, with
  three notable gaps: async database/template helpers are still blocking
  (upstream #515), `hash_directory` lives in a hidden module (upstream #525),
  and `pg_worker` has no version query (upstream #522). Wildside accepts the
  hidden `hash_directory` import as a single explicit exception and escalates
  worker version/provenance alignment as an unmet criterion rather than
  claiming version-matched workers. Recorded tolerance disposition: the branch
  changes 100 non-ExecPlan files over the current base `8dc5a49` (at the
  100-file budget; 97 after excluding the two generated upstream guides and
  `Cargo.lock`), but 107 non-ExecPlan files over the original baseline
  `7671ae9` because it includes seven additional prerequisite files from PR
  #678 (an eighth, `docs/developers-guide.md`, is edited by both); the backend
  diff is 5,495 lines (1,138 added + 4,357 deleted), above the 4,000-line
  budget, mostly because of the deleted local harness and skip-policy modules
  and including the two small opt-in support modules added during the repair
  round. The original-baseline file count and the backend line count are
  recorded as escalation dispositions rather than attributed solely to this
  branch; prerequisite changes are not claimed as adoption work.
- Hosted coverage-lane timing was measured on the pre-repair candidate and
  pre-rebase head; root/privileged mode, non-Linux platforms and mutation
  runtime were not exercised; interrupted-run recovery was exercised with a
  SIGKILL probe that confirmed watcher cleanup and restart. On the repaired
  2026-12-20 candidate the full local gates passed (`make lint`,
  `make test-rust`, `make check-fmt`, `make markdownlint`, `make nixie` and
  `make typecheck`), with the remaining `make test` components run
  individually; the residual gap list keeps the pre-repair full-target
  `make test` interruption recorded as history.

## What changed

### Dependency and lockfile

`backend/Cargo.toml` now depends on `pgtestkit = "0.9.0"` directly. The normal
dependency remains because the production `er-snapshots` binary calls
`TestCluster::new()` in `backend/src/er_snapshots.rs`; ADR-0008 records that
decision. The direct `postgresql_embedded = "0.20.2"` and development `libc`
dependencies were removed.

`Cargo.lock` resolves a single `ortho_config` 0.12.0 (the old 0.5.0 copy
disappeared with `pg-embed-setup-unpriv`), `postgresql_embedded` and
`postgresql_archive` 0.22.0, and `smallvec` 2.0.0-beta.4 alongside 1.15.1 (the
beta release brings `smallvec-macro` 0.0.0). The resolver initially chose
`smallvec` 2.0.0-rc.2 through `ortho_config`'s YAML feature and `serde-saphyr`
0.0.6; `rc.2` requires Rust 1.100, which the Whitaker Dylint gate's
`nightly-2026-05-28` (rustc 1.98) toolchain rejected. The lockfile was pinned
with `cargo update -p smallvec@2.0.0-rc.2 --precise 2.0.0-beta.4`
(`rust-version` 1.86); upstream issue #523 tracks the resolver/MSRV issue. The
old `pg-embed-setup-unpriv`, `serde_yaml`, `unsafe-libyaml`, `openssl-src`,
`nix`, and `dirs` packages were removed; `fs4`, `arraydeque`, `nohash-hasher`,
`saphyr-parser`, `serde-saphyr`, and `target-tuple` arrived transitively.

### Harness migration and removals

Test suites now call `pgtestkit::fixtures::shared_cluster_handle()` directly.
`backend/tests/support/embedded_postgres.rs` hashes the migrations directory
with `pgtestkit::test_support::hash_directory`, creates the migration template
with `ClusterHandle::ensure_template_exists`, clones it with
`temporary_database_from_template`, and returns a `TemporaryDatabase` guard.
The local template mutex, existence/create/migrate sequence, and five-attempt
retry loop are gone. The opt-in helpers live in
`backend/tests/support/embedded_postgres_blocking.rs` (`run_blocking_postgres`)
and `backend/tests/support/embedded_postgres_schema.rs` (`drop_users_table`),
so binaries that only clone the template do not compile unused helpers;
`declare_test_support!` exposes `format_postgres_error` only through the
`postgres_error` marker to keep `-D warnings` free of unused shared support.
The unused `setup_apalis_storage` helper and its stale documentation were
removed, because queue tests provision Apalis tables through
`ApalisPostgresProvider::new()`.

Deleted from `backend/tests/support/`: `atexit_cleanup.rs`, `cluster_skip.rs`,
`er_snapshots_skip.rs`, `password_state.rs`, `password_state_fixture.rs`,
`password_state_paths_tests.rs`, `password_state_tests.rs`,
`postgres_timezone.rs`, and `stable_cluster_env.rs`, plus their standalone
tests. The `SKIP_TEST_CLUSTER` policy and its plumbing were removed from every
test binary, workflow, Makefile, and living document. A cluster setup failure
now panics the affected test. Only historical ExecPlans/investigations, this
adoption's ExecPlan/postmortem narrative, and the vendored upstream guide
retain the term or prefix; no live policy or test branch reads
`SKIP_TEST_CLUSTER`.

The deleted standalone tests (`atexit_cleanup_tests.rs`,
`postgres_timezone_tests.rs`, and the password/timezone support tests)
exercised the retired lock, password-repair, UTC probe, alias-repair, and
retry-budget helpers; those helpers were mandatory removals, so their tests
were removed with them. Replacement evidence is the real-cluster UTC acceptance
checks (`shared_cluster_accepts_the_utc_timezone` and
`diesel_connection_accepts_the_utc_timezone`), template isolation and guard
cleanup, the missing-worker child tests, and the manual SIGKILL interruption
probe. No deterministic local test recreates the deleted repair error paths
because those local mechanisms no longer exist; library-internal failure paths
are not reimplemented or retested as third-party behaviour. This replacement
and gap disposition is recorded for review.

The single shared async wrapper is `run_blocking_postgres()` in
`backend/tests/support/embedded_postgres_blocking.rs`. It wraps the blocking
`pgtestkit` helpers in `tokio::task::spawn_blocking` and converts a failed task
into a `BootstrapError`; its documentation links it to upstream #515.

### Worker provisioning and lanes

`Makefile` derives `PGTESTKIT_VERSION` from `Cargo.lock`, checks
`pgtestkit --version` against `pgtestkit <locked version>`, requires an
executable sibling `pg_worker`, and invokes fail-closed
`cargo binstall --strategies crate-meta-data,quick-install pgtestkit@<version>`
when the setup binary or sibling is missing or the setup version differs. It
copies that sibling worker to `target/pg_worker` and exports it as
`PG_EMBEDDED_WORKER` for `test-rust`. The check cannot verify the worker's
version or provenance, so an older or foreign `pg_worker` placed beside a
matching setup binary passes (upstream #522). This unmet worker-alignment
criterion is explicitly escalated and recorded in the ExecPlan and issue
dispositions; the recipe verifies only the setup binary's version and the
executable sibling's presence. The old manifest probe and unchecked `PATH`
fallback were removed. The mutation-testing workflow now invokes
`make prepare-pg-worker` in its setup commands and exports the copied
`PG_EMBEDDED_WORKER`, so the same lockfile version check and fail-closed
installation apply there too; the behavioural contract tests run the real
recipe under stub `pgtestkit`, `pg_worker`, `cargo-binstall` and `cargo`
executables, proving setup-version drift, missing/non-executable sibling and
failed-install rejection, the verified copy, and the forced fail-closed
binstall path. CI comments describe the setup-version/sibling check accurately.

### Nextest grouping and local defaults

`.config/nextest.toml` keeps the `pg-embed` group at `max-threads = 4` with no
`threads-required` override and a 300 s slow timeout. The stale
`NEXTEST_TEST_THREADS ?= 1` Makefile default was removed: it serialized the
whole run and prevented the group bound from taking effect locally. The dead
`target/pg-embed-*` cleanup line and stale "serializes the cluster" comments in
the CI workflows were also corrected.

### Architecture and documentation

`tools/architecture-lint` now forbids `pgtestkit` in the domain and inbound
layers, with regression cases in `tools/architecture-lint/src/tests.rs`.
ADR-0008 was added and ADR-0002 carries an amendments addendum; ADR-0002's
accepted body text is preserved verbatim as the review required. The old users'
guide, v0.5.0 migration guide, and mutex proposal were retired. The generated
upstream guides and the provenance record live under `docs/pgtestkit-*.md`;
`AGENTS.md`, the testing guide, developers' guide, backend architecture, and
sample-data design were updated to the new dependency and fail-closed policy.
Historical ExecPlans, this postmortem's narrative and the immutable vendored
upstream guide retain literal `SKIP_TEST_CLUSTER`/`SKIP-TEST-CLUSTER` mentions;
these are preserved records, not live policy, and live code, configuration,
workflow and test paths contain none.

## Before-and-after examples

Before the adoption, a test binary bootstrapped the cluster through the local
wrapper, which combined a file lock, `libc::atexit`, password repair, and retry
logic:

```rust
// Baseline shape in backend/tests/support/atexit_cleanup.rs
let cluster = bootstrap_shared_cluster()?;
let database = provision_template_database(cluster)?;
```

After the adoption, the library owns the lifecycle. Callers obtain the shared
handle from `pgtestkit::fixtures::shared_cluster_handle()`, and
`backend/tests/support/embedded_postgres.rs` provisions a template and clones
it:

```rust
// backend/tests/support/embedded_postgres.rs
let template = template_database_name()?;
cluster.ensure_template_exists(template.as_str(), |db_name| {
    let url = cluster.connection().database_url(db_name);
    migrate_schema(&url).map_err(|error| template_migration_error(db_name, error))
})?;
let database = cluster.temporary_database_from_template(
    new_test_database_name().as_str(),
    template.as_str(),
)?;
```

In the async pagination test, blocking helpers now go through the shared
`spawn_blocking` wrapper:

```rust
let (database_url, database) = run_blocking_postgres(|| {
    let cluster = shared_cluster_handle()?;
    let database = provision_template_database(cluster)?;
    let database_url = database.url().to_owned();
    Ok::<_, pgtestkit::BootstrapError>((database_url, database))
})
.await
.expect("embedded PostgreSQL setup");
```

The worker recipe changed from a version-0.5.2 manifest probe with a `PATH`
fallback to a lockfile-derived setup-and-sibling check:

```make
expected="$(PGTESTKIT_VERSION)"
# check_pair verifies `pgtestkit --version` equals `pgtestkit $expected`
# and that its sibling `pg_worker` is executable (not its version).
cargo binstall --no-confirm --force \
  --strategies crate-meta-data,quick-install "pgtestkit@$expected"
```

## Verification evidence

Local verification on the adoption branch recorded:

- `cargo check --locked --workspace --all-targets --all-features` exited 0 with
  `-D warnings` after the migration.
- A focused nextest run over eleven PostgreSQL-backed binaries and their
  linkage tests passed `72 passed, 0 failed` in 14.150 s, using a fresh
  `PG_EMBED_ROOT` and a fresh extraction cache. The `er_snapshots_cli` binary
  test generated the Mermaid snapshot from a live embedded database. That
  earlier CLI helper cleared the child environment without forwarding those two
  path settings, so only its parent test process was guaranteed to use the
  fresh paths; the repair round forwards them and records a fresh-cache CLI
  rerun below.
- `backend/tests/pg_embed_isolation.rs` initially passed `5 passed, 0 failed`
  after the Diesel UTC test was added. The 2026-12-20 repair round expanded it
  to cover the digest-named template and guard cleanup, helper/template error
  mapping, blocking-helper return/error/panic propagation, the raw `postgres`
  client `UTC` check, a real Diesel `PgConnection` with `SET TIME ZONE 'UTC'`
  and `SHOW TimeZone`, and fixture-backed bootstrap. The new missing-worker
  child tests execute a representative PostgreSQL test and a fixture test with
  no worker override and an empty `PATH`, requiring a non-zero exit whose
  diagnostic names `pg_worker` and `Test cluster setup failed` rather than a
  skip.
- The full `pg-embed` nextest group passed `266 passed, 0 failed` in 290.544 s
  at `max-threads = 4` with a fresh root and warm extraction cache; an earlier
  265-test run passed in 272.153 s. The same 265-test set took 1090.787 s at
  `max-threads = 1`. After the review round added `er_snapshots_cli` to the
  group, the final 31-binary group passed `268 passed, 0 failed` in 278.285 s
  (sampler 280.729 s; peak tree RSS 291.5 MiB, peak PostgreSQL RSS 184.3 MiB,
  16 PostgreSQL processes).
- A missing `PG_EMBEDDED_WORKER` failed a test with a panic naming the worker
  path instead of skipping; the automated child tests above now cover the
  representative and fixture paths. Behavioural recipe tests run the real
  `make prepare-pg-worker` under stub executables and verify setup-version
  drift, missing/non-executable sibling, failed install, verified copy and the
  forced fail-closed `cargo binstall` path. With an isolated `HOME`, a drifted
  `pgtestkit` (`0.8.0`) made `make prepare-pg-worker` exit non-zero without
  copying a worker. A cold `make prepare-pg-worker` in an isolated `CARGO_HOME`
  installed both binaries via `cargo binstall` in 2.245 s; a warm re-check took
  0.056 s.
- `scripts/warm-pg-embedded-cache.sh` (left unchanged for #675) completed in
  1.018 s cold and 0.016 s warm against a temporary cache root, producing a 35
  MiB cache.
- Repeated runs left no orphaned `postgres` processes and no `postmaster.pid`;
  under a fresh test root, `data/` contained only zero-byte slot lock and
  `.claim-guard` files plus small `.pgpass` metadata files, with no live
  postmaster or retained database directory. The 2026-12-20 fresh-cache
  targeted run confirmed the same after its 15 tests.
- An interrupted-run probe paused the test process once the real postmaster was
  running, sent `SIGKILL` to that process (bypassing `atexit` and destructors),
  and observed the orphan watcher stop the postmaster and exit. No leftover
  processes or `postmaster.pid` remained, and restarting the same
  `PG_EMBED_ROOT` succeeded (`restart_after_interrupt=ok`); the scratch root
  was removed afterwards.
- An earlier completed milestone tree (2026-12-18) had `make test` exit 0:
  nextest reported `1732 passed, 4 skipped` in 323.471 s; the `pg-embed` group
  kept its `max-threads = 4` bound, with 266 PostgreSQL-backed tests observed
  and a longest single test of 49.0 s. All four compile-fail binaries passed
  (`198.47 s`, `433.00 s`, `3932.40 s`, `140.82 s`); frontend reported
  `7 files, 92 tests`; workflow contracts `674 passed, 4 skipped` in 60.37 s;
  scripts `142 passed, 13 skipped` in 9.40 s; lint-actions `14 passed` in 5.95
  s. The preceding `make lint` also passed doc, clippy, both Whitaker
  invocations (with `smallvec 2.0.0-beta.4`), architecture, frontend, specs,
  Python, Makefile and action lint.
- After the earlier review-round repair, the deterministic gates were rerun and
  passed: `make check-fmt`, `make markdownlint` (158 files, 0 errors),
  `make nixie`, `make test-workflow-contracts` (`674 passed, 4 skipped`),
  `make lint` (doc, clippy, Whitaker, architecture, frontend, specs, Python,
  Makefile, actions), and `make test` exit 0 (`1732 passed, 4 skipped` in
  282.117 s; compile-fail binaries `2763.26 s`, `38.96 s`, `1893.78 s`,
  `47.66 s`; frontend `7 files, 92 tests`; `bun test` `170 tests`; workflow
  contracts `674 passed, 4 skipped` in 65.15 s; scripts
  `142 passed, 13 skipped` in 9.35 s; lint-actions `14 passed` in 6.18 s).
- On the repaired 2026-12-20 candidate, a focused nextest run over
  `pg_embed_isolation` and `er_snapshots_cli` with fresh
  `PG_BINARY_CACHE_DIR=/tmp/pr-677-fresh-cache-20261220` and
  `PG_EMBED_ROOT=/tmp/pr-677-fresh-root-20261220` passed `15 passed, 0 skipped`
  in 5.523 s. The run exercised the forwarding stub-worker test, both
  missing-worker child tests, the digest template/migrated-schema assertion,
  template isolation and guard cleanup, blocking-helper return/error/panic
  tests, raw and Diesel UTC connections, and the CLI Mermaid snapshot. No
  orphaned `postgres` process or `postmaster.pid` remained.
- On the repaired 2026-12-20 candidate, `make lint` exited 0 in 447 s (rustdoc,
  Clippy, both Whitaker invocations, architecture, frontend, specs, Python
  100.0% docstring coverage and 10.00/10 Pylint, Makefile and actions; the only
  lint diagnostic is the pre-existing `dependabot-automerge` actionlint truthy
  warning), and `make test-rust` exited 0 in 1,567 s. Nextest reported
  `1682 passed, 4 skipped` in `304.891 s`; the count is 60 lower than the
  pre-repair run because removing the linkage-only `embedded_postgres` test
  module eliminated two vacuous tests from each of 30 binaries, while 10 new
  behavioural tests were added. All four compile-fail binaries reported
  `1 passed` (`52.32 s`, `40.69 s`, `896.35 s`, `31.08 s` in make order:
  declare, pagination, `retry_const_api_ui`, sha2). `make typecheck`,
  `make test-frontend` (vitest `92 passed`; Bun `170 passed, 0 failed`; tokens
  `3 passed`), `make test-workflow-contracts` (`679 passed, 4 skipped` in
  `75.67 s`), `make test-scripts` (`142 passed, 13 skipped` in `9.92 s`) and
  `make test-lint-actions` (`14 passed` in `5.18 s`) all exited 0.
  `make check-fmt`, `make markdownlint` and `make nixie` were rerun after the
  final documentation edits and exited 0.

Full repository gate results are recorded in the ExecPlan and pull request; the
hosted CI run was not used to derive the local benchmark numbers above.

## Performance

### Methodology and environment

Benchmarks ran on the adoption host: Rocky Linux 10, 24 logical CPUs, 125 GiB
RAM, `rustc 1.101.0-nightly` (nightly-2026-10-31), `cargo-nextest` 0.9.133,
`cargo-binstall` 1.19.1, PostgreSQL 16.10.0, `pgtestkit` 0.9.0. Compile
admission and other agent workloads were active; the recorded load average was
approximately 15 during the repeated runs. Each benchmark used a warm
`PG_BINARY_CACHE_DIR` unless labelled cold, a fresh `PG_EMBED_ROOT` (or a warm
root where stated), an explicit `PG_VERSION_REQ='=16.10.0'`, and the compiled
`target/pg_worker`. Times are wall-clock durations from a process-tree sampler
with 0.1 s polling, except where nextest's own summary is named; the sampler
adds a small overhead and reports peak RSS over the sampled descendant tree.

The local pre-adoption baseline was captured on this host after the stale
cross-project `/var/tmp/pg-embed-1000` state identified in issue #420 had been
moved aside. The Rust source and harness were at baseline revision `7671ae9`;
the only other working-tree changes were the front-end audit prerequisite later
landed separately as PR #678, which does not touch the Rust suite. With the
repository's then-default `NEXTEST_TEST_THREADS=1` and `pg-embed` group
`max-threads = 1`, the retired harness (`pg-embed-setup-unpriv` 0.5.1 library
with its 0.5.2 setup/worker binary and `postgresql_embedded` 0.20.2) completed
`make test` twice: nextest reported `2842 passed, 4 skipped` in `1294.436 s` and
`1251.318 s`. The new suite runs `1732 passed, 4 skipped` in `282.117 s` with
no global cap and `max-threads = 4`. The suites are not identical: 1110 fewer
cases run after the migration. The old run had 1143 cases absent from the new
run (1080 starting `support::` from the deleted support modules plus 63 other
retired harness cases), while the new run added 33 cases (30 copies of the
support linkage test plus three architecture or UTC cases). The hosted baseline
in the ExecPlan (`49652428142`; PR #659) includes hosted hardware, coverage
instrumentation and compile steps; it is reported separately below and is not
substituted for an equivalent local before/after measurement.

### Bootstrap and database provisioning

| Workload                                              | Runs (s)                  | Peak tree RSS | Peak PostgreSQL RSS |
| ----------------------------------------------------- | ------------------------- | ------------- | ------------------- |
| Cold extraction cache, fresh root, one UTC test       | 2.77, 2.637, 2.138, 1.784 | 69.7–73.6 MiB | 50.4–52.7 MiB       |
| Warm cache, fresh root, one UTC test                  | 1.356, 0.853, 0.865       | 64.3–66.6 MiB | 44.1–49.5 MiB       |
| Warm populated root, one UTC test                     | 0.716 (libtest 0.59)      | 63.9 MiB      | 44.3 MiB            |
| Warm root, one Diesel UTC test                        | 0.856 (libtest 0.71)      | 65.5 MiB      | 46.4 MiB            |
| One process, 7 tests (5 Diesel repository, 2 linkage) | 1.769 (libtest 1.60)      | 68.1 MiB      | 50.5 MiB            |

*Table: single-process bootstrap and per-test provisioning measurements. The
7-test binary run includes one cluster bootstrap, one template migration and
five temporary database clones.*

The cold extraction cache was 35 MiB and the fresh root was 35 MiB for
PostgreSQL 16.10.0. An unpinned direct-binary probe omitted `PG_VERSION_REQ`
and resolved PostgreSQL 19.0.0 instead; its cold run took 15.817 s and produced
a 119 MiB cache and 118 MiB root. That is an environment caveat, not a
comparison point: Cargo injects the repository pin from `.cargo/config.toml`,
but a direct test binary must be given the same environment explicitly.

### Whole PostgreSQL suite and nextest concurrency

The retired-harness baseline also covered the whole PostgreSQL group. Its
30-binary group contained 1309 test cases; summing nextest's per-test durations
gives 1114.697 s: 183 functional cases took 1081.610 s and 1126 duplicated
support-module cases took 33.087 s. Because the old configuration serialized
the entire suite, that sum closely tracks the group's elapsed share of the
1251.318 s whole-run wall time. The new harness's serialized `max-threads = 1`
row below gives 1090.787 s for 265 cases. Because the old and new workloads
differ in test membership, this comparison is inconclusive and cannot establish
whether per-process cluster bootstrap caused a serialized regression. The
four-way run reduces elapsed time for the new workload, with higher measured
peak memory.

| Configuration                 | Tests | nextest wall time | Peak tree RSS | Peak PostgreSQL RSS | Peak PG processes |
| ----------------------------- | ----- | ----------------- | ------------- | ------------------- | ----------------- |
| `max-threads = 1`             | 265   | 1090.787 s        | 168.7 MiB     | 50.8 MiB            | 6                 |
| `max-threads = 4`             | 265   | 272.153 s         | 289.2 MiB     | 179.7 MiB           | 18                |
| `max-threads = 4`, final set  | 266   | 290.544 s         | 303.2 MiB     | 184.4 MiB           | 19                |
| `max-threads = 4`, review set | 268   | 278.285 s         | 291.5 MiB     | 184.3 MiB           | 16                |

*Table: full `pg-embed` group runs with a warm extraction cache and fresh root.
The 265-test rows compare the same test set; the 266-test row includes the
added Diesel UTC test; the 268-test row is the final 31-binary group after the
review round added `er_snapshots_cli` (sampler elapsed 280.729 s).*

Four-way concurrency gave approximately a 4.0× speedup on the 265-test set
(272.153 s versus 1090.787 s), close to linear scaling, with no failed tests
and no observed lock contention. Peak PostgreSQL RSS rose from 50.8 MiB to
179.7 MiB because four independent clusters ran at once; the total root disk
footprint was 35 MiB for the installed 16.10.0 tree, and `data/` retained no
database directory after cleanup (a later fresh-root check observed only small
slot lock and `.pgpass` metadata). A first `max-threads = 4` run took 272.153
s; the next run with the added test took 290.544 s (about 6% variability on the
shared host), and the final 268-test rerun took 278.285 s. No process or
retained slot data directory remained after any configuration.

The serialized `max-threads = 1` result reflects the expected cost of
per-process clusters: each nextest test process bootstraps its own cluster
because the shared handle is process-local. Its total is close to the cleared
issue #420 baseline's serialized group total (1090.787 s for 265 cases versus
1114.697 s for 1309 cases, 1126 of which were duplicated support tests). The
retired shared-directory harness still required whole-suite serialization and
retained cross-project `/var/tmp` state; the measured four-way bound improves
overall throughput while limiting descriptor and memory growth, and the
`pg-embed` group keeps clusters isolated. Upstream #517 tracks sharing one
cluster across nextest processes.

### CI and worker-install context

The baseline recorded in the ExecPlan was coverage run `49652428142`:
`Generate Rust coverage` took 21m39s (21:32:12–21:53:51), `coverage-upload`
took 22m25s, and PR #659 reported about 671 s of nextest wall time with about
600 s in the serial `pg-embed` group. Those are hosted-runner measurements from
the old harness; they include compile, coverage instrumentation, and
worker/cache steps, so they are not directly comparable to the local test-only
table above. On PR #677's pre-rebase head `8dad5db`, hosted run `50450057917`
passed the `coverage` job in 15m01s (`Generate Rust coverage` step 14m02s,
05:41:11–05:55:13) and `pagination-image` in 5m37s. Its `build` job failed
after 1m12s only in the unrelated front-end Audit step, which the prerequisite
audit fix resolved in prerequisite PR #678 (landed as `8dc5a49`), after which
this branch was replayed and the full hosted CI passed on `645091ac`. The
coverage step was shorter than the old harness's 21m39s step, but test
membership and hosted cache state differ, so this is context rather than a
controlled comparison.

`make prepare-pg-worker` took 0.056 s when reusing the installed setup binary
and sibling worker and 2.245 s cold in an isolated `CARGO_HOME` (including
`cargo binstall` download and installation of both `pgtestkit` and
`pg_worker`). The warm-cache shell script took 1.018 s cold and 0.016 s warm,
downloading a 10.5 MiB archive into a 35 MiB cache. The `cargo binstall` output
includes a harmless warning that the optional `pg_worker_hang` development
binary is absent; both production binaries were installed and copied.

The benchmark rows on code `8dad5db` were recorded before the prerequisite
rebase from PR #678 (front-end/security changes), before the documentation
commits through `645091ac`, and before the 2026-12-20 repair round that added
test-only coverage and split opt-in test-support helpers. The measurements
therefore describe the pre-repair harness layout rather than a matched
equivalent-workload comparison against the final repaired tree; no such matched
run exists, and that remains an explicitly unverified limitation. Hosted run
`50517477077` on `645091ac` completed `build` in 57m20s, `coverage` in 8m53s and
`pagination-image` in 6m16s; CodeScene Code Health Review and Gecko Security
Review succeeded. Hosted hardware, cache state and instrumentation differ, so
the hosted timings are context rather than a controlled comparison.

## Documentation assessment

The vendored users' guide and v0.9.0 migration guide were sufficient to
complete the migration once read alongside the source and the upstream issue
tracker. The migration guide clearly documented the `pg-embed-setup-unpriv` to
`pgtestkit` package/CLI rename, the
`pgtestkit::fixtures::shared_cluster_handle` surface, template helpers,
`TemporaryDatabase`, `PG_EMBED_ORPHAN_WATCHER`, `PG_EMBED_DURABLE`, the
per-cluster data directory layout, and the `pg_worker` requirement. The users'
guide examples for `shared_cluster_handle`, `ensure_template_exists` with
`temporary_database_from_template`, `TestCluster::new_with`, and `MapEnv` were
the most useful concrete references.

Gaps and ambiguities found during implementation:

- The guides for releases between 0.5 and 0.9 are not collected into a
  composite upgrade path; adopting from 0.5.1 required reading several
  intermediate guides and source files (upstream #524).
- The recommended content digest helper, `hash_directory`, is reachable only
  under the hidden `test_support` module and is not presented as a stable
  public API (upstream #525). The repository keeps it as one explicit exception
  to the documented-API criterion because the guide's template example uses it
  and duplicating the digester would be worse; it imports no other hidden
  helper.
- The guide says `pg_worker` must match the library but does not provide a
  version query; the Makefile can only verify that `pgtestkit --version`
  matches the lockfile and that a sibling `pg_worker` exists (upstream #522).
  The setup-only CLI also requires a worker, which is easy to miss when
  provisioning a CLI-only lane (upstream #526).
- The shared cluster handle's retry policy, process-local cache, and
  per-cluster directory naming had to be read from the source
  (`shared_singleton.rs`, `bootstrap`, `cluster`) to reason about nextest
  concurrency and failure cleanup. The documentation could state explicitly that
  `shared_cluster_handle()` is a per-process singleton and that blocking
  helpers are not safe to call directly on an async runtime (upstream #515,
  #517).
- `PG_VERSION_REQ` and the other Cargo-injected defaults are not loaded when a
  compiled test binary runs outside Cargo; direct binary runs need the
  environment passed explicitly. This repository-specific behaviour is now
  documented in the developers' guide, and the unpinned probe demonstrated it
  with PostgreSQL 19.0.0.
- The upstream `rstest` fixtures (`test_cluster`, `shared_test_cluster`) panic
  with a `SKIP-TEST-CLUSTER` prefix when bootstrap fails. Wildside
  intentionally calls `shared_cluster_handle()` directly and uses its own
  fail-closed panic messages, so the upstream prefix is not part of Wildside's
  skip policy.
- The imported users' guide overstates the nextest failure scope: it says
  each test binary runs in its own process, but nextest isolates each test in
  its own process, so a failed shared-cluster bootstrap is remembered only by
  that test's process. The imported migration guide also uses second-person
  "your recorder" in one checklist item. Both are preserved verbatim because
  the import is pinned to immutable tag `v0.9.0`; the corrections are recorded
  in the
  [provenance errata](../pgtestkit-v0-9-0-provenance.md#errata-for-upstream-documentation).

Documentation changes that would reduce friction for the next adopter are a
single upgrade index across 0.5–0.9, an explicit process-concurrency section,
public documentation for `hash_directory`, and a worker version/provenance
command.

## API flexibility

`pgtestkit` expressed the repository's requirements without a compatibility
layer. `ClusterHandle::ensure_template_exists` supplied the per-template lock
and drop-on-failure semantics that previously required a local `Mutex` and
retry loop; `temporary_database_from_template` and `TemporaryDatabase` replaced
the local clone/drop guard; `shared_cluster_handle` supplied bounded retries,
process-exit shutdown registration, per-cluster directories, password reuse,
and orphan watching. The injected-environment constructors and
`TestBootstrapConfig` are available and compose naturally with the repository's
ADR-0002 seam taxonomy, but the migration deliberately kept runner-composed
`PG_*` settings and left explicit settings to issue #434.

The only interim shim is `run_blocking_postgres` (linked to upstream #515).
Other limitations are explicit rather than hidden: the Makefile cannot inspect
`pg_worker`'s version or provenance and worker-version alignment is escalated
as an unmet criterion (upstream #522); `hash_directory` is imported from a
hidden module under the single documented exception above (upstream #525); the
cache-warming script is retained untouched because the upstream helper does not
yet exist (#675, blocked by #519); and per-process cluster independence leaves
cross-process sharing to upstream #517. No site was blocked from migrating or
left on the old harness, and the `er-snapshots` binary continues to own a normal
`TestCluster` dependency under ADR-0008.

## API ergonomics

The names and types are clear: `shared_cluster_handle`, `ClusterHandle`,
`TestClusterConnection`, `TemporaryDatabase`, `ensure_template_exists`, and
`TemporaryDatabase::drop_database` describe their roles directly.
`ClusterHandle` is `Send + Sync`, `TestCluster::new_split` separates the handle
from the non-`Send` guard, and the drop guard makes cleanup hard to forget. The
explicit `TestBootstrapConfig` and `MapEnv` surface is a good fit for the
repository's environment-seam policy.

Friction observed:

- Every database and template helper is blocking, so async integration tests
  need a `spawn_blocking` wrapper and error conversion; `run_blocking_postgres`
  is the one repository shim until upstream #515 lands.
- `ensure_template_exists` takes a closure returning `BootstrapError`; mapping
  the repository's typed `UserPersistenceError` requires an `eyre!` conversion
  in the closure. The error chain remains readable through `BootstrapError`,
  but callers lose typed inspection unless they preserve the source themselves.
- Provisioning and cloning return bootstrap errors rather than a small
  alias/error type tailored to database setup, so BDD fixtures commonly map
  errors to `String` for `rstest-bdd` step results.
- The shared handle's `'static` reference and singleton semantics are easy to
  use inside one process but require a nextest concurrency policy to avoid
  surprising resource use; the per-process cache is not obvious from the
  function signature alone.
- The setup binary's `--version` is useful, but the lack of a worker version
  flag leaves the Makefile's check dependent on sibling packaging (upstream
  #522). A provisioned worker that is older than the library is not caught by a
  pure sibling-existence check.

## Engineering outcomes

The completed diff over base `8dc5a49` touches 100 non-ExecPlan files, or 97
after excluding the two generated upstream guides and `Cargo.lock` as the
plan's budget note specifies (including the new behavioural provisioning test
and two opt-in support modules added in the repair round); the backend diff is
5,495 lines (1,138 added, 4,357 deleted), dominated by the deleted local
harness, skip policy and duplicated support tests. The authored documentation
files net -1,268 lines across 11 files after retiring two old guides, the mutex
proposal and stale harness instructions, while the two generated upstream
guides add 2,517 lines and the provenance record 159 lines. The lockfile
changed +443/-270 lines. The ExecPlan and this postmortem are excluded from
those totals.

Mechanisms eliminated:

- local `libc::atexit` postmaster shutdown, cross-process file lock and
  `postmaster.pid` parsing;
- stable-password resolution, `.pgpass` repair and data-directory repair;
- UTC readiness probe and timezone alias repair;
- manual template creation/drop, local template mutex and five-attempt retry
  loop;
- `SKIP_TEST_CLUSTER` skip branches across test binaries and workflow/docs
  plumbing;
- direct `postgresql_embedded`/`libc` manifest dependencies and the old
  `pg-embed-setup-unpriv` package/CLI name;
- the Makefile's manifest-probe worker resolver, unchecked `PATH` fallback,
  whole-run `NEXTEST_TEST_THREADS=1` default, and the dead CI
  `target/pg-embed-*` cleanup line.

Mechanisms introduced:

- the lockfile-derived `PGTESTKIT_VERSION` check and fail-closed
  `cargo binstall` provisioning of `pgtestkit` and its sibling `pg_worker`,
  including mutation-lane setup;
- one shared async `spawn_blocking` wrapper for blocking database/template
  helpers;
- template naming through `hash_directory` plus `ensure_template_exists` and
  `temporary_database_from_template`;
- architecture-lint regression cases for `pgtestkit`, ADR-0008, vendored
  `pgtestkit` guides with provenance, and the Diesel UTC test.

Significant difficulties were environmental and policy-related rather than API
related: shared compile-admission queues made full builds slow; the compile
check needed corrections in several migrated fixtures; `er_snapshots_cli`
child-process environment forwarding needed `PG_VERSION_REQ`; Makefile
`HOME/.cargo/bin` precedence initially masked the intended PATH-drift test
until the test isolated `HOME`; and the first Diesel UTC test needed a Diesel
column-name override for `SHOW TimeZone`. Effort was two calendar days and
several checkpoint commits; wall time was dominated by compile admission,
full-gate reruns and the long serial benchmark, not by the library migration
itself.

## Related work and retained debt

- #674: implemented by PR #677; the ExecPlan and this postmortem are linked
  from the pull request, and a postmortem link/comment and the related-issue
  dispositions are recorded on the issue. #420, #482, #598, #502 and PR #417
  are resolved or superseded by the adoption and sequenced for closure on
  landing; #434 and #675 remain open with their next steps stated below.
- #434: `pgtestkit` 0.9.0 exposes `TestCluster::new_with` and
  `TestBootstrapConfig`; explicit-settings migration remains available but was
  deliberately left out of this adoption.
- #482: the Makefile and workflow contract tests now derive the pinned
  `pgtestkit` version from `Cargo.lock` and require its executable sibling
  `pg_worker`; setup-binary drift such as the old 0.5.1/0.5.2 mismatch is
  caught, while worker-version drift remains possible because `pg_worker` has
  no version query (upstream #522).
- #598: per-cluster data directories (and library-managed cleanup) replace the
  local repair of the per-uid shared default; `PG_EMBED_ROOT` remains
  configurable for users sharing a host.
- #502: the dead `target/pg-embed-*` cleanup line was removed; the cache
  archive never carries `target/` and the new data root is outside `target/`.
- #420: the root cause was stale cross-project `/var/tmp/pg-embed-1000` state,
  not a Rocky Linux 10 incompatibility. Once that state was moved aside, the
  retired harness completed the full local suite (`2842 passed, 4 skipped` in
  `1251.318 s` nextest) and the `pg-embed` group unprivileged. The adoption
  isolates cluster data by default on Linux while retaining the shared
  `/var/tmp/pg-embed-{uid}` root and installation tree. An explicit
  `PG_DATA_DIR` fixes the data directory at that path. Clusters using the same
  path share data, and those using the same installation with explicit data
  directories share `<install>/.pgpass`. Privileged and hosted mutation runs
  remain unverified.
- #417 (Dependabot): superseded; the direct `postgresql_embedded` 0.20.2
  requirement is gone and `pgtestkit` carries 0.22.0 transitively.
- #675: blocked by upstream #519; `scripts/warm-pg-embedded-cache.sh` is
  intentionally unchanged and remains interim debt. The legacy
  `POSTGRESQL_VERSION`/`POSTGRESQL_RELEASES_URL` plumbing that the warm script
  and environment-policy contracts still consume remains alongside `pgtestkit`'s
  `PG_VERSION_REQ` default; revisit it when #675 replaces the warm-up helper.
- #479: closed historical worker-asset issue; this adoption renames the
  provisioned setup binary and sibling worker.
- Upstream #515–#526: links below record the specific gaps; no new duplicate
  issue was opened.

## Upstream recommendations

1. **Async database and template helpers (#515).** Problem: every
   `ClusterHandle` database/template helper blocks, forcing async tests to wrap
   calls in `spawn_blocking` and manually convert `JoinError` into a bootstrap
   error. Evidence: Wildside's pagination async test needs
   `run_blocking_postgres` for `shared_cluster_handle`, template provisioning
   and drop. Boundary: the blocking helpers remain valid for synchronous
   callers; an async facade or documented wrapper is needed only for async
   executors. Minimal reproduction: call `ensure_template_exists` or
   `temporary_database_from_template` from an async test executor and observe
   executor blocking. Impact/priority: high for async integration suites.
   Proposed direction: provide async variants (returning the same error type)
   or a documented blocking-helper pattern, without forcing async callers to
   reimplement error conversion. Existing issue:
   <https://github.com/leynos/pg-embed-setup-unpriv/issues/515>.

2. **Share one cluster across nextest processes (#517).** Problem: the shared
   handle is a process singleton and per-cluster directories prevent
   cross-process reuse, so serialized nextest test processes each bootstrap a
   cluster. Evidence: 265 tests took 1090.8 s at `max-threads = 1` versus 272.2
   s at `max-threads = 4` on the adoption host. Boundary: the safe per-process
   default must stay; sharing must be opt-in and preserve the existing orphan
   watcher and lock ownership. Minimal reproduction: run the `pg-embed` group
   serialized and observe one bootstrap per test process. Impact/priority: high
   for teams with constrained runners; medium for suites that can run four
   processes concurrently. Proposed direction: an opt-in cross-process cluster
   ownership protocol rather than changing the default. Existing issue:
   <https://github.com/leynos/pg-embed-setup-unpriv/issues/517>.

3. **Worker version query (#522).** Problem: `pg_worker` has no `--version`
   flag, so a downstream Makefile can verify `pgtestkit --version` and sibling
   presence but cannot detect a stale or unrelated worker. Evidence: Wildside's
   pair check must rely on co-installation from the same release archive.
   Boundary: a version or provenance query on `pg_worker`; sibling checking can
   remain the documented fallback. Minimal reproduction: place an older
   `pg_worker` beside a matching `pgtestkit`; the current sibling check accepts
   it. Impact/priority: medium for fail-closed supply-chain checks. Proposed
   direction: add `pg_worker --version` (or a manifest checksum query) and
   document sibling checking as the fallback. Existing issue:
   <https://github.com/leynos/pg-embed-setup-unpriv/issues/522>.

4. **Expose `hash_directory` as documented API (#525).** Problem: the guide's
   template-isolation pattern uses `pgtestkit::test_support::hash_directory`,
   but `test_support` is a hidden module, so downstream code depends on an
   undocumented path. Evidence: Wildside imports the hidden module for its
   migrations digest instead of duplicating the digester. Boundary: the helper
   computes a directory digest for template naming; it need not expose internal
   test-support modules. Minimal reproduction: compile a downstream test using
   `pgtestkit::test_support::hash_directory` and note the hidden path. Impact:
   low-to-medium adoption friction. Proposed direction: re-export the helper
   from a documented module or add a public file/directory digest helper.
   Existing issue: <https://github.com/leynos/pg-embed-setup-unpriv/issues/525>.

5. **Composite upgrade path (#524).** Problem: moving from 0.5.1 to 0.9.0
   crosses four migration guides and several renamed or removed APIs; adopters
   must reconstruct the path from old snapshots. Evidence: Wildside read the
   0.6, 0.7, 0.8 and 0.9 guides plus source during this migration. Boundary:
   documentation and compatibility guidance, not API redesign. Minimal
   reproduction: follow only the 0.9.0 guide from a 0.5.1 manifest and observe
   missing intermediate renames. Impact/priority: medium for downstream
   maintainers. Proposed direction: a maintained compatibility matrix or
   sequential upgrade checklist linking each release's guide, avoiding
   version-specific special cases in the library. Existing issue:
   <https://github.com/leynos/pg-embed-setup-unpriv/issues/524>.

6. **Resolver-selected `smallvec` prerelease with high MSRV (#523).** Problem:
   `serde-saphyr` 0.0.6 requires `smallvec "2.0.0-alpha.11"`, and Cargo resolved
   `2.0.0-rc.2`, which declares `rust-version = "1.100"`. Evidence: Wildside's
   main toolchain (nightly 1.101) compiled it, but its Whitaker Dylint gate
   runs on `nightly-2026-05-28` (rustc 1.98), where Cargo rejected the package
   (`smallvec@2.0.0-rc.2 requires rustc 1.100`); pinning `smallvec` 2.0.0-beta.4
   (`rust-version = "1.86"`) in `Cargo.lock` resolved the gate. Boundary:
   `serde-saphyr` uses only `SmallVec`; a requirement that does not admit
   incompatible high-MSRV prereleases or explicit guidance on pinning would
   avoid surprising consumer resolvers. Minimal reproduction: resolve
   `serde-saphyr` 0.0.6 with a pre-1.100 toolchain and let Cargo select
   `smallvec` 2.0.0-rc.2. Impact/priority: medium for consumers enforcing an
   MSRV or running multiple toolchains. Proposed direction: constrain the
   dependency requirement to a stable release or document the resolver/MSRV
   constraint; do not require consumers to override without guidance. Existing
   issue: <https://github.com/leynos/pg-embed-setup-unpriv/issues/523>.

7. **Retry and diagnostics follow-ups (#516, #518, #519).** Problem and
   evidence: the shared handle's bounded retry removed Wildside's bootstrap
   retry loop, but direct and async constructors still need wider retry
   coverage (#516); explicit `PG_DATA_DIR` incompatibility diagnostics remain
   an upstream gap (#518); and a reusable cache-warming helper is not yet
   available, leaving the repository script duplication tracked by Wildside
   #675 (#519). Boundary: library retry/diagnostic/cache helpers, without
   depending on Wildside's CI layout. Minimal reproduction: exercise direct
   construction with a transient failure, point `PG_DATA_DIR` at an
   incompatible cluster, and compare the cache-warming script with the
   library's archive download path. Impact/priority: medium for reliability and
   maintenance. Proposed direction: extend retry coverage, report incompatible
   data directories with specific causes, and expose an optional cache-warming
   helper that does not embed project-specific paths. Existing issues:
   <https://github.com/leynos/pg-embed-setup-unpriv/issues/516>,
   <https://github.com/leynos/pg-embed-setup-unpriv/issues/518>,
   <https://github.com/leynos/pg-embed-setup-unpriv/issues/519>.

8. **Worker provisioning documentation (#520, #521, #526).** Problem and
   evidence: the migration guide could state more prominently that non-inherited
   `PATH` environments must supply `PG_EMBEDDED_WORKER`, that
   `ensure_worker_env` was removed, and that setup-only CLI use still requires
   `pg_worker`; Wildside's Makefile and mutation workflow now provision the
   pair explicitly, but the documentation gap caused repeated source
   inspection. Boundary: documentation for ambient versus explicit worker
   resolution. Minimal reproduction: run a compiled test binary outside Cargo's
   environment without `PG_EMBEDDED_WORKER` and with a setup-only CLI
   invocation. Impact: medium for first-time adopters. Proposed direction: add
   a worker provisioning section with the precedence rules and setup-only CLI
   requirement. Existing issues:
   <https://github.com/leynos/pg-embed-setup-unpriv/issues/520>,
   <https://github.com/leynos/pg-embed-setup-unpriv/issues/521>,
   <https://github.com/leynos/pg-embed-setup-unpriv/issues/526>.

## Remaining limitations

- Hosted coverage lane duration was measured on the pre-rebase and pre-repair
  candidates; mutation-testing runtime with `pgtestkit` 0.9.0 was not measured.
  Local measurements exclude coverage instrumentation and hosted-runner
  hardware. The full pre-repair `make test` target was stopped by the two-hour
  background command limit after nextest completed; on the repaired candidate
  `make test-rust` completed and the remaining `make test` components were run
  individually with identical Makefile flags and passed.
- A matched equivalent-workload local before/after benchmark was not completed.
  Existing comparisons disclose that test membership and concurrency differ
  (1080 duplicated support-module cases and 63 other old cases removed, 33
  added), so the performance requirement for an isolated equivalent comparison
  remains unverified.
- Worker version/provenance alignment is an unmet criterion escalated under
  upstream #522: `pg_worker` has no version query, so the recipe verifies only
  the `pgtestkit` setup binary's version and an executable sibling's presence.
- `pgtestkit::test_support::hash_directory` is imported from a hidden module
  under the one documented exception (upstream #525); no other hidden API is
  used.
- Historical ExecPlans, this postmortem and the immutable upstream guide retain
  literal `SKIP_TEST_CLUSTER`/`SKIP-TEST-CLUSTER` references as history; live
  code, configuration, workflows and test branches contain none.
- The SIGKILL probe exercised one Linux single-process interruption and clean
  restart; other signals, concurrent interruptions, and watcher timing under
  extreme load were not stress-tested.
- Privileged/root execution and non-Linux platforms were not exercised; all
  local results are unprivileged Linux. Root mode remains documented by the
  upstream guide.
- Explicit settings (`TestCluster::new_with`/`TestBootstrapConfig`) were not
  adopted for the whole test support tree; that migration remains issue #434.
- `scripts/warm-pg-embedded-cache.sh` retains repository-owned cache logic
  until upstream #519 enables #675, and `pg_worker` version validation remains
  sibling-based until #522.
- The production `er-snapshots` binary continues to compile `pgtestkit` as a
  normal dependency by design (ADR-0008); changing that would require a
  separate production/binary boundary decision.
