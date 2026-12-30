# Wildside testing guide

This guide summarizes how to run the test suites locally and which toggles to
adjust when running without elevated privileges.

For behavioural test strategy, fixture conventions, and contributor workflow
rules, read the [developers guide](developers-guide.md) first. This file
focuses on command execution and local environment setup.

## Core commands

- `make fmt` – formats Rust and JS/TS sources.
- `make lint` – runs Clippy and Biome lint checks.
- `make check-fmt` – verifies formatting without writing changes.
- `make test` – executes Rust nextest suites, workspace JS/TS tests, and
  Python script tests. Honour the notes below before running.

## Behavioural test stack

Rust behavioural suites use `rstest-bdd` v0.5.0 with strict compile-time
validation through `rstest-bdd-macros`. This keeps Gherkin scenarios aligned
with local step definitions at build time.

## Embedded Postgres helper tools

`make test` runs `make prepare-pg-worker`, which provisions the `pgtestkit`
setup binary and its sibling `pg_worker` helper. `pgtestkit` requires a
`pg_worker` helper for every cluster lifecycle operation. The Makefile derives
the expected `pgtestkit` version from `Cargo.lock` and checks
`pgtestkit --version` against it, so the setup binary cannot drift from the
library the tests link against.

- If `pgtestkit` is already on `PATH` and `pgtestkit --version` reports
  `pgtestkit <locked version>`, and an executable `pg_worker` sits beside it,
  the Makefile copies that sibling worker to `PG_WORKER_PATH`.
- Otherwise, when `cargo-binstall` is available, the Makefile runs a
  fail-closed `cargo binstall` of `pgtestkit@<locked version>`. The release
  archive installs both binaries and nothing is compiled from source.
- If no matching `pgtestkit` and executable sibling `pg_worker` can be found or
  installed, the target fails. It does not fall back to an unchecked
  `pg_worker` on `PATH`.
- `pg_worker` has no `--version` flag in 0.9.1 (upstream issue #522), so the
  check verifies only the executable-sibling relationship, not the worker's
  version. An older or foreign `pg_worker` placed beside a matching `pgtestkit`
  passes the check, so worker-version drift remains possible; reinstall from
  the release archive when in doubt.
- By default, `PG_WORKER_PATH` is `target/pg_worker`. Override it when you need
  a different writable destination, for example:

  ```bash
  PG_WORKER_PATH=/tmp/pg_worker make test
  ```

- The Makefile exports `PG_WORKER_PATH` as `PG_EMBEDDED_WORKER` to the test
  runner, keeping the test runner and the helper aligned while still allowing
  local overrides. `make -s print-pgtestkit-version` prints the locked version.

## Embedded Postgres test strategy

Backend integration tests use `pgtestkit` 0.9.1.
`backend::test_support::postgres::shared_cluster_handle()` provisions one shared cluster
handle per test process, and `backend/tests/support/embedded_postgres.rs`
creates a migration-backed template through
`ClusterHandle::ensure_template_exists` and clones it per test into a
`TemporaryDatabase`. This keeps per-test setup fast while preserving
database-level isolation. The template name includes the first eight characters
of `hash_directory`'s digest of `backend/migrations`, so changing a migration
creates a new template name.

When the test bootstrap derives its data directory from `PG_EMBED_ROOT`, each
bootstrap gets its own per-cluster directory and concurrent test processes do
not share a mutable cluster directory. On Linux, an unset root uses the per-user
`/var/tmp/pg-embed-<uid>` root. On macOS and Windows, an unset root uses the
upstream default data directory, so concurrent runs need a dedicated
`PG_EMBED_ROOT`. An explicit `PG_DATA_DIR` selects one fixed directory on every
platform and removes this per-cluster isolation. For concurrent runs, set
`PG_EMBED_ROOT` to a unique writable root and leave `PG_DATA_DIR` unset.
Nextest bounds the `pg-embed` group to four concurrent test processes in
`.config/nextest.toml`; `make test-rust` leaves global `NEXTEST_TEST_THREADS`
unset so that bound applies, and callers can still set `NEXTEST_TEST_THREADS`
to cap the whole run. Test clusters use `initdb --no-sync` by default; set
`PG_EMBED_DURABLE=1` only when a durable test cluster is required. Cluster
setup failures fail the test directly; no skip opt-out exists.

The test harness consults `PG_TEST_BACKEND` according to `pgtestkit`'s backend
selection; `postgresql_embedded` is the supported value. The runner supplies
`PG_PASSWORD`, `PG_EMBEDDED_WORKER` and the PostgreSQL version/release-mirror
settings through the Makefile, CI step environment, and `.cargo/config.toml`
rather than the test process mutating its own environment.

If full cluster-level isolation is required (for example, to change server-wide
settings), use the per-test `pgtestkit::TestCluster` helper
(`TestCluster::new()` or `TestCluster::new_split()`) instead of the shared
cluster path.

A migration change selects a new template name automatically. Old template
databases stay in the test clusters that created them. With a derived data
directory, `pgtestkit` allocates a slot under the shared root's `data`
directory: `<root>/data/<pid>-<nanos>-<counter>/` with sibling `<name>.pgpass`
and `<name>.lock` files. The next bootstrap sweeps dead slots whose owning
process has exited: it stops any `postgres` server a dead owner orphaned and
then removes the slot's data directory, password file and lock file. If the
server cannot be stopped or confirmed stopped, the sweep retains the slot and
logs a warning. `TemporaryDatabase` guards drop their databases when tests
finish, and the shared cluster shutdown hook stops the server on process exit.

An explicit `PG_DATA_DIR` bypasses slot allocation, the orphan watcher and
automatic sweeping. If the owner dies, verify that the server belongs to that
test directory and stop it manually before reusing the path.

To clear dead test slots manually, stop the test processes that own them, then
either let a test bootstrap run (it performs the sweep above) or stop any
remaining server belonging to the slot before removing its entries under
`<root>/data`: the `<pid>-<nanos>-<counter>/` directory and its sibling
`.pgpass` and `.lock` files. Do not remove a slot's lock file while its server
is still running, because the next bootstrap needs the slot record to find and
stop an orphaned server. The shared root defaults to `/var/tmp/pg-embed-<uid>`
on Linux or the configured `PG_EMBED_ROOT`. Do not remove the whole root or
`<root>/data` itself: a setup-only cluster created by the `pgtestkit` CLI or
`pgtestkit::run` lives directly in `<root>/data` with its password in the
install tree, and removing the root would destroy it. Leaving dead slots in
place is also safe; the next test bootstrap attempts to sweep them and retains
any slot whose orphaned server it cannot stop.

## Troubleshooting

- Permission denied during `prepare-pg-worker`: re-run with `PG_WORKER_PATH` as
  shown above, or ensure the destination directory is writable.
- `pgtestkit ... not found` from `prepare-pg-worker`: install `cargo-binstall`
  so the locked release archive can be fetched, or place `pgtestkit` and its
  sibling `pg_worker` from the same release on `PATH`.
- Doctor-style errors from doctests: ensure `TraceId` imports use the public
  re-export (`use backend::TraceId;`).
