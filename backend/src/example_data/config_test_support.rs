//! Shared hermetic fixtures for the example data configuration tests.
//!
//! The helpers inject a `MapEnv` into discovery and into the production
//! environment-provider builder, so the tests exercise the real composition
//! without reading or changing the process environment. `config.rs` includes
//! this module through `#[path = "config_test_support.rs"]`;
//! `config_tests.rs`, `config_discovery_tests.rs`, and `config_env_tests.rs`
//! consume it.

use std::error::Error as StdError;
use std::sync::Arc;

use cap_std::{ambient_authority, fs::Dir};
use ortho_config::figment::providers::Serialized;
use ortho_config::{CsvEnv, MapEnv, OrthoMergeExt, SharedEnvSource};
use serde_json::Value;
use tempfile::TempDir;

use super::*;

/// Result type for tests that exercise fallible helpers.
pub(super) type TestResult<T = ()> = Result<T, Box<dyn StdError>>;

/// Build an injected discovery environment that cannot read host configuration
/// directories or a host home directory.
///
/// A `MapEnv` already reports no home fallback. Naming the XDG variables and
/// the temporary working directory keeps automatic discovery inside the test's
/// own directory.
pub(super) fn hermetic_env(dir: &TempDir) -> MapEnv {
    MapEnv::new()
        .with_current_dir(dir.path())
        .with_var("XDG_CONFIG_HOME", dir.path().join("xdg-config-home"))
        .with_var("XDG_CONFIG_DIRS", dir.path().join("xdg-config-dirs"))
        .with_var("HOME", dir.path().join("home"))
}

/// Build the discovery source for a test.
pub(super) fn hermetic_discovery(dir: &TempDir) -> SharedEnvSource {
    Arc::new(hermetic_env(dir))
}

/// Load the settings from an explicit environment layer and a hermetic
/// discovery source.
pub(super) fn load_with_env_layer(
    env_layer: Value,
    discovery: SharedEnvSource,
) -> Result<ExampleDataSettings, Arc<ortho_config::OrthoError>> {
    ExampleDataSettings::load_with_sources(Serialized::defaults(env_layer), discovery)
}

/// Write the discovered dotfile into `dir`.
pub(super) fn write_dotfile(dir: &TempDir, contents: &str) -> TestResult {
    let handle = Dir::open_ambient_dir(dir.path(), ambient_authority())?;
    handle.write(DOTFILE_NAME, contents)?;
    Ok(())
}

/// Write one named configuration file into `dir` and return its path.
pub(super) fn write_config_file(dir: &TempDir, name: &str, contents: &str) -> TestResult<PathBuf> {
    let handle = Dir::open_ambient_dir(dir.path(), ambient_authority())?;
    handle.write(name, contents)?;
    Ok(dir.path().join(name))
}

/// Write one configuration file at a directory-relative path, creating parent
/// directories.
///
/// Automatic candidates live under the XDG directories pinned by
/// [`hermetic_env`], so a test needs to plant a file below a nested path
/// without touching the host.
pub(super) fn write_nested_config_file(
    dir: &TempDir,
    relative: &str,
    contents: &str,
) -> TestResult {
    let handle = Dir::open_ambient_dir(dir.path(), ambient_authority())?;
    if let Some(parent) = std::path::Path::new(relative).parent() {
        handle.create_dir_all(parent)?;
    }
    handle.write(relative, contents)?;
    Ok(())
}

/// Build the production environment provider over an injected `MapEnv`.
pub(super) fn injected_env_provider(env: MapEnv) -> CsvEnv {
    super::env::env_provider(Arc::new(env))
}

/// Extract the environment layer produced by the real `CsvEnv` provider.
pub(super) fn csv_env_layer(env: MapEnv) -> ortho_config::OrthoResult<Value> {
    Figment::from(injected_env_provider(env))
        .extract::<Value>()
        .into_ortho_merge()
}
