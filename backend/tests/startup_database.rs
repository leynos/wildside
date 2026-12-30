//! Verify rejection by the production binary before session setup or binding.

use rstest::rstest;
use std::time::Duration;
use tokio::process::Command;

#[rstest]
#[case::absent(None, None, "127.0.0.1", "DATABASE_URL is required")]
#[case::blank(Some("  "), None, "127.0.0.1", "DATABASE_URL is required")]
#[case::wildcard(None, Some("1"), "0.0.0.0", "requires a loopback HOST")]
#[case::fallback(None, Some("1"), "invalid", "requires a loopback HOST")]
#[case::conflict(
    Some("private-value"),
    Some("1"),
    "127.0.0.1",
    "unset WILDSIDE_DEV_FIXTURES"
)]
#[tokio::test]
async fn unsafe_startup_is_rejected(
    #[case] database: Option<&str>,
    #[case] fixtures: Option<&str>,
    #[case] host: &str,
    #[case] diagnostic: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_backend"));
    command
        .env_clear()
        .env("HOST", host)
        .env("PORT", "0")
        .kill_on_drop(true);
    if let Some(url) = database {
        command.env("DATABASE_URL", url);
    }
    if let Some(flag) = fixtures {
        command.env("WILDSIDE_DEV_FIXTURES", flag);
    }
    let output = tokio::time::timeout(Duration::from_secs(10), command.output()).await??;
    assert!(!output.status.success(), "unsafe startup must fail");
    let error = String::from_utf8(output.stderr)?;
    assert!(
        error.contains(diagnostic),
        "expected startup diagnostic {diagnostic}"
    );
    assert!(
        !error.contains("private-value"),
        "database values must stay private"
    );
    Ok(())
}
