//! A support module without the marker must omit the PostgreSQL formatter.

// Resolve the macro's support paths from the integration-test root.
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
