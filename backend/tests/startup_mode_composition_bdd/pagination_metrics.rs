//! Exact Prometheus assertions for startup-mode composition scenarios.

use prometheus::Encoder;

/// Assert the composition recorded one terminal first page and its rows.
pub(super) fn assert_pagination_metrics_recorded(
    registry: &prometheus::Registry,
    expected_rows: usize,
) {
    let mut exposition = Vec::new();
    prometheus::TextEncoder::new()
        .encode(&registry.gather(), &mut exposition)
        .expect("test registry should encode its metrics");
    let exposition = String::from_utf8(exposition).expect("Prometheus exposition should be UTF-8");

    let samples = samples(&exposition);
    assert_eq!(
        samples
            .get(
                "wildside_pagination_pages_total{endpoint=\"users\",limit_source=\"default\",outcome=\"terminal\",traversal=\"first\"}"
            )
            .copied(),
        Some("1"),
        "composition should record exactly one terminal first page"
    );
    let expected_rows = expected_rows.to_string();
    assert_eq!(
        samples
            .get("wildside_pagination_rows_returned_total{endpoint=\"users\",traversal=\"first\"}")
            .copied(),
        Some(expected_rows.as_str()),
        "composition should record exactly the rows returned by the users response"
    );
}

/// Index the non-comment exposition lines by their exact sample identity.
fn samples(exposition: &str) -> std::collections::BTreeMap<&str, &str> {
    exposition
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.rsplit_once(' '))
        .collect()
}
