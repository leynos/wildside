//! Compile-fail coverage for the `declare_test_support!` module-wiring macro.
//!
//! Integration binaries exercise successful declarations. These fixtures
//! check that unknown modules fail during expansion and that the PostgreSQL error
//! formatter must remain unavailable unless explicitly requested.
//!
//! Gated behind the `trybuild-tests` feature so ordinary `cargo test` runs stay
//! fast; `make test` and CI enable it via `--all-features`.

#[cfg(feature = "trybuild-tests")]
#[test]
fn declare_test_support_enforces_module_selection() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/support/ui/declare_test_support_unknown_module.rs");
    t.compile_fail("tests/support/ui/postgres_error_marker_required.rs");
}
