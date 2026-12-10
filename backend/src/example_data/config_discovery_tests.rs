//! Discovery and explicit-selector tests for `ExampleDataSettings`.
//!
//! The cases here cover the v0.12.0 discovery contract: an explicit selector
//! wins over automatic candidates and fails closed when it cannot be read, an
//! empty selector selects nothing, and automatic candidates are optional with
//! deferred errors. `config.rs` includes the module through `#[path]`; the
//! fixtures come from `config_test_support.rs`.

use std::sync::Arc;

use rstest::rstest;
use serde_json::json;
use tracing_test::traced_test;

use super::test_support::{
    TestResult, hermetic_discovery, hermetic_env, load_with_env_layer, write_config_file,
    write_dotfile, write_nested_config_file,
};
use super::*;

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

/// Scenario: a malformed automatic candidate is skipped in favour of a later
/// candidate.
///
/// Invariant: the deferred failure is still visible as a warning that names
/// the malformed file, so the fallback is never silent (#563).
#[traced_test]
#[test]
fn a_deferred_automatic_candidate_failure_is_logged() -> TestResult {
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
        "the later candidate must still supply the value"
    );
    assert!(
        logs_contain("optional configuration candidate failed"),
        "the deferred failure must be logged so it stays visible"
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
