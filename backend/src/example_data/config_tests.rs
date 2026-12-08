//! Precedence, discovery, alias, and reset tests for `ExampleDataSettings`.
//!
//! The module exercises defaults < discovered files < environment through
//! `load_with_sources`, plus the fail-closed explicit-selector contract.
//! `config.rs` includes it through `#[path = "config_tests.rs"]`; the
//! fixtures come from `config_test_support.rs`.

use std::borrow::Cow;
use std::sync::Arc;

use ortho_config::declarative::{MergeLayer, merge_value};
use proptest::prelude::*;
use rstest::rstest;
use serde_json::json;

use super::test_support::{
    TestResult, hermetic_discovery, hermetic_env, load_with_env_layer, write_config_file,
    write_dotfile, write_nested_config_file,
};
use super::*;

/// Scenario: no `EXAMPLE_DATA_*` value reaches the loader.
///
/// Invariant: every setting falls back to its documented default, and the
/// registry-path setting itself stays absent.
#[rstest]
fn default_values_are_used_when_missing() -> TestResult {
    let dir = tempfile::tempdir()?;
    let settings = load_with_env_layer(json!({}), hermetic_discovery(&dir))?;

    assert!(!settings.is_enabled(), "seeding must default to disabled");
    assert_eq!(
        settings.seed_name(),
        DEFAULT_SEED_NAME,
        "an unset seed name must fall back to the documented default"
    );
    assert!(
        settings.registry_path.is_none(),
        "an unset registry path must stay absent in the merged settings"
    );
    assert!(
        settings.count.is_none(),
        "an unset count must stay absent rather than defaulting to a number"
    );
    Ok(())
}

/// Scenario: the registry-path accessor is consulted with no configured
/// override.
///
/// Invariant: the accessor falls back to the built-in resolver. That resolver
/// reads the process working directory; this is the suite's only ambient
/// read, kept in one test so the remaining cases stay fully injected.
#[rstest]
fn the_registry_accessor_falls_back_to_the_working_directory() -> TestResult {
    let dir = tempfile::tempdir()?;
    let settings = load_with_env_layer(json!({}), hermetic_discovery(&dir))?;

    assert_eq!(
        settings.registry_path(),
        default_registry_path(),
        "an unset registry path must fall back to the built-in resolver"
    );
    Ok(())
}

/// Scenario: every setting is supplied through the environment layer.
///
/// Invariant: the environment layer wins over the defaults layer for each
/// field.
#[rstest]
fn environment_overrides_are_respected() -> TestResult {
    let dir = tempfile::tempdir()?;
    let settings = load_with_env_layer(
        json!({
            "is_enabled": true,
            "seed_name": "rainbow-fox",
            "count": 5,
            "registry_path": "/tmp/example_registry.json",
        }),
        hermetic_discovery(&dir),
    )?;

    assert!(settings.is_enabled(), "the environment must enable seeding");
    assert_eq!(
        settings.seed_name(),
        "rainbow-fox",
        "the environment seed name must win over the default"
    );
    assert_eq!(
        settings.registry_path(),
        PathBuf::from("/tmp/example_registry.json"),
        "the environment registry path must win over the default"
    );
    assert_eq!(
        settings.count,
        Some(5),
        "the environment count must win over the absent default"
    );
    Ok(())
}

/// Scenario: the environment layer supplies one field and omits the rest.
///
/// Invariant: the supplied field overrides its default and the omitted ones
/// keep theirs, so the layers merge field by field rather than wholesale.
#[rstest]
fn a_partial_environment_layer_overrides_only_its_own_fields() -> TestResult {
    let dir = tempfile::tempdir()?;
    let settings = load_with_env_layer(
        json!({ "seed_name": "rainbow-fox" }),
        hermetic_discovery(&dir),
    )?;

    assert_eq!(
        settings.seed_name(),
        "rainbow-fox",
        "the supplied seed name must win over the default"
    );
    assert!(
        !settings.is_enabled(),
        "an unset toggle must keep its default rather than being cleared"
    );
    assert!(
        settings.count.is_none(),
        "an unset count must keep its default rather than being cleared"
    );
    Ok(())
}

/// Scenario: a discovered dotfile supplies a value and the environment layer
/// supplies the same field.
///
/// Invariant: the environment layer outranks the discovered file.
#[rstest]
fn environment_overrides_a_discovered_file() -> TestResult {
    let dir = tempfile::tempdir()?;
    write_dotfile(&dir, "seed_name = \"file-seed\"\ncount = 2\n")?;

    let settings = load_with_env_layer(
        json!({ "seed_name": "environment-seed" }),
        hermetic_discovery(&dir),
    )?;

    assert_eq!(
        settings.seed_name(),
        "environment-seed",
        "the environment must outrank the discovered file"
    );
    assert_eq!(
        settings.count,
        Some(2),
        "a field supplied only by the file must survive the environment layer"
    );
    Ok(())
}

/// Scenario: a configuration file is selected explicitly.
///
/// Invariant: the selected file contributes its values, and its path is
/// resolved against the injected working directory.
#[rstest]
fn an_explicit_selector_loads_that_file() -> TestResult {
    let dir = tempfile::tempdir()?;
    write_dotfile(&dir, "seed_name = \"automatic-seed\"\n")?;
    let selected = write_config_file(&dir, "selected.toml", "seed_name = \"selected-seed\"\n")?;
    let env = hermetic_env(&dir).with_var(CONFIG_ENV_VAR, &selected);

    let settings = load_with_env_layer(json!({}), Arc::new(env))?;

    assert_eq!(
        settings.seed_name(),
        "selected-seed",
        "the explicit selector must outrank the automatic dotfile"
    );
    Ok(())
}

/// Scenario: a stale explicit selector names a file that does not exist while
/// a valid automatic candidate exists.
///
/// Invariant: the load fails closed instead of silently using the automatic
/// candidate, which is the v0.12.0 discovery contract.
#[rstest]
fn a_missing_explicit_selector_fails_even_when_a_dotfile_loads() -> TestResult {
    let dir = tempfile::tempdir()?;
    write_dotfile(&dir, "seed_name = \"automatic-seed\"\n")?;
    let missing = dir.path().join("missing.toml");
    let env = hermetic_env(&dir).with_var(CONFIG_ENV_VAR, &missing);

    let error = load_with_env_layer(json!({}), Arc::new(env))
        .expect_err("a missing explicit selector must fail even when the dotfile is loadable");

    assert!(
        error.to_string().contains("missing.toml"),
        "the failure must name the missing selector, got {error}"
    );
    Ok(())
}

/// Scenario: the explicit selector is present but empty.
///
/// Invariant: an empty selector selects nothing, so automatic discovery still
/// supplies the dotfile.
#[rstest]
fn an_empty_explicit_selector_selects_nothing() -> TestResult {
    let dir = tempfile::tempdir()?;
    write_dotfile(&dir, "seed_name = \"automatic-seed\"\n")?;
    let env = hermetic_env(&dir).with_var(CONFIG_ENV_VAR, "");

    let settings = load_with_env_layer(json!({}), Arc::new(env))?;

    assert_eq!(
        settings.seed_name(),
        "automatic-seed",
        "an empty selector must leave automatic discovery in charge"
    );
    Ok(())
}

/// Scenario: the highest-priority automatic candidate is malformed while a
/// later automatic candidate loads.
///
/// Invariant: v0.12.0's first-wins discovery defers an optional candidate's
/// error until fallbacks are exhausted, so the later project dotfile loads on
/// its own. This regression pins the upstream contract that the application
/// inherits; the stricter "always report a malformed automatic candidate"
/// policy remains tracked by #563 rather than being invented here.
#[rstest]
fn a_malformed_automatic_candidate_defers_to_a_later_success() -> TestResult {
    let dir = tempfile::tempdir()?;
    write_nested_config_file(
        &dir,
        "xdg-config-home/example_data/config.toml",
        "seed_name = \n",
    )?;
    write_dotfile(&dir, "seed_name = \"project-seed\"\n")?;

    let settings = load_with_env_layer(json!({}), hermetic_discovery(&dir))?;

    assert_eq!(
        settings.seed_name(),
        "project-seed",
        "the later automatic candidate must supply the value after the malformed one is skipped"
    );
    Ok(())
}

/// Scenario: the only automatic candidate is malformed.
///
/// Invariant: with no later candidate to fall back to, the deferred optional
/// error is reported, so a malformed dotfile is not mistaken for an absent
/// one.
#[rstest]
fn a_malformed_automatic_candidate_fails_when_nothing_else_loads() -> TestResult {
    let dir = tempfile::tempdir()?;
    write_dotfile(&dir, "seed_name = \n")?;

    let error = load_with_env_layer(json!({}), hermetic_discovery(&dir))
        .expect_err("a malformed dotfile must fail when no other candidate loads");

    assert!(
        error.to_string().contains(DOTFILE_NAME),
        "the failure must name the malformed file, got {error}"
    );
    Ok(())
}

/// Scenario: the raw declarative merge overlays two spellings of one field.
///
/// Invariant: without the alias-supersession step both spellings survive, so
/// the settings deserializer would reject the document as a duplicate field.
/// This pins the reason `merge_from_layers` supersedes the lower spelling.
#[test]
fn the_raw_merge_keeps_both_alias_spellings() {
    let mut buffer = json!({ "user_count": 3 });
    merge_value(&mut buffer, json!({ "count": 5 }));

    assert_eq!(
        buffer.pointer("/user_count"),
        Some(&json!(3)),
        "the raw merge must keep the lower layer's alias spelling"
    );
    assert_eq!(
        buffer.pointer("/count"),
        Some(&json!(5)),
        "the raw merge must add the higher layer's canonical spelling"
    );
}

/// Scenario: the environment layer uses the `user_count` Serde alias.
///
/// Invariant: the alias fills the `count` field.
#[rstest]
fn the_serde_alias_fills_the_count_field() -> TestResult {
    let dir = tempfile::tempdir()?;
    let settings = load_with_env_layer(json!({ "user_count": 4 }), hermetic_discovery(&dir))?;

    assert_eq!(
        settings.count,
        Some(4),
        "the user_count alias must populate count"
    );
    Ok(())
}

/// Scenario: an alias and the canonical spelling appear in different layers,
/// in either direction.
///
/// Invariant: the higher layer wins and the merged document carries only one
/// spelling, so Serde does not reject a duplicate field.
#[rstest]
#[case::higher_alias("count = 3\n", json!({ "user_count": 5 }), 5)]
#[case::higher_canonical("user_count = 3\n", json!({ "count": 5 }), 5)]
fn a_higher_layer_spelling_supersedes_the_lower_one(
    #[case] file_contents: &str,
    #[case] env_layer: Value,
    #[case] expected: usize,
) -> TestResult {
    let dir = tempfile::tempdir()?;
    write_dotfile(&dir, file_contents)?;

    let settings = load_with_env_layer(env_layer, hermetic_discovery(&dir))?;

    assert_eq!(
        settings.count,
        Some(expected),
        "the higher layer's spelling must win over the lower layer's spelling"
    );
    Ok(())
}

/// Scenario: a higher layer supplies `null` for an optional field.
///
/// Invariant: the null clears the lower layer's value rather than leaving it
/// in place.
#[rstest]
fn a_null_in_a_higher_layer_clears_an_option() -> TestResult {
    let dir = tempfile::tempdir()?;
    write_dotfile(&dir, "seed_name = \"file-seed\"\n")?;

    let settings = load_with_env_layer(json!({ "seed_name": null }), hermetic_discovery(&dir))?;

    assert!(
        settings.seed_name.is_none(),
        "a null in the environment must clear the file's seed name"
    );
    assert_eq!(
        settings.seed_name(),
        DEFAULT_SEED_NAME,
        "the accessor must fall back to the documented default after a null reset"
    );
    Ok(())
}

/// Scenario: the environment layer carries a value of the wrong type.
///
/// Invariant: loading reports an error rather than silently falling back to
/// the default, so a malformed `EXAMPLE_DATA_COUNT` is not mistaken for an
/// absent one.
#[rstest]
fn a_malformed_value_fails_the_load() {
    let dir = tempfile::tempdir().expect("a temporary directory must be available");
    let outcome = load_with_env_layer(json!({ "count": "not-a-number" }), hermetic_discovery(&dir));

    assert!(
        outcome.is_err(),
        "a non-numeric count must fail the load, not fall back to the default"
    );
}

/// One generated `count` spelling for a merge layer.
#[derive(Debug, Clone)]
enum CountSpelling {
    /// The layer supplies no `count` value.
    Absent,
    /// The layer supplies the canonical spelling.
    Canonical(usize),
    /// The layer supplies the `user_count` alias.
    Alias(usize),
    /// The layer clears the accumulated value.
    Null,
}

fn count_spelling_strategy() -> impl Strategy<Value = CountSpelling> {
    prop_oneof![
        Just(CountSpelling::Absent),
        (0usize..1_000).prop_map(CountSpelling::Canonical),
        (0usize..1_000).prop_map(CountSpelling::Alias),
        Just(CountSpelling::Null),
    ]
}

fn count_layer_value(spelling: &CountSpelling) -> serde_json::Value {
    match spelling {
        CountSpelling::Absent => json!({}),
        CountSpelling::Canonical(count) => json!({ "count": count }),
        CountSpelling::Alias(count) => json!({ "user_count": count }),
        CountSpelling::Null => json!({ "count": null }),
    }
}

proptest! {
    /// Invariant: any sequence of alias, canonical, absent, and null layers
    /// merges to one spelling, the highest supplied value wins, and a null
    /// clears the accumulated value.
    #[test]
    fn count_layers_keep_one_spelling_and_honour_precedence(
        spellings in prop::collection::vec(count_spelling_strategy(), 1..8),
    ) {
        let mut expected = None;
        let mut layers = Vec::with_capacity(spellings.len());
        for spelling in &spellings {
            if !matches!(spelling, CountSpelling::Absent) {
                expected = Some(match spelling {
                    CountSpelling::Null => None,
                    CountSpelling::Canonical(count) | CountSpelling::Alias(count) => Some(*count),
                    CountSpelling::Absent => None,
                });
            }
            layers.push(MergeLayer::environment(Cow::Owned(count_layer_value(spelling))));
        }

        let settings = ExampleDataSettings::merge_from_layers(layers)
            .expect("every generated layer sequence must merge into one spelling");
        prop_assert_eq!(settings.count, expected.flatten());
    }
}
