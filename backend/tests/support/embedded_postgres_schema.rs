//! Schema-loss helpers for embedded PostgreSQL integration tests.
//!
//! Selected suites simulate schema loss by dropping tables after template
//! provisioning. Keeping these helpers in an opt-in support module lets those
//! binaries use them without exposing dead code to suites that only clone the
//! migration template.

use backend::domain::ports::UserPersistenceError;
use postgres::{Client, NoTls};

use super::format_postgres_error;

/// Drops the `users` table from the given database URL.
///
/// Uses CASCADE to also drop tables that have foreign key dependencies on users
/// (e.g., routes, user_preferences, route_notes, route_progress).
// Only select integration suites exercise user table loss scenarios.
///
/// # Errors
///
/// Returns a [`UserPersistenceError`] when connecting to the database or
/// executing the drop fails.
///
/// # Examples
///
/// ```text
/// drop_users_table(&database_url)?;
/// ```
pub fn drop_users_table(url: &str) -> Result<(), UserPersistenceError> {
    let mut client = Client::connect(url, NoTls)
        .map_err(|err| UserPersistenceError::connection(format_postgres_error(&err)))?;
    client
        .batch_execute("DROP TABLE IF EXISTS users CASCADE;")
        .map_err(|err| UserPersistenceError::query(format_postgres_error(&err)))?;
    Ok(())
}
