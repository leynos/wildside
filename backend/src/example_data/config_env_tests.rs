//! Provider-level tests for the example data `CsvEnv` layer.
//!
//! The module drives the production provider builder over a `MapEnv` to pin
//! prefix handling, key-case normalization, nesting, and scalar/object
//! conflicts. `config.rs` includes it through `#[path = "config_env_tests.rs"]`;
//! the fixtures come from `config_test_support.rs`.

use ortho_config::MapEnv;
use proptest::prelude::*;
use rstest::rstest;
use serde_json::json;

use super::test_support::{TestResult, csv_env_layer, hermetic_discovery, injected_env_provider};
use super::*;

/// Scenario: the environment layer carries a value for every field.
///
/// Invariant: the production provider shape yields the typed values the merge
/// path exposes, proving the provider and merge layers agree.
#[rstest]
fn a_complete_environment_layer_round_trips() -> TestResult {
    let dir = tempfile::tempdir()?;
    let env = MapEnv::new()
        .with_var("EXAMPLE_DATA_IS_ENABLED", "true")
        .with_var("EXAMPLE_DATA_SEED_NAME", "painted-otter")
        .with_var("EXAMPLE_DATA_COUNT", "7")
        .with_var("EXAMPLE_DATA_REGISTRY_PATH", "/tmp/registry.json");

    let settings = ExampleDataSettings::load_with_sources(
        injected_env_provider(env),
        hermetic_discovery(&dir),
    )?;

    assert!(settings.is_enabled(), "the provider must parse the boolean");
    assert_eq!(
        settings.seed_name(),
        "painted-otter",
        "the provider must parse the seed name"
    );
    assert_eq!(
        settings.count,
        Some(7),
        "the provider must parse the numeric count"
    );
    assert_eq!(
        settings.registry_path(),
        PathBuf::from("/tmp/registry.json"),
        "the provider must parse the registry path"
    );
    Ok(())
}

/// Scenario: sibling nested environment variables name two fields under one
/// object.
///
/// Invariant: both leaves survive under the same object, which is the v0.12.0
/// `CsvEnv` deep-merge contract.
#[rstest]
fn nested_environment_siblings_merge() -> TestResult {
    let env = MapEnv::new()
        .with_var("EXAMPLE_DATA_DATABASE__URL", "postgres://localhost/app")
        .with_var("EXAMPLE_DATA_DATABASE__POOL_SIZE", "8");
    let layer = csv_env_layer(env)?;

    assert_eq!(
        layer.pointer("/database/url"),
        Some(&json!("postgres://localhost/app")),
        "the nested url leaf must survive the sibling merge"
    );
    assert_eq!(
        layer.pointer("/database/pool_size"),
        Some(&json!(8)),
        "the nested pool_size leaf must survive the sibling merge"
    );
    Ok(())
}

/// Scenario: one environment key names an object and another names a scalar
/// for the same prefix.
///
/// Invariant: the provider reports a conflict rather than choosing whichever
/// key the platform enumerates last.
#[rstest]
fn a_scalar_and_nested_environment_key_conflict() {
    let env = MapEnv::new()
        .with_var("EXAMPLE_DATA_DATABASE", "scalar")
        .with_var("EXAMPLE_DATA_DATABASE__URL", "postgres://localhost/app");
    let outcome = csv_env_layer(env);

    let error = outcome.expect_err("a scalar/object conflict must fail the provider");
    assert!(
        error.to_string().contains("conflicts"),
        "the provider error must describe the scalar/object conflict, got {error}"
    );
}

/// Scenario: the provider receives a variable name in lower or mixed case.
///
/// Invariant: the prefix match and the key transform make the field available
/// regardless of how the variable was spelled.
#[rstest]
#[case::lower_case("example_data_seed_name", "lower-case-seed")]
#[case::mixed_case("Example_Data_Seed_Name", "mixed-case-seed")]
#[case::already_upper_case("EXAMPLE_DATA_SEED_NAME", "upper-case-seed")]
fn the_provider_accepts_every_variable_spelling(
    #[case] key: &str,
    #[case] expected: &str,
) -> TestResult {
    let layer = csv_env_layer(MapEnv::new().with_var(key, expected))?;

    assert_eq!(
        layer.pointer("/seed_name"),
        Some(&json!(expected)),
        "the provider must normalize {key} to the seed_name field"
    );
    Ok(())
}

/// The canonical lower-case environment key exercised by the casing property.
const LOWER_CASE_SEED_KEY: &str = "example_data_seed_name";

proptest! {
    /// Invariant: any ASCII casing of the prefixed seed-name key reaches the
    /// `seed_name` field through the production provider builder.
    #[test]
    fn any_ascii_casing_reaches_the_seed_name_field(
        casing in prop::collection::vec(any::<bool>(), LOWER_CASE_SEED_KEY.len()),
    ) {
        let key: String = LOWER_CASE_SEED_KEY
            .chars()
            .zip(casing)
            .map(|(character, is_upper)| {
                if is_upper {
                    character.to_ascii_uppercase()
                } else {
                    character
                }
            })
            .collect();
        let layer = csv_env_layer(MapEnv::new().with_var(key, "value"))
            .expect("any ASCII casing of the prefixed key must load");

        prop_assert_eq!(layer.pointer("/seed_name"), Some(&json!("value")));
    }
}
