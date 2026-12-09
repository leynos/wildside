//! Public-boundary tests for the `er-snapshots` executable.
//!
//! Each case runs the compiled binary as its own process, so exit status,
//! stdout and stderr are observed at the same boundary an operator uses. One
//! case drives a malformed environment value and expects the configuration
//! failure that stops the process before generation; the other drives the
//! successful generation path against the binary's embedded PostgreSQL
//! cluster and checks the written artefacts. The child environment is built
//! explicitly from a cleared base, so no ambient `ER_SNAPSHOTS_*` value can
//! decide an outcome.

use std::error::Error as StdError;
use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Output};

mod support {
    //! Minimal view of the shared test helpers.
    //!
    //! Only the process-environment reader and the cluster-skip policy are
    //! pulled in. The full `support` module also re-exports a PostgreSQL error
    //! formatter, which this binary never calls; under the workspace's
    //! `-D dead-code` it would fail the build.

    #[path = "test_env.rs"]
    mod test_env;

    pub use test_env::process_env;

    #[path = "cluster_skip.rs"]
    pub mod cluster_skip;
}

type TestResult<T = ()> = Result<T, Box<dyn StdError>>;

/// Forward one variable from the test process to the child when it is set.
///
/// The embedded cluster is provisioned by the test runner, so the variables
/// that select the worker, password and release source have to reach the
/// binary; everything else is cleared.
fn forward(command: &mut Command, name: &str) {
    if let Some(value) = support::process_env(name) {
        command.env(name, value);
    }
}

/// Run the compiled binary with a cleared, hermetically configured
/// environment.
///
/// `HOME` and the XDG variables point into `dir`, so configuration discovery
/// cannot read the host. `args` and `envs` are supplied per case.
fn run_binary(dir: &Path, args: &[&OsStr], envs: &[(&str, &OsStr)]) -> TestResult<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_er-snapshots"));
    command
        .current_dir(dir)
        .env_clear()
        .env(
            "PATH",
            support::process_env("PATH").ok_or("PATH must be set for the child process")?,
        )
        .env("HOME", dir.join("home"))
        .env("XDG_CONFIG_HOME", dir.join("xdg-config-home"))
        .env("XDG_CONFIG_DIRS", dir.join("xdg-config-dirs"))
        .args(args);
    for (name, value) in envs {
        command.env(name, value);
    }
    for name in [
        "PG_PASSWORD",
        "PG_EMBEDDED_WORKER",
        "POSTGRESQL_RELEASES_URL",
    ] {
        forward(&mut command, name);
    }
    Ok(command.output()?)
}

/// Scenario: a malformed `ER_SNAPSHOTS_SKIP_SVG` value reaches the loader.
///
/// Invariant: the binary fails before generation and names the malformed
/// boolean, rather than silently falling back to the default.
#[test]
fn a_malformed_skip_svg_environment_value_fails_the_binary() -> TestResult {
    let dir = tempfile::tempdir()?;
    let output = run_binary(
        dir.path(),
        &[],
        &[("ER_SNAPSHOTS_SKIP_SVG", OsStr::new("not-a-boolean"))],
    )?;

    assert_eq!(
        output.status.code(),
        Some(1),
        "a configuration failure must exit with the standard failure code, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.is_empty(),
        "a configuration failure must not write to stdout, got: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
    assert!(
        stderr.contains("skip_svg") || stderr.contains("invalid type"),
        "the failure must describe the malformed skip_svg value, got: {stderr}"
    );
    Ok(())
}

/// Scenario: the binary generates a snapshot against its embedded database.
///
/// Invariant: the process exits successfully, reports the written Mermaid
/// path on stdout, writes the snapshot file, and honours `--skip-svg` by not
/// writing an SVG. The embedded cluster is the binary's own production path;
/// an environment that cannot start it skips the case only when
/// `SKIP_TEST_CLUSTER` opts out, mirroring the other cluster-backed suites.
#[test]
fn the_binary_writes_a_mermaid_snapshot_for_an_embedded_database() -> TestResult {
    let dir = tempfile::tempdir()?;
    let output_dir = dir.path().join("er");
    let output = run_binary(
        dir.path(),
        &[
            OsStr::new("--output-dir"),
            output_dir.as_os_str(),
            OsStr::new("--skip-svg"),
        ],
        &[],
    )?;
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !output.status.success() && stderr.contains("embedded postgres setup failed") {
        let _skipped: Option<()> =
            support::cluster_skip::handle_cluster_setup_failure(stderr.trim());
        return Ok(());
    }

    assert!(
        output.status.success(),
        "a valid configuration must generate a snapshot, stderr: {stderr}"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Wrote Mermaid snapshot"),
        "the successful run must report the written snapshot, got: {stdout}"
    );
    assert!(
        !stderr.lines().any(|line| line.starts_with("Error:")),
        "a successful run must not emit failure diagnostics on stderr, got: {stderr}"
    );
    let mermaid = output_dir.join("schema-baseline.mmd");
    assert!(
        mermaid.is_file(),
        "the run must write {}",
        mermaid.display()
    );
    assert!(
        !output_dir.join("schema-baseline.svg").exists(),
        "--skip-svg must not write an SVG snapshot"
    );
    Ok(())
}

/// Scenario: the environment requests SVG rendering while the flag disables it.
///
/// Invariant: an explicit `--skip-svg=false` outranks
/// `ER_SNAPSHOTS_SKIP_SVG=true`, so the SVG decision reaches `main`. A success
/// writes the SVG; a missing renderer fails with a renderer diagnostic instead
/// of silently skipping, which still proves the decision was `render`.
#[test]
fn an_explicit_false_skip_svg_flag_overrides_a_true_environment_value() -> TestResult {
    let dir = tempfile::tempdir()?;
    let output_dir = dir.path().join("er");
    let output = run_binary(
        dir.path(),
        &[
            OsStr::new("--output-dir"),
            output_dir.as_os_str(),
            OsStr::new("--skip-svg=false"),
        ],
        &[("ER_SNAPSHOTS_SKIP_SVG", OsStr::new("true"))],
    )?;
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !output.status.success() && stderr.contains("embedded postgres setup failed") {
        let _skipped: Option<()> =
            support::cluster_skip::handle_cluster_setup_failure(stderr.trim());
        return Ok(());
    }

    if output.status.success() {
        let svg = output_dir.join("schema-baseline.svg");
        assert!(
            svg.is_file(),
            "the explicit false flag must render an SVG, got none in {}",
            output_dir.display()
        );
    } else {
        assert!(
            stderr.contains("renderer command"),
            "the failure must come from the renderer, proving the SVG decision reached main; stderr: {stderr}"
        );
    }
    Ok(())
}
