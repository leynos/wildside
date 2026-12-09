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

use super::{log_filter, report_invalid_rust_log};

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

/// Render the events emitted by `emit` under `filter` into a string.
fn render(filter: EnvFilter, emit: impl FnOnce()) -> String {
    let buffer = SharedBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .with_writer(buffer.clone())
        .finish();
    with_default(subscriber, emit);
    let bytes = buffer
        .0
        .lock()
        .expect("the log buffer must not be poisoned")
        .clone();
    String::from_utf8(bytes).expect("log output must be UTF-8")
}

/// The visibility a case expects from the selected filter.
#[derive(Debug, Clone, Copy)]
enum Expected {
    /// The default filter: configuration warnings only.
    Default,
    /// An `info` filter: every emitted event is visible.
    Info,
    /// An `error` filter: nothing emitted here is visible.
    ErrorOnly,
}

impl Expected {
    /// Return the expected `(configuration, unrelated warning, info)` flags.
    const fn flags(self) -> (bool, bool, bool) {
        match self {
            Self::Default => (true, false, false),
            Self::Info => (true, true, true),
            Self::ErrorOnly => (false, false, false),
        }
    }
}

/// One `RUST_LOG` case: the supplied value, expected visibility, and validity.
#[derive(Debug, Clone, Copy)]
struct LogFilterCase {
    rust_log: Option<&'static str>,
    expected: Expected,
    is_valid: bool,
}

impl LogFilterCase {
    /// Build one case.
    const fn new(rust_log: Option<&'static str>, expected: Expected, is_valid: bool) -> Self {
        Self {
            rust_log,
            expected,
            is_valid,
        }
    }
}

/// Emit the three events the visibility cases assert.
fn emit_visibility_events() {
    tracing::warn!(
        target: "backend::example_data::config",
        "deferred discovery failure"
    );
    tracing::warn!(target: "backend::inbound::http", "unrelated warning");
    tracing::info!(target: "backend::inbound::http", "unrelated info");
}

/// Scenario: `RUST_LOG` is unset, empty, blank, malformed, informational, or
/// error-only.
///
/// Invariant: the default keeps the configuration warning visible while
/// hiding unrelated events; an explicit value replaces the default, with
/// surrounding whitespace trimmed; a malformed value falls back to the
/// default instead of silently disabling every directive.
#[rstest]
#[case::unset(LogFilterCase::new(None, Expected::Default, true))]
#[case::empty(LogFilterCase::new(Some(""), Expected::Default, true))]
#[case::whitespace(LogFilterCase::new(Some("   "), Expected::Default, true))]
#[case::trimmed_info(LogFilterCase::new(Some(" info "), Expected::Info, true))]
#[case::error_only(LogFilterCase::new(Some("error"), Expected::ErrorOnly, true))]
#[case::malformed(LogFilterCase::new(Some("foo=notalevel"), Expected::Default, false))]
fn log_filter_selection(#[case] case: LogFilterCase) {
    let LogFilterCase {
        rust_log,
        expected,
        is_valid,
    } = case;
    let (filter, parse_error) = log_filter(rust_log);
    assert_eq!(
        parse_error.is_none(),
        is_valid,
        "RUST_LOG validity for {rust_log:?}"
    );
    let output = render(filter, || {
        emit_visibility_events();
        report_invalid_rust_log(rust_log, parse_error.as_deref());
    });
    assert_eq!(
        output.contains("invalid RUST_LOG"),
        !is_valid,
        "fallback diagnostic presence for {rust_log:?}"
    );
    let (config_warning_visible, unrelated_warning_visible, unrelated_info_visible) =
        expected.flags();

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

/// Scenario: `RUST_LOG` is malformed.
///
/// Invariant: the fallback default is selected and the misconfiguration is
/// reported at error level through the real subscriber.
#[test]
fn a_malformed_rust_log_is_reported_under_the_default_filter() {
    let (filter, parse_error) = log_filter(Some("foo=notalevel"));
    let parse_error = parse_error.expect("the malformed value must fail to parse");

    let output = render(filter, || {
        report_invalid_rust_log(Some("foo=notalevel"), Some(&parse_error));
    });
    let events = output
        .lines()
        .map(serde_json::from_str::<serde_json::Value>)
        .collect::<Result<Vec<_>, _>>()
        .expect("every log line must be JSON");
    let event = events
        .iter()
        .find(|event| {
            event["fields"]["message"].as_str()
                == Some("invalid RUST_LOG; using the default filter")
        })
        .expect("the diagnostic event must be rendered");

    assert_eq!(
        event["fields"]["parse_error"].as_str(),
        Some(parse_error.as_str()),
        "the diagnostic must carry the parse error"
    );
    assert_eq!(
        event["fields"]["rust_log"].as_str(),
        Some("foo=notalevel"),
        "the diagnostic must carry the supplied value"
    );
}
