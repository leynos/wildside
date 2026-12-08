//! Load and merge the settings that control example data seeding.
//!
//! [`ExampleDataSettings`] composes built-in defaults, configuration files
//! discovered through `EXAMPLE_DATA_CONFIG_PATH` or `.example_data.toml`, and
//! the `EXAMPLE_DATA_` environment layer. Both the value provider and the
//! discovery source are injected through `compose_layers` and
//! `ExampleDataSettings::load_with_sources`, so tests exercise the real
//! composition without reading or changing the process environment.
//!
//! The sibling `mod.rs` re-exports [`ExampleDataSettings`], and `startup.rs`
//! consumes it. The module includes `config_test_support.rs`,
//! `config_tests.rs`, `config_discovery_tests.rs`, and `config_env_tests.rs`
//! through `#[path]` declarations at the end of the file; those modules share
//! the production provider builder and the alias-supersession rule.
//!
//! A malformed or unreadable automatic candidate is skipped when a later
//! candidate loads, and the deferred failure is logged as a warning so it
//! stays visible (#563).

use std::path::PathBuf;
use std::sync::Arc;

use ortho_config::declarative::{
    LayerComposition, MergeComposer, MergeLayer, merge_value, supersede_alias_spellings,
};
use ortho_config::discovery::{ConfigDiscovery, DiscoveryLayersOutcome};
use ortho_config::figment::{Figment, Provider};
use ortho_config::{
    CsvEnv, OrthoConfig, OrthoError, OrthoJsonMergeExt, OrthoMergeExt, OrthoResult,
    SharedEnvSource, SharedScanEnvSource, process_env_source, process_scan_env_source,
    sanitize_value,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const APP_NAME: &str = "example_data";
const CONFIG_ENV_VAR: &str = "EXAMPLE_DATA_CONFIG_PATH";
const DEFAULT_SEED_NAME: &str = "mossy-owl";
const DOTFILE_NAME: &str = ".example_data.toml";
const ENV_PREFIX: &str = "EXAMPLE_DATA_";

/// Locate the bundled seed registry relative to the current directory.
///
/// Tries `fixtures/` and then `backend/fixtures/` so the binary works whether
/// it runs from the workspace root or from the backend crate.
fn default_registry_path() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let direct = cwd.join("fixtures").join("example-data").join("seeds.json");
    if direct.is_file() {
        return direct;
    }

    let nested = cwd
        .join("backend")
        .join("fixtures")
        .join("example-data")
        .join("seeds.json");
    if nested.is_file() {
        return nested;
    }

    direct
}

/// Configuration values controlling example data seeding at startup.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ExampleDataSettings {
    /// Enable example data seeding on startup.
    #[serde(default)]
    pub is_enabled: bool,
    /// Seed name to load from the registry.
    pub seed_name: Option<String>,
    /// Optional override for the number of users generated.
    #[serde(alias = "user_count")]
    pub count: Option<usize>,
    /// Optional registry path override.
    pub registry_path: Option<PathBuf>,
}

impl ExampleDataSettings {
    /// Report whether example data seeding is enabled.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use backend::example_data::ExampleDataSettings;
    ///
    /// let settings = ExampleDataSettings {
    ///     is_enabled: false,
    ///     seed_name: None,
    ///     count: None,
    ///     registry_path: None,
    /// };
    /// assert!(!settings.is_enabled());
    /// ```
    pub fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// Return the configured seed name, falling back to the default.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use backend::example_data::ExampleDataSettings;
    ///
    /// let settings = ExampleDataSettings {
    ///     is_enabled: false,
    ///     seed_name: Some("rainbow-fox".to_string()),
    ///     count: None,
    ///     registry_path: None,
    /// };
    /// assert_eq!(settings.seed_name(), "rainbow-fox");
    /// ```
    pub fn seed_name(&self) -> &str {
        self.seed_name.as_deref().unwrap_or(DEFAULT_SEED_NAME)
    }

    /// Return the configured registry path, falling back to the default.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use std::path::PathBuf;
    ///
    /// use backend::example_data::ExampleDataSettings;
    ///
    /// let settings = ExampleDataSettings {
    ///     is_enabled: false,
    ///     seed_name: None,
    ///     count: None,
    ///     registry_path: Some(PathBuf::from("/tmp/example_registry.json")),
    /// };
    /// assert_eq!(
    ///     settings.registry_path(),
    ///     PathBuf::from("/tmp/example_registry.json")
    /// );
    /// ```
    pub fn registry_path(&self) -> PathBuf {
        self.registry_path
            .clone()
            .unwrap_or_else(default_registry_path)
    }

    /// Load the settings from the defaults, any discovered configuration
    /// files, and an explicit environment layer.
    ///
    /// Both the value provider and the discovery source are injected. The
    /// production entry point supplies the process-backed pair, while tests
    /// supply a `MapEnv` so they exercise the same composition and discovery
    /// path without reading or changing the process environment (#464, #653).
    fn load_with_sources(
        env_provider: impl Provider,
        discovery_env: SharedEnvSource,
    ) -> OrthoResult<Self> {
        compose_layers(env_provider, discovery_env).into_merge_result(Self::merge_from_layers)
    }

    /// Merge the composed layers, lowest precedence first, into the settings.
    fn merge_from_layers(layers: Vec<MergeLayer<'static>>) -> OrthoResult<Self> {
        let mut buffer = Value::Object(Map::new());
        for layer in layers {
            let value = layer.into_value();
            supersede_count_spelling(&mut buffer, &value);
            merge_value(&mut buffer, value);
        }
        serde_json::from_value(buffer).into_ortho_merge_json()
    }
}

impl OrthoConfig for ExampleDataSettings {
    fn load_from_iter<I, T>(_iter: I) -> OrthoResult<Self>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        Self::load_with_sources(process_env_provider(), process_env_source())
    }

    fn prefix() -> &'static str {
        ENV_PREFIX
    }
}

/// Remove a lower layer's spelling of the aliased `count` field.
///
/// Serde accepts `count` and `user_count`, but the merge overlays JSON by key.
/// Without this step a lower layer's spelling and a higher layer's other
/// spelling would both survive, and Serde would reject the merged document as
/// a duplicate field. The v0.12.0 derived loader applies the same rule, so the
/// manual loader stays in step with it.
fn supersede_count_spelling(buffer: &mut Value, layer: &Value) {
    if let Some(map) = layer.as_object() {
        supersede_alias_spellings(buffer, map, "count", &["user_count"]);
    }
}

/// Build the `EXAMPLE_DATA_` environment provider over `source`.
///
/// Production passes the process-backed scan source; tests pass a `MapEnv`.
/// Sharing this builder keeps the prefix, case normalization, and `__` nesting
/// under the same code the tests exercise.
fn env_provider(source: SharedScanEnvSource) -> CsvEnv {
    CsvEnv::prefixed(ENV_PREFIX)
        .uppercase(true)
        .split("__")
        .with_source(source)
}

/// The process-backed `EXAMPLE_DATA_` environment provider.
fn process_env_provider() -> CsvEnv {
    env_provider(process_scan_env_source())
}

/// Report optional candidates that failed on the way to a later success.
///
/// v0.12.0 withholds an optional candidate's error once a later candidate
/// loads. Dropping the error silently would hide a malformed or unreadable
/// file, so each deferred failure is logged while the winning layer is kept
/// (#563). When no candidate loads, the caller receives the error instead.
fn report_deferred_candidates(errors: &[Arc<OrthoError>]) {
    for error in errors {
        tracing::warn!(
            error = %error,
            "optional configuration candidate failed; a later candidate supplied the value"
        );
    }
}

/// Compose the defaults, any discovered configuration files, and the supplied
/// environment layer, in ascending order of precedence.
///
/// Errors from each stage are collected rather than short-circuiting, so a
/// caller sees every problem at once.
fn compose_layers(provider: impl Provider, discovery_env: SharedEnvSource) -> LayerComposition {
    let mut errors = Vec::new();
    let mut composer = MergeComposer::with_capacity(3);

    let defaults = ExampleDataSettings {
        is_enabled: false,
        seed_name: None,
        count: None,
        registry_path: None,
    };
    match sanitize_value(&defaults) {
        Ok(value) => composer.push_defaults(value),
        Err(err) => errors.push(err),
    }

    let discovery = ConfigDiscovery::builder(APP_NAME)
        .env_var(CONFIG_ENV_VAR)
        .dotfile_name(DOTFILE_NAME)
        .env_source(discovery_env)
        .build();
    let DiscoveryLayersOutcome {
        value: layers,
        mut required_errors,
        mut optional_errors,
    } = discovery.compose_layers();
    errors.append(&mut required_errors);
    if layers.is_empty() {
        errors.append(&mut optional_errors);
    } else {
        report_deferred_candidates(&optional_errors);
    }
    for layer in layers {
        composer.push_layer(layer);
    }

    match Figment::from(provider)
        .extract::<Value>()
        .into_ortho_merge()
    {
        Ok(value) => composer.push_environment(value),
        Err(err) => errors.push(err),
    }

    LayerComposition::new(composer.layers(), errors)
}

#[cfg(test)]
#[path = "config_test_support.rs"]
mod test_support;

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "config_discovery_tests.rs"]
mod discovery_tests;

#[cfg(test)]
#[path = "config_env_tests.rs"]
mod env_tests;
