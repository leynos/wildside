//! The `EXAMPLE_DATA_` environment provider and its process-backed twin.
//!
//! Production passes the process-backed scan source; tests pass a `MapEnv`.
//! Sharing this builder keeps the prefix, case normalization, and `__`
//! nesting under the same code the tests exercise (#464, #653).

use ortho_config::{CsvEnv, SharedScanEnvSource, process_scan_env_source};

use super::ENV_PREFIX;

/// Build the `EXAMPLE_DATA_` environment provider over `source`.
pub(super) fn env_provider(source: SharedScanEnvSource) -> CsvEnv {
    CsvEnv::prefixed(ENV_PREFIX)
        .uppercase(true)
        .split("__")
        .with_source(source)
}

/// The process-backed `EXAMPLE_DATA_` environment provider.
pub(super) fn process_env_provider() -> CsvEnv {
    env_provider(process_scan_env_source())
}
