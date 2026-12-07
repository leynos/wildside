//! Shared embedded PostgreSQL cluster bootstrap for the test binaries.
//!
//! `pg-embed-setup-unpriv` gives every process its own data directory under
//! the shared root and arms its own process-exit hook for the cluster that
//! `shared_cluster_handle()` leaks, so test binaries bootstrap concurrently
//! under `nextest` with no cross-process lock and no `atexit` handler of their
//! own. This module adds the bounded retry and the `UTC` readiness check.
//!
//! The module keeps its historical name because every test binary imports it
//! by path.

use std::time::Duration;

use pg_embedded_setup_unpriv::{BootstrapError, BootstrapResult, ClusterHandle};

#[path = "postgres_timezone.rs"]
mod postgres_timezone;

const SHARED_CLUSTER_RETRIES: usize = 5;
const SHARED_CLUSTER_RETRY_DELAY: Duration = Duration::from_millis(500);

/// Bootstrap the shared embedded PostgreSQL cluster for the current binary.
///
/// This is deliberately not named after handle acquisition because it has
/// observable effects beyond obtaining the handle:
///
/// - it acquires the process-wide cluster handle, whose shutdown hook stops
///   the postmaster when the test binary exits;
/// - it connects to the server and sets `UTC` to verify timezone support;
/// - when `UTC` is missing from the bundled data, it runs the installation's
///   `bin/pg_config` and creates a hard link from `UCT` to `UTC` inside the
///   installation's bundled timezone directory.
///
/// # Environment preconditions
///
/// `PG_PASSWORD` and `POSTGRESQL_RELEASES_URL` are supplied to the test process
/// by the runner; nothing here mutates the process environment.
///
/// # Failure caching
///
/// `pg_embedded_setup_unpriv::test_support::shared_cluster_handle()` stores
/// its result in a library-internal `OnceLock`. Once a failure is recorded,
/// every subsequent call within the same process returns the same cached error
/// immediately — the retry loop below does **not** re-attempt the download.
/// The retries exist solely to handle the race window where a parallel test
/// thread's first-use bootstrap is still in progress. They provide no
/// protection against a failed bootstrap; for that, ensure the binary cache
/// is warm before the test process starts (see CI workflow and
/// `scripts/warm-pg-embedded-cache.sh`).
///
/// # Examples
///
/// ```rust,ignore
/// let cluster = bootstrap_shared_cluster()
///     .expect("embedded postgres cluster should be available");
/// let temp_db = cluster
///     .create_temporary_database()
///     .expect("temporary database should be created");
/// println!("connection URL: {}", temp_db.url());
/// ```
// Unit tests for this function are impractical: exercising the happy path
// requires a live embedded PostgreSQL cluster. Coverage is provided
// end-to-end by every BDD integration-test binary that bootstraps the cluster.
pub fn bootstrap_shared_cluster() -> BootstrapResult<&'static ClusterHandle> {
    let mut attempt = 1;
    loop {
        match pg_embedded_setup_unpriv::test_support::shared_cluster_handle() {
            Ok(handle) => {
                ensure_utc_timezone_alias(handle)?;
                return Ok(handle);
            }
            Err(error) => {
                if attempt >= SHARED_CLUSTER_RETRIES {
                    return Err(error);
                }
                std::thread::sleep(SHARED_CLUSTER_RETRY_DELAY);
                attempt += 1;
            }
        }
    }
}

/// Check PostgreSQL UTC readiness, repairing verified bundled data if needed.
///
/// A successful check is memoized for the process: UTC support cannot regress
/// once the server has accepted `SET TIME ZONE 'UTC'`, and every call site
/// otherwise pays for a fresh connection and probe. Failures stay uncached so
/// a later call can retry once the cluster is healthy.
fn ensure_utc_timezone_alias(handle: &ClusterHandle) -> BootstrapResult<()> {
    static UTC_READY: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if UTC_READY.get().is_some() {
        return Ok(());
    }

    let url = handle.connection().database_url("postgres");
    postgres_timezone::ensure_utc_ready(&url, &handle.settings().installation_dir)
        .map_err(BootstrapError::from)?;
    let _ = UTC_READY.set(());
    Ok(())
}
