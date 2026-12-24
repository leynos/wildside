# Architecture Decision Record (ADR) 008: Embedded PostgreSQL harness as a normal dependency

## Status

Accepted — 2026-12-17: keep `pgtestkit` as a normal dependency of the `backend`
crate rather than a development-only dependency. The version requirement was
amended on 2026-12-23 to `pgtestkit` 0.9.1.

## Date

2026-12-17

## Context and problem statement

`backend::er_snapshots` generates the ER diagram snapshots shipped in the
documentation. Its `generate_from_migrations` function starts an embedded
PostgreSQL cluster, applies the backend migrations to a temporary database,
introspects the schema, and drops the cluster. The `er-snapshots` binary is
built from the `backend` crate and calls that function, so the embedded
PostgreSQL harness is needed by a production binary target, not only by tests.

`pgtestkit` 0.9.1 is the embedded PostgreSQL test harness. Its `TestCluster` and
`ClusterHandle` API is the documented way to create and manage an embedded
cluster, and its `pg_worker` helper is required for every cluster lifecycle
operation. The question is whether the harness belongs in `[dependencies]` or in
`[dev-dependencies]`, and how its dependency boundary is enforced.

## Decision drivers

- `er-snapshots` is a shipped binary, so its embedded cluster code must compile
  under the normal dependency graph.
- The hexagonal architecture forbids infrastructure harnesses in domain and
  inbound layers; the dependency boundary must be linted.
- Tests and the snapshot generator should share one harness implementation and
  one provenance record.
- A development-only dependency would force the snapshot binary to duplicate or
  reimplement cluster management.

## Options considered

### Option A: Keep `pgtestkit` as a normal dependency

Declare `pgtestkit = "0.9.1"` in `[dependencies]` of `backend/Cargo.toml`.
`er_snapshots` imports `pgtestkit::TestCluster` directly; tests use the shared
fixtures and cluster handle from the same crate. Extend the architecture lint
to forbid `pgtestkit` in the domain and inbound layers.

### Option B: Move the harness to `[dev-dependencies]` and isolate snapshots

Move `pgtestkit` out of `[dependencies]` and either hide snapshot generation
behind a feature only test targets enable or maintain a separate cluster
implementation for the binary. That either makes `er-snapshots` unbuildable
without the feature or creates two harness paths to maintain and provision.

## Decision outcome / proposed direction

Choose option A. `pgtestkit` remains a normal dependency of `backend`, because
`backend::er_snapshots` and the `er-snapshots` binary are production library
and binary surfaces that start an embedded cluster. The harness is still
forbidden from domain and inbound layers: `tools/architecture-lint` rejects
`pgtestkit` imports in those layers, so the dependency cannot leak across the
hexagonal boundary. This replaces the earlier `pg-embed-setup-unpriv` version
of the same decision.

The adoption keeps the repository's runner-composed `PG_*` environment
configuration described in [ADR-0002](adr-0002-environment-seam-taxonomy.md).
`pgtestkit` 0.9.1 exposes explicit cluster configuration
(`TestCluster::new_with` and `TestBootstrapConfig`), so migrating test support
to explicit settings is now possible and remains tracked by issue #434.

## Consequences

- `er-snapshots` builds with the normal workspace dependency graph and uses the
  same harness as the integration tests.
- Architecture-lint policy must list `pgtestkit` alongside the other forbidden
  infrastructure roots for domain and inbound code.
- `pgtestkit` and its transitive dependencies are always compiled with the
  backend crate, including for binaries that do not start a cluster.

## References

- Issue #674: adopt `pgtestkit` v0.9.1 as the embedded-PostgreSQL harness.
- Issue #434: replace environment-driven embedded PostgreSQL test support with
  explicit settings.
- [ADR-0002: Environment seam taxonomy](adr-0002-environment-seam-taxonomy.md).
- [pgtestkit v0.9.0 users' guide](../pgtestkit-users-guide.md).
- [pgtestkit v0.9.1 upgrade note](https://github.com/leynos/pg-embed-setup-unpriv/blob/v0.9.1/docs/v0-9-1-migration-guide.md).
