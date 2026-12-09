//! Tests for the application's default log filter.
//!
//! The binary builds its subscriber from `RUST_LOG`, defaulting to an
//! ERROR-only configuration plus configuration-loader warnings. These tests
//! drive the real `fmt` subscriber with a shared buffer, so the filter's
//! observable effect is asserted rather than its internal directives.

use std::io;
use std::sync::{Arc, Mutex};

use rstest::rstest;
use tracing::subscriber::with_default;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

use super::log_filter;

/// A writer that keeps rendered log lines in a shared buffer.
#[derive(Clone, Default)]
struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

impl io::Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .expect("the log buffer must not be poisoned")
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for SharedBuffer {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// Render the events emitted under `filter` into a string.
fn render(filter: EnvFilter) -> String {
    let buffer = SharedBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .with_writer(buffer.clone())
        .finish();
    with_default(subscriber, || {
        tracing::warn!(
            target: "backend::example_data::config",
            "deferred discovery failure"
        );
        tracing::warn!(target: "backend::inbound::http", "unrelated warning");
        tracing::info!(target: "backend::inbound::http", "unrelated info");
    });
    let bytes = buffer
        .0
        .lock()
        .expect("the log buffer must not be poisoned")
        .clone();
    String::from_utf8(bytes).expect("log output must be UTF-8")
}

/// Scenario: `RUST_LOG` is unset, empty, blank, malformed, informational, or
/// error-only.
///
/// Invariant: the default keeps the configuration warning visible while
/// hiding unrelated events; an explicit value replaces the default, with
/// surrounding whitespace trimmed; a malformed value falls back to the
/// default instead of silently disabling every directive.
#[rstest]
#[case::unset(None, true, false, false, true)]
#[case::empty(Some(""), true, false, false, true)]
#[case::whitespace(Some("   "), true, false, false, true)]
#[case::trimmed_info(Some(" info "), true, true, true, true)]
#[case::error_only(Some("error"), false, false, false, true)]
#[case::malformed(Some("foo=notalevel"), true, false, false, false)]
fn log_filter_selection(
    #[case] rust_log: Option<&str>,
    #[case] config_warning_visible: bool,
    #[case] unrelated_warning_visible: bool,
    #[case] unrelated_info_visible: bool,
    #[case] is_valid: bool,
) {
    let (filter, is_rust_log_valid) = log_filter(rust_log);
    assert_eq!(
        is_rust_log_valid, is_valid,
        "RUST_LOG validity for {rust_log:?}"
    );
    let output = render(filter);

    assert_eq!(
        output.contains("deferred discovery failure"),
        config_warning_visible,
        "configuration warning visibility for RUST_LOG={rust_log:?}, got: {output}"
    );
    assert_eq!(
        output.contains("unrelated warning"),
        unrelated_warning_visible,
        "unrelated warning visibility for RUST_LOG={rust_log:?}, got: {output}"
    );
    assert_eq!(
        output.contains("unrelated info"),
        unrelated_info_visible,
        "unrelated info visibility for RUST_LOG={rust_log:?}, got: {output}"
    );
}
