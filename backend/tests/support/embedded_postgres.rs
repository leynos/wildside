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
//!
//! Suites that also simulate schema loss or call blocking helpers from async
//! tests opt into `embedded_postgres_schema` and `embedded_postgres_blocking`
//! respectively.

use std::path::PathBuf;

use backend::domain::ports::UserPersistenceError;
use color_eyre::eyre::eyre;
use diesel::Connection;
use diesel::pg::PgConnection;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use pgtestkit::test_support::hash_directory;
use pgtestkit::{BootstrapError, BootstrapResult, ClusterHandle, TemporaryDatabase};
use uuid::Uuid;

/// Embedded migrations from the backend/migrations directory.
const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");

const TEMPLATE_NAME_PREFIX: &str = "backend_template";

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("migrations")
}

/// Returns the migration-template database name for the current migrations
/// directory digest.
///
/// The name is derived from the migrations content so a template is only reused
/// while the schema input is unchanged. The digest helper is re-exported by
/// `pgtestkit` from its hidden test-support module (upstream issue #525); it is
/// the helper used by the upstream template example.
///
/// # Errors
///
/// Returns a [`BootstrapError`] when the migrations directory cannot be hashed.
///
/// # Examples
///
/// ```text
/// let name = template_database_name()?;
/// assert!(name.starts_with("backend_template_"));
/// ```
pub fn template_database_name() -> BootstrapResult<String> {
    let hash = hash_directory(migrations_dir())?;
    let short_hash = hash.get(..8).unwrap_or(&hash);
    Ok(format!("{TEMPLATE_NAME_PREFIX}_{short_hash}"))
}

fn new_test_database_name() -> String {
    format!("test_{}", Uuid::new_v4())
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
        migrate_schema(&url).map_err(|error| template_migration_error(db_name, error))
    })?;

    let db_name = new_test_database_name();
    cluster.temporary_database_from_template(db_name.as_str(), template_name.as_str())
}

/// Converts a Diesel migration failure into the bootstrap error reported for a
/// template database.
///
/// `ensure_template_exists` requires a [`BootstrapError`], while the migration
/// helper keeps the repository's typed [`UserPersistenceError`]. Keeping the
/// conversion in one function preserves the template name and cause in the
/// diagnostic and gives the mapping a focused test boundary.
///
/// # Examples
///
/// ```text
/// let error = template_migration_error(
///     "backend_template_0123abcd",
///     UserPersistenceError::query("synthetic migration failure"),
/// );
/// assert!(error.to_string().contains("backend_template_0123abcd"));
/// ```
pub fn template_migration_error(db_name: &str, error: UserPersistenceError) -> BootstrapError {
    BootstrapError::from(eyre!(
        "apply Diesel migrations to template database '{db_name}': {error}"
    ))
}

/// Runs all pending Diesel migrations against the test database.
pub fn migrate_schema(url: &str) -> Result<(), UserPersistenceError> {
    let mut conn = PgConnection::establish(url)
        .map_err(|err| UserPersistenceError::connection(format!("{err:?}")))?;
    conn.run_pending_migrations(MIGRATIONS)
        .map_err(|err| UserPersistenceError::query(format!("migration: {err:?}")))?;
    Ok(())
}
