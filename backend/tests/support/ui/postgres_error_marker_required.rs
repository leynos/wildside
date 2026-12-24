//! Trybuild fixture for `declare_test_support_compile_fail.rs`. Omitting the
//! `postgres_error` marker must leave `support::format_postgres_error` out of
//! scope (E0425), even when another valid support module is selected.

#[path = "../../"]
mod harness {
    //! Exercise the same module layout as a test binary.
    include!("../entrypoint.rs");

    declare_test_support!(apalis_job_id);

    /// Require the same formatter signature used by database tests.
    pub fn formatter() -> fn(&postgres::Error) -> String {
        support::format_postgres_error
    }
}

fn main() {
    let _formatter = harness::formatter();
}
