#![cfg_attr(not(any(test, doctest)), deny(clippy::unwrap_used))]
#![cfg_attr(not(any(test, doctest)), deny(clippy::expect_used))]
//! Generate ER diagram snapshots from migration-backed schema metadata.
//!
//! # Examples
//! ```sh
//! cargo run --manifest-path backend/Cargo.toml --bin er-snapshots -- --output-dir docs/diagrams/er
//! ```

use std::env;
use std::io;
use std::path::PathBuf;

use backend::er_snapshots::{CommandMermaidRenderer, SnapshotRequest, generate_from_migrations};
use ortho_config::OrthoConfig;
use serde::{Deserialize, Serialize};

fn default_output_dir() -> PathBuf {
    PathBuf::from("docs/diagrams/er")
}

#[derive(Debug, Clone, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "ER_SNAPSHOTS")]
struct CliArgs {
    #[ortho_config(default = default_output_dir())]
    output_dir: PathBuf,
    #[ortho_config(cli_long = "skip-svg", default = false)]
    skip_svg: bool,
}

fn main() -> io::Result<()> {
    let parsed = CliArgs::load_from_iter(env::args_os()).map_err(io::Error::other)?;
    let request = SnapshotRequest {
        output_dir: parsed.output_dir,
        should_render_svg: !parsed.skip_svg,
    };
    let renderer = CommandMermaidRenderer::default();

    let output = generate_from_migrations(&renderer, &request)
        .map_err(|error| io::Error::other(format!("generate ER snapshots: {error}")))?;

    println!(
        "Wrote Mermaid snapshot: {}",
        output.mermaid_path.to_string_lossy()
    );
    if let Some(svg_path) = output.svg_path {
        println!("Wrote SVG snapshot: {}", svg_path.to_string_lossy());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    //! Unit tests for the snapshot binary's configuration contract.

    use std::error::Error as StdError;
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::sync::Arc;

    use ortho_config::{MapEnv, OrthoConfig};
    use tempfile::TempDir;

    use super::{CliArgs, default_output_dir};

    type TestResult<T = ()> = Result<T, Box<dyn StdError>>;

    /// Build an injected environment that keeps discovery inside `dir`.
    fn hermetic_env(dir: &TempDir) -> MapEnv {
        MapEnv::new()
            .with_current_dir(dir.path())
            .with_var("XDG_CONFIG_HOME", dir.path().join("xdg-config-home"))
            .with_var("XDG_CONFIG_DIRS", dir.path().join("xdg-config-dirs"))
            .with_var("HOME", dir.path().join("home"))
    }

    /// Build the environment-variable name the derive generates for a field
    /// suffix, using the struct's own prefix so the test cannot drift from the
    /// parser.
    fn env_name(suffix: &str) -> String {
        format!("{}{suffix}", CliArgs::prefix())
    }

    /// Load `CliArgs` from one injected environment backing discovery and
    /// merging.
    fn load(args: &[&str], env: MapEnv) -> ortho_config::OrthoResult<CliArgs> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        CliArgs::load_from_iter_with_env(args, Arc::new(env))
    }

    /// Scenario: no argument and no environment variable is supplied.
    ///
    /// Invariant: the documented defaults apply.
    #[test]
    fn defaults_apply_when_nothing_is_supplied() -> TestResult {
        let dir = tempfile::tempdir()?;
        let parsed =
            load(&["er-snapshots"], hermetic_env(&dir)).expect("an empty configuration must load");

        assert_eq!(
            parsed.output_dir,
            default_output_dir(),
            "an omitted output directory must use the documented default"
        );
        assert!(!parsed.skip_svg, "SVG rendering must default to enabled");
        Ok(())
    }

    /// Scenario: the environment names an output directory and the command
    /// line omits the option.
    ///
    /// Invariant: the environment value applies.
    #[test]
    fn environment_applies_when_the_option_is_omitted() -> TestResult {
        let dir = tempfile::tempdir()?;
        let env = hermetic_env(&dir).with_var(env_name("OUTPUT_DIR"), "/tmp/environment-output");

        let parsed = load(&["er-snapshots"], env).expect("the environment value must load");

        assert_eq!(
            parsed.output_dir,
            PathBuf::from("/tmp/environment-output"),
            "the environment must supply an omitted output directory"
        );
        Ok(())
    }

    /// Scenario: the environment names one output directory and the command
    /// line explicitly restates the default.
    ///
    /// Invariant: the explicit CLI value wins even when it equals the
    /// configured default, which is the v0.10.0 precedence fix.
    #[test]
    fn an_explicit_value_equal_to_the_default_beats_the_environment() -> TestResult {
        let dir = tempfile::tempdir()?;
        let env = hermetic_env(&dir).with_var(env_name("OUTPUT_DIR"), "/tmp/environment-output");
        let default = default_output_dir();
        let default_text = default.to_string_lossy().into_owned();

        let parsed = load(
            &["er-snapshots", "--output-dir", default_text.as_str()],
            env,
        )
        .expect("an explicit value equal to the default must load");

        assert_eq!(
            parsed.output_dir, default,
            "an explicit CLI value equal to the default must outrank the environment"
        );
        Ok(())
    }

    /// Scenario: a bare boolean flag is supplied.
    ///
    /// Invariant: the bare flag means `true`.
    #[test]
    fn a_bare_boolean_flag_supplies_true() -> TestResult {
        let dir = tempfile::tempdir()?;
        let parsed = load(&["er-snapshots", "--skip-svg"], hermetic_env(&dir))
            .expect("a bare boolean flag must parse");

        assert!(parsed.skip_svg, "a bare flag must supply true");
        Ok(())
    }

    /// Scenario: the environment enables the boolean flag and the command line
    /// supplies an explicit `false`.
    ///
    /// Invariant: `--flag=false` clears a configured `true`.
    #[test]
    fn an_explicit_false_clears_a_configured_true() -> TestResult {
        let dir = tempfile::tempdir()?;
        let env = hermetic_env(&dir).with_var(env_name("SKIP_SVG"), "true");

        let parsed =
            load(&["er-snapshots", "--skip-svg=false"], env).expect("an explicit false must parse");

        assert!(
            !parsed.skip_svg,
            "an explicit false must clear the environment's true"
        );
        Ok(())
    }

    /// Scenario: the environment supplies a value that is not a boolean.
    ///
    /// Invariant: loading fails rather than treating the malformed value as
    /// absent.
    #[test]
    fn a_malformed_boolean_fails_the_load() {
        let dir = tempfile::tempdir().expect("a temporary directory must be available");
        let env = hermetic_env(&dir).with_var(env_name("SKIP_SVG"), "not-a-boolean");

        let outcome = load(&["er-snapshots"], env);

        assert!(
            outcome.is_err(),
            "a malformed boolean must fail the load rather than use the default"
        );
    }
}
