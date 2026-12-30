//! Error types for the example-data crate.
//!
//! This module defines semantic error enums for registry parsing and user
//! generation, following the project's error handling conventions with
//! `thiserror`.

use camino::Utf8PathBuf;
use thiserror::Error;

/// Errors that can occur when parsing or querying a seed registry.
///
/// These errors cover file I/O, JSON parsing, schema validation, and seed
/// lookup failures.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RegistryError {
    /// The registry file could not be read.
    #[error("failed to read registry file at '{path}': {message}")]
    IoError {
        /// Path to the registry file.
        path: Utf8PathBuf,
        /// Description of the I/O error.
        message: String,
    },

    /// The registry JSON is malformed or missing required fields.
    #[error("invalid registry JSON: {message}")]
    ParseError {
        /// Description of the parse error.
        message: String,
    },

    /// The registry could not be serialized to JSON.
    #[error("failed to serialize registry JSON: {message}")]
    SerializationError {
        /// Description of the serialization error.
        message: String,
    },

    /// The registry file could not be written.
    #[error("failed to write registry file at '{path}': {message}")]
    WriteError {
        /// Path to the registry file.
        path: Utf8PathBuf,
        /// Description of the write error.
        message: String,
    },

    /// The registry version is not supported.
    #[error("unsupported registry version: expected {expected}, found {actual}")]
    UnsupportedVersion {
        /// Expected version number.
        expected: u32,
        /// Actual version found in the registry.
        actual: u32,
    },

    /// An interest theme ID is not a valid UUID.
    #[error("invalid interest theme UUID at index {index}: {value}")]
    InvalidInterestThemeId {
        /// Index of the invalid ID in the array.
        index: usize,
        /// The invalid UUID string.
        value: String,
    },

    /// A safety toggle ID is not a valid UUID.
    #[error("invalid safety toggle UUID at index {index}: {value}")]
    InvalidSafetyToggleId {
        /// Index of the invalid ID in the array.
        index: usize,
        /// The invalid UUID string.
        value: String,
    },

    /// The registry contains no seed definitions.
    #[error("registry contains no seed definitions")]
    EmptySeeds,

    /// The registry contains no interest theme IDs.
    #[error("registry contains no interest theme IDs")]
    EmptyInterestThemes,

    /// The requested seed name was not found in the registry.
    #[error("seed '{name}' not found in registry")]
    SeedNotFound {
        /// The seed name that was not found.
        name: String,
    },

    /// The registry already contains a seed with the requested name.
    #[error("seed '{name}' already exists in registry")]
    DuplicateSeedName {
        /// The seed name that already exists.
        name: String,
    },
}

/// Errors that can occur during user generation.
///
/// These errors indicate failures in the generation process itself, such as
/// inability to produce valid display names.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GenerationError {
    /// Failed to generate a valid display name after maximum retries.
    #[error("failed to generate valid display name after {max_attempts} attempts")]
    DisplayNameGenerationFailed {
        /// Number of attempts made before giving up.
        max_attempts: usize,
    },
}

#[cfg(test)]
mod tests {
    //! Regression coverage for registry and generation error formatting.

    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::io_error(
        RegistryError::IoError {
            path: Utf8PathBuf::from("/tmp/seeds.json"),
            message: "file not found".to_owned(),
        },
        "failed to read registry file at '/tmp/seeds.json': file not found"
    )]
    #[case::parse_error(
        RegistryError::ParseError { message: "unexpected token".to_owned() },
        "invalid registry JSON: unexpected token"
    )]
    #[case::serialization_error(
        RegistryError::SerializationError { message: "boom".to_owned() },
        "failed to serialize registry JSON: boom"
    )]
    #[case::write_error(
        RegistryError::WriteError {
            path: Utf8PathBuf::from("/tmp/seeds.json"),
            message: "permission denied".to_owned(),
        },
        "failed to write registry file at '/tmp/seeds.json': permission denied"
    )]
    #[case::unsupported_version(
        RegistryError::UnsupportedVersion { expected: 1, actual: 2 },
        "unsupported registry version: expected 1, found 2"
    )]
    #[case::invalid_interest_theme_id(
        RegistryError::InvalidInterestThemeId { index: 2, value: "not-a-uuid".to_owned() },
        "invalid interest theme UUID at index 2: not-a-uuid"
    )]
    #[case::invalid_safety_toggle_id(
        RegistryError::InvalidSafetyToggleId { index: 0, value: "bad".to_owned() },
        "invalid safety toggle UUID at index 0: bad"
    )]
    #[case::empty_seeds(RegistryError::EmptySeeds, "registry contains no seed definitions")]
    #[case::empty_interest_themes(
        RegistryError::EmptyInterestThemes,
        "registry contains no interest theme IDs"
    )]
    #[case::seed_not_found(
        RegistryError::SeedNotFound { name: "mossy-owl".to_owned() },
        "seed 'mossy-owl' not found in registry"
    )]
    #[case::duplicate_seed(
        RegistryError::DuplicateSeedName { name: "mossy-owl".to_owned() },
        "seed 'mossy-owl' already exists in registry"
    )]
    fn registry_error_formats_correctly(#[case] err: RegistryError, #[case] expected: &str) {
        assert_eq!(
            err.to_string(),
            expected,
            "the registry error must retain its diagnostic context"
        );
    }

    #[rstest]
    #[case::display_name_failed(
        GenerationError::DisplayNameGenerationFailed { max_attempts: 100 },
        "failed to generate valid display name after 100 attempts"
    )]
    fn generation_error_formats_correctly(#[case] err: GenerationError, #[case] expected: &str) {
        assert_eq!(
            err.to_string(),
            expected,
            "the error display must identify the invalid input"
        );
    }
}
