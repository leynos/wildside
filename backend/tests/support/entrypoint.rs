/**
Declares the test-local `support` module used by BDD and integration test
binaries.

This file is pulled into each test binary with `include!`, so its contents are
pasted inline rather than compiled as a module of their own. That is why this
purpose documentation is an *outer* doc comment (`/** */`) attached to the
macro rather than an inner `//!` module doc: an inner doc comment at an
`include!` site is rejected by rustc with E0753.

`declare_test_support!` expands to a `support` submodule that conditionally
wires in support submodules (for example `embedded_postgres`) by name, so each
test binary only compiles the support code it actually uses. The
`postgres_error` marker opts into the shared error formatter in
`../support/mod.rs`; binaries that never format a PostgreSQL error do not
compile it.
*/
macro_rules! declare_test_support {
    ($($module:ident),+ $(,)?) => {
        mod support {
            //! Test-local view of shared support helpers.
            $(declare_test_support!(@module $module);)+
        }
    };
    (@module apalis_job_id) => {
        #[path = "../support/apalis_job_id.rs"]
        pub mod apalis_job_id;
    };
    (@module postgres_error) => {
        #[path = "../support/mod.rs"]
        mod shared;
        pub use shared::format_postgres_error;
    };
    (@module embedded_postgres) => {
        #[path = "../support/embedded_postgres.rs"]
        pub mod embedded_postgres;
    };
    (@module embedded_postgres_blocking) => {
        #[path = "../support/embedded_postgres_blocking.rs"]
        pub mod embedded_postgres_blocking;
    };
    (@module embedded_postgres_schema) => {
        #[path = "../support/embedded_postgres_schema.rs"]
        pub mod embedded_postgres_schema;
    };
    (@module example_data_seeding_world) => {
        #[path = "../support/example_data_seeding_world.rs"]
        pub mod example_data_seeding_world;
    };
    (@module login_fixture) => {
        #[path = "../support/login_fixture.rs"]
        pub mod login_fixture;
    };
    (@module fixture_auth) => {
        #[path = "../support/fixture_auth.rs"]
        pub mod fixture_auth;
    };
    (@module flow_helpers) => {
        #[path = "../support/flow_helpers.rs"]
        pub mod flow_helpers;
    };
    (@module profile_interests) => {
        #[path = "../support/profile_interests.rs"]
        pub mod profile_interests;
    };
    (@module queue_retry_worker) => {
        #[path = "../support/queue_retry_worker.rs"]
        pub mod queue_retry_worker;
    };
    (@module redis) => {
        #[path = "../support/redis.rs"]
        pub mod redis;
    };
    (@module redis_skip) => {
        #[path = "../support/redis_skip.rs"]
        pub mod redis_skip;
    };
    (@module seed_connection_helpers) => {
        #[path = "../support/seed_connection_helpers.rs"]
        pub mod seed_connection_helpers;
    };
    (@module seed_helpers) => {
        #[path = "../support/seed_helpers.rs"]
        pub mod seed_helpers;
    };
    (@module session_middleware) => {
        #[path = "../support/session_middleware.rs"]
        pub mod session_middleware;
    };
    (@module table_helpers) => {
        #[path = "../support/table_helpers.rs"]
        pub mod table_helpers;
    };
}
