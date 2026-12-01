//! Compile-fail coverage for the closed pagination telemetry label enums.
//!
//! `PaginatedEndpoint`, `PageTraversal`, `PageOutcome`, and `LimitSource` are
//! fieldless enums so the metric label vocabulary cannot grow through a
//! free-form string. Runtime tests prove each declared variant maps to a
//! stable label; these fixtures prove the compiler rejects values outside the
//! vocabulary.
//!
//! Gated behind the `trybuild-tests` feature so ordinary `cargo test` runs stay
//! fast; `make test` and CI enable it via `--all-features`.

#[cfg(feature = "trybuild-tests")]
#[test]
fn pagination_label_enums_are_closed() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/support/ui/pagination_label_enums_reject_strings.rs");
    t.compile_fail("tests/support/ui/pagination_label_enums_are_closed.rs");
}
