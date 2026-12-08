//! Public-boundary tests for the `er-snapshots` configuration CLI.
//!
//! The compiled binary is run through its own executable, so exit status and
//! stderr are observed at the same boundary an operator uses. The successful
//! generation path needs an embedded PostgreSQL cluster and is covered by the
//! `er_snapshots_bdd` suite; these tests cover the configuration failures that
//! stop the process before generation starts.

use std::error::Error as StdError;
use std::process::Command;

type TestResult<T = ()> = Result<T, Box<dyn StdError>>;

#[test]
fn a_malformed_skip_svg_environment_value_fails_the_binary() -> TestResult {
    let dir = tempfile::tempdir()?;
    let output = Command::new(env!("CARGO_BIN_EXE_er-snapshots"))
        .current_dir(dir.path())
        .env_clear()
        .env("HOME", dir.path().join("home"))
        .env("XDG_CONFIG_HOME", dir.path().join("xdg-config-home"))
        .env("XDG_CONFIG_DIRS", dir.path().join("xdg-config-dirs"))
        .env("ER_SNAPSHOTS_SKIP_SVG", "not-a-boolean")
        .output()?;

    assert!(
        !output.status.success(),
        "a malformed boolean must fail the binary, stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
    assert!(
        stderr.contains("skip_svg") || stderr.contains("invalid type"),
        "the failure must describe the malformed skip_svg value, got: {stderr}"
    );
    Ok(())
}
