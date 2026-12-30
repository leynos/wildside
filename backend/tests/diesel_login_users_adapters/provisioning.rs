//! End-to-end administrator provisioning and database-backed HTTP login.

use super::{
    Arc, Client, FIXTURE_AUTH_ID, FixtureRouteSubmissionService, NoTls, assert_unauthorized,
    build_http_state_for_tests, run_async, run_flow, seed_user, server_config, setup_db_context,
};

/// Only the provisioned account may authenticate, even if a profile already
/// exists under the administrator's name.
#[test]
fn provisioning_is_atomic_and_never_promotes_an_existing_profile()
-> Result<(), Box<dyn std::error::Error>> {
    let db = setup_db_context();
    seed_user(&db.database_url, FIXTURE_AUTH_ID, "admin")?;
    let login = |secret: &str| {
        let state = build_http_state_for_tests(
            &server_config(Some(db.pool.clone())),
            Arc::new(FixtureRouteSubmissionService),
        );
        run_async(run_flow(state, "admin", secret)).0
    };
    assert_unauthorized(&login("password"));
    let secret = "isolated administrator secret";
    let provision = || async {
        let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_provision-admin"));
        command
            .env_clear()
            .env("DATABASE_URL", &db.database_url)
            .env("WILDSIDE_ADMIN_PASSWORD", secret)
            .kill_on_drop(true);
        tokio::time::timeout(std::time::Duration::from_secs(30), command.status()).await
    };
    let (a, b) = run_async(async { tokio::join!(provision(), provision()) });
    assert_ne!(
        a??.success(),
        b??.success(),
        "only one command may provision"
    );
    let mut client = Client::connect(&db.database_url, NoTls)?;
    let row = client.query_one(
        "SELECT user_id, password_hash, (SELECT count(*) FROM users) FROM user_credentials",
        &[],
    )?;
    assert_ne!(
        row.get::<_, uuid::Uuid>(0).to_string(),
        FIXTURE_AUTH_ID,
        "existing profile must not be promoted"
    );
    assert!(
        row.get::<_, String>(1).starts_with("$argon2id$"),
        "only a password hash may be stored"
    );
    assert_eq!(
        row.get::<_, i64>(2),
        2,
        "losing bootstrap must roll back its profile"
    );
    assert_unauthorized(&login("password"));
    assert_eq!(
        login(secret).status,
        200,
        "operator secret must authenticate"
    );
    Ok(())
}
