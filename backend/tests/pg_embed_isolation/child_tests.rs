//! Test the real shared-cluster composition in isolated child processes.

use super::TestResult;
use cap_std::{ambient_authority, fs::Dir};
use std::process::{Command, Output};

/// Test invoked in a child with no worker on PATH or in the environment.
#[derive(Clone, Copy)]
struct ChildTest(&'static str);

impl ChildTest {
    const REPRESENTATIVE: Self = Self("shared_cluster_accepts_the_utc_timezone");
    const FIXTURE_BACKED: Self = Self("fixture_backed_test_bootstraps_the_shared_cluster");
}

/// Runs one named test from this binary in a child with no worker on PATH or
/// in the environment.
fn run_child_test_without_worker(
    child_test: ChildTest,
    releases: Option<&str>,
) -> TestResult<Output> {
    let dir = tempfile::tempdir()?;
    let empty_path = dir.path().join("empty-bin");
    let home = dir.path().join("home");
    let embed_root = dir.path().join("embed-root");
    let cache_dir = dir.path().join("binary-cache");
    for path in [&empty_path, &home, &embed_root, &cache_dir] {
        Dir::create_ambient_dir_all(path, ambient_authority())?;
    }
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["--exact", child_test.0, "--nocapture"])
        .env_clear()
        .env("PATH", empty_path)
        .env("HOME", home)
        .env("PG_EMBED_ROOT", embed_root)
        .env("PG_BINARY_CACHE_DIR", cache_dir)
        .env("PG_VERSION_REQ", "=16.10.0");
    if let Some(value) = releases {
        command.env("POSTGRESQL_RELEASES_URL", value);
    }
    let output = command.output()?;
    Ok(output)
}

fn assert_missing_worker_failure(output: &Output, child_test: ChildTest) {
    let test_name = child_test.0;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "{test_name} must fail when no pg_worker is available, stderr: {stderr}"
    );
    assert!(
        stderr.contains("Test cluster setup failed"),
        "{test_name} must report a cluster setup failure, got: {stderr}"
    );
    assert!(
        stderr.contains("pg_worker") || stderr.contains("PG_EMBEDDED_WORKER"),
        "{test_name} failure must name the missing worker, got: {stderr}"
    );
    assert!(
        !stderr.contains("running 0 tests"),
        "{test_name} must actually execute in the child process, got: {stderr}"
    );
}

#[test]
fn missing_worker_fails_the_representative_postgres_test() -> TestResult {
    let child_test = ChildTest::REPRESENTATIVE;
    let output = run_child_test_without_worker(child_test, None)?;
    assert_missing_worker_failure(&output, child_test);
    Ok(())
}

#[test]
fn missing_worker_fails_the_fixture_backed_test() -> TestResult {
    let child_test = ChildTest::FIXTURE_BACKED;
    let output = run_child_test_without_worker(child_test, None)?;
    assert_missing_worker_failure(&output, child_test);
    Ok(())
}

/// The explicit constructor validates the mirror before worker discovery.
/// Falling back to the ambient constructor would report a missing worker.
#[test]
fn rejects_blank_release_mirror_before_worker_discovery() -> TestResult {
    let output = run_child_test_without_worker(ChildTest::REPRESENTATIVE, Some(" "))?;
    assert!(
        !output.status.success(),
        "blank release mirror must not start a cluster"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("releases URL must not be empty"),
        "pgtestkit must receive and validate the supplied mirror"
    );
    Ok(())
}
