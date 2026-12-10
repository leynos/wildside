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
use std::io::Write;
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

#[path = "support/er_snapshots_skip.rs"]
mod skip;

use skip::{RunOutcome, apply_generation_policy};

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

/// Apply the skip policy to a recorded run and assert the marker was written.
///
/// Returns `true` when the run skipped because the embedded cluster is
/// unavailable. The `writer` is injected so a test can assert the emitted
/// marker; production callers pass the process's standard error.
fn policy_for_run(output: &Output, may_skip_cluster: bool, writer: &mut dyn Write) -> RunOutcome {
    let stderr = String::from_utf8_lossy(&output.stderr);
    apply_generation_policy(output.status.success(), &stderr, may_skip_cluster, writer)
}

/// Run the no-SVG generation through `run` and apply the skip policy.
///
/// Returns `true` when the run skipped because the embedded cluster is
/// unavailable. The injected `run` lets a test drive a recorded cluster
/// failure without a live cluster; the injected `writer` lets it assert the
/// emitted marker.
fn assert_no_svg_generation_with(
    dir: &Path,
    may_skip_cluster: bool,
    writer: &mut dyn Write,
    run: impl FnOnce() -> TestResult<Output>,
) -> TestResult<bool> {
    let output_dir = dir.join("er");
    let output = run()?;
    let outcome = policy_for_run(&output, may_skip_cluster, writer);
    if outcome == RunOutcome::SkippedCluster {
        return Ok(true);
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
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
    Ok(false)
}

/// The two live generation cases the executable boundary test drives.
#[derive(Clone, Copy)]
enum LiveCase {
    /// The Mermaid-only run, selected by `--skip-svg`.
    NoSvg,
    /// The SVG run, selected by `--skip-svg=false` against a true environment.
    Svg,
}

/// Run the SVG generation through `run` and apply the skip policy.
///
/// The explicit false flag must outrank the environment and render the SVG.
/// The renderer `merman-cli` is a repository tool, so the run requires it to be
/// installed; there is no silent local pass for this precedence case. Returns
/// `true` when the embedded cluster was unavailable and the run skipped.
fn assert_svg_generation_with(
    dir: &Path,
    may_skip_cluster: bool,
    writer: &mut dyn Write,
    run: impl FnOnce() -> TestResult<Output>,
) -> TestResult<bool> {
    let output_dir = dir.join("er-with-svg");
    let output = run()?;
    let outcome = policy_for_run(&output, may_skip_cluster, writer);
    if outcome == RunOutcome::SkippedCluster {
        return Ok(true);
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the explicit false flag must render an SVG, stderr: {stderr}"
    );
    let svg = output_dir.join("schema-baseline.svg");
    assert!(
        svg.is_file(),
        "the explicit false flag must write {}, got none",
        svg.display()
    );
    Ok(false)
}

/// Run one live generation case through the matching assertion helper.
///
/// Returns `true` when the run skipped because the embedded cluster is
/// unavailable, so the caller can stop before the SVG run starts.
fn assert_live_generation(dir: &Path, case: LiveCase) -> TestResult<bool> {
    let (suffix, flag) = match case {
        LiveCase::NoSvg => ("er", "--skip-svg"),
        LiveCase::Svg => ("er-with-svg", "--skip-svg=false"),
    };
    let output_dir = dir.join(suffix);
    let args = [
        OsStr::new("--output-dir"),
        output_dir.as_os_str(),
        OsStr::new(flag),
    ];
    let may_skip_cluster = support::cluster_skip::should_skip_test_cluster();
    let mut stderr = std::io::stderr();
    match case {
        LiveCase::NoSvg => {
            assert_no_svg_generation_with(dir, may_skip_cluster, &mut stderr, || {
                run_binary(dir, &args, &[])
            })
        }
        LiveCase::Svg => {
            let envs = [("ER_SNAPSHOTS_SKIP_SVG", OsStr::new("true"))];
            assert_svg_generation_with(dir, may_skip_cluster, &mut stderr, || {
                run_binary(dir, &args, &envs)
            })
        }
    }
}

/// Run the Mermaid-only generation, then the SVG run unless the first skipped.
///
/// The first run reports a cluster skip so the SVG run never starts against a
/// cluster that is known to be unavailable; the injected closures make that
/// control flow testable without a live cluster.
fn run_generations(
    dir: &Path,
    no_svg: impl FnOnce(&Path) -> TestResult<bool>,
    svg: impl FnOnce(&Path) -> TestResult<bool>,
) -> TestResult {
    if no_svg(dir)? {
        return Ok(());
    }
    svg(dir).map(|_| ())
}

/// Scenario: the binary generates snapshots against its embedded database.
///
/// Invariant: the Mermaid-only run succeeds and writes no SVG; the second run
/// proves `--skip-svg=false` outranks a true environment value and renders the
/// SVG. The runs are sequential so only one embedded cluster starts at a time;
/// an environment that cannot start either skips both only when
/// `SKIP_TEST_CLUSTER` opts out.
#[test]
fn the_binary_writes_a_mermaid_snapshot_for_an_embedded_database() -> TestResult {
    let dir = tempfile::tempdir()?;
    run_generations(
        dir.path(),
        |path| assert_live_generation(path, LiveCase::NoSvg),
        |path| assert_live_generation(path, LiveCase::Svg),
    )
}

/// Build a recorded embedded-cluster setup failure.
#[cfg(unix)]
fn cluster_failure_output() -> Output {
    use std::os::unix::process::ExitStatusExt;

    Output {
        status: std::process::ExitStatus::from_raw(1),
        stdout: Vec::new(),
        stderr: b"embedded postgres setup failed: test".to_vec(),
    }
}

/// Scenario: the first generation skips because the cluster is unavailable.
///
/// Invariant: the real no-SVG classifier and policy report the skip through
/// the reporter, the emitted message carries the marker, and the SVG run does
/// not start.
#[cfg(unix)]
#[test]
fn a_first_run_skip_prevents_the_svg_run() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut is_svg_called = false;
    run_generations(
        dir.path(),
        |path| {
            let mut reported = Vec::new();
            let skipped = assert_no_svg_generation_with(path, true, &mut reported, || {
                Ok(cluster_failure_output())
            })?;
            let reported = String::from_utf8_lossy(&reported);
            assert!(
                skipped,
                "a permitted cluster failure must skip the no-SVG run"
            );
            assert!(
                reported.contains("SKIP-TEST-CLUSTER:"),
                "the no-SVG skip must emit the suite marker, got: {reported}"
            );
            Ok(true)
        },
        |_| {
            is_svg_called = true;
            Ok(false)
        },
    )?;
    assert!(
        !is_svg_called,
        "the SVG run must not start after the first run skipped"
    );
    Ok(())
}

/// Scenario: the SVG generation skips because the cluster is unavailable.
///
/// Invariant: the real SVG classifier and policy report the skip through the
/// reporter, the emitted message carries the marker, and no SVG is required.
#[cfg(unix)]
#[test]
fn an_svg_run_skip_is_reported() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut reported = Vec::new();
    let skipped = assert_svg_generation_with(dir.path(), true, &mut reported, || {
        Ok(cluster_failure_output())
    })?;
    let reported = String::from_utf8_lossy(&reported);

    assert!(skipped, "a permitted cluster failure must skip the SVG run");
    assert!(
        reported.contains("SKIP-TEST-CLUSTER:"),
        "the SVG skip must emit the suite marker, got: {reported}"
    );
    let svg = dir.path().join("er-with-svg").join("schema-baseline.svg");
    assert!(
        !svg.exists(),
        "a skipped SVG run must not leave {}, got one",
        svg.display()
    );
    Ok(())
}
