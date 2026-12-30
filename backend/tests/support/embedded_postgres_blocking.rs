//! Async wrapper for blocking embedded PostgreSQL helpers.
//!
//! `pgtestkit` 0.9.1's database and template helpers are blocking. Async tests
//! must not call them directly on an executor thread; this module keeps the
//! one shared `spawn_blocking` wrapper available to the binaries that need it
//! without compiling it into suites that never make async calls.

use color_eyre::eyre::eyre;
use pgtestkit::{BootstrapError, BootstrapResult};

/// Runs a blocking embedded-PostgreSQL database or template helper off the
/// async runtime.
///
/// `pgtestkit` 0.9.1's database and template helpers are blocking. Async tests
/// must not call them directly on an executor thread; upstream issue #515
/// tracks async equivalents, and this is the single shared wrapper until they
/// land.
///
/// # Errors
///
/// Returns the operation's [`BootstrapError`], or a bootstrap error wrapping a
/// failed or cancelled blocking task. A panic inside the operation surfaces as
/// a `JoinError` wrapped in that error rather than unwinding the executor
/// thread.
///
/// # Examples
///
/// ```text
/// let cluster = run_blocking_postgres(|| {
///     backend::test_support::postgres::shared_cluster_handle()
/// })
/// .await?;
/// let database = run_blocking_postgres(move || {
///     provision_template_database(cluster)
/// })
/// .await?;
/// ```
pub async fn run_blocking_postgres<T, F>(operation: F) -> BootstrapResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> BootstrapResult<T> + Send + 'static,
{
    match tokio::task::spawn_blocking(operation).await {
        Ok(result) => result,
        Err(error) => Err(BootstrapError::from(eyre!(
            "blocking embedded PostgreSQL helper failed: {error}"
        ))),
    }
}
