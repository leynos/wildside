//! Unit tests for the seed registry module.
//!
//! These tests validate registry parsing, seed lookups, append operations,
//! and file I/O behaviour.

#![expect(
    clippy::expect_used,
    reason = "test code uses expect for clear failure messages"
)]

mod test_support;

use camino::Utf8Path;
use example_data::{RegistryError, SeedDefinition, SeedRegistry};
use rstest::{fixture, rstest};
use test_support::{cleanup_path, open_registry_dir, unique_temp_path};

const VALID_JSON: &str = r#"{
    "version": 1,
    "interestThemeIds": [
        "3fa85f64-5717-4562-b3fc-2c963f66afa6",
        "4fa85f64-5717-4562-b3fc-2c963f66afa7"
    ],
    "safetyToggleIds": [
        "7fa85f64-5717-4562-b3fc-2c963f66afa6"
    ],
    "seeds": [
        {"name": "mossy-owl", "seed": 2026, "userCount": 12},
        {"name": "snowy-penguin", "seed": 1234, "userCount": 5}
    ]
}"#;

#[fixture]
fn registry_fixture() -> SeedRegistry {
    SeedRegistry::from_json(VALID_JSON).expect("valid registry")
}

#[rstest]
fn parses_valid_registry(registry_fixture: SeedRegistry) {
    let registry = registry_fixture;

    assert_eq!(
        registry.version(),
        1,
        "the fixture uses registry format version one"
    );
    assert_eq!(
        registry.interest_theme_ids().len(),
        2,
        "both interest themes must survive parsing"
    );
    assert_eq!(
        registry.safety_toggle_ids().len(),
        1,
        "retain the sole safety toggle"
    );
    assert_eq!(
        registry.seeds().len(),
        2,
        "both seed entries must survive parsing"
    );
}

#[rstest]
fn finds_seed_by_name(registry_fixture: SeedRegistry) {
    let registry = registry_fixture;
    let seed = registry.find_seed("mossy-owl").expect("seed found");

    assert_eq!(
        seed.name(),
        "mossy-owl",
        "resolve the requested seed by name"
    );
    assert_eq!(seed.seed(), 2026, "return the registered seed value");
    assert_eq!(
        seed.user_count(),
        12,
        "retain the requested population size"
    );
}

#[rstest]
fn returns_error_for_unknown_seed(registry_fixture: SeedRegistry) {
    let registry = registry_fixture;
    let result = registry.find_seed("unknown");

    assert_eq!(
        result,
        Err(RegistryError::SeedNotFound {
            name: "unknown".to_owned()
        }),
        "report the missing seed by name"
    );
}

/// Tests that use pattern matching for parse errors (message content varies).
#[rstest]
#[case::malformed_json("not valid json")]
#[case::missing_version(
    r#"{"interestThemeIds": [], "safetyToggleIds": [], "seeds": [{"name": "a", "seed": 1, "userCount": 1}]}"#
)]
fn rejects_json_with_parse_error(#[case] json: &str) {
    let result = SeedRegistry::from_json(json);
    assert!(
        matches!(result, Err(RegistryError::ParseError { .. })),
        "invalid JSON must be classified as a parse failure"
    );
}

/// Tests that check exact error variants.
#[rstest]
#[case::unsupported_version(
    r#"{"version": 99, "interestThemeIds": [], "safetyToggleIds": [], "seeds": [{"name": "a", "seed": 1, "userCount": 1}]}"#,
    RegistryError::UnsupportedVersion { expected: 1, actual: 99 }
)]
#[case::invalid_interest_theme_uuid(
    r#"{"version": 1, "interestThemeIds": ["not-a-uuid"], "safetyToggleIds": [], "seeds": [{"name": "a", "seed": 1, "userCount": 1}]}"#,
    RegistryError::InvalidInterestThemeId { index: 0, value: "not-a-uuid".to_owned() }
)]
#[case::invalid_safety_toggle_uuid(
    r#"{"version": 1, "interestThemeIds": ["3fa85f64-5717-4562-b3fc-2c963f66afa6"], "safetyToggleIds": ["bad"], "seeds": [{"name": "a", "seed": 1, "userCount": 1}]}"#,
    RegistryError::InvalidSafetyToggleId { index: 0, value: "bad".to_owned() }
)]
#[case::empty_seeds(
    r#"{"version": 1, "interestThemeIds": ["3fa85f64-5717-4562-b3fc-2c963f66afa6"], "safetyToggleIds": [], "seeds": []}"#,
    RegistryError::EmptySeeds
)]
fn rejects_invalid_registry(#[case] json: &str, #[case] expected: RegistryError) {
    let result = SeedRegistry::from_json(json);
    assert_eq!(
        result,
        Err(expected),
        "return the specific registry validation error"
    );
}

#[rstest]
#[case("3fa85f64-5717-4562-b3fc-2c963f66afa6")]
#[case("00000000-0000-0000-0000-000000000000")]
fn accepts_valid_uuid_formats(#[case] uuid_str: &str) {
    let json = format!(
        r#"{{"version": 1, "interestThemeIds": ["{uuid_str}"], "safetyToggleIds": [], "seeds": [{{"name": "a", "seed": 1, "userCount": 1}}]}}"#
    );
    let result = SeedRegistry::from_json(&json);
    assert!(result.is_ok(), "accept the valid UUID {uuid_str}");
}

#[rstest]
fn seed_definition_getters_work(registry_fixture: SeedRegistry) {
    let registry = registry_fixture;
    let seed = registry.find_seed("snowy-penguin").expect("seed found");

    assert_eq!(seed.name(), "snowy-penguin", "preserve the seed name");
    assert_eq!(seed.seed(), 1234, "preserve the numeric seed");
    assert_eq!(seed.user_count(), 5, "preserve the user count");
}

#[rstest]
fn append_seed_adds_new_seed(registry_fixture: SeedRegistry) {
    let registry = registry_fixture;
    let new_seed = SeedDefinition::new("autumn-breeze".to_owned(), 77, 4);

    let updated = registry.append_seed(new_seed).expect("append seed");

    assert_eq!(
        updated.seeds().len(),
        3,
        "appending a seed must grow the registry by one"
    );
    assert!(
        updated.find_seed("autumn-breeze").is_ok(),
        "the appended seed must be discoverable"
    );
}

#[rstest]
fn append_seed_rejects_duplicate_name(registry_fixture: SeedRegistry) {
    let registry = registry_fixture;
    let duplicate = SeedDefinition::new("mossy-owl".to_owned(), 77, 4);

    let result = registry.append_seed(duplicate);

    assert_eq!(
        result,
        Err(RegistryError::DuplicateSeedName {
            name: "mossy-owl".to_owned()
        }),
        "reject a duplicate with its original name"
    );
}

#[rstest]
fn serializes_registry_to_pretty_json(registry_fixture: SeedRegistry) {
    let registry = registry_fixture;

    let json = registry.to_json_pretty().expect("serialize registry");
    let round_trip = SeedRegistry::from_json(&json).expect("round trip");

    assert_eq!(
        registry, round_trip,
        "round trips must preserve every registry field"
    );
}

#[rstest]
fn writes_registry_to_file(registry_fixture: SeedRegistry) {
    let registry = registry_fixture;
    let path = unique_temp_path("seed-registry", "seeds.json").expect("create temp registry path");
    let dir = open_registry_dir(&path).expect("open registry dir");
    let file_name = Utf8Path::new(path.file_name().expect("registry file name"));

    registry
        .write_to_file(&dir, file_name)
        .expect("write registry file");

    let round_trip = SeedRegistry::from_file(&dir, file_name).expect("load registry");
    assert_eq!(
        registry, round_trip,
        "persisted registries must reload without data loss"
    );

    cleanup_path(&path).expect("cleanup temp dir");
}

#[rstest]
fn write_to_file_rejects_directory_path(registry_fixture: SeedRegistry) {
    let registry = registry_fixture;
    let path = unique_temp_path("seed-registry", "seeds.json").expect("create temp registry path");

    assert_directory_path_error(&path, RegistryPathError::Write, |dir, directory_path| {
        registry.write_to_file(dir, directory_path)
    });

    cleanup_path(&path).expect("cleanup temp dir");
}

#[rstest]
fn from_file_rejects_directory_path(registry_fixture: SeedRegistry) {
    let _ = registry_fixture;
    let path = unique_temp_path("seed-registry", "seeds.json").expect("create temp registry path");

    assert_directory_path_error(&path, RegistryPathError::Read, |dir, directory_path| {
        SeedRegistry::from_file(dir, directory_path)
    });

    cleanup_path(&path).expect("cleanup temp dir");
}

#[derive(Clone, Copy)]
enum RegistryPathError {
    Read,
    Write,
}

fn assert_directory_path_error<T: std::fmt::Debug>(
    path: &Utf8Path,
    kind: RegistryPathError,
    action: impl FnOnce(&cap_std::fs::Dir, &Utf8Path) -> Result<T, RegistryError>,
) {
    let dir = open_registry_dir(path).expect("open registry dir");
    let directory_path = path.parent().expect("temp dir").to_path_buf();
    let err = action(&dir, &directory_path).expect_err("directory path should fail");
    let expected = match kind {
        RegistryPathError::Read => RegistryError::IoError {
            path: directory_path.clone(),
            message: "registry path must be a file".to_owned(),
        },
        RegistryPathError::Write => RegistryError::WriteError {
            path: directory_path.clone(),
            message: "registry path must be a file".to_owned(),
        },
    };
    assert_eq!(
        err, expected,
        "report the correct path operation on failure"
    );
}
