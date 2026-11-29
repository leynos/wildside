//! Seeded, listening-server pagination telemetry acceptance.

use std::collections::BTreeMap;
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
    let session = Session::start(base).await;
    session.drive().await;
    let metrics = session.scrape().await;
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

struct Session {
    client: Client,
    base: String,
    cookie: String,
}

impl Session {
    async fn start(base: String) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("the client must build");
        let cookie = login_cookie(&client, &base).await;
        Self {
            client,
            base,
            cookie,
        }
    }

    async fn drive(&self) {
        let first = self
            .get(format!("{}/api/v1/users?limit=2", self.base))
            .await;
        let middle = self.get(link(&first, Rel::Next)).await;
        let final_page = self.get(link(&middle, Rel::Next)).await;
        let _previous = self.get(link(&final_page, Rel::Prev)).await;
    }

    async fn get(&self, url: String) -> Value {
        self.client
            .get(url)
            .header(COOKIE, &self.cookie)
            .send()
            .await
            .expect("the users page must send")
            .json()
            .await
            .expect("the users page must be JSON")
    }

    async fn scrape(&self) -> String {
        self.client
            .get(format!("{}/metrics", self.base))
            .send()
            .await
            .expect("the metrics scrape must send")
            .text()
            .await
            .expect("the metrics scrape must read")
    }
}

async fn login_cookie(client: &Client, base: &str) -> String {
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

fn assert_gathered_metrics(metrics: &str) {
    let samples = samples(metrics);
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
        assert_eq!(
            samples.get(series.as_str()).copied(),
            Some(expected),
            "the listening-server scrape must report exactly {expected} for {series}"
        );
    }
}

fn samples(metrics: &str) -> BTreeMap<&str, &str> {
    metrics
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.rsplit_once(' '))
        .collect()
}

#[test]
#[should_panic(expected = "must report exactly")]
fn an_incorrect_sample_total_is_rejected() {
    let metrics = format!(
        "{PAGES}{{endpoint=\"users\",limit_source=\"explicit\",outcome=\"continuing\",traversal=\"first\"}} 10\n"
    );
    assert_gathered_metrics(&metrics);
}

#[derive(Clone, Copy)]
enum Rel {
    Next,
    Prev,
}

impl Rel {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Next => "next",
            Self::Prev => "prev",
        }
    }
}

fn link(page: &Value, rel: Rel) -> String {
    let name = rel.as_str();
    let Some(link) = page
        .get("links")
        .and_then(|links| links.get(name))
        .and_then(Value::as_str)
    else {
        panic!("the page must expose a {name} link");
    };
    link.to_owned()
}
