//! Tests for the application's default log filter.
//!
//! The binary builds its subscriber from `RUST_LOG`, defaulting to an
//! ERROR-only configuration plus configuration-loader warnings. These tests
//! drive the real `fmt` subscriber with a shared buffer, so the filter's
//! observable effect is asserted rather than its internal directives.

use std::io;
use std::sync::{Arc, Mutex};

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

/// Scenario: `RUST_LOG` is unset.
///
/// Invariant: a deferred discovery warning from the configuration loader is
/// rendered, while an unrelated warning at the same level stays filtered.
#[test]
fn the_default_filter_keeps_configuration_warnings_visible() {
    let output = render(log_filter(None), || {
        tracing::warn!(
            target: "backend::example_data::config",
            "deferred discovery failure"
        );
        tracing::warn!(target: "backend::inbound::http", "unrelated warning");
    });

    assert!(
        output.contains("deferred discovery failure"),
        "the default filter must keep configuration warnings visible, got: {output}"
    );
    assert!(
        !output.contains("unrelated warning"),
        "the default filter must keep the historical error-only level elsewhere, got: {output}"
    );
}

/// Scenario: `RUST_LOG` is explicitly restrictive.
///
/// Invariant: an explicit filter replaces the default, so the configuration
/// warning is hidden when the operator asks for errors only.
#[test]
fn an_explicit_filter_replaces_the_default() {
    let output = render(log_filter(Some("error")), || {
        tracing::warn!(
            target: "backend::example_data::config",
            "deferred discovery failure"
        );
    });

    assert!(
        !output.contains("deferred discovery failure"),
        "an explicit RUST_LOG must replace the default filter, got: {output}"
    );
}
