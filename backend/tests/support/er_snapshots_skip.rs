//! Cluster-skip classification and policy for the `er-snapshots` CLI tests.
//!
//! The classifier is pure, so the skip policy is exercised without a live
//! cluster. A permitted skip is written through the reporter the generation
//! helpers use, and the caller injects the writer, so a test can prove the
//! emitted message carries the `SKIP-TEST-CLUSTER` marker. A cluster failure
//! with skipping disallowed delegates to the shared `cluster_skip` policy
//! point, which panics.

use std::io::Write;

use rstest::rstest;

use super::support::cluster_skip;

/// Classification of a generation run's raw outcome.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum GenerationFailure {
    /// The run succeeded.
    Succeeded,
    /// The embedded cluster could not start and the suite may skip it.
    ClusterSkipped,
    /// The embedded cluster could not start and skipping is not permitted.
    ClusterUnavailable,
    /// Any other failure.
    Other,
}

/// Classify a generation run from its exit status and stderr.
pub(super) fn classify_generation_failure(
    is_success: bool,
    stderr: &str,
    may_skip_cluster: bool,
) -> GenerationFailure {
    if is_success {
        return GenerationFailure::Succeeded;
    }
    if stderr.contains("embedded postgres setup failed") {
        return if may_skip_cluster {
            GenerationFailure::ClusterSkipped
        } else {
            GenerationFailure::ClusterUnavailable
        };
    }
    GenerationFailure::Other
}

/// Outcome of a generation run after the cluster-skip policy is applied.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum RunOutcome {
    /// The run completed or failed for a non-cluster reason.
    Completed,
    /// The embedded cluster was unavailable and the suite skipped the run.
    SkippedCluster,
}

/// Format the suite's cluster-skip marker.
pub(super) fn skip_marker(reason: &str) -> String {
    format!("SKIP-TEST-CLUSTER: {reason}")
}

/// Write a permitted cluster skip through `writer`.
///
/// The generation helpers pass the process's standard error, and tests pass a
/// buffer, so both exercise the same reporter and the marker content is
/// asserted rather than assumed.
pub(super) fn report_skip(writer: &mut dyn Write, reason: &str) {
    let marker = skip_marker(reason);
    // Mirror `eprintln!`: a broken test log must not mask the skip itself.
    let _ = writeln!(writer, "{marker}");
}

/// Apply the cluster-skip policy to a classified run.
///
/// A skip is reported through `writer` and returned as a distinct outcome; a
/// cluster failure with skipping disallowed goes through the shared policy
/// point, which panics.
pub(super) fn apply_generation_policy(
    is_success: bool,
    stderr: &str,
    may_skip_cluster: bool,
    writer: &mut dyn Write,
) -> RunOutcome {
    match classify_generation_failure(is_success, stderr, may_skip_cluster) {
        GenerationFailure::ClusterSkipped => {
            report_skip(writer, stderr);
            RunOutcome::SkippedCluster
        }
        GenerationFailure::ClusterUnavailable => {
            let _skipped: Option<()> = cluster_skip::handle_cluster_setup_failure(stderr.trim());
            RunOutcome::Completed
        }
        GenerationFailure::Succeeded | GenerationFailure::Other => RunOutcome::Completed,
    }
}

/// Scenario: a permitted cluster failure is handled.
///
/// Invariant: the policy reports the skip through the injected writer and
/// returns the distinct skip outcome, and the emitted message carries the
/// suite prefix and the failure reason.
#[test]
fn a_cluster_skip_reports_the_marker() {
    let mut reported = Vec::new();
    let outcome = apply_generation_policy(
        false,
        "embedded postgres setup failed: test",
        true,
        &mut reported,
    );
    let reported = String::from_utf8_lossy(&reported);

    assert_eq!(
        outcome,
        RunOutcome::SkippedCluster,
        "a permitted cluster failure must be reported as a skip"
    );
    assert!(
        reported.contains("SKIP-TEST-CLUSTER:"),
        "the emitted message must carry the suite prefix, got: {reported}"
    );
    assert!(
        reported.contains("embedded postgres setup failed"),
        "the emitted message must carry the cluster failure, got: {reported}"
    );
}

/// Scenario: a cluster failure with skipping disallowed.
///
/// Invariant: the shared policy panics instead of reporting a skip.
#[test]
fn a_cluster_failure_without_skipping_fails() {
    if cluster_skip::should_skip_test_cluster() {
        return;
    }

    let outcome = std::panic::catch_unwind(|| {
        apply_generation_policy(
            false,
            "embedded postgres setup failed: test",
            false,
            &mut std::io::sink(),
        )
    });
    assert!(
        outcome.is_err(),
        "a cluster failure with skipping disallowed must fail"
    );
}

/// Scenario: a generation run's raw outcome is classified.
///
/// Invariant: only an embedded-cluster setup failure can skip, and only when
/// the suite permits skipping; every other failure is fatal.
#[rstest]
#[case::success(true, "", true, GenerationFailure::Succeeded)]
#[case::cluster_skip(
    false,
    "embedded postgres setup failed: test",
    true,
    GenerationFailure::ClusterSkipped
)]
#[case::cluster_fatal(
    false,
    "embedded postgres setup failed: test",
    false,
    GenerationFailure::ClusterUnavailable
)]
#[case::other(
    false,
    "renderer command 'merman-cli' failed",
    true,
    GenerationFailure::Other
)]
fn generation_failure_classification(
    #[case] is_success: bool,
    #[case] stderr: &str,
    #[case] may_skip_cluster: bool,
    #[case] expected: GenerationFailure,
) {
    assert_eq!(
        classify_generation_failure(is_success, stderr, may_skip_cluster),
        expected,
        "classification for success={is_success}, stderr={stderr:?}, \
         may_skip={may_skip_cluster}"
    );
}
