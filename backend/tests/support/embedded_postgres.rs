//! Shared embedded PostgreSQL helpers for integration tests.
//!
//! These helpers keep embedded PostgreSQL setup consistent across integration
//! test suites:
//!
//! - Template databases are created through `pgtestkit::ClusterHandle`'s locked
//!   `ensure_template_exists` operation, with migrations applied before any
//!   clone is handed out.
//! - Per-test isolation clones that template into a `TemporaryDatabase` guard.
//! - Schema setup runs embedded Diesel migrations so test schemas do not drift.
//! - Table teardown helpers provide a standard way to simulate schema loss.
//! - Blocking database and template helpers called from async tests go through
//!   one shared [`run_blocking_postgres`] wrapper.

use std::path::PathBuf;

use backend::domain::ports::UserPersistenceError;
use color_eyre::eyre::eyre;
use diesel::Connection;
use diesel::pg::PgConnection;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use pgtestkit::test_support::hash_directory;
use pgtestkit::{BootstrapError, BootstrapResult, ClusterHandle, TemporaryDatabase};
use postgres::{Client, NoTls};
use sqlx::PgPool;
use uuid::Uuid;

use super::format_postgres_error;

/// Embedded migrations from the backend/migrations directory.
const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");

const TEMPLATE_NAME_PREFIX: &str = "backend_template";

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("migrations")
}

fn template_database_name() -> BootstrapResult<String> {
    let hash = hash_directory(migrations_dir())?;
    let short_hash = hash.get(..8).unwrap_or(&hash);
    Ok(format!("{TEMPLATE_NAME_PREFIX}_{short_hash}"))
}

fn new_test_database_name() -> String {
    format!("test_{}", Uuid::new_v4())
}

/// Runs a blocking embedded-PostgreSQL database or template helper off the
/// async runtime.
///
/// `pgtestkit` 0.9.0's database and template helpers are blocking. Async tests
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
///     pgtestkit::fixtures::shared_cluster_handle()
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

/// Provisions a temporary database cloned from the migration template.
///
/// The template is created once per migrations directory digest through
/// `ClusterHandle::ensure_template_exists`, which serializes concurrent
/// creators per template name and drops a partially created database when
/// setup fails. Each call then clones that template into a unique
/// `TemporaryDatabase` guard that drops its database when dropped.
///
/// # Errors
///
/// Returns a [`BootstrapError`] when hashing the migrations directory, creating
/// or migrating the template, or cloning the temporary database fails.
pub fn provision_template_database(cluster: &ClusterHandle) -> BootstrapResult<TemporaryDatabase> {
    let template_name = template_database_name()?;
    cluster.ensure_template_exists(template_name.as_str(), |db_name| {
        let url = cluster.connection().database_url(db_name);
        migrate_schema(&url).map_err(|error| {
            BootstrapError::from(eyre!(
                "apply Diesel migrations to template database '{db_name}': {error}"
            ))
        })
    })?;

    let db_name = new_test_database_name();
    cluster.temporary_database_from_template(db_name.as_str(), template_name.as_str())
}

/// Runs all pending Diesel migrations against the test database.
pub fn migrate_schema(url: &str) -> Result<(), UserPersistenceError> {
    let mut conn = PgConnection::establish(url)
        .map_err(|err| UserPersistenceError::connection(format!("{err:?}")))?;
    conn.run_pending_migrations(MIGRATIONS)
        .map_err(|err| UserPersistenceError::query(format!("migration: {err:?}")))?;
    Ok(())
}

/// Drops the `users` table from the given database URL.
///
/// Uses CASCADE to also drop tables that have foreign key dependencies on users
/// (e.g., routes, user_preferences, route_notes, route_progress).
// Only select integration suites exercise user table loss scenarios.
pub fn drop_users_table(url: &str) -> Result<(), UserPersistenceError> {
    let mut client = Client::connect(url, NoTls)
        .map_err(|err| UserPersistenceError::connection(format_postgres_error(&err)))?;
    client
        .batch_execute("DROP TABLE IF EXISTS users CASCADE;")
        .map_err(|err| UserPersistenceError::query(format_postgres_error(&err)))?;
    Ok(())
}

/// Sets up Apalis PostgreSQL storage tables for queue testing.
///
/// Creates the necessary job queue tables that Apalis requires using
/// `apalis_postgres::PostgresStorage::setup()`. This should be called after
/// Diesel migrations have run to ensure the database schema is ready for queue
/// operations.
///
/// # Examples
///
/// ```text
/// let temp_db = provision_template_database(&cluster)?;
/// let url = temp_db.url();
/// let runtime = Runtime::new()?;
/// runtime.block_on(setup_apalis_storage(url))?;
/// ```
pub async fn setup_apalis_storage(url: &str) -> Result<PgPool, UserPersistenceError> {
    use apalis_postgres::PostgresStorage;

    let pool = PgPool::connect(url)
        .await
        .map_err(|err| UserPersistenceError::connection(format!("connect: {err:?}")))?;

    // The setup method is on PostgresStorage<(), (), ()> (specific type parameters)
    PostgresStorage::<(), (), ()>::setup(&pool)
        .await
        .map_err(|err| UserPersistenceError::query(format!("setup apalis storage: {err:?}")))?;

    Ok(pool)
}

#[cfg(test)]
mod tests {
    //! Linkage checks for embedded postgres helpers.

    use super::*;

    #[test]
    fn template_helpers_are_linked() {
        let _ = MIGRATIONS;
        let _ = migrations_dir as fn() -> PathBuf;
        let _ = template_database_name as fn() -> BootstrapResult<String>;
        let _ = new_test_database_name as fn() -> String;
        let _ =
            provision_template_database as fn(&ClusterHandle) -> BootstrapResult<TemporaryDatabase>;
        let _ = migrate_schema as fn(&str) -> Result<(), UserPersistenceError>;
        let _ = drop_users_table as fn(&str) -> Result<(), UserPersistenceError>;
        let _ = run_blocking_postgres::<(), fn() -> BootstrapResult<()>>;
    }

    #[test]
    fn setup_apalis_storage_is_linked() {
        let _ = setup_apalis_storage;
    }
}
