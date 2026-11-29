//! Behavioural coverage for keyset-paginated users listing.

use backend::domain::ports::{LimitSource, PageOutcome, PageTraversal};
use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};

#[cfg(feature = "metrics")]
use serial_test::serial;

#[cfg(feature = "metrics")]
use std::sync::Arc;

#[cfg(feature = "metrics")]
use backend::outbound::metrics::PrometheusPaginationPageMetrics;
#[cfg(feature = "metrics")]
use prometheus::Registry;

include!("support/entrypoint.rs");
declare_test_support!(
    atexit_cleanup,
    cluster_skip,
    embedded_postgres,
    flow_helpers,
    session_middleware
);

use crate::support::cluster_skip::handle_cluster_setup_failure;

#[path = "users_list_pagination_bdd/flow_support.rs"]
mod flow_support;
#[path = "users_list_pagination_bdd/page_metrics.rs"]
mod page_metrics;

use flow_support::{
    ORDERED_USER_IDS, World, assert_error, assert_error_trace_id, assert_full_traversal,
    assert_next_only, assert_prev_only, assert_status, assert_users, run_authenticated_request,
    run_default_and_explicit_limits, run_first_page, run_follow_next_to_final, run_next_then_prev,
    run_unauthenticated_request, seed_users, setup_db_context, skip, store_db,
};

#[fixture]
fn world() -> World {
    World::default()
}

#[given("db-present startup mode with five ordered users")]
fn db_present_startup_mode_with_five_ordered_users(world: &mut World) {
    match setup_db_context().and_then(seed_users) {
        Ok(db) => store_db(world, db),
        Err(error) => {
            let _ = handle_cluster_setup_failure::<()>(error.as_str());
            skip(world, error);
        }
    }
}

#[when("the client requests the first users page with limit 2")]
fn the_client_requests_the_first_users_page_with_limit_2(world: &mut World) {
    run_first_page(world);
}

#[when("the client follows users next links with limit 2 until the final page")]
fn the_client_follows_users_next_links_with_limit_2_until_the_final_page(world: &mut World) {
    run_follow_next_to_final(world);
}

#[when("the client follows next then prev users links with limit 2")]
fn the_client_follows_next_then_prev_users_links_with_limit_2(world: &mut World) {
    run_next_then_prev(world);
}

#[when("the client requests the users list with default then explicit limits")]
fn the_client_requests_the_users_list_with_default_then_explicit_limits(world: &mut World) {
    run_default_and_explicit_limits(world);
}

#[when("the client requests the users list with limit 200")]
fn the_client_requests_the_users_list_with_limit_200(world: &mut World) {
    run_authenticated_request(world, "/api/v1/users?limit=200");
}

#[when("the client requests the users list with an invalid cursor")]
fn the_client_requests_the_users_list_with_an_invalid_cursor(world: &mut World) {
    run_authenticated_request(world, "/api/v1/users?cursor=not-a-cursor");
}

#[when("the client requests the users list with an unsupported cursor direction")]
fn the_client_requests_the_users_list_with_an_unsupported_cursor_direction(world: &mut World) {
    run_authenticated_request(
        world,
        concat!(
            "/api/v1/users?cursor=",
            "eyJrZXkiOnsiY3JlYXRlZF9hdCI6IjIwMjYtMDEtMDFUMDA6MDA6MDBaIiwiaWQi",
            "OiIxMTExMTExMS0xMTExLTExMTEtMTExMS0xMTExMTExMTExMTEifSwiZGlyIjoi",
            "U2lkZXdheXMifQ"
        ),
    );
}

#[when("the client requests the users list without a session")]
fn the_client_requests_the_users_list_without_a_session(world: &mut World) {
    run_unauthenticated_request(world);
}

#[then("the users response is ok")]
fn the_users_response_is_ok(world: &mut World) {
    assert_status(world, 200);
}

#[then("the users page contains users 1 through 2")]
fn the_users_page_contains_users_1_through_2(world: &mut World) {
    assert_users(world, &ORDERED_USER_IDS[0..2]);
}

#[then("the users page contains users 3 through 4")]
fn the_users_page_contains_users_3_through_4(world: &mut World) {
    assert_users(world, &ORDERED_USER_IDS[2..4]);
}

#[then("the users page contains user 5 only")]
fn the_users_page_contains_user_5_only(world: &mut World) {
    assert_users(world, &ORDERED_USER_IDS[4..5]);
}

#[then("the users page includes a next link and omits the prev link")]
fn the_users_page_includes_a_next_link_and_omits_the_prev_link(world: &mut World) {
    assert_next_only(world);
}

#[then("the users page includes a prev link and omits the next link")]
fn the_users_page_includes_a_prev_link_and_omits_the_next_link(world: &mut World) {
    assert_prev_only(world);
}

#[then("forward traversal returned every seeded user once")]
fn forward_traversal_returned_every_seeded_user_once(world: &mut World) {
    assert_full_traversal(world);
}

#[then("page telemetry records three forward pages and five rows")]
fn page_telemetry_records_three_forward_pages_and_five_rows(world: &mut World) {
    page_metrics::assert_page_metrics(
        world,
        &[
            (
                PageTraversal::First,
                PageOutcome::Continuing,
                LimitSource::Explicit,
                2,
                2,
            ),
            (
                PageTraversal::Next,
                PageOutcome::Continuing,
                LimitSource::Explicit,
                2,
                2,
            ),
            (
                PageTraversal::Next,
                PageOutcome::Terminal,
                LimitSource::Explicit,
                2,
                1,
            ),
        ],
    );
}

#[then("page telemetry records the backward page after the forward traversal")]
fn page_telemetry_records_the_backward_page_after_the_forward_traversal(world: &mut World) {
    page_metrics::assert_page_metrics(
        world,
        &[
            (
                PageTraversal::First,
                PageOutcome::Continuing,
                LimitSource::Explicit,
                2,
                2,
            ),
            (
                PageTraversal::Next,
                PageOutcome::Continuing,
                LimitSource::Explicit,
                2,
                2,
            ),
            (
                PageTraversal::Next,
                PageOutcome::Terminal,
                LimitSource::Explicit,
                2,
                1,
            ),
            (
                PageTraversal::Prev,
                PageOutcome::Continuing,
                LimitSource::Explicit,
                2,
                2,
            ),
        ],
    );
}

#[then("page telemetry distinguishes default and explicit limits")]
fn page_telemetry_distinguishes_default_and_explicit_limits(world: &mut World) {
    page_metrics::assert_page_metrics(
        world,
        &[
            (
                PageTraversal::First,
                PageOutcome::Terminal,
                LimitSource::Default,
                20,
                5,
            ),
            (
                PageTraversal::First,
                PageOutcome::Terminal,
                LimitSource::Explicit,
                5,
                5,
            ),
        ],
    );
}

#[then("the users response is bad request with invalid_limit details")]
fn the_users_response_is_bad_request_with_invalid_limit_details(world: &mut World) {
    assert_error(world, 400, "invalid_limit");
}

#[then("the users response is bad request with invalid_cursor details")]
fn the_users_response_is_bad_request_with_invalid_cursor_details(world: &mut World) {
    assert_error(world, 400, "invalid_cursor");
}

#[then("the users response is bad request with unsupported_direction details")]
fn the_users_response_is_bad_request_with_unsupported_direction_details(world: &mut World) {
    assert_error(world, 400, "unsupported_direction");
}

#[then("the users response is unauthorised")]
fn the_users_response_is_unauthorized(world: &mut World) {
    assert_status(world, 401);
}

#[then("the users error response includes a trace id")]
fn the_users_error_response_includes_a_trace_id(world: &mut World) {
    assert_error_trace_id(world);
}

#[scenario(
    path = "tests/features/users_list_pagination.feature",
    name = "First users page exposes the next link only"
)]
fn first_users_page_exposes_the_next_link_only(world: World) {
    drop(world);
}

#[scenario(
    path = "tests/features/users_list_pagination.feature",
    name = "Following next reaches the final users page"
)]
fn following_next_reaches_the_final_users_page(world: World) {
    drop(world);
}

#[scenario(
    path = "tests/features/users_list_pagination.feature",
    name = "Following prev from the final users page returns the prior page"
)]
fn following_prev_from_the_final_users_page_returns_the_prior_page(world: World) {
    drop(world);
}

#[scenario(
    path = "tests/features/users_list_pagination.feature",
    name = "Page telemetry distinguishes default and explicit limits"
)]
fn page_telemetry_distinguishes_default_and_explicit_limits_scenario(world: World) {
    drop(world);
}

#[scenario(
    path = "tests/features/users_list_pagination.feature",
    name = "Oversized users page limit is rejected"
)]
fn oversized_users_page_limit_is_rejected(world: World) {
    drop(world);
}

#[scenario(
    path = "tests/features/users_list_pagination.feature",
    name = "Invalid users cursor is rejected"
)]
#[cfg_attr(feature = "metrics", serial)]
fn invalid_users_cursor_is_rejected(world: World) {
    drop(world);
}

#[scenario(
    path = "tests/features/users_list_pagination.feature",
    name = "Unsupported users cursor direction is rejected"
)]
#[cfg_attr(feature = "metrics", serial)]
fn unsupported_users_cursor_direction_is_rejected(world: World) {
    drop(world);
}

#[scenario(
    path = "tests/features/users_list_pagination.feature",
    name = "Users list requires a session"
)]
fn users_list_requires_a_session(world: World) {
    drop(world);
}

/// Gather the real Prometheus adapter's counters after a forward traversal to
/// the final page and one backward step.
#[cfg(feature = "metrics")]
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
    let state = flow_support::build_state(db.pool.clone(), metrics);
    flow_support::run_async(async {
        let app = flow_support::build_app(state).await;
        let cookie = flow_support::login_cookie(&app).await;

        let first =
            flow_support::get_users(&app, "/api/v1/users?limit=2", Some(cookie.clone())).await;
        let middle_path = flow_support::build_path_from_link(
            &flow_support::link(&first, "next").expect("first page must expose a next link"),
        );
        let middle = flow_support::get_users(&app, &middle_path, Some(cookie.clone())).await;
        let final_path = flow_support::build_path_from_link(
            &flow_support::link(&middle, "next").expect("middle page must expose a next link"),
        );
        let final_page = flow_support::get_users(&app, &final_path, Some(cookie.clone())).await;
        let prev_path = flow_support::build_path_from_link(
            &flow_support::link(&final_page, "prev").expect("final page must expose a prev link"),
        );
        let _previous = flow_support::get_users(&app, &prev_path, Some(cookie)).await;
    });

    assert_eq!(
        counter_value(
            &registry,
            "wildside_pagination_pages_total",
            &[
                ("endpoint", "users"),
                ("traversal", "first"),
                ("outcome", "continuing"),
                ("limit_source", "explicit"),
            ],
        ),
        1.0,
        "the first page must be counted once as a continuing explicit page"
    );
    assert_eq!(
        counter_value(
            &registry,
            "wildside_pagination_pages_total",
            &[
                ("endpoint", "users"),
                ("traversal", "next"),
                ("outcome", "continuing"),
                ("limit_source", "explicit"),
            ],
        ),
        1.0,
        "the middle page must be counted once as a continuing explicit page"
    );
    assert_eq!(
        counter_value(
            &registry,
            "wildside_pagination_pages_total",
            &[
                ("endpoint", "users"),
                ("traversal", "next"),
                ("outcome", "terminal"),
                ("limit_source", "explicit"),
            ],
        ),
        1.0,
        "the final page must be counted once as a terminal explicit page"
    );
    assert_eq!(
        counter_value(
            &registry,
            "wildside_pagination_pages_total",
            &[
                ("endpoint", "users"),
                ("traversal", "prev"),
                ("outcome", "continuing"),
                ("limit_source", "explicit"),
            ],
        ),
        1.0,
        "the backward step must be counted once as a continuing explicit page"
    );
    assert_eq!(
        counter_value(
            &registry,
            "wildside_pagination_pages_total",
            &[
                ("endpoint", "users"),
                ("traversal", "first"),
                ("outcome", "terminal"),
                ("limit_source", "explicit"),
            ],
        ),
        0.0,
        "the exact series match must not count a first page as terminal"
    );
    for (traversal, expected_rows) in [("first", 2.0), ("next", 3.0), ("prev", 2.0)] {
        assert_eq!(
            counter_value(
                &registry,
                "wildside_pagination_rows_returned_total",
                &[("endpoint", "users"), ("traversal", traversal)],
            ),
            expected_rows,
            "the gathered rows for {traversal} must match the delivered pages"
        );
    }
}

/// Return one gathered counter value by metric family name and labels.
#[cfg(feature = "metrics")]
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
