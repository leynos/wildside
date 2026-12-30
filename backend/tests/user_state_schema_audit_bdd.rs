//! Behavioural tests for roadmap 3.5.1 user-state schema audits.

use backend::domain::{
    EntitySchemaCoverage, InterestsStorageCoverage, LoginSchemaCoverage, MigrationDecision,
    UserStateSchemaAuditReport, audit_user_state_schema_coverage,
};
use backend::outbound::persistence::PostgresSchemaSnapshotRepository;
use pgtestkit::fixtures::shared_cluster_handle;
use pgtestkit::{BootstrapError, TemporaryDatabase};
use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};

include!("support/entrypoint.rs");
declare_test_support!(
    embedded_postgres,
    embedded_postgres_schema,
    table_helpers,
    postgres_error
);
use support::embedded_postgres::provision_template_database;
use support::embedded_postgres_schema::drop_users_table;
use support::table_helpers::drop_table;

#[derive(Debug, Default)]
struct UserStateSchemaAuditWorld {
    database: Option<TemporaryDatabase>,
    report: Option<UserStateSchemaAuditReport>,
}

impl UserStateSchemaAuditWorld {
    fn database_url(&self) -> &str {
        self.database
            .as_ref()
            .expect("database should be available")
            .url()
    }
}

fn get_report(world: &UserStateSchemaAuditWorld) -> &UserStateSchemaAuditReport {
    world.report.as_ref().expect("report should be captured")
}

/// Expected migration decisions for interests-related migrations.
struct ExpectedInterestsMigrations {
    storage: MigrationDecision,
    revision_tracking: MigrationDecision,
    conflict_handling: MigrationDecision,
}

/// Assert interests storage coverage and migration decisions.
fn assert_interests_migration_state(
    report: &UserStateSchemaAuditReport,
    expected_storage_coverage: InterestsStorageCoverage,
    expected_migrations: ExpectedInterestsMigrations,
) {
    assert_eq!(report.interests_storage_coverage, expected_storage_coverage);
    assert_eq!(
        report.interests_storage_migration,
        expected_migrations.storage
    );
    assert_eq!(
        report.interests_revision_tracking_migration,
        expected_migrations.revision_tracking
    );
    assert_eq!(
        report.update_conflict_handling_migration,
        expected_migrations.conflict_handling
    );
}

/// Assert users and profile coverage and migration decision.
fn assert_users_and_profile_state(
    report: &UserStateSchemaAuditReport,
    expected_users_coverage: EntitySchemaCoverage,
    expected_profile_coverage: EntitySchemaCoverage,
    expected_profile_migration: MigrationDecision,
) {
    assert_eq!(report.users_coverage, expected_users_coverage);
    assert_eq!(report.profile_coverage, expected_profile_coverage);
    assert_eq!(report.profile_storage_migration, expected_profile_migration);
}

#[fixture]
fn world() -> UserStateSchemaAuditWorld {
    UserStateSchemaAuditWorld::default()
}

#[given("a migrated schema baseline")]
fn a_migrated_schema_baseline(world: &mut UserStateSchemaAuditWorld) -> Result<(), BootstrapError> {
    let cluster = shared_cluster_handle()?;
    world.database = Some(provision_template_database(cluster)?);
    Ok(())
}

#[given("the users table is missing")]
fn the_users_table_is_missing(world: &mut UserStateSchemaAuditWorld) {
    drop_users_table(world.database_url()).expect("users table should drop");
}

#[given("interests use a canonical revisioned model")]
fn interests_use_a_canonical_revisioned_model(world: &mut UserStateSchemaAuditWorld) {
    drop_table(world.database_url(), "user_interest_themes")
        .expect("join-table interests model should be removable");
}

#[when("executing the user state schema audit")]
fn executing_the_user_state_schema_audit(world: &mut UserStateSchemaAuditWorld) {
    let repository = PostgresSchemaSnapshotRepository::new(world.database_url());
    world.report =
        Some(audit_user_state_schema_coverage(&repository).expect("schema audit should succeed"));
}

#[then("login credentials storage is reported as persisted")]
fn login_credentials_storage_is_reported_as_persisted(world: &mut UserStateSchemaAuditWorld) {
    let report = get_report(world);
    assert_eq!(
        report.login_coverage,
        LoginSchemaCoverage::CredentialsPersisted,
        "the migrated schema must retain credential storage"
    );
}

#[then("users and profile storage are reported as covered")]
fn users_and_profile_storage_are_reported_as_covered(world: &mut UserStateSchemaAuditWorld) {
    let report = get_report(world);
    assert_users_and_profile_state(
        report,
        EntitySchemaCoverage::Covered,
        EntitySchemaCoverage::Covered,
        MigrationDecision::NotRequired,
    );
}

#[then("interests migration decisions are required")]
fn interests_migration_decisions_are_required(world: &mut UserStateSchemaAuditWorld) {
    let report = get_report(world);
    assert_interests_migration_state(
        report,
        InterestsStorageCoverage::DualModel,
        ExpectedInterestsMigrations {
            storage: MigrationDecision::Required,
            revision_tracking: MigrationDecision::NotRequired,
            conflict_handling: MigrationDecision::NotRequired,
        },
    );
}

#[then("users and profile migrations are required")]
fn users_and_profile_migrations_are_required(world: &mut UserStateSchemaAuditWorld) {
    let report = get_report(world);
    assert_users_and_profile_state(
        report,
        EntitySchemaCoverage::Missing,
        EntitySchemaCoverage::Missing,
        MigrationDecision::Required,
    );
}

#[then("interests migration decisions are not required")]
fn interests_migration_decisions_are_not_required(world: &mut UserStateSchemaAuditWorld) {
    let report = get_report(world);
    assert_interests_migration_state(
        report,
        InterestsStorageCoverage::CanonicalPreferences,
        ExpectedInterestsMigrations {
            storage: MigrationDecision::NotRequired,
            revision_tracking: MigrationDecision::NotRequired,
            conflict_handling: MigrationDecision::NotRequired,
        },
    );
}

#[scenario(
    path = "tests/features/user_state_schema_audit.feature",
    name = "Baseline schema reports user-state migration gaps"
)]
fn baseline_schema_reports_user_state_migration_gaps(world: UserStateSchemaAuditWorld) {
    drop(world);
}

#[scenario(
    path = "tests/features/user_state_schema_audit.feature",
    name = "Missing users table requires users and profile migrations"
)]
fn missing_users_table_requires_users_and_profile_migrations(world: UserStateSchemaAuditWorld) {
    drop(world);
}

#[scenario(
    path = "tests/features/user_state_schema_audit.feature",
    name = "Canonical interests model with revision needs no interests migrations"
)]
fn canonical_interests_model_with_revision_needs_no_interests_migrations(
    world: UserStateSchemaAuditWorld,
) {
    drop(world);
}
