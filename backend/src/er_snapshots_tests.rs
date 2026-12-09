//! Unit tests for ER snapshot orchestration behaviour.

use std::{env, error::Error as StdError, path::PathBuf};

use cap_std::{ambient_authority, fs::Dir};
use rstest::{fixture, rstest};
use uuid::Uuid;

use crate::domain::er_diagram::{SchemaColumn, SchemaDiagram, SchemaRelationship, SchemaTable};
use crate::domain::ports::{SchemaSnapshotRepository, SchemaSnapshotRepositoryError};
use crate::er_snapshots::{
    CommandMermaidRenderer, MermaidRenderer, SnapshotGenerationError, SnapshotRequest,
    generate_from_repository,
};
use crate::test_support::cap_fs::{path_exists, read_file_to_string, remove_directory, write_file};
use crate::test_support::er_snapshots::FixtureMermaidRenderer;

type TestResult<T = ()> = Result<T, Box<dyn StdError>>;

#[derive(Debug, Clone)]
struct FixtureRepository {
    diagram: SchemaDiagram,
}

impl SchemaSnapshotRepository for FixtureRepository {
    fn load_schema_diagram(&self) -> Result<SchemaDiagram, SchemaSnapshotRepositoryError> {
        Ok(self.diagram.clone())
    }
}

#[fixture]
fn repository() -> FixtureRepository {
    FixtureRepository {
        diagram: fixture_diagram(),
    }
}

#[fixture]
fn successful_renderer() -> FixtureMermaidRenderer {
    FixtureMermaidRenderer { should_fail: false }
}

#[fixture]
fn failing_renderer() -> FixtureMermaidRenderer {
    FixtureMermaidRenderer { should_fail: true }
}

#[rstest]
fn generate_from_repository_writes_mermaid_and_svg(
    repository: FixtureRepository,
    successful_renderer: FixtureMermaidRenderer,
) -> TestResult {
    let output_dir = temp_output_dir("writes")?;
    let request = SnapshotRequest {
        output_dir: output_dir.clone(),
        should_render_svg: true,
    };

    let result = generate_from_repository(&repository, &successful_renderer, &request)?;
    let mermaid = read_file_to_string(&result.mermaid_path)?;
    let svg = read_file_to_string(
        result
            .svg_path
            .as_ref()
            .ok_or_else(|| std::io::Error::other("svg path"))?,
    )?;

    assert!(mermaid.starts_with("%% Generated from backend migrations."));
    assert!(mermaid.contains("erDiagram"));
    assert!(svg.contains("<svg>"));
    cleanup(output_dir);
    Ok(())
}

#[rstest]
fn generate_from_repository_keeps_output_clean_when_renderer_fails(
    repository: FixtureRepository,
    failing_renderer: FixtureMermaidRenderer,
) -> TestResult {
    let output_dir = temp_output_dir("renderer-fails")?;
    let request = SnapshotRequest {
        output_dir: output_dir.clone(),
        should_render_svg: true,
    };

    let result = generate_from_repository(&repository, &failing_renderer, &request);
    assert!(matches!(
        result,
        Err(SnapshotGenerationError::RendererFailed { .. })
    ));
    assert!(!path_exists(
        output_dir.join("schema-baseline.mmd").as_path()
    ));
    assert!(!path_exists(
        output_dir.join("schema-baseline.svg").as_path()
    ));
    cleanup(output_dir);
    Ok(())
}

#[rstest]
fn generate_from_repository_is_deterministic_across_reruns(
    repository: FixtureRepository,
    successful_renderer: FixtureMermaidRenderer,
) -> TestResult {
    let output_dir = temp_output_dir("deterministic")?;
    let request = SnapshotRequest {
        output_dir: output_dir.clone(),
        should_render_svg: false,
    };

    let first = generate_from_repository(&repository, &successful_renderer, &request)?;
    let first_mermaid = read_file_to_string(&first.mermaid_path)?;

    let second = generate_from_repository(&repository, &successful_renderer, &request)?;
    let second_mermaid = read_file_to_string(&second.mermaid_path)?;

    assert_eq!(first_mermaid, second_mermaid);
    cleanup(output_dir);
    Ok(())
}

#[rstest]
fn generate_from_repository_removes_stale_svg_when_render_is_disabled(
    repository: FixtureRepository,
    successful_renderer: FixtureMermaidRenderer,
) -> TestResult {
    let output_dir = temp_output_dir("stale-svg")?;
    let stale_svg_path = output_dir.join("schema-baseline.svg");
    write_file(
        &stale_svg_path,
        "<svg><text>stale</text></svg>\n".as_bytes(),
    )?;

    let request = SnapshotRequest {
        output_dir: output_dir.clone(),
        should_render_svg: false,
    };

    let result = generate_from_repository(&repository, &successful_renderer, &request)?;

    assert!(
        path_exists(&result.mermaid_path),
        "Mermaid snapshot should exist after generation"
    );
    assert_eq!(None, result.svg_path, "svg path should be omitted");
    assert!(
        !path_exists(&stale_svg_path),
        "stale svg should be removed when svg rendering is disabled"
    );

    cleanup(output_dir);
    Ok(())
}

fn fixture_diagram() -> SchemaDiagram {
    SchemaDiagram {
        tables: vec![
            SchemaTable {
                name: "users".to_owned(),
                columns: vec![SchemaColumn {
                    name: "id".to_owned(),
                    data_type: "uuid".to_owned(),
                    is_primary_key: true,
                    is_nullable: false,
                }],
            },
            SchemaTable {
                name: "routes".to_owned(),
                columns: vec![
                    SchemaColumn {
                        name: "id".to_owned(),
                        data_type: "uuid".to_owned(),
                        is_primary_key: true,
                        is_nullable: false,
                    },
                    SchemaColumn {
                        name: "user_id".to_owned(),
                        data_type: "uuid".to_owned(),
                        is_primary_key: false,
                        is_nullable: false,
                    },
                ],
            },
        ],
        relationships: vec![SchemaRelationship {
            referencing_table: "routes".to_owned(),
            referencing_column: "user_id".to_owned(),
            referenced_table: "users".to_owned(),
            referenced_column: "id".to_owned(),
            referencing_is_nullable: false,
        }],
    }
}

fn temp_output_dir(prefix: &str) -> TestResult<PathBuf> {
    let path = env::temp_dir().join(format!(
        "backend-er-snapshots-{prefix}-{}",
        Uuid::new_v4().simple()
    ));
    Dir::create_ambient_dir_all(&path, ambient_authority())?;
    Ok(path)
}

fn cleanup(path: PathBuf) {
    let _cleanup_result = remove_directory(path.as_path());
}

#[test]
fn the_embedded_postgres_error_names_the_setup_failure() {
    let error = SnapshotGenerationError::EmbeddedPostgres {
        message: "boom".to_owned(),
    };

    assert!(
        error
            .to_string()
            .starts_with("embedded postgres setup failed"),
        "the CLI skip classifier matches this prefix, got: {error}"
    );
}

#[test]
fn the_default_renderer_runs_the_browser_free_merman_cli() {
    let renderer = CommandMermaidRenderer::default();

    assert_eq!(
        renderer.command_label(),
        "merman-cli",
        "the default renderer must not invoke a browser-backed Mermaid CLI"
    );
}

/// Report whether a renderer failure is only "no such program".
///
/// `merman-cli` is a repository tool, not a Rust dependency. Treating a
/// missing program as a skip keeps `make test` working on a developer machine
/// that has not installed it, while still failing on any other renderer error,
/// including a command that exists but cannot render. The condition comes from
/// the spawn error's kind rather than its display text, which is localized and
/// differs by platform. Continuous integration installs the pinned tool, so a
/// skip there would hide a broken default renderer; the caller turns the skip
/// into a failure when `CI` is set.
fn renderer_is_missing(error: &SnapshotGenerationError) -> bool {
    matches!(
        error,
        SnapshotGenerationError::RendererUnavailable {
            missing_program: true,
            ..
        }
    )
}

/// Report whether this run must render rather than skip a missing tool.
///
/// The `CI` variable is the only signal available to the test process, and it
/// is the one continuous integration sets for every step. Reading it is
/// scoped to this probe rather than a crate-wide suppression, so the
/// environment-seam policy still reports any other ambient read.
#[expect(
    clippy::disallowed_methods,
    reason = "test probe: CI is the suite's own environment signal, read once \
              to turn a missing renderer from a skip into a failure"
)]
fn renders_must_not_be_skipped() -> bool {
    env::var_os("CI").is_some()
}

#[test]
fn the_default_renderer_renders_an_er_diagram_to_svg() -> TestResult {
    let directory = temp_output_dir("default-renderer")?;
    let input = directory.join("diagram.mmd");
    let output = directory.join("diagram.svg");
    write_file(&input, b"erDiagram\n    users ||--o{ routes : owns\n")?;

    match CommandMermaidRenderer::default().render_svg(&input, &output) {
        Ok(()) => {}
        Err(error) if renderer_is_missing(&error) => {
            cleanup(directory);
            assert!(
                !renders_must_not_be_skipped(),
                "merman-cli is missing in CI, where the Rust lane installs it; \
                 the default renderer test must not be skipped there"
            );
            eprintln!("SKIP-TEST-RENDERER: merman-cli is not installed");
            return Ok(());
        }
        Err(error) => {
            cleanup(directory);
            return Err(error.into());
        }
    }

    assert!(
        path_exists(output.as_path()),
        "the default renderer must write the SVG it was asked for"
    );
    let svg = read_file_to_string(output.as_path())?;
    assert!(
        svg.contains("<svg"),
        "a successful render must produce SVG markup"
    );
    cleanup(directory);
    Ok(())
}

#[test]
fn a_program_that_does_not_exist_is_reported_as_missing() -> TestResult {
    let directory = temp_output_dir("missing-program")?;
    let input = directory.join("diagram.mmd");
    let output = directory.join("diagram.svg");
    write_file(&input, b"erDiagram\n")?;

    let program = format!("merman-cli-does-not-exist-{}", Uuid::new_v4().simple());
    let error = CommandMermaidRenderer::new(program, std::iter::empty::<&str>())
        .render_svg(&input, &output)
        .expect_err("a spelling that is not on PATH must fail to spawn");

    assert!(
        renderer_is_missing(&error),
        "a spawn failure for an absent program must be classified as missing, \
         whatever the platform's message says: {error}"
    );
    match error {
        SnapshotGenerationError::RendererUnavailable {
            missing_program,
            message,
            ..
        } => {
            assert!(missing_program, "the flag must carry the classification");
            assert!(!message.is_empty(), "the message must stay for diagnostics");
        }
        other => panic!("expected RendererUnavailable, got {other:?}"),
    }

    cleanup(directory);
    Ok(())
}
