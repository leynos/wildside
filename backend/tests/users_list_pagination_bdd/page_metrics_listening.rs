//! Seeded, listening-server pagination telemetry acceptance.

use std::net::TcpListener;
use std::time::Duration;

use actix_web::cookie::{Key, SameSite};
use actix_web::dev::ServerHandle;
use actix_web::web;
use actix_web_prom::PrometheusMetricsBuilder;
use backend::inbound::http::health::HealthState;
use backend::outbound::persistence::DbPool;
use backend::server::{ServerConfig, create_server};
use reqwest::Client;
use reqwest::header::{COOKIE, SET_COOKIE};
use serde_json::{Value, json};
use tokio::task::JoinHandle;

use crate::flow_support::{DbContext, seed_users};
use crate::support::cluster_skip::handle_cluster_setup_failure;

const PAGES: &str = "wildside_pagination_pages_total";
const ROWS: &str = "wildside_pagination_rows_returned_total";

#[actix_rt::test]
async fn seeded_listening_server_gathers_forward_and_backward_totals() {
    let Some(db) = seeded_db().await else {
        return;
    };
    let (handle, join, base) = start_server(&db.pool);
    let client = client();
    let cookie = login(&client, &base).await;
    drive_traversal(&client, &base, &cookie).await;
    let metrics = scrape(&client, &base).await;
    stop_server(handle, join).await;
    drop_db(db).await;
    assert_gathered_metrics(&metrics);
}

/// Open the cluster, seed the ordered users, and handle the skip policy.
async fn seeded_db() -> Option<DbContext> {
    let db = match setup_seeded_db().await {
        Ok(db) => db,
        Err(error) => {
            let _: Option<()> = handle_cluster_setup_failure(error);
            return None;
        }
    };
    match tokio::task::spawn_blocking(move || seed_users(db)).await {
        Ok(Ok(db)) => Some(db),
        Ok(Err(error)) => {
            let _: Option<()> = handle_cluster_setup_failure(error);
            None
        }
        Err(error) => panic!("the seed task must join: {error}"),
    }
}

/// Open the cluster and database pool off the async thread.
async fn setup_seeded_db() -> Result<DbContext, String> {
    let (database_url, database) = tokio::task::spawn_blocking(|| {
        crate::support::atexit_cleanup::ensure_stable_cluster_environment()
            .map_err(|error| error.to_string())?;
        let cluster = crate::support::atexit_cleanup::bootstrap_shared_cluster()
            .map_err(|error| error.to_string())?;
        let database = crate::support::embedded_postgres::provision_template_database(cluster)
            .map_err(|error| error.to_string())?;
        let database_url = database.url().to_owned();
        Ok::<_, String>((database_url, database))
    })
    .await
    .map_err(|error| error.to_string())??;
    let pool = DbPool::new(
        backend::outbound::persistence::PoolConfig::new(database_url.as_str())
            .with_max_size(2)
            .with_min_idle(Some(1)),
    )
    .await
    .map_err(|error| error.to_string())?;
    Ok(DbContext {
        database_url,
        pool,
        _database: database,
    })
}

/// Start the real server with its metrics layer on a free loopback port.
fn start_server(pool: &DbPool) -> (ServerHandle, JoinHandle<std::io::Result<()>>, String) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a free loopback port");
    let bind_addr = listener.local_addr().expect("the loopback address");
    drop(listener);
    let prometheus = PrometheusMetricsBuilder::new("test")
        .endpoint("/metrics")
        .build()
        .expect("the metrics layer must build");
    let config = ServerConfig::new(Key::generate(), false, SameSite::Lax, bind_addr)
        .with_db_pool(pool.clone())
        .with_metrics(Some(prometheus));
    let server = create_server(web::Data::new(HealthState::new()), config)
        .expect("the listening server must start");
    let handle = server.handle();
    let join = actix_rt::spawn(server);
    (handle, join, format!("http://{bind_addr}"))
}

async fn stop_server(handle: ServerHandle, join: JoinHandle<std::io::Result<()>>) {
    handle.stop(true).await;
    let _ = join.await.expect("the server task must join");
}

/// The temporary database drops through a blocking client; keep that off
/// the async test thread.
async fn drop_db(db: DbContext) {
    let _ = tokio::task::spawn_blocking(move || drop(db)).await;
}

fn client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .expect("the client must build")
}

async fn login(client: &Client, base: &str) -> String {
    let response = client
        .post(format!("{base}/api/v1/login"))
        .json(&json!({"username": "admin", "password": "password"}))
        .send()
        .await
        .expect("the login request must send");
    assert!(
        response.status().is_success(),
        "the fixture login must succeed"
    );
    response
        .headers()
        .get(SET_COOKIE)
        .expect("the login must set a session cookie")
        .to_str()
        .expect("the cookie must be text")
        .split(';')
        .next()
        .expect("the cookie must have a pair")
        .to_owned()
}

async fn drive_traversal(client: &Client, base: &str, cookie: &str) {
    let first = get(client, format!("{base}/api/v1/users?limit=2"), cookie).await;
    let middle = get(client, link(&first, "next"), cookie).await;
    let final_page = get(client, link(&middle, "next"), cookie).await;
    let _previous = get(client, link(&final_page, "prev"), cookie).await;
}

async fn get(client: &Client, url: String, cookie: &str) -> Value {
    client
        .get(url)
        .header(COOKIE, cookie)
        .send()
        .await
        .expect("the users page must send")
        .json()
        .await
        .expect("the users page must be JSON")
}

async fn scrape(client: &Client, base: &str) -> String {
    client
        .get(format!("{base}/metrics"))
        .send()
        .await
        .expect("the metrics scrape must send")
        .text()
        .await
        .expect("the metrics scrape must read")
}

fn assert_gathered_metrics(metrics: &str) {
    for (series, expected) in [
        (
            format!(
                "{PAGES}{{endpoint=\"users\",limit_source=\"explicit\",outcome=\"continuing\",traversal=\"first\"}}"
            ),
            "1",
        ),
        (
            format!(
                "{PAGES}{{endpoint=\"users\",limit_source=\"explicit\",outcome=\"continuing\",traversal=\"next\"}}"
            ),
            "1",
        ),
        (
            format!(
                "{PAGES}{{endpoint=\"users\",limit_source=\"explicit\",outcome=\"terminal\",traversal=\"next\"}}"
            ),
            "1",
        ),
        (
            format!(
                "{PAGES}{{endpoint=\"users\",limit_source=\"explicit\",outcome=\"continuing\",traversal=\"prev\"}}"
            ),
            "1",
        ),
        (
            format!("{ROWS}{{endpoint=\"users\",traversal=\"first\"}}"),
            "2",
        ),
        (
            format!("{ROWS}{{endpoint=\"users\",traversal=\"next\"}}"),
            "3",
        ),
        (
            format!("{ROWS}{{endpoint=\"users\",traversal=\"prev\"}}"),
            "2",
        ),
    ] {
        assert_series(metrics, &series, expected);
    }
}

fn assert_series(metrics: &str, series: &str, expected: &str) {
    let value = metrics.lines().find_map(|line| {
        line.strip_prefix(series)
            .and_then(|rest| rest.strip_prefix(' '))
    });
    let Some(value) = value else {
        panic!("the listening-server scrape must contain {series}");
    };
    assert_eq!(
        value.trim(),
        expected,
        "the listening-server scrape must report exactly {expected} for {series}"
    );
}

#[test]
#[should_panic(expected = "must report exactly")]
fn an_incorrect_sample_total_is_rejected() {
    let metrics = format!(
        "{PAGES}{{endpoint=\"users\",limit_source=\"explicit\",outcome=\"continuing\",traversal=\"first\"}} 10\n"
    );
    assert_gathered_metrics(&metrics);
}

fn link(page: &Value, rel: &str) -> String {
    let Some(link) = page
        .get("links")
        .and_then(|links| links.get(rel))
        .and_then(Value::as_str)
    else {
        panic!("the page must expose a {rel} link");
    };
    link.to_owned()
}
