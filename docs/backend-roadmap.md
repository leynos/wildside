# Wildside backend roadmap

This roadmap captures the outstanding delivery work for the Wildside backend.
It follows the phase -> step -> task hierarchy defined in
`docs/documentation-style-guide.md`. Progress is tracked with checkboxes; tasks
may only be marked complete when their acceptance criteria are met and the
related automated checks pass.

For future steps that change shared infrastructure, split independently
reviewable outcomes into separate tasks. For example, a pagination step might
separate repository and HTTP error mapping, cursor validation, observability,
and parity between local and continuous integration (CI) checks. Give each task
its own acceptance criteria and tests, and name any prerequisite task so
reviewers can follow the dependency order.

The backend must uphold the hexagonal modular monolith described in
`docs/wildside-backend-architecture.md` from the outset of every change. Hex
architecture is not a future refactor: every deliverable must lean on the
domain, port, and adapter seams established in section 1. No downstream task
can be considered done if it violates these constraints.

## 1. Hexagonal foundations

These steps gate all other phases. Complete them before tackling feature
delivery, so future work remains inside the hexagonal boundaries.

### 1.1. Domain and ports baseline

- [x] 1.1.1. Create `backend/src/domain/mod.rs` by moving the existing
  `backend/src/models` module (errors, users, and future route entities) and
  enforcing constructor validation plus immutable state.
- [x] 1.1.2. Introduce explicit port traits inside `backend/src/domain/ports.rs`
  (for example, `RouteRepository`, `RouteCache`, `RouteQueue`, `RouteMetrics`,
  and `UserRepository`) with strongly typed error enums instead of
  `anyhow::Result`.
- [x] 1.1.3. Replace direct data transfer object usage in `backend/src/api/*`
  with domain factories (for example, `RouteRequest::try_from_login_payload`)
  so inbound adapters never construct domain structs manually.
- [x] 1.1.4. Convert shared error handling in `backend/src/models/error.rs`
  into domain error types that translate to HTTP responses via adapter-level
  mapping.

### 1.2. Adapter boundaries

- [x] 1.2.1. Move the current `backend/src/api` module into
  `backend/src/inbound/http`, keeping handlers thin (request parsing -> domain
  service call -> response mapping) and ensuring handler bodies only coordinate
  domain calls and high-level session helpers (no direct framework-specific
  session manipulation).
- [x] 1.2.2. Rework the WebSocket entry point in `backend/src/ws` into an
  inbound adapter (`backend/src/inbound/ws`) that consumes domain events
  instead of building messages inline.
- [x] 1.2.3. Introduce `backend/src/outbound/persistence`,
  `backend/src/outbound/cache`, and `backend/src/outbound/queue` modules to
  encapsulate Diesel, Redis, and Apalis integrations once those backends are
  introduced, wiring them to the new port traits.
- [x] 1.2.4. Update all modules to depend on the domain ports rather than
  reaching into `backend/src/models` or framework-specific types, ensuring the
  dependency flow points inward.

### 1.3. Architecture guardrails

- [x] 1.3.1. Extend `docs/wildside-backend-architecture.md` with inbound and
  outbound module diagrams, port usage examples, and a checklist for
  introducing new adapters, so the boundaries stay visible.
- [x] 1.3.2. Add an architectural lint (for example, dependency allowlists
  enforced via `cargo deny` or a custom build script) that fails when inbound
  adapters import outbound modules or infrastructure crates directly, and wire
  it into `make lint`.
- [x] 1.3.3. Provide integration tests that exercise HTTP and WebSocket
  handlers against mocked ports to ensure adapters remain side effect free and
  domain logic stays framework-agnostic.
- [x] 1.3.4. Standardize metrics recording and enforce outbound adapter
  boundaries with architecture lint. See
  `docs/execplans/competing-metrics-patterns.md` and PR #460.

## 2. Core access and sessions

All delivery in this phase must consume domain services via the inbound HTTP
adapter; direct stateful logic belongs behind the ports established above.

### 2.1. Session lifecycle hardening

- [x] 2.1.1. Implement `POST /api/v1/login` with signed-cookie sessions, two-
  hour time-to-live (TTL), and production-grade key management.
- [x] 2.1.2. Wire `/api/v1/users/me` and `/api/v1/users/me/interests` to require
  the session middleware, returning `401` with trace identifiers when
  unauthenticated.
- [x] 2.1.3. Enforce configuration toggles for `SESSION_SAMESITE`,
  `SESSION_COOKIE_SECURE`, and `SESSION_ALLOW_EPHEMERAL`, failing fast in
  release builds when secrets are missing or keys are too short.
- [x] 2.1.4. Document and script the rotation procedure for session signing
  keys, including Kubernetes secret rollout and dual validation during deploys.

### 2.2. Route submission idempotency

- [x] 2.2.1. Persist `Idempotency-Key` headers for `POST /api/v1/routes` in
  PostgreSQL, rejecting conflicting payloads with `409` and replaying
  successful responses within 24 hours.
- [x] 2.2.2. Introduce a shared `IdempotencyRepository` with configurable
  time-to-live (TTL) and reuse it for outbox-backed mutations (notes, progress,
  preferences, and offline bundles).
- [x] 2.2.3. Capture idempotency audit metrics (hits, misses, and conflicts)
  and expose them via Prometheus with labels for user scope and key age buckets.

### 2.3. Progressive web app preferences and annotations

- [x] 2.3.1. Add domain types for `UserPreferences`, `RouteNote`, and
  `RouteProgress`, plus ports `UserPreferencesRepository`,
  `RouteAnnotationRepository`, and driving commands that enforce revision
  checks.
- [x] 2.3.2. Implement `GET/PUT /api/v1/users/me/preferences`,
  `GET /api/v1/routes/{route_id}/annotations`,
  `POST /api/v1/routes/{route_id}/notes`, and
  `PUT /api/v1/routes/{route_id}/progress` with idempotency headers and
  consistent error envelopes.
- [x] 2.3.3. Add contract tests covering optimistic concurrency, idempotency
  conflicts, and deterministic responses for retried requests.

### 2.4. Example data seeding

- [x] 2.4.1. Draft the design and ExecPlan for example data seeding and the
  `example-data` crate (`docs/execplans/backend-sample-data-design.md`).
- [x] 2.4.2. Implement the `example-data` crate using the `fake` crate with
  deterministic generation, JSON seed registry parsing, and display-name
  validation.
- [x] 2.4.3. Add the `example_data_runs` migration plus a repository helper to
  guard seeding once per seed name.
- [x] 2.4.4. Deliver a seed registry CLI that generates memorable seed names
  from the EFF long word list and updates the JSON registry safely. The
  dependency behind this changed on 2026-10-28; the original `base-d`
  (`eff_long`) encoding is preserved, see
  `docs/wildside-backend-architecture.md`.
- [x] 2.4.5. Wire startup seeding behind the `example-data` feature flag and
  `ortho-config` settings, logging when seeding is skipped or applied.
- [x] 2.4.6. Add integration tests for once-only seeding and update backend
  documentation to describe the demo data flow.

## 3. Data platform foundation

Ensure schema and ingestion work expose their operations through domain ports,
so persistence details stay confined to outbound adapters.

### 3.1. Schema baseline

- [x] 3.1.1. Deliver Diesel migrations that materialize the schema in
  `docs/wildside-backend-architecture.md`, including catalogue, descriptor, and
  user state tables plus GiST/GIN indices and unique constraints for composite
  keys.
- [x] 3.1.2. Generate entity-relationship (ER) diagram snapshots from
  migrations and store them alongside documentation for traceability.

### 3.2. Catalogue and descriptor read models

- [x] 3.2.1. Define catalogue and descriptor domain types (`RouteSummary`,
  `RouteCategory`, `Theme`, `RouteCollection`, `TrendingRouteHighlight`,
  `CommunityPick`, `Tag`, `Badge`, `SafetyToggle`, and `SafetyPreset`) with
  localization maps and semantic icon identifiers.
- [x] 3.2.2. Add `CatalogueRepository` and `DescriptorRepository` ports plus
  persistence adapters with contract tests for localization payloads.
- [x] 3.2.3. Implement `GET /api/v1/catalogue/explore` and
  `GET /api/v1/catalogue/descriptors` endpoints backed by the read models, with
  cache headers and snapshot `generated_at` metadata.

### 3.3. Offline bundles and walk completion

- [x] 3.3.1. Add `OfflineBundle` and `WalkSession` domain types plus
  repositories for manifests and completion summaries.
- [x] 3.3.2. Deliver migrations for `offline_bundles` and `walk_sessions` with
  audit timestamps and bounds/zoom metadata.
- [x] 3.3.3. Implement `GET/POST/DELETE /api/v1/offline/bundles` and
  `POST /api/v1/walk-sessions` endpoints, returning stable identifiers and
  revision updates where applicable.

### 3.4. Data ingestion and enrichment

- [x] 3.4.1. Ship the Rust-based `ingest-osm` command-line interface (CLI) by
  integrating [`wildside-engine`](https://github.com/leynos/wildside-engine)
  ingestion capabilities through `wildside-data` (the library underpinning
  `wildside-cli ingest`) and documenting:
  - backend-owned behaviour:
    - launch geofence filtering.
    - provenance persistence (source URL, input digest, timestamp, and
      bounding box).
    - deterministic reruns keyed by geofence and input digest.
- [x] 3.4.2. Add Overpass enrichment workers with semaphore-governed quotas,
  circuit breaking, and metrics wired to the enrichment job counters.
- [x] 3.4.3. Configure enrichment provenance persistence (source URL,
  timestamp, and bounding box) and expose it via admin reporting endpoints.

### 3.5. User state port persistence parity

- [x] 3.5.1. Audit current schema coverage for login, users, profile, and
  interests persistence, then document whether new migrations are required for
  profile and interests storage, revision tracking, and update conflict
  handling.
- [x] 3.5.2. Replace fixture-backed `LoginService` and `UsersQuery` wiring in
  server state construction with explicit DB-backed concrete types, either by
  extending `DieselUserRepository` to satisfy those ports directly or by
  introducing adapter wrappers around it, while preserving current session and
  error-envelope behaviour.
  - Execution note (2026-02-28): focused test coverage and architecture docs
    landed in `backend/tests/diesel_login_users_adapters.rs`,
    `backend/tests/user_state_startup_modes_bdd.rs`, and
    `backend/tests/features/user_state_startup_modes.feature`; full-gate replay
    (`make check-fmt`, `make lint`, `make test`) completed before closure.
- [x] 3.5.3. Replace fixture-backed `UserProfileQuery` and
  `UserInterestsCommand` wiring with explicit DB-backed concrete types, and
  document whether this uses repository extensions (for example
  `DieselUserRepository`) or dedicated adapters (for example
  `DieselProfileRepository` and `DieselInterestsRepository`).
  - Execution note (2026-03-04): implementation closed with dedicated adapters
    for profile/interests wiring and architecture decision-log updates;
    coordinator-owned gate evidence references are tracked in the 3.5.3
    ExecPlan closure notes.
- [x] 3.5.4. Define and implement the revision-safe interests update strategy
  (for example optimistic concurrency via expected revision checks), including
  the persistence contract and error mapping for stale-write conflicts.
- [x] 3.5.5. Harden `backend/src/server/state_builders.rs` startup-mode
  composition with explicit helper seams and regression assertions so
  DB-present versus fixture-fallback adapter selection remains deterministic as
  user-state wiring evolves.
  - Execution note (2026-05-26): implementation added the private
    `compose_user_state_ports` helper seam and `UserStatePortsBundle`, then
    strengthened `backend/tests/startup_mode_composition_bdd.rs` with
    adapter-selection assertions at the HTTP boundary. `make check-fmt`,
    `make lint`, `make test`, and CodeRabbit agent review passed before
    closure; evidence is tracked in
    `docs/execplans/backend-3-5-5-harden-startup-mode-composition.md`.
- [ ] 3.5.6. Expand behavioural and repository-level regression coverage for the
  full login/users/profile/interests startup matrix, and include
  revision-conflict interests scenarios after 3.5.4 lands.

## 4. Pagination infrastructure

Pagination relies on domain repositories exposing ordered queries via ports; see
`docs/keyset-pagination-design.md` for the detailed crate design.

### 4.1. Pagination crate foundation

- [x] 4.1.1. Implement `backend/crates/pagination` providing opaque cursor
  encoding, `PageParams`, and `Paginated<T>` envelopes with navigation links,
  backed by unit tests for cursor round-tripping.
- [x] 4.1.2. Add support for direction-aware cursors (`Next` and `Prev`) with
  serde-based encoding and property tests ensuring decode-encode stability.
- [x] 4.1.3. Publish crate-level documentation outlining ordering
  requirements, default and maximum limits (20 and 100), and error mapping
  guidelines.

### 4.2. Endpoint adoption

- [x] 4.2.1. Replace offset pagination in `GET /api/v1/users` with the new
      crate,
  including Diesel filters that respect `(created_at, id)` ordering and bb8
  connection pooling.
- [x] 4.2.2. Update the repository layer to surface pagination-aware errors
  (for example, invalid cursor format and unsupported direction) with HTTP 400
  responses.
- [x] 4.2.3. Ensure pagination telemetry records page size, cursor direction,
  and page traversal counts for analytics.
- [ ] 4.2.4. Preserve the shipped admin provenance reporting baseline for
  `GET /api/v1/admin/enrichment/provenance`: keep admin-only access,
  deterministic `(imported_at, id)` ordering, and legacy `before` compatibility
  (Request for Comments 3339 (RFC 3339) `RFC3339` or `RFC3339|UUID`) while
  layering the shared pagination crate on top.
- [ ] 4.2.5. Implement dual query compatibility for admin enrichment reporting:
  add the new opaque `cursor` parameter alongside the shipped `before`
  contract, reject requests that provide both, and map invalid cursor or
  direction inputs to HTTP `400`.
- [ ] 4.2.6. Introduce transitional response compatibility for admin enrichment
  reporting by adding cursor-navigation fields (`nextCursor` and hypermedia
  links) while retaining shipped `nextBefore` until client migration is
  complete.
- [ ] 4.2.7. Extend repository and endpoint tests to prove lossless traversal
  across `(imported_at, id)` tie boundaries for opaque cursor mode, plus
  regression coverage that the shipped legacy `before` behaviour remains stable
  during migration.
- [ ] 4.2.8. Execute and document the deprecation plan for legacy `before` /
  `nextBefore` support, including removal criteria and release sequencing once
  consumers have migrated to opaque cursors.

### 4.3. Documentation and quality gates

- [ ] 4.3.1. Update the OpenAPI schema, AsyncAPI artefacts, and developer
  guides to document the new `cursor` and `limit` query parameters and response
  envelope.
- [ ] 4.3.2. Add integration tests exercising forward and backward
  pagination, plus contract tests guaranteeing link generation and page-size
  guardrails.
- [ ] 4.3.3. Provide sample client implementations (TypeScript and Rust) that
  follow `next` and `prev` links without constructing URLs manually.

## 5. Background jobs and caching

Background workers and caches must interact with the domain exclusively via the
queue, cache, and repository ports defined in section 1.

### 5.1. Cache adapter (Redis)

- [x] 5.1.1. Implement `RouteCache` using Redis with `bb8-redis` for connection
  pooling, replacing the current stub adapter.
- [x] 5.1.2. Add serialization with `serde_json` for cached plan payloads.
- [x] 5.1.3. Implement time-to-live (TTL) with jitter (24-hour window, +/- 10%)
  to prevent thundering herd on cache expiry.
- [x] 5.1.4. Add contract tests for cache key canonicalization (sorted themes,
  rounded coordinates, Secure Hash Algorithm 256-bit (SHA-256) key format).
- [x] 5.1.4a. Add property-based tests for cache key canonicalization
  invariants (theme permutation invariance, coordinate rounding equivalence and
  divergence, normalization idempotence, single-leaf divergence, key format,
  known-answer digest, coordinate admission bound).

### 5.2. Queue adapter (Apalis)

- [x] 5.2.1. Implement `RouteQueue` using Apalis with PostgreSQL backend,
  replacing the current stub adapter.
- [x] 5.2.2. Define job structs for `GenerateRouteJob` and `EnrichmentJob`.
- [x] 5.2.3. Implement retry policies with exponential backoff and dead-letter
  handling. Durable scheduling, guarded dead-letter operations, and their
  canaries are implemented; worker composition remains in 5.3.1.
- [ ] 5.2.4. Propagate trace IDs through job metadata for observability.

### 5.3. Worker deployment

- [ ] 5.3.1. Deploy Apalis worker pools in Kubernetes with queue partitioning,
  bounded retries, and dead-letter handling for `GenerateRoute` and
  `Enrichment` jobs.
  - Build each worker over `AttemptBoundStorage` and give every instance a
    distinct worker name. The attempt-bound acknowledgement needs the former;
    the latter keeps another instance's stale delivery from matching a row at
    all. See
    [ADR 0004](adrs/adr-0004-durable-retry-scheduling-for-apalis-jobs.md).

### 5.4. Caching strategy

- [ ] 5.4.1. Finalize the Redis caching adapter, so requests share
  canonicalized keys, jittered TTLs, and metrics for hit-and-miss ratios before
  enabling caching in production.
- [ ] 5.4.2. Implement cache invalidation hooks for schema or engine version
  upgrades, including namespace suffix rotation and eviction-safe rollouts.
- [ ] 5.4.3. Add contract tests verifying canonicalization rules (sorted
  themes, rounded coordinates, SHA-256 key format).

## 6. Map delivery and observability

Tile serving and telemetry must remain adapter concerns; domain services
publish events and metrics through their ports only.

Queue observability also needs an operator or admin surface for dead-letter
operations and an agreed owner and policy for retaining and pruning completed
and dead `apalis.jobs` rows as history grows. Define that surface and policy
alongside the worker and operational rollout; they are not implemented by 5.2.3.

### 6.1. Tile service rollout

The delivery contract and engine follow-up proposal are specified in
[the tile delivery design](backend-tile-delivery-design.md). All items remain
planned. Execute the data and authorization prerequisites before exposing route
tiles; POI-only rollout can proceed independently of engine geometry.

- [ ] 6.1.1. Deploy Martin with point of interest (POI) and route sources,
  read-only credentials, and ingress routing via `/tiles` or
  `tiles.wildside.app`.
  - [ ] 6.1.1.1. Add PostGIS-backed tile read models and spatial indexes in
    backend migrations, converting native PostgreSQL `POINT` explicitly and
    retaining legacy `PATH` until verified route geometry is available.
    Acceptance: fresh install and upgrade tests preserve POI identities,
    reject invalid coordinates, and decode a fixture POI tile. Requires 3.1.1.
  - [ ] 6.1.1.2. Implement the backend outbound `wildside-engine` integration
    behind a domain route-inference port, reusing the route repository, queue,
    cache, and event ports. Pin compatible engine packages, translate request
    and result types, bound worker concurrency, and persist inferred geometry
    atomically with ordered POIs and provenance before reporting completion.
    Acceptance: deterministic adapter contracts and a real queued worker test
    prove retry-safe persistence and failure mapping. A `proptest` property
    samples generated crash, duplicate-delivery, and retry sequences and checks
    that each sampled ordering converges on one committed result, including a
    crash between commit and completion publication, with a test subscriber
    receiving exactly one completion event; a second property samples identity
    values through the ingest, store, solve, and serialization round trip.
    Requires 5.3.1 and 6.1.1.1; route geometry also requires the engine
    follow-up in the design.
  - [ ] 6.1.1.3. Extend `deploy/charts/wildside` with opt-in Martin Deployment,
    Service, ConfigMap, dedicated Secret references, resources, probes, and
    network policies. Pin an upstream image and explicitly allowlist sources;
    provision a non-owner role with only required read and function grants.
    Acceptance: Helm render tests cover disabled, POI-only, and route-enabled
    modes, missing configuration, and absence of credentials in ConfigMaps.
    Requires 6.1.1.1; route-enabled mode requires 6.1.2.2.
  - [ ] 6.1.1.4. Route public POI traffic to Martin and protected route traffic
    through the backend tile adapter, using standard Kubernetes Ingress for
    either `/tiles` or the tile hostname, with TLS, explicit prefix handling,
    and origin configuration. The chart's guard-limited Ingress only renders
    `/` with `Prefix`, so use a separate tile host or Ingress object that keeps
    the `/metrics` guard protections rather than widening the existing paths.
    Acceptance: local preview decodes both sources, checks TileJSON URLs, and
    proves direct route-source bypass is denied; the grant, expiry, and
    revoked-access cases from 6.1.2.2 pass end to end in both ingress modes,
    which this task owns because it creates those modes. Document Nile Valley
    overlay requirements and rollback. Requires 6.1.1.3 for POI-only ingress;
    route ingress additionally requires 6.1.1.2 and 6.1.2.2. POI-only
    acceptance decodes POIs and denies all route paths.
- [ ] 6.1.2. Add the `get_route_tile` PostGIS function, JSON Web Token (JWT)
  validation path, and Grafana dashboards covering tile latency and error rates.
  - [ ] 6.1.2.1. Add `get_route_tile(z integer, x integer, y integer,
    query_params json) RETURNS bytea`, exposed internally as Martin source
    `routes`. Extract the authorized route UUID and revision from query JSON,
    clip and transform geometry, and emit a Mapbox Vector Tile (MVT).
    Acceptance: real PostGIS/Martin tests decode the expected layer, reject bad
    coordinates and identifiers, return empty tiles outside the route, and
    verify read-only grants. A `proptest` property samples generated `z`, `x`,
    and `y` across valid and invalid ranges and checks that no sampled
    out-of-bounds tile reaches spatial work. Requires 6.1.1.1 and 6.1.1.2.
  - [ ] 6.1.2.2. Add session-authorized route tile grants and a fail-closed
    backend JWT validator/proxy. Bind tokens to subject, route, revision,
    issuer, audience, and expiry; enforce current access on every request and
    construct the internal Martin URL without forwarding client query data.
    Acceptance: expired, forged, wrong-route, revoked-access, and direct-source
    requests fail, including after a successful cache warm-up; rotation passes
    its end-to-end test. A `proptest` property samples generated route and
    revision sequences and checks that a superseded revision is not served from
    a tile or cache path; that is sampled coverage, not proof of the property
    over every sequence. The two-ingress-mode end-to-end test belongs to 6.1.1.4
    so this task does not depend on ingress that 6.1.1.4 supplies. Requires
    6.1.2.1.
  - [ ] 6.1.2.3. Add optional Prometheus scraping, Grafana dashboard resources,
    and alerts with bounded source/status labels for tile request rates,
    p50/p95/p99 latency, authorization failures, and server error ratios.
    Acceptance: fixture traffic and injected upstream failures populate panels
    and fire/resolve alerts; documents specify metric names, thresholds, and
    runbooks for the pinned Martin version. Domain telemetry uses ports only.
    Requires 6.1.1.4; share monitoring installation with 6.2.1.

### 6.2. Observability extensions

- [ ] 6.2.1. Install Prometheus exporters for API, workers, Redis, Postgres,
  and Martin, wiring alerts for latency spikes, queue backlogs, and cache
  eviction rates.
- [ ] 6.2.2. Extend structured logging to include route identifiers, user
  identifiers, and trace IDs across HTTP, WebSocket, and worker boundaries with
  Loki dashboards.
- [ ] 6.2.3. Instrument PostHog events (`RouteGenerated`, `UserSignup`, and
  similar) with consistent payload schemas and batching policies.

## 7. Deployment coordination

Deployment automation, preview environment workflows, and operational runbooks
are maintained in the Nile Valley repository. Coordinate roadmap changes with
that repository when deployment or infrastructure behaviour needs updates.

- [x] 7.1. Align Wildside with Nile Valley preview and GitOps workflows by
  hardening the backend health contract, container image, Helm chart, and
  repository-local provider-aware Kubernetes preview helper.

## 8. Local preview stateful backing services

The repository-local Kubernetes preview delivered in 7.1 deploys the backend as
a stateless application and expects database and cache credentials from an
external Secret. To prove out what can run on Nile Valley, the preview must be
able to provision the same operator-managed stateful services the deployment
target uses — CloudNativePG (CNPG) for PostgreSQL and the Valkey operator for
the Redis-compatible cache — as optional, composable orchestration stages. This
mirrors the approach proven in the sibling `corbusier` project's
`scripts/local_k8s/` (`cnpg.py`, `valkey.py`). Backing-service provisioning
must stay optional so the lightweight app-only preview remains available for
fast iteration and offline or rootless flows, and it must not regress the
rootless Podman plus `kind` or Docker plus `k3d` support hardened in 7.1.

### 8.1. PostgreSQL via CloudNativePG

- [ ] 8.1.1. Add a `scripts/local_k8s/cnpg.py` module that installs the
  CloudNativePG operator via Helm (repository add and update,
  `helm upgrade --install` into a dedicated namespace, and a wait for operator
  readiness) and applies a single-instance PostgreSQL `Cluster` custom resource
  (CR) sized for local previews.
- [ ] 8.1.2. Derive the application `DATABASE_URL` from the operator-generated
  connection Secret and thread it into the backend deployment, extending the
  external-Secret path in `deploy/charts/wildside/values.local.yaml` so the
  previewed application runs against the provisioned database.
- [ ] 8.1.3. Apply the backend Diesel migrations against the provisioned cluster
  before the application becomes ready (an init container or a pre-deploy step)
  so the preview exercises the real schema.
- [ ] 8.1.4. Gate the stage on operator and `Cluster` readiness with explicit
  fail-fast diagnostics, and ensure `local-k8s-down` removes the `Cluster`, its
  persistent volume claims (PVCs), and the operator cleanly.

### 8.2. Redis-compatible cache via the Valkey operator

- [ ] 8.2.1. Add a `scripts/local_k8s/valkey.py` module that installs the Valkey
  operator via Helm and provisions a single-instance Valkey resource in the
  preview namespace.
- [ ] 8.2.2. Derive the Redis-compatible uniform resource identifier (URI) from
  the operator-managed Secret and inject it into the backend deployment,
  matching the `RouteCache` Redis adapter configuration from 5.1.
- [ ] 8.2.3. Gate the stage on Valkey readiness with fail-fast diagnostics and
  clean teardown on `local-k8s-down`.

### 8.3. Orchestration and configuration

- [ ] 8.3.1. Extend the preview orchestration flow in `scripts/local_k8s/` to
  compose the stages as provision database, then provision cache, then deploy
  application, while preserving the existing app-only path when backing
  services are disabled.
- [ ] 8.3.2. Add `PreviewConfig` toggles (for example
  `WILDSIDE_PREVIEW_DATABASE=cnpg|external|none` and
  `WILDSIDE_PREVIEW_CACHE=valkey|external|none`) with validation that rejects
  incompatible combinations and fails fast, mirroring the container-engine and
  provider validation already in `scripts/local_k8s/config.py`.
- [ ] 8.3.3. Preserve rootless Podman plus `kind` and Docker plus `k3d` support
  across the new stages, extend the fail-before-changes preflight to account
  for operator image pulls, and document any additional required executables.
- [ ] 8.3.4. Make provisioning idempotent and re-runnable (safe to re-apply
  operators and CRs) with deterministic teardown that leaves no orphaned
  namespaces, custom resources, or persistent volumes.

### 8.4. Nile Valley parity and verification

- [ ] 8.4.1. Align the preview's CNPG and Valkey manifests (operator versions,
  CR shapes, and Secret keys) with the Nile Valley deployment definitions so
  the local stack proves what will run there, and document any intentional
  divergences.
- [ ] 8.4.2. Add an end-to-end preview smoke test that brings up the stateful
  preview, applies migrations, and exercises a database-backed and cache-backed
  request path, asserting the backend reports healthy against the provisioned
  services rather than fixture fallback.
- [ ] 8.4.3. Extend `scripts/local_k8s/unittests/` coverage for the new
  configuration validation, manifest rendering, and orchestration stage
  sequencing, including the disabled app-only path.
- [ ] 8.4.4. Update `docs/local-k8s-preview-design.md` and
  `docs/developers-guide.md` to document the stateful preview, the new toggles,
  the required operators and executables, and the Nile Valley parity contract.
