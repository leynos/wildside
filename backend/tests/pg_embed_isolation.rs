//! Integration tests for template-cloned database isolation.

include!("support/entrypoint.rs");
declare_test_support!(
    embedded_postgres,
    embedded_postgres_blocking,
    postgres_error
);

use std::error::Error as StdError;
use std::path::PathBuf;
use std::process::{Command, Output};

use backend::domain::ports::UserPersistenceError;
use cap_std::{ambient_authority, fs::Dir};
use color_eyre::eyre::eyre;
use diesel::connection::{Connection, SimpleConnection};
use diesel::pg::PgConnection;
use diesel::sql_types::Text;
use diesel::{QueryableByName, RunQueryDsl, sql_query};
use pgtestkit::fixtures::shared_cluster_handle;
use pgtestkit::test_support::hash_directory;
use pgtestkit::{BootstrapError, ClusterHandle};
use postgres::{Client, NoTls};
use rstest::{fixture, rstest};
use support::embedded_postgres::{
    migrate_schema, provision_template_database, template_database_name, template_migration_error,
};
use support::embedded_postgres_blocking::run_blocking_postgres;
use support::format_postgres_error;

type TestResult<T = ()> = Result<T, Box<dyn StdError>>;

fn shared_cluster_or_panic() -> &'static ClusterHandle {
    match shared_cluster_handle() {
        Ok(cluster) => cluster,
        Err(reason) => panic!("Test cluster setup failed: {reason}"),
    }
}

/// Connection target named in panic diagnostics.
#[derive(Clone, Copy)]
struct ConnectionLabel(&'static str);

impl ConnectionLabel {
    const ADMIN_DATABASE: Self = Self("admin database");
    const TEMPLATE_DATABASE: Self = Self("template database");
    const FIRST_TEMPORARY_DATABASE: Self = Self("db one");
    const SECOND_TEMPORARY_DATABASE: Self = Self("db two");
    const SHARED_CLUSTER: Self = Self("shared cluster");
}

fn connect_database(url: &str, label: ConnectionLabel) -> Client {
    match Client::connect(url, NoTls) {
        Ok(client) => client,
        Err(err) => panic!(
            "failed to connect to {}: {}",
            label.0,
            format_postgres_error(&err)
        ),
    }
}

fn assert_template_database_registered(
    admin: &mut Client,
    cluster: &ClusterHandle,
    template_name: &str,
) {
    let template_row = admin
        .query_opt(
            "SELECT 1 FROM pg_database WHERE datname = $1",
            &[&template_name],
        )
        .expect("query template database row");
    assert!(
        template_row.is_some(),
        "the digest-named migration template {template_name} must exist"
    );

    let template_url = cluster.connection().database_url(template_name);
    let mut template_client = connect_database(&template_url, ConnectionLabel::TEMPLATE_DATABASE);
    let row = template_client
        .query_one(
            concat!(
                "SELECT EXISTS (",
                "SELECT 1 FROM information_schema.tables ",
                "WHERE table_schema = 'public' AND table_name = 'users')"
            ),
            &[],
        )
        .expect("query migrated template schema");
    let has_users_table: bool = row.get(0);
    assert!(
        has_users_table,
        "the digest-named migration template {template_name} must contain migrated tables"
    );
}

fn assert_database_presence(admin: &mut Client, database_name: &str, should_exist: bool) {
    let row = admin
        .query_opt(
            "SELECT 1 FROM pg_database WHERE datname = $1",
            &[&database_name],
        )
        .expect("query database row");
    assert_eq!(
        row.is_some(),
        should_exist,
        "database {database_name} presence must be {should_exist}"
    );
}

#[test]
fn temporary_databases_are_isolated_from_template() {
    let cluster = shared_cluster_or_panic();
    let db_one = provision_template_database(cluster).expect("Test cluster setup failed");
    let db_two = provision_template_database(cluster).expect("Test cluster setup failed");

    let template_name = template_database_name().expect("derive template database name");
    let admin_url = cluster.connection().database_url("postgres");
    let mut admin = connect_database(&admin_url, ConnectionLabel::ADMIN_DATABASE);
    assert_template_database_registered(&mut admin, cluster, &template_name);
    for database_name in [db_one.name(), db_two.name()] {
        assert_database_presence(&mut admin, database_name, true);
    }

    let mut client_one = connect_database(db_one.url(), ConnectionLabel::FIRST_TEMPORARY_DATABASE);
    client_one
        .batch_execute(concat!(
            "CREATE TABLE isolation_test (id INT PRIMARY KEY, value TEXT);",
            "INSERT INTO isolation_test (id, value) VALUES (1, 'alpha');"
        ))
        .expect("seed db one");

    let mut client_two = connect_database(db_two.url(), ConnectionLabel::SECOND_TEMPORARY_DATABASE);
    let err = client_two
        .query("SELECT value FROM isolation_test", &[])
        .expect_err("db two should not see tables created in db one");
    let err_text = format_postgres_error(&err);
    assert!(
        err_text.contains("isolation_test"),
        "unexpected isolation error: {err_text}"
    );

    drop(client_two);
    let dropped_name = db_two.name().to_owned();
    db_two
        .drop_database()
        .expect("dropping the temporary database guard must succeed");
    assert_database_presence(&mut admin, &dropped_name, false);
}

#[test]
fn temporary_database_guard_drop_removes_the_database() {
    let cluster = shared_cluster_or_panic();
    let database = provision_template_database(cluster).expect("Test cluster setup failed");
    let database_name = database.name().to_owned();
    let admin_url = cluster.connection().database_url("postgres");
    let mut admin = connect_database(&admin_url, ConnectionLabel::ADMIN_DATABASE);
    assert_database_presence(&mut admin, &database_name, true);
    drop(database);
    assert_database_presence(&mut admin, &database_name, false);
}

#[test]
fn template_database_name_uses_the_migrations_digest() {
    let migrations_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let digest = hash_directory(&migrations_dir).expect("hash migrations directory");
    let prefix = digest
        .get(..8)
        .expect("the migrations digest must contain at least eight characters");
    let expected = format!("backend_template_{prefix}");
    let actual = template_database_name().expect("derive template database name");
    assert_eq!(
        actual, expected,
        "the template name must use the migrations digest prefix"
    );
}

#[test]
fn migrate_schema_reports_an_unusable_database_url() {
    let error = migrate_schema("not-a-postgresql-url")
        .expect_err("an invalid database URL must report a connection error");
    let message = error.to_string();
    assert!(
        message.contains("user repository connection failed"),
        "unexpected connection error: {message}"
    );
}

#[test]
fn template_migration_error_preserves_template_and_cause() {
    let error = template_migration_error(
        "backend_template_0123abcd",
        UserPersistenceError::query("synthetic migration failure"),
    );
    let message = format!("{error:#}");
    assert!(
        message.contains("backend_template_0123abcd"),
        "the mapped error must name the template database, got: {message}"
    );
    assert!(
        message.contains("synthetic migration failure"),
        "the mapped error must retain the migration cause, got: {message}"
    );
}

#[tokio::test]
async fn run_blocking_postgres_returns_an_ok_value() {
    let value = run_blocking_postgres(|| Ok(41_u32 + 1))
        .await
        .expect("an Ok blocking operation must return its value");
    assert_eq!(value, 42, "the blocking result must be forwarded unchanged");
}

#[tokio::test]
async fn run_blocking_postgres_propagates_an_error() {
    let error = run_blocking_postgres(|| {
        Err::<(), _>(BootstrapError::from(eyre!(
            "synthetic blocking setup failure"
        )))
    })
    .await
    .expect_err("an Err blocking operation must propagate its error");
    let message = format!("{error:#}");
    assert!(
        message.contains("synthetic blocking setup failure"),
        "the original error must be preserved, got: {message}"
    );
}

#[tokio::test]
async fn run_blocking_postgres_maps_a_panic_to_a_bootstrap_error() {
    let error = run_blocking_postgres(|| -> pgtestkit::BootstrapResult<()> {
        panic!("synthetic blocking panic");
    })
    .await
    .expect_err("a panicking blocking operation must become an error");
    let message = format!("{error:#}");
    assert!(
        message.contains("blocking embedded PostgreSQL helper failed"),
        "a panic must name the blocking helper wrapper, got: {message}"
    );
    assert!(
        message.contains("synthetic blocking panic") || message.contains("panicked"),
        "a panic must retain its cause, got: {message}"
    );
}

/// The shared cluster accepts `UTC` on a fresh connection.
///
/// `pgtestkit` 0.9.1 relies on an archive extraction that carries the timezone
/// database, repairing stale binary-cache entries that lack time-zone files.
/// Later suites rely on SQLx connecting with the `UTC` timezone, so this smoke
/// test exercises it against a live cluster.
#[test]
fn shared_cluster_accepts_the_utc_timezone() {
    let cluster = shared_cluster_or_panic();

    let url = cluster.connection().database_url("postgres");
    let mut client = connect_database(&url, ConnectionLabel::SHARED_CLUSTER);
    client
        .batch_execute("SET TIME ZONE 'UTC'")
        .expect("shared cluster must accept the UTC timezone");
    let row = client
        .query_one("SHOW TimeZone", &[])
        .expect("read the session timezone");
    let timezone: String = row.get(0);
    assert_eq!(
        timezone, "UTC",
        "shared cluster must report UTC after SET TIME ZONE 'UTC'"
    );
}

/// Row returned when reading the session time zone through Diesel.
#[derive(QueryableByName)]
struct TimeZoneSetting {
    #[diesel(sql_type = Text)]
    #[diesel(column_name = "TimeZone")]
    timezone: String,
}

/// A Diesel connection from the fresh extraction cache accepts `UTC`.
///
/// The repository's persistence adapters use Diesel. This exercises the same
/// `PgConnection` boundary as the adapters, not only the raw `postgres` client
/// used by the isolation test.
#[test]
fn diesel_connection_accepts_the_utc_timezone() {
    let cluster = shared_cluster_or_panic();

    let url = cluster.connection().database_url("postgres");
    let mut connection = match PgConnection::establish(&url) {
        Ok(connection) => connection,
        Err(error) => {
            panic!("Diesel connection to the shared cluster failed: {error}");
        }
    };
    connection
        .batch_execute("SET TIME ZONE 'UTC'")
        .expect("Diesel connection must accept SET TIME ZONE 'UTC'");
    let setting: TimeZoneSetting = sql_query("SHOW TimeZone")
        .get_result(&mut connection)
        .expect("read the Diesel session timezone");
    assert_eq!(
        setting.timezone, "UTC",
        "Diesel session must report the UTC timezone"
    );
}

/// Fixture used to exercise bootstrap through the same shape as a BDD world.
#[fixture]
fn fixture_cluster() -> &'static ClusterHandle {
    shared_cluster_or_panic()
}

/// A fixture-backed test bootstraps the shared cluster.
///
/// The companion missing-worker test proves that the same fixture fails closed
/// when no worker is available, rather than turning the setup failure into a
/// skip.
#[rstest]
fn fixture_backed_test_bootstraps_the_shared_cluster(fixture_cluster: &'static ClusterHandle) {
    let url = fixture_cluster.connection().database_url("postgres");
    assert!(
        url.starts_with("postgresql://"),
        "fixture bootstrap must yield a PostgreSQL connection URL, got: {url}"
    );
}

/// Test invoked in a child with no worker on PATH or in the environment.
#[derive(Clone, Copy)]
struct ChildTest(&'static str);

impl ChildTest {
    const REPRESENTATIVE: Self = Self("shared_cluster_accepts_the_utc_timezone");
    const FIXTURE_BACKED: Self = Self("fixture_backed_test_bootstraps_the_shared_cluster");
}

/// Runs one named test from this binary in a child with no worker on PATH or
/// in the environment.
fn run_child_test_without_worker(child_test: ChildTest) -> TestResult<Output> {
    let dir = tempfile::tempdir()?;
    let empty_path = dir.path().join("empty-bin");
    let home = dir.path().join("home");
    let embed_root = dir.path().join("embed-root");
    let cache_dir = dir.path().join("binary-cache");
    for path in [&empty_path, &home, &embed_root, &cache_dir] {
        Dir::create_ambient_dir_all(path, ambient_authority())?;
    }
    let output = Command::new(std::env::current_exe()?)
        .args(["--exact", child_test.0, "--nocapture"])
        .env_clear()
        .env("PATH", empty_path)
        .env("HOME", home)
        .env("PG_EMBED_ROOT", embed_root)
        .env("PG_BINARY_CACHE_DIR", cache_dir)
        .env("PG_VERSION_REQ", "=16.10.0")
        .output()?;
    Ok(output)
}

fn assert_missing_worker_failure(output: &Output, child_test: ChildTest) {
    let test_name = child_test.0;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "{test_name} must fail when no pg_worker is available, stderr: {stderr}"
    );
    assert!(
        stderr.contains("Test cluster setup failed"),
        "{test_name} must report a cluster setup failure, got: {stderr}"
    );
    assert!(
        stderr.contains("pg_worker") || stderr.contains("PG_EMBEDDED_WORKER"),
        "{test_name} failure must name the missing worker, got: {stderr}"
    );
    assert!(
        !stderr.contains("running 0 tests"),
        "{test_name} must actually execute in the child process, got: {stderr}"
    );
}

#[test]
fn missing_worker_fails_the_representative_postgres_test() -> TestResult {
    let child_test = ChildTest::REPRESENTATIVE;
    let output = run_child_test_without_worker(child_test)?;
    assert_missing_worker_failure(&output, child_test);
    Ok(())
}

#[test]
fn missing_worker_fails_the_fixture_backed_test() -> TestResult {
    let child_test = ChildTest::FIXTURE_BACKED;
    let output = run_child_test_without_worker(child_test)?;
    assert_missing_worker_failure(&output, child_test);
    Ok(())
}
