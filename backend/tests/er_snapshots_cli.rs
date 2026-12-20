//! Public-boundary tests for the `er-snapshots` executable.
//!
//! Each case runs the compiled binary as its own process, so exit status,
//! stdout and stderr are observed at the same boundary an operator uses. One
//! case drives a malformed environment value and expects the configuration
//! failure that stops the process before generation; the other drives the
//! successful generation path against the binary's embedded PostgreSQL
//! cluster and checks the written artefacts. The child environment is built
//! explicitly from a cleared base, so no ambient `ER_SNAPSHOTS_*` value can
//! decide an outcome. The runner's PostgreSQL settings, including its binary
//! cache and embedded root paths, are forwarded explicitly so the child uses
//! the same verified environment as its parent.

#[cfg(unix)]
use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Output};

#[cfg(unix)]
use cap_std::ambient_authority;
#[cfg(unix)]
use cap_std::fs::{Dir, Permissions, PermissionsExt};

mod support {
    //! Minimal view of the shared test helpers.
    //!
    //! Only the process-environment reader is pulled in. The full `support`
    //! module also re-exports a PostgreSQL error formatter, which this binary
    //! never calls; under the workspace's `-D dead-code` it would fail the
    //! build.

    #[path = "test_env.rs"]
    mod test_env;

    pub use test_env::process_env;
}

type TestResult<T = ()> = Result<T, Box<dyn StdError>>;

/// PostgreSQL settings the embedded cluster reads from the runner.
///
/// The child environment is cleared, so every setting that selects the worker,
/// password, version pin, release source, cache or data root has to cross the
/// boundary explicitly. Forwarding the cache and root paths keeps a test run's
/// fresh-cache or isolated-root configuration intact in the child.
const FORWARDED_PG_ENVIRONMENT: &[&str] = &[
    "PG_PASSWORD",
    "PG_EMBEDDED_WORKER",
    "PG_VERSION_REQ",
    "POSTGRESQL_RELEASES_URL",
    "PG_BINARY_CACHE_DIR",
    "PG_EMBED_ROOT",
    "PG_RUNTIME_DIR",
    "PG_DATA_DIR",
    "PG_SHUTDOWN_TIMEOUT_SECS",
    "PG_EMBED_ORPHAN_WATCHER",
    "PG_EMBED_DURABLE",
    "PG_TEST_BACKEND",
];

/// Forward one variable from the injected reader to the child when it is set.
fn forward(command: &mut Command, name: &str, read_env: &dyn Fn(&str) -> Option<String>) {
    if let Some(value) = read_env(name) {
        command.env(name, value);
    }
}

/// Run the compiled binary with a cleared, hermetically configured
/// environment, reading forwarded values from `read_env`.
///
/// `HOME` and the XDG variables point into `dir`, so configuration discovery
/// cannot read the host. `args` and `envs` are supplied per case.
fn run_binary_with_env(
    dir: &Path,
    args: &[&OsStr],
    envs: &[(&str, &OsStr)],
    read_env: &dyn Fn(&str) -> Option<String>,
) -> TestResult<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_er-snapshots"));
    command
        .current_dir(dir)
        .env_clear()
        .env(
            "PATH",
            read_env("PATH").ok_or("PATH must be set for the child process")?,
        )
        .env("HOME", dir.join("home"))
        .env("XDG_CONFIG_HOME", dir.join("xdg-config-home"))
        .env("XDG_CONFIG_DIRS", dir.join("xdg-config-dirs"))
        .args(args);
    for (name, value) in envs {
        command.env(name, value);
    }
    for name in FORWARDED_PG_ENVIRONMENT {
        forward(&mut command, name, read_env);
    }
    Ok(command.output()?)
}

/// Run the compiled binary with the current process environment as the
/// forwarded source.
fn run_binary(dir: &Path, args: &[&OsStr], envs: &[(&str, &OsStr)]) -> TestResult<Output> {
    let read_env = support::process_env;
    run_binary_with_env(dir, args, envs, &read_env)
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

/// Assert that the no-SVG generation succeeds and writes no SVG.
fn assert_no_svg_generation(output: &Output, output_dir: &Path) -> TestResult {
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
    Ok(())
}

/// Assert that the SVG generation succeeds and writes the SVG.
///
/// The explicit false flag must outrank the environment and render the SVG.
/// The renderer `merman-cli` is a repository tool, so the run requires it to be
/// installed; there is no silent local pass for this precedence case.
fn assert_svg_generation(output: &Output, output_dir: &Path) -> TestResult {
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
    Ok(())
}

/// Scenario: the binary generates snapshots against its embedded database.
///
/// Invariant: the Mermaid-only run succeeds and writes no SVG; the second run
/// proves `--skip-svg=false` outranks a true environment value and renders the
/// SVG. The runs are sequential so only one embedded cluster starts at a time.
/// A cluster setup failure fails this test; there is no skip policy.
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
    assert_no_svg_generation(&output, &output_dir)?;

    let svg_dir = dir.path().join("er-with-svg");
    let envs = [("ER_SNAPSHOTS_SKIP_SVG", OsStr::new("true"))];
    let svg_output = run_binary(
        dir.path(),
        &[
            OsStr::new("--output-dir"),
            svg_dir.as_os_str(),
            OsStr::new("--skip-svg=false"),
        ],
        &envs,
    )?;
    assert_svg_generation(&svg_output, &svg_dir)
}

/// Open the parent directory of `path` as a capability handle with its name.
#[cfg(unix)]
fn open_parent_directory(path: &Path) -> TestResult<(Dir, String)> {
    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path must have a parent directory",
        )
    })?;
    let name = path.file_name().and_then(OsStr::to_str).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path must have a UTF-8 file name",
        )
    })?;
    let dir = Dir::open_ambient_dir(parent, ambient_authority())?;
    Ok((dir, name.to_owned()))
}

/// Write a stub worker that records its inherited PostgreSQL paths and exits.
#[cfg(unix)]
fn write_worker_stub(path: &Path) -> TestResult {
    let script = concat!(
        "#!/bin/sh\n",
        "printf '%s\\n%s\\n' \"${PG_BINARY_CACHE_DIR-}\" ",
        "\"${PG_EMBED_ROOT-}\" > \"${WILDSIDE_TEST_WORKER_LOG}\"\n",
        "exit 42\n",
    );
    let (dir, name) = open_parent_directory(path)?;
    dir.write(name.as_str(), script)?;
    dir.set_permissions(name.as_str(), Permissions::from_mode(0o755))?;
    Ok(())
}

/// Build the minimal forwarded environment for the stub-worker child.
#[cfg(unix)]
fn forwarded_worker_env(
    worker_stub: &Path,
    cache_dir: &Path,
    embed_root: &Path,
) -> BTreeMap<String, String> {
    let mut forwarded = BTreeMap::new();
    if let Some(value) = support::process_env("PATH") {
        forwarded.insert("PATH".to_owned(), value);
    }
    forwarded.insert(
        "PG_PASSWORD".to_owned(),
        support::process_env("PG_PASSWORD").unwrap_or_else(|| "wildside_embedded_test".to_owned()),
    );
    forwarded.insert(
        "PG_EMBEDDED_WORKER".to_owned(),
        worker_stub.to_string_lossy().into_owned(),
    );
    forwarded.insert("PG_VERSION_REQ".to_owned(), "=16.10.0".to_owned());
    forwarded.insert(
        "PG_BINARY_CACHE_DIR".to_owned(),
        cache_dir.to_string_lossy().into_owned(),
    );
    forwarded.insert(
        "PG_EMBED_ROOT".to_owned(),
        embed_root.to_string_lossy().into_owned(),
    );
    forwarded
}

/// Assert the stub worker recorded both forwarded path settings.
#[cfg(unix)]
fn assert_worker_environment(worker_log: &Path, cache_dir: &Path, embed_root: &Path) -> TestResult {
    let (dir, name) = open_parent_directory(worker_log)?;
    let log = dir
        .read_to_string(name.as_str())
        .map_err(|error| format!("worker stub did not record its environment: {error}"))?;
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(
        lines.len(),
        2,
        "the worker stub must record both forwarded paths, got: {log:?}"
    );
    let cache_line = lines
        .first()
        .expect("the worker stub must record PG_BINARY_CACHE_DIR");
    let root_line = lines
        .get(1)
        .expect("the worker stub must record PG_EMBED_ROOT");
    assert_eq!(
        *cache_line,
        cache_dir.to_string_lossy().as_ref(),
        "PG_BINARY_CACHE_DIR must reach the child and its worker"
    );
    assert_eq!(
        *root_line,
        embed_root.to_string_lossy().as_ref(),
        "PG_EMBED_ROOT must reach the child and its worker"
    );
    Ok(())
}

/// Scenario: the runner supplies binary cache and embedded root paths.
///
/// Invariant: both settings reach the child process. A stub worker writes the
/// environment it inherits and exits, so the child fails quickly without
/// starting PostgreSQL or downloading an archive; the parent asserts that the
/// forwarded paths are present in the worker's environment.
#[cfg(unix)]
#[test]
fn forwarded_pgtestkit_paths_reach_the_child_process() -> TestResult {
    let dir = tempfile::tempdir()?;
    let cache_dir = dir.path().join("binary-cache");
    let embed_root = dir.path().join("embed-root");
    let worker_stub = dir.path().join("pg_worker_stub");
    write_worker_stub(&worker_stub)?;
    let forwarded = forwarded_worker_env(&worker_stub, &cache_dir, &embed_root);
    let worker_log = dir.path().join("pg_worker_stub.env");
    let read_env = |name: &str| forwarded.get(name).cloned();
    let output_dir = dir.path().join("er");
    let envs = [("WILDSIDE_TEST_WORKER_LOG", worker_log.as_os_str())];
    let output = run_binary_with_env(
        dir.path(),
        &[
            OsStr::new("--output-dir"),
            output_dir.as_os_str(),
            OsStr::new("--skip-svg"),
        ],
        &envs,
        &read_env,
    )?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "a failing worker stub must fail the child, stderr: {stderr}"
    );
    assert_worker_environment(&worker_log, &cache_dir, &embed_root)
}
