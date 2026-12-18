//! Integration tests for template-cloned database isolation.

include!("support/entrypoint.rs");
declare_test_support!(embedded_postgres);

use diesel::connection::{Connection, SimpleConnection};
use diesel::pg::PgConnection;
use diesel::sql_types::Text;
use diesel::{QueryableByName, RunQueryDsl, sql_query};
use pgtestkit::fixtures::shared_cluster_handle;
use postgres::{Client, NoTls};
use support::embedded_postgres::provision_template_database;
use support::format_postgres_error;

#[test]
fn temporary_databases_are_isolated_from_template() {
    let cluster = match shared_cluster_handle() {
        Ok(cluster) => cluster,
        Err(reason) => {
            panic!("Test cluster setup failed: {reason}");
        }
    };
    let db_one = match provision_template_database(cluster) {
        Ok(db) => db,
        Err(err) => {
            panic!("Test cluster setup failed: {err}");
        }
    };
    let db_two = match provision_template_database(cluster) {
        Ok(db) => db,
        Err(err) => {
            panic!("Test cluster setup failed: {err}");
        }
    };

    let mut client_one = match Client::connect(db_one.url(), NoTls) {
        Ok(client) => client,
        Err(err) => {
            panic!(
                "failed to connect to db one: {}",
                format_postgres_error(&err)
            );
        }
    };
    match client_one.batch_execute(concat!(
        "CREATE TABLE isolation_test (id INT PRIMARY KEY, value TEXT);",
        "INSERT INTO isolation_test (id, value) VALUES (1, 'alpha');"
    )) {
        Ok(()) => {}
        Err(err) => {
            panic!("failed to seed db one: {}", format_postgres_error(&err));
        }
    }

    let mut client_two = match Client::connect(db_two.url(), NoTls) {
        Ok(client) => client,
        Err(err) => {
            panic!(
                "failed to connect to db two: {}",
                format_postgres_error(&err)
            );
        }
    };
    let err = client_two
        .query("SELECT value FROM isolation_test", &[])
        .expect_err("db two should not see tables created in db one");
    let err_text = format_postgres_error(&err);
    assert!(
        err_text.contains("isolation_test"),
        "unexpected isolation error: {err_text}"
    );
}

/// The shared cluster accepts `UTC` on a fresh connection.
///
/// `pgtestkit` 0.9.0 relies on a clean archive extraction that carries the
/// timezone database. Later suites rely on SQLx connecting with the `UTC`
/// timezone, so this smoke test exercises it against a live cluster.
#[test]
fn shared_cluster_accepts_the_utc_timezone() {
    let cluster = match shared_cluster_handle() {
        Ok(cluster) => cluster,
        Err(reason) => {
            panic!("Test cluster setup failed: {reason}");
        }
    };

    let url = cluster.connection().database_url("postgres");
    let mut client = match Client::connect(&url, NoTls) {
        Ok(client) => client,
        Err(err) => {
            panic!(
                "failed to connect to the shared cluster: {}",
                format_postgres_error(&err)
            );
        }
    };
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
    let cluster = match shared_cluster_handle() {
        Ok(cluster) => cluster,
        Err(reason) => {
            panic!("Test cluster setup failed: {reason}");
        }
    };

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
