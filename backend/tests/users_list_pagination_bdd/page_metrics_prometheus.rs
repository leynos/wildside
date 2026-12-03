//! Gather real Prometheus counters for users-list traversal coverage.

use std::sync::Arc;

use actix_web::body::BoxBody;
use actix_web::cookie::Cookie;
use actix_web::dev::{Service, ServiceResponse};
use actix_web::web;
use backend::inbound::http::state::HttpState;
use backend::outbound::metrics::PrometheusPaginationPageMetrics;
use prometheus::Registry;

use crate::flow_support::{self, seed_users, setup_db_context};
use crate::support::cluster_skip::handle_cluster_setup_failure;

/// Gather the real Prometheus adapter's counters after a forward traversal to
/// the final page and one backward step.
#[test]
fn gathered_counters_match_forward_and_backward_traversals() {
    let db = match setup_db_context().and_then(seed_users) {
        Ok(db) => db,
        Err(error) => {
            let _: Option<()> = handle_cluster_setup_failure(error);
            return;
        }
    };

    let registry = Registry::new();
    let metrics = Arc::new(
        PrometheusPaginationPageMetrics::new(&registry)
            .expect("the pagination page metrics must register"),
    );
    flow_support::run_async(drive_forward_then_back(flow_support::build_state(
        db.pool.clone(),
        metrics,
    )));

    assert_gathered_page_counters(&registry);
    assert_gathered_row_counters(&registry);
}

/// Drive the users endpoint through first, next, next, and prev.
async fn drive_forward_then_back(state: web::Data<HttpState>) {
    let app = flow_support::build_app(state).await;
    let cookie = flow_support::login_cookie(&app).await;
    let first = flow_support::get_users(&app, "/api/v1/users?limit=2", Some(cookie.clone())).await;
    let middle = follow(&app, &first, "next", &cookie).await;
    let final_page = follow(&app, &middle, "next", &cookie).await;
    let _previous = follow(&app, &final_page, "prev", &cookie).await;
}

/// Follow one pagination link and return the response.
async fn follow<S>(
    app: &S,
    page: &flow_support::Snapshot,
    rel: &str,
    cookie: &Cookie<'static>,
) -> flow_support::Snapshot
where
    S: Service<actix_http::Request, Response = ServiceResponse<BoxBody>, Error = actix_web::Error>,
{
    let Some(link) = flow_support::link(page, rel) else {
        panic!("{rel} link must exist");
    };
    let path = flow_support::build_path_from_link(&link);
    flow_support::get_users(app, &path, Some(cookie.clone())).await
}

/// Assert the exact gathered page totals for the traversal.
fn assert_gathered_page_counters(registry: &Registry) {
    let cases = [
        (
            "first",
            "continuing",
            1.0,
            "the first page must be counted once as a continuing explicit page",
        ),
        (
            "next",
            "continuing",
            1.0,
            "the middle page must be counted once as a continuing explicit page",
        ),
        (
            "next",
            "terminal",
            1.0,
            "the final page must be counted once as a terminal explicit page",
        ),
        (
            "prev",
            "continuing",
            1.0,
            "the backward step must be counted once as a continuing explicit page",
        ),
        (
            "first",
            "terminal",
            0.0,
            "the exact series match must not count a first page as terminal",
        ),
    ];
    for (traversal, outcome, expected, message) in cases {
        assert_eq!(
            counter_value(
                registry,
                "wildside_pagination_pages_total",
                &[
                    ("endpoint", "users"),
                    ("traversal", traversal),
                    ("outcome", outcome),
                    ("limit_source", "explicit"),
                ],
            ),
            expected,
            "{message}"
        );
    }
}

/// Assert the exact gathered row totals for the traversal.
fn assert_gathered_row_counters(registry: &Registry) {
    for (traversal, expected_rows) in [("first", 2.0), ("next", 3.0), ("prev", 2.0)] {
        assert_eq!(
            counter_value(
                registry,
                "wildside_pagination_rows_returned_total",
                &[("endpoint", "users"), ("traversal", traversal)],
            ),
            expected_rows,
            "the gathered rows for {traversal} must match the delivered pages"
        );
    }
}

/// Return one gathered counter value by metric family name and labels.
fn counter_value(registry: &Registry, name: &str, expected_labels: &[(&str, &str)]) -> f64 {
    let families = registry.gather();
    let family = families
        .iter()
        .find(|family| family.name() == name)
        .expect("the pagination metric family is registered");
    family
        .get_metric()
        .iter()
        .find(|metric| {
            expected_labels
                .iter()
                .all(|(expected_name, expected_value)| {
                    metric.get_label().iter().any(|pair| {
                        pair.name() == *expected_name && pair.value() == *expected_value
                    })
                })
        })
        .expect("the expected label name/value pairing is gathered")
        .get_counter()
        .value()
}
