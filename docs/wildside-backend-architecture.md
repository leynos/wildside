# Wildside Backend Architecture (Hexagonal Design)

## Architecture Overview (Hexagonal Modular Monolith)

Wildside’s backend is implemented as a **modular monolith** in Rust that
follows a **hexagonal architecture** (ports-and-adapters) design. All core
server functionality – including the RESTful API, WebSocket endpoints, and
business logic – runs within a single deployable binary for simplicity, but is
internally organized into decoupled
modules([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L5-L13)
)(
[2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L262-L265)).
This approach accelerates early development and debugging by avoiding the
complexity of microservices while maintaining clear boundaries between domains.
In production, the backend runs as a containerized service (e.g. in Kubernetes)
and connects to external services like a Postgres database, a Redis cache, and
a tile server for map
data([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L19-L27)
)(
[3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L40-L48)).
A high-level system diagram (from the original design spec) illustrates these
components and interactions:

- **Actix Web API Server:** The main web service handling HTTP requests and
  WebSocket
  upgrades([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L36-L44)).

- **Background Workers:** A planned pool of worker processes that will consume
  PostgreSQL-backed Apalis jobs once the route-worker bootstrap and dispatch
  flow land in the backend
  binary([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L37-L45)
  )(
  [3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L659-L663)).

- **PostgreSQL (with PostGIS):** The primary data store for both application
  data and geospatial data.

- **Redis Cache:** An in-memory store used for caching expensive
  results([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L654-L662)).

- **Martin Tile Server:** A separate service (Martin) that serves map tiles
  from the same PostGIS
  database([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L96-L105)).

- **External APIs:** For certain features, external services like the
  **Overpass API** are consulted (e.g. to enrich point-of-interest
  data)([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L46-L49)
  )(
  [3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L632-L640)).

- **Observability Stack:** Monitoring and logging components including
  Prometheus (metrics), Loki (logs via FluentBit), Grafana (dashboards), and
  PostHog (analytics) ensure full visibility into system
  behaviour([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L50-L58)).

All these pieces communicate primarily through well-defined interfaces
(HTTP/HTTPS, WebSocket, PostgreSQL-backed job tables for Apalis queueing, and
Redis for caching). The monolithic design means the API server contains the
domain logic and adapter code for database, cache, etc., but thanks to the
hexagonal structure, each concern is isolated behind abstractions. The system
can evolve into multiple services if needed by extracting modules, since the
boundaries are already enforced.

**Hexagonal architecture approach:** Within the application, code is divided
into layers corresponding to **domain**, **ports**, and **adapters**. Core
business logic lives in the **domain layer** (pure logic with no direct I/O or
framework
dependencies)([2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L262-L265)).
The domain defines abstract interfaces (ports) for external interactions like
persistence, caching, or messaging. Surrounding this, infrastructure and
framework-specific code (adapters) implement these interfaces – for example,
the database adapter uses Diesel to fulfil the persistence port, and the web
API layer (Actix Web controllers) acts as an adapter converting HTTP requests
into domain service calls. This design prevents business logic from depending
on details of Actix, Diesel, or other external tools. It also simplifies
testing – domain services can be unit-tested with mock implementations of
ports, and the real adapters can be integration-tested
separately([2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L262-L266)).
The repository is structured to reflect this separation, with distinct modules
for `inbound::http` (HTTP handlers), `inbound::ws` (WebSocket handlers),
`domain` (business logic and domain models), and `outbound` (persistence,
cache, and other external adapters that implement the domain ports)
([2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L56-L64)).

**Observability by design:** From the outset, Wildside’s backend includes
thorough instrumentation in each component. We use the `tracing` library for
structured logging and distributed tracing, and every incoming request or job
is tagged with a **trace ID** (UUID) that is propagated across asynchronous
calls and even into background
jobs([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L712-L720)).
Key metrics are collected and exposed via **Prometheus** endpoints or
exporters, covering HTTP request rates/latencies, active WebSocket connections,
job processing times, database performance, cache hits,
etc.([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L81-L89)
)(
[3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L727-L735)).
Additionally, the backend emits high-level **analytics events** to **PostHog**
to track user behaviour (for example, when a route is generated or a POI is
viewed)(
[1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L88-L95)).
This observability stack ensures that developers and operators can monitor
system health and user engagement in real time. (Details on specific metrics
and tracing follow in each component’s description.)

In summary, the Wildside backend is a single Rust application embracing a
hexagonal (ports and adapters) architecture. It leverages **Actix Web** for
high-performance async HTTP/WS handling, **Diesel** (with Postgres/PostGIS) for
persistence, **bb8** for async connection
pooling([4](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/keyset-pagination-design.md#L34-L40)),
**Redis** for caching, **PostgreSQL** for Apalis-backed queue persistence, and
**Apalis** for robust background job execution. The design emphasizes clear
domain boundaries, scalability (via potential service extraction or horizontal
scaling of the monolith and workers), and thorough observability for both
technical and product metrics.

## Core Components and Layers

### Hexagonal module boundaries (guardrails)

Wildside treats hexagonal architecture as a *module boundary*, not just an
aspiration. The repo is a single Rust crate (`backend`), so the most common
boundary regressions are **module-level imports** (for example an HTTP handler
reaching into `outbound::persistence`).

The diagrams below are intended to make the boundaries visible during day-to-
day work, and to give reviewers a quick "smell test" for new modules.

#### Top-level module dependency direction

```mermaid
flowchart LR
    subgraph Inbound["backend::inbound (driving adapters)"]
        InHttp["http (Actix handlers)"]
        InWs["ws (WebSocket handler + payload mapping)"]
    end

    subgraph Domain["backend::domain (entities + services + ports)"]
        Ports["ports (traits + error enums)"]
        Model["models (User, Route, etc.)"]
        Services["services (pure orchestration)"]
    end

    subgraph Outbound["backend::outbound (driven adapters)"]
        OutDb["persistence (Diesel/Postgres)"]
        OutCache["cache (Redis)"]
        OutQueue["queue (jobs)"]
    end

    Inbound --> Domain
    Outbound --> Domain
```

#### Inbound adapter module map

Inbound adapters translate transport concerns into domain concerns. They may
depend on `domain` (and shared middleware), but must not depend on `outbound`.

```mermaid
flowchart TB
    subgraph Inbound["backend/src/inbound"]
        Http["http"]
        HttpUsers["http/users.rs"]
        HttpSession["http/session.rs"]
        HttpError["http/error.rs"]
        HttpHealth["http/health.rs"]
        HttpCatalogue["http/catalogue.rs"]

        Ws["ws"]
        WsSession["ws/session.rs"]
        WsMessages["ws/messages.rs"]
    end

    Http --> HttpUsers
    Http --> HttpSession
    Http --> HttpError
    Http --> HttpHealth
    Http --> HttpCatalogue

    Ws --> WsSession
    Ws --> WsMessages
```

#### Outbound adapter module map

Outbound adapters implement domain ports for specific infrastructure. They may
depend on `domain` + infrastructure crates, but must not depend on `inbound`.

```mermaid
flowchart TB
    subgraph Outbound["backend/src/outbound"]
        Persistence["persistence"]
        PersistenceRepo["persistence/diesel_user_repository.rs"]
        PersistencePool["persistence/pool.rs"]

        Cache["cache"]
        Queue["queue"]
    end

    Persistence --> PersistenceRepo
    Persistence --> PersistencePool
```

#### Port usage examples

Ports are defined in the domain and implemented by outbound adapters or by
domain-owned default implementations. Inbound adapters consume ports via
injected state rather than importing outbound modules directly.

- **Port (domain):** `backend/src/domain/ports/user_repository.rs` defines the
  `UserRepository` trait and `UserPersistenceError`.
- **Adapter (outbound):**
  `backend/src/outbound/persistence/diesel_user_repository.rs` implements
  `UserRepository` using Diesel and maps Diesel errors to domain errors.
- **Contract (tests):** `backend/tests/ports_behaviour.rs` exercises the port
  semantics against a Postgres-backed implementation using `pgtestkit`.
- **Health port (domain):** `backend/src/domain/ports/health_observer.rs`
  defines `HealthObserver`, while `backend/src/domain/health.rs` provides the
  process-local `ProcessHealth` implementation. The Actix adapter in
  `backend/src/inbound/http/health.rs` only maps those observations to
  `/health/live` and `/health/ready` HTTP status codes, cache headers, and JSON
  response envelopes.

The intended runtime wiring pattern is:

```rust
use std::sync::Arc;

use actix_web::{web, App, HttpServer};

use backend::domain::ports::UserRepository;
use backend::inbound::http::users;

#[derive(Clone)]
pub struct AppState {
    pub users: Arc<dyn UserRepository>,
}

pub async fn run_http_server(state: AppState) -> std::io::Result<()> {
    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(state.clone()))
            .service(web::scope("/api/v1").service(users::login))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
```

This keeps handlers inside the hexagon: they only ever see domain ports, never
concrete outbound implementations.

#### Checklist for introducing a new adapter

When adding a new adapter (inbound or outbound), use this checklist to keep the
boundary explicit:

- **Choose the right side:** driving adapters go in `backend/src/inbound/*`;
  driven adapters go in `backend/src/outbound/*`.
- **Define/extend the port first:** if the capability is new, add a port trait
  under `backend/src/domain/ports/*` and model errors as domain enums (via
  `define_port_error!`).
- **Keep the dependency direction:** inbound must not import `outbound`;
  outbound must not import `inbound`; domain must not import either.
- **Map errors at the edge:** translate infrastructure errors to domain port
  errors inside the adapter, not in the domain and not in the handlers.
- **Provide test doubles:** add at least one deterministic test implementation
  (in-memory or fixture-driven) for the port so domain services can be unit
  tested without I/O.
- **Add contract tests for driven adapters:** for adapters that talk to
  infrastructure (Postgres/Redis/etc.), add contract tests that validate the
  port semantics (happy + unhappy paths) using `rstest` fixtures.
- **Add behaviour coverage where it matters:** for user-visible behaviour,
  prefer `rstest-bdd` scenarios backed by `rstest` fixtures.
- **Run the gates:** `make check-fmt`, `make lint`, and `make test` must all
  pass before considering the work complete.

#### Guardrail tooling

Module boundaries are enforced by a repo-local lint that runs during
`make lint`:

- Runner: `tools/architecture-lint` (invoked as
  `cargo run -p architecture-lint`).
- Rules: `tools/architecture-lint/src/lib.rs` parses Rust syntax (via `syn`)
  and rejects forbidden imports per layer.
- Coverage: unit tests (`rstest`) and behaviour tests (`rstest-bdd`) validate
  happy and unhappy paths.

##### Design decisions

- **2025-12-14:** Use a repo-local, syntax-aware lint (`architecture-lint`) to
  enforce module boundaries. Cargo-level dependency tools are insufficient
  because the backend is a single crate, and the most common regressions are
  `use`-level imports across `domain`/`inbound`/`outbound`.
- **2025-12-15:** Introduce driving-port traits (`LoginService`, `UsersQuery`,
  `UserOnboarding`) and inject them into inbound adapters via Actix
  `web::Data`. This keeps handlers and WebSocket handlers I/O-free and allows
  integration guardrail tests (`backend/tests/adapter_guardrails.rs`) to
  exercise HTTP and WebSocket paths against deterministic test doubles.
- **2025-12-27:** Add `IdempotencyMetrics` port for recording request outcomes
  (hits, misses, conflicts) independently of the HTTP layer. User scope labels
  use first 8 hex characters of SHA-256 hash of user ID to preserve privacy
  while enabling per-user analysis with low Prometheus label cardinality. Age
  buckets (`0-1m`, `1-5m`, `5-30m`, `30m-2h`, `2h-6h`, `6h-24h`) align with
  typical retry patterns for the 24-hour TTL. Metrics are recorded in the
  domain service (`RouteSubmissionServiceImpl`) as fire-and-forget operations
  to avoid impacting request latency.
- **2025-12-29:** Add optimistic concurrency via revision fields to
  `UserPreferences`, `RouteNote`, and `RouteProgress` domain types. Updates
  require clients to provide an `expected_revision`; mismatches result in
  `RevisionMismatch` errors. This pattern detects concurrent edits without
  pessimistic locking. Repository ports (`UserPreferencesRepository`,
  `RouteAnnotationRepository`) and driving command ports
  (`UserPreferencesCommand`, `RouteAnnotationsCommand`) enforce revision
  semantics. Diesel adapters implement the pattern with conditional UPDATE
  queries (`WHERE revision = expected`). Combined with idempotency keys, this
  provides safe retries for offline-first PWA scenarios.
- **2025-12-30:** `GET /api/v1/users/me/preferences` persists default
  preferences when none exist so responses always include a revisioned payload
  for offline caching. The endpoint is therefore a side-effecting read, guarded
  by a `user_preferences.user_id` primary key to prevent concurrent inserts and
  `Cache-Control: private, must-revalidate, no-cache` to avoid unsafe caching.
- **2026-12-29:** Before note or progress writes and replays, the annotations
  service asks
  `RouteAnnotationRepository::owns_route` whether the route belongs to the
  session user. The Diesel adapter tests both identifiers together. Missing,
  unowned and foreign routes produce the same not-found response. Database
  failures retain their error mapping. The annotations service owns this policy
  for route-scoped writes. The plan repository only looks up request
  identifiers and cannot establish ownership.
- **2025-12-30:** Route annotations responses return the full note list because
  note counts are expected to remain bounded by route POIs. If future work
  introduces unbounded annotations, pagination will be added to the query port
  and HTTP endpoint.
- **2026-01-05:** Add contract tests for PWA endpoint guarantees (optimistic
  concurrency, idempotency conflicts, deterministic replay). BDD scenarios
  exercise the HTTP adapter layer with test doubles for fast, deterministic
  validation. Repository-level tests with embedded PostgreSQL validate
  SQL-level revision semantics. This layered approach ensures clients can
  safely implement offline-first retry patterns while avoiding redundant test
  coverage.
- **2026-01-18:** Use `base-d` with the `eff_long` word list to generate
  hyphen-joined seed names for the seed registry CLI, replacing `lexis` to
  avoid licence concerns. The CLI writes registry updates atomically via a
  temporary file and rename to prevent partial writes.
- **2026-10-28:** The 2026-01-18 decision is superseded for the dependency
  only; its naming contract still holds. `base-d` was exchanged for
  `diceware_wordlists` (EFF long word list) plus `num-bigint` (radix
  conversion) to clear a reported advisory, and the encoder in
  `crates/example-data/src/seed_registry_cli/seed_name.rs` reproduces the
  retired implementation: the seed's decimal UTF-8 bytes are read as one
  big-endian integer and converted to base 7,776, emitting words most
  significant first and joining them with `-`. Every `u64` seed therefore keeps
  the name it already had, which property tests in
  `crates/example-data/tests/properties/seed_names.rs` check against an
  independent reference implementation. Names are opaque labels: the word list
  contains its own hyphens (`felt-tip`), so consumers must not split a name to
  recover its words. Atomic registry writes are unchanged.
- **2026-02-15:** `GET /api/v1/catalogue/explore` and
  `GET /api/v1/catalogue/descriptors` are session-authenticated read endpoints
  consuming `CatalogueRepository` and `DescriptorRepository` ports. Responses
  include `Cache-Control: private, no-cache, must-revalidate` and a top-level
  `generatedAt` RFC 3339 timestamp so clients can detect staleness. Response
  DTOs wrap domain snapshot types as opaque `serde_json::Value` fields to keep
  `ToSchema` derives in the inbound layer.
- **2026-03-22:** Roadmap item 5.1.1 replaces the `RouteCache` stub with
  `RedisRouteCache`, a driven adapter backed by `bb8-redis` pooling and
  JSON-encoded byte payloads. This change is intentionally adapter-first: it
  adds Redis contract coverage and error mapping, but does not yet wire cache
  reuse into route submission or HTTP request flows. Behaviour tests start a
  local `redis-server` process from `backend/src/test_support/redis.rs` so the
  adapter runs against a real Redis protocol server without booting the Actix
  application.

- **2026-03-24:** Add direction-aware cursors to the `pagination` crate. Cursors
  now embed a `Direction` enum (`Next` or `Prev`) to indicate traversal
  direction. The `Direction` enum derives `Default` with `Next` as the default
  value, ensuring backward-compatible decoding of cursors created before this
  change. Cursors without the `dir` field deserialize as `Direction::Next`,
  preserving existing forward-pagination behaviour. The opaque base64url JSON
  encoding remains unchanged; clients continue to treat cursors as opaque
  tokens. This enables bidirectional pagination without breaking existing
  cursor consumers.

### Web API and WebSocket Layer (Actix Web)

The **Actix Web** framework powers Wildside’s HTTP API layer, exposing RESTful
endpoints under a versioned path (e.g. `/api/v1/...`) and handling WebSocket
upgrades for real-time
features([2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L28-L36)
)(
[2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L38-L46)).
This layer is the primary **entry point** into the system, responsible for
receiving client requests, authenticating and validating them, then invoking
domain services or enqueuing jobs as needed.

**Responsibilities:** The Actix web server module handles:

- **Inbound adapter location:** HTTP adapters live in
  `backend/src/inbound/http`, keeping handlers thin (request parsing →
  domain/service call → response mapping). Session interactions are wrapped by a
  `SessionContext` helper so persistence or framework details stay out of the
  handler bodies.

- **Routing and HTTP endpoints:** Defining routes for all API functions (e.g.
  user login, fetching user profiles, initiating route generation,
  etc.)([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L130-L138)).
  Each endpoint is implemented as an async handler that uses domain logic or
  interacts with the database through domain ports. The API follows RESTful
  principles and uses JSON for request/response bodies.

- **Authentication and sessions:** Enforcing authentication (e.g. Bearer tokens
  or cookies) on protected endpoints. Wildside uses stateless, signed cookies
  for session management, via `actix-session` with cookie storage. A secret key
  is loaded from a secure source (Kubernetes Secret or Vault) at startup to sign
  cookies([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L145-L153)
  )(
  [3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L169-L177)).
  Session cookies are HTTPOnly and Secure, with SameSite policies adjustable
  by configuration for development vs
  production([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L147-L155)
  )(
  [3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L169-L178)).
  This provides a lightweight way to identify users without server-side
  sessions.

- **WebSocket endpoint:** Handling upgrades to `/ws` for real-time
  client-server
  communication([2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L38-L46)).
  When a client connects over WebSocket (after authenticating with a session
  token or bearer token), the server establishes a persistent connection for
  bi-directional messaging. This is used, for example, to push **route
  generation status** updates asynchronously to the client. Actix Web’s
  WebSocket support (via `actix-ws`) efficiently manages these connections. The
  server ensures security by validating the `Origin` of WebSocket upgrade
  requests against an allowlist (e.g., localhost for dev, and the official
  domain in prod) to prevent unauthorized cross-site WebSocket
  hijacking([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L40-L48)
  )(
  [1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L55-L63)).
  Connections with missing or invalid origins are rejected with clear error
  codes (400/403) and logged for
  auditing([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L53-L61)).
  The `/ws` entry point now lives in `backend/src/inbound/ws` as an inbound
  adapter. Incoming JSON messages are deserialized into domain commands and
  passed to `UserOnboardingService`, which emits domain events (e.g.,
  `UserCreated`, `DisplayNameRejected`). The WebSocket handler only serializes
  those events to wire payloads and maintains heartbeats, keeping transport
  concerns at the edge.

- **Delegating to domain logic:** The web handlers do minimal processing
  themselves; they parse inputs, perform light validation, then call into the
  **domain layer** (or orchestrate calls to other layers) to perform the
  business operation. For example, when a client requests a new route
  (`POST /api/v1/routes`), the Actix handler will authenticate the user,
  validate the JSON body, and then **enqueue a background job**
  (`GenerateRouteJob`) via the job queue adapter, rather than compute the route
  inline(
  [1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L135-L143)).
  It immediately returns a 202 Accepted with a request ID, allowing the
  expensive work to happen
  asynchronously([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L135-L143)).
  Another example: a `GET /api/v1/users` endpoint will call a domain service
  to fetch a page of users from the database (likely using the pagination
  service described later) and return the results.

- **Health and metrics endpoints:** The server exposes health check endpoints
  (e.g. `/health/ready` and `/health/live`) for Kubernetes liveness/readiness
  probes(
  [3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L139-L143)).
  It also mounts a Prometheus metrics endpoint (e.g. `/metrics`) which
  publishes application metrics for
  scraping([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L82-L90)
  )(
  [5](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/backend/src/main.rs#L93-L101)).
  These endpoints are lightweight and allow integration with ops tooling.

#### REST API Specification

All REST endpoints live under the `/api/v1` prefix and use JSON payloads.
Endpoints share a consistent error envelope so clients can rely on shape
stability.

| Method   | Path                                    | Description                                                                                                                                                                                                  | Authentication       |
| -------- | --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------- |
| `POST`   | `/api/v1/login`                         | Issue a session cookie from user credentials.                                                                                                                                                                | None                 |
| `GET`    | `/api/v1/users/me`                      | Return the authenticated user profile.                                                                                                                                                                       | Session cookie       |
| `GET`    | `/api/v1/users/me/preferences`          | Fetch the user’s preferences.                                                                                                                                                                                | Session cookie       |
| `PUT`    | `/api/v1/users/me/interests`            | Update the user’s selected interest themes.                                                                                                                                                                  | Session cookie       |
| `PUT`    | `/api/v1/users/me/preferences`          | Update interests, safety toggles, and unit system.                                                                                                                                                           | Session cookie       |
| `GET`    | `/api/v1/interest-themes`               | List all available interest themes.                                                                                                                                                                          | Optional             |
| `GET`    | `/api/v1/catalogue/explore`             | Fetch the Explore catalogue snapshot.                                                                                                                                                                        | Session cookie       |
| `GET`    | `/api/v1/catalogue/descriptors`         | Fetch descriptor registries (tags, badges, safety).                                                                                                                                                          | Session cookie       |
| `GET`    | `/api/v1/admin/enrichment/provenance`   | List persisted enrichment provenance rows with `limit` and `before` query params. Returns `{ records, nextBefore? }`, `400` for validation failures, and `503` when the reporting repository is unavailable. | Admin session cookie |
| `POST`   | `/api/v1/routes`                        | Request generation of a personalized walking route.                                                                                                                                                          | Session cookie       |
| `GET`    | `/api/v1/routes/{request_id}`           | Poll for completion or fetch a generated route.                                                                                                                                                              | Session cookie       |
| `GET`    | `/api/v1/routes/{route_id}`             | Fetch a generated route plan by ID.                                                                                                                                                                          | Session cookie       |
| `GET`    | `/api/v1/routes/{route_id}/annotations` | Fetch notes and progress for a route.                                                                                                                                                                        | Session cookie       |
| `POST`   | `/api/v1/routes/{route_id}/notes`       | Upsert a route note (idempotent).                                                                                                                                                                            | Session cookie       |
| `PUT`    | `/api/v1/routes/{route_id}/progress`    | Update route progress (idempotent).                                                                                                                                                                          | Session cookie       |
| `GET`    | `/api/v1/users/me/routes`               | List routes previously generated by the user.                                                                                                                                                                | Session cookie       |
| `GET`    | `/api/v1/offline/bundles`               | List offline bundle manifests.                                                                                                                                                                               | Session cookie       |
| `POST`   | `/api/v1/offline/bundles`               | Create an offline bundle manifest (idempotent).                                                                                                                                                              | Session cookie       |
| `DELETE` | `/api/v1/offline/bundles/{bundle_id}`   | Delete an offline bundle manifest (idempotent).                                                                                                                                                              | Session cookie       |
| `POST`   | `/api/v1/walk-sessions`                 | Record a walk session and completion projection.                                                                                                                                                             | Session cookie       |

Offline and walk-session HTTP handlers are inbound adapters only: they parse
request payloads, delegate to driving ports (`OfflineBundleCommand`,
`OfflineBundleQuery`, and `WalkSessionCommand`), then map domain responses to
JSON. Persistence remains behind outbound Diesel adapters and is never called
directly from handlers.

`PUT /api/v1/users/me/interests` updates the interest subset only and remains
available for backward compatibility, while
`GET/PUT /api/v1/users/me/preferences` exposes the full preference payload
(interests, safety toggles, and unit system) and should be preferred for new
clients.

Interests writes are not a separate aggregate. They update the
`user_preferences` row in place, share the same `revision` counter as full
preferences writes, preserve `safety_toggle_ids` and `unit_system`, and follow
the same optimistic-concurrency policy. A first interests write may omit
`expectedRevision` and creates revision `1`; once a preferences row exists,
`PUT /api/v1/users/me/interests` must receive `expectedRevision` and returns
HTTP `409 Conflict` with top-level `code: "conflict"` and nested `details`
containing `code: "revision_mismatch"`, `expectedRevision`, and
`actualRevision` when the token is stale or omitted.

`GET /api/v1/users/me/preferences` always returns a fully populated preferences
payload. When the user has never saved preferences, the service creates and
persists default preferences (revision 1) before responding so clients can
cache a stable baseline. Updates via `PUT /api/v1/users/me/preferences` require
`expectedRevision` once a record exists; omitting it yields a conflict to
prevent silent overwrites.

`POST /api/v1/routes` validates the request, hands it to the driving domain port
(`RouteService`), and allows the service to coordinate cache lookup,
idempotency tracking, queueing, and persistence. Responses follow the sequence
below:

- `202 Accepted` with `{ "request_id": "uuid" }` when a job starts. The
  handler also emits a `Location` header pointing to
  `/api/v1/routes/{request_id}` for polling.
- `409 Conflict` if the supplied `Idempotency-Key` header matches an
  existing payload with different parameters. Keys are persisted in PostgreSQL
  for 24 hours (configurable via `IDEMPOTENCY_TTL_HOURS`) so retries survive
  restarts.
- Standardized errors use the structure
  `{ "error": { "code": "string", "message": "string", "trace_id": "uuid" } }`
  allowing clients to correlate failures with server logs.

`GET /api/v1/routes/{request_id}` returns:

- `202 Accepted` with `Retry-After` while a job is pending.
- `200 OK` and the stored route once processing succeeds.
- `404 Not Found` when the identifier is unknown or has expired.

Request bodies must honour camelCase keys; responses use the same casing to
align with generated TypeScript clients. The example below illustrates the
minimum request envelope:

```json
{
  "startLocation": {
    "type": "Point",
    "coordinates": [-3.1883, 55.9533]
  },
  "durationMinutes": 60,
  "interestThemeIds": [
    "f47ac10b-58cc-4372-a567-0e02b2c3d479"
  ],
  "popularityBias": 0.7
}
```

#### Error handling boundary

Domain errors live in `backend/src/domain/error.rs` and stay
transport-agnostic. The inbound HTTP adapter applies the Actix `ResponseError`
mapping in `backend/src/inbound/http/error.rs`, translating error codes to HTTP
status codes, propagating the `trace-id` header when present, and redacting
`InternalError` payloads to the generic message "Internal server error".

### PWA data model alignment

The Progressive Web App (PWA) data model described in
`docs/wildside-pwa-data-model.md` introduces catalogue read models, descriptor
registries, and local-first user state. The backend must expose these shapes
through ports and repositories so the frontend can switch from fixtures to API
data without rewriting view components.

#### Domain modules

- `domain::catalogue` for route summaries, categories, themes, collections,
  trending highlights, and community picks.
- `domain::descriptors` for interest themes, tags, badges, safety toggles,
  and safety presets.
- `domain::routing` for route requests, route plans, stops, and POI
  projections.
- `domain::user` for profiles and preferences (interests, safety toggles,
  and unit system).
- `domain::annotations` for route notes and progress.
- `domain::offline` for offline bundle manifests (metadata only).
- `domain::walks` for walk sessions and completion summaries.

#### Driven ports (repositories)

- `CatalogueRepository` (read): returns `ExploreCatalogueSnapshot` plus
  catalogue entities used by Explore and Discover.
- `DescriptorRepository` (read): returns descriptor registries for interest
  themes, tags, badges, safety toggles, and safety presets.
- `RouteRepository` (read/write): persists route plans, resolves by
  `request_id` or `route_id`, and lists routes per user.
- `PoiRepository` (read): hydrates POIs for route plans and map overlays.
- `OsmPoiRepository` (write): upserts geofence-filtered OSM POIs keyed by
  `(element_type, id)` while keeping SQL and geometry mapping in outbound
  adapters.
- `OsmIngestionProvenanceRepository` (read/write): persists ingestion
  provenance (`source_url`, `input_digest`, `imported_at`, and geofence bounds)
  and exposes deterministic rerun lookups by `(geofence_id, input_digest)`.
- `EnrichmentProvenanceRepository` (read/write): persists Overpass enrichment
  provenance (`source_url`, `imported_at`, and request bounding box) and
  exposes newest-first reporting pages for admin observability endpoints.
- `OsmSourceRepository` (read): extracts POIs from `.osm.pbf` files through the
  `wildside-data` integration adapter without exposing parser details to the
  domain.
- `UserPreferencesRepository` (read/write): stores `UserPreferences` with
  optimistic concurrency via `revision`.
- `RouteAnnotationRepository` (read/write): manages `RouteNote` and
  `RouteProgress` aggregates with revision checks.
- `OfflineBundleRepository` (read/write): stores offline bundle manifests and
  progress status per user and device, including bounds/zoom metadata and owner
  scoping used by offline list/delete operations.
- `WalkSessionRepository` (read/write): persists walk sessions and completion
  summaries, including completion-only projections for finished sessions.
- `IdempotencyRepository` (read/write): persists idempotency keys for outbox
  style mutations (routes, notes, progress, offline bundles, preferences).
  Scopes keys by `MutationType` enum so the same client-generated UUID can be
  reused across different mutation types without collision. TTL is configurable
  via `IDEMPOTENCY_TTL_HOURS` environment variable (defaults to 24 hours).
- `ExampleDataRunsRepository` (read/write): records which example data seeds
  have been applied using `INSERT ... ON CONFLICT DO NOTHING` semantics. Guards
  against duplicate seeding on concurrent startups or restarts. Returns
  `SeedingResult::Applied` or `SeedingResult::AlreadySeeded` to distinguish
  between new and previously applied seeds. Provides `is_seeded` for read-only
  existence checks.
- `ExampleDataSeedRepository` (write): applies example data within a single
  transaction, recording the seed run and upserting users plus preferences.

> **Design decision (2026-02-03):** Example data seeding runs only when the
> backend is compiled with the `example-data` feature flag. Configuration is
> loaded with `ortho_config` using the `EXAMPLE_DATA_` prefix (for example
> `EXAMPLE_DATA_IS_ENABLED`, `EXAMPLE_DATA_SEED_NAME`, `EXAMPLE_DATA_COUNT`,
> and `EXAMPLE_DATA_REGISTRY_PATH`). The default registry path is
> `backend/fixtures/example-data/seeds.json`, and the default seed name is
> `mossy-owl`. Startup wiring invokes `ExampleDataSeeder` with the
> `DieselExampleDataSeedRepository`, ensuring the seed run record, users, and
> preferences are written atomically. `ExampleDataSeeder` receives a
> `mockable::Clock` so timestamping is deterministic in tests. When seeding is
> disabled, already applied, or a database URL is missing, the service logs the
> skip; registry parse failures or missing seeds abort startup to prevent
> partial demo data.
>
> **Design decision (2026-12-07):** `ExampleDataSettings` loads through
> OrthoConfig v0.12.0 with three precedence tiers: built-in defaults, a
> discovered configuration file selected by `EXAMPLE_DATA_CONFIG_PATH` or the
> `.example_data.toml` dotfile, and the `EXAMPLE_DATA_` environment layer.
> Automatic discovery checks `$XDG_CONFIG_HOME/example_data/config.toml`,
> the other XDG entries, and the home-directory candidates before the project
> `.example_data.toml`, which is the only automatic working-directory
> candidate; see the
> [users' guide](users-guide.md#example-data-seeding-configuration) for the
> full order. The derived `er-snapshots` command uses its own `ER_SNAPSHOTS_`
> configuration and
> does not read `EXAMPLE_DATA_CONFIG_PATH` or the example-data file. A
> non-empty selector is a required candidate: a missing, unreadable, or
> malformed selected file fails startup instead of silently falling back to the
> dotfile. Tests inject `MapEnv` discovery and merge sources rather than
> changing the process environment, and the manual loader applies the same
> cross-layer Serde-alias rule as the derived loader.

#### Demo data flow (startup seeding)

When the backend boots with `example-data` enabled, demo users and preferences
flow through the same hexagonal seams as production writes. The flow is:

1. Startup reads `ExampleDataSettings` from `ortho_config` using
   `EXAMPLE_DATA_` environment overrides.
2. `seed_example_data_on_startup` in `backend::example_data` checks whether
   seeding is enabled and whether a database pool is available.
3. The adapter loads the JSON registry
   (`backend/fixtures/example-data/seeds.json` by default) and resolves the
   configured seed name.
4. `ExampleDataSeeder` (domain service) generates deterministic users from
   `crates/example-data` and prepares validated domain entities.
5. `DieselExampleDataSeedRepository` applies the seed in one transaction:
   insert seed run marker (`example_data_runs`), then upsert `users` and
   `user_preferences`.
6. Startup logs one structured outcome: applied, already seeded, or skipped.

This keeps once-only semantics and transactional writes in outbound adapters,
while startup orchestration remains an inbound concern that depends on domain
services.

> **Design decision (2026-02-05):** Once-only startup seeding is validated with
> embedded Postgres behavioural scenarios that assert both outcome labels and
> persistent row counts. Repeat runs for the same seed key must keep user and
> preference counts unchanged, and registry/seed failures must not write any
> partial demo data rows.
>
> **Design decision (2026-02-06):** Roadmap item 3.1.1 establishes the schema
> baseline via Diesel migrations that add core spatial catalogue entities
> (`interest_themes`, `user_interest_themes`, `pois`, `poi_interest_themes`,
> and `route_pois`), catalogue read models, and descriptor registries with
> composite-key constraints and GiST/GIN indexes. `routes` is aligned to the
> architecture schema (`path` + `generation_params`) in the same baseline. For
> local embedded Postgres testing, the migration uses native geometric types
> (`PATH` and `POINT`) without requiring the PostGIS extension while preserving
> GiST/GIN index coverage and composite-key guarantees. Ingestion write
> operations are introduced behind domain ports
> (`CatalogueIngestionRepository` and `DescriptorIngestionRepository`) so
> persistence details remain confined to outbound adapters.
>
> **Design decision (2026-02-09):** Roadmap item 3.1.2 captures ER snapshots
> from migration-backed schemas through a domain port
> (`SchemaSnapshotRepository`) with a PostgreSQL outbound adapter. Snapshot
> generation is exposed via the inbound command
> `backend/src/bin/er_snapshots.rs`, which writes deterministic artefacts to
> `docs/diagrams/er/schema-baseline.mmd` and
> `docs/diagrams/er/schema-baseline.svg`. The Mermaid source is the canonical
> review artefact; the SVG is regenerated from it. Snapshot writes stage files
> atomically so renderer failures do not leave partial documentation output.
>
> **Design decision (2026-02-10):** Roadmap item 3.2.1 moves catalogue and
> descriptor ingestion payload ownership into the domain by introducing
> validated read-model entities (`RouteSummary`, `RouteCategory`, `Theme`,
> `RouteCollection`, `TrendingRouteHighlight`, `CommunityPick`, `Tag`,
> `Badge`, `SafetyToggle`, and `SafetyPreset`) plus shared value objects
> (`LocalizationMap` and `SemanticIconIdentifier`). Domain ports now consume
> these entities directly. JSONB and array serialization remain outbound
> concerns inside Diesel adapters, preserving hexagonal boundaries while
> enforcing localization and icon semantics before persistence.
>
> **Design decision (2026-02-12):** Roadmap item 3.2.2 adds read-side domain
> ports `CatalogueRepository` and `DescriptorRepository` with cohesive
> snapshot return types (`ExploreCatalogueSnapshot` and
> `DescriptorSnapshot`). Diesel adapters query all catalogue and descriptor
> tables with deterministic ordering (by `slug` for registries,
> `highlighted_at DESC` for trending, `picked_at DESC LIMIT 1` for the
> single community pick) and reconstruct validated domain entities through
> existing Draft constructors and JSON decode helpers. JSONB localization
> payloads are validated on read via `LocalizationMap::new` so malformed
> rows surface as typed `Query` errors rather than passing silently through
> the domain boundary. Snapshot structs are domain-owned so inbound HTTP
> adapters (3.2.3) can map them to endpoint responses without coupling to
> the persistence layer.
>
> **Design decision (2026-02-20):** Roadmap item 3.3.1 introduces domain-owned
> offline and walk-completion types (`OfflineBundle` and `WalkSession`) plus
> dedicated driven ports (`OfflineBundleRepository` and
> `WalkSessionRepository`). `OfflineBundle` now validates bundle scope
> invariants (route vs region references), bounds ordering, zoom ranges, and
> status/progress compatibility before persistence. `WalkSession` validates
> chronological ordering (`ended_at >= started_at`), duplicate stat categories,
> and duplicate highlighted POI identifiers, and exposes
> `WalkCompletionSummary` as a derived, completion-only projection. Behavioural
> contract tests run these repository interfaces against embedded PostgreSQL
> (`pgtestkit`) to prove query-error mapping and persistence
> round-tripping while keeping all storage mechanics outside the domain module.
>
> **Design decision (2026-02-20):** Roadmap item 3.3.2 persists offline and
> walk-completion data through migration-backed PostgreSQL tables
> (`offline_bundles` and `walk_sessions`) with explicit audit timestamps,
> bounds metadata, and zoom metadata. `offline_bundles` stores
> `[min_lng, min_lat, max_lng, max_lat]` as a constrained float array with
> `min_zoom`/`max_zoom` range checks and `updated_at` trigger updates.
> `walk_sessions` stores completion payloads (`primary_stats`,
> `secondary_stats`, and highlighted POI IDs) with `ended_at >= started_at`
> constraints plus a completed-session index for summary reads.
> `DieselOfflineBundleRepository` and `DieselWalkSessionRepository` implement
> the corresponding driven ports so SQL remains confined to outbound adapters.
> Adapter/unit tests (`rstest`) and behavioural contracts (`rstest-bdd`) run
> against `pgtestkit` databases, including schema-loss unhappy
> paths and completion/ordering edge cases.
>
> **Design decision (2026-02-22):** Roadmap item 3.3.3 wires
> `GET/POST/DELETE /api/v1/offline/bundles` and
> `POST /api/v1/walk-sessions` through explicit driving ports in the domain:
> `OfflineBundleCommand`, `OfflineBundleQuery`, and `WalkSessionCommand`.
> Inbound Actix handlers now pass session-scoped requests into these ports and
> return stable identifiers from domain responses (`bundleId` and `sessionId`),
> plus idempotency replay metadata for offline mutations. This keeps
> idempotency policy and ownership checks in domain services while outbound
> repositories remain the only layer with SQL/persistence details.
>
> **Design decision (2026-02-24):** Roadmap item 3.4.1 introduces the
> `ingest-osm` CLI as an inbound command adapter
> (`backend/src/bin/ingest_osm.rs`)
> backed by a dedicated driving port (`OsmIngestionCommand`). The command
> delegates to a domain service that enforces backend-owned ingestion behaviour:
> launch geofence filtering, provenance persistence, and deterministic reruns
> keyed by `(geofence_id, input_digest)`. Outbound concerns are split into
> three driven ports: `OsmSourceRepository` (wrapping `wildside-data`
> ingestion),
> `OsmPoiRepository` (POI upserts into `pois`), and
> `OsmIngestionProvenanceRepository` (rerun-key lookup and provenance writes).
> This keeps parser and SQL details outside the domain while preserving an
> auditable rerun contract for launch geofences.
>
> **Design decision (2026-02-26):** Roadmap item 3.5.1 introduces a domain
> schema-audit operation for user-state persistence using the existing
> `SchemaSnapshotRepository` port. The audit is implemented in
> `backend::domain::user_state_schema_audit` and evaluated via
> `UserStateSchemaAuditReport`. Current baseline findings are:
> login credential persistence is missing in schema-backed storage,
> users/profile storage is covered by the `users` table, and interests storage
> is ambiguous because both `user_preferences.interest_theme_ids` and
> `user_interest_themes` are present. Based on that audit, migrations are not
> required for the current minimal profile model, and interests storage
> canonicalization still requires migration while baseline revision tracking and
> stale-write conflict handling are already supported by
> `user_preferences.revision`. The canonical audit record is
> documented in `docs/user-state-schema-audit-3-5-1.md`.
>
> **Design decision (2026-02-28):** Roadmap item 3.5.2 replaces fixture-backed
> `LoginService` and `UsersQuery` wiring in
> `backend/src/server/state_builders.rs` with explicit DB-backed adapters when
> `config.db_pool` is present: `DieselLoginService` and `DieselUsersQuery`,
> both backed by `DieselUserRepository`. This keeps SQL ownership in outbound
> adapters while preserving fixture fallback when no DB pool is configured.
> `POST /api/v1/login` preserves session-cookie and unauthorized envelope
> behaviour, and `GET /api/v1/users` preserves session enforcement and response
> envelope contracts. Dedicated startup-mode coverage lives in
> `backend/tests/diesel_login_users_adapters.rs` (`rstest`) and
> `backend/tests/user_state_startup_modes_bdd.rs` (`rstest-bdd`) with embedded
> PostgreSQL helpers. Credential-storage schema remains intentionally unchanged
> in 3.5.2 and continues to be tracked in
> `docs/user-state-schema-audit-3-5-1.md`.
>
> **Design decision (2026-03-04):** Roadmap item 3.5.3 closes profile and
> interests adapter parity by choosing dedicated outbound adapters instead of
> extending `DieselUserRepository` to implement `UserProfileQuery` and
> `UserInterestsCommand` directly. DB-present startup now resolves profile and
> interests via explicit adapter types (`DieselUserProfileQuery` and
> `DieselUserInterestsCommand`), while DB-absent startup keeps fixture fallback
> behaviour. This strategy preserves repository cohesion, localizes dual-model
> interests persistence mapping to the interests adapter, and avoids growing
> `DieselUserRepository` into a mixed-responsibility type. Roadmap item 3.5.4
> then completed the shared-revision write contract so interests writes now use
> the same optimistic-concurrency semantics as full preferences updates.
>
> **Design decision (2026-05-26):** Roadmap item 3.5.5 hardens the HTTP state
> composition root with a private user-state port bundle in
> `backend/src/server/state_builders.rs`. `build_http_state` still owns the
> public startup boundary, but login, users, profile, interests, preferences,
> and route-annotation port selection now pass through one explicit helper seam
> before being inserted into `HttpStatePorts` and `HttpStateExtraPorts`.
> DB-present mode continues to select outbound Diesel adapters, DB-absent mode
> continues to select fixture fallbacks, and regression coverage asserts the
> selected adapter through current-user, users-list, and preferences responses.
> The helper remains private so persistence details stay confined to outbound
> adapters and HTTP handlers continue to consume domain ports only.

For screen readers: The following sequence diagram shows the idempotent offline
bundle upsert flow, including replay handling and duplicate-key race recovery.

```mermaid
sequenceDiagram
    autonumber
    actor Client
    participant HTTP as "HTTP Handler"
    participant Domain as "Domain Service"
    participant Idempotency as "Idempotency Repo"
    participant Bundle as "Bundle Repo"
    Client->>HTTP: POST /api/v1/offline/bundles (Idempotency-Key)
    HTTP->>HTTP: Parse & validate payload
    HTTP->>Domain: upsert_bundle(request)
    Domain->>Domain: Compute payload_hash / idempotency context
    Domain->>Idempotency: lookup(idempotency_key)
    alt Matching record found
        Idempotency-->>Domain: stored response (matching)
        Domain-->>HTTP: UpsertResponse (is_replayed = true)
    else Not found
        Idempotency-->>Domain: NotFound
        Domain->>Bundle: validate ownership & persist bundle
        Bundle-->>Domain: Saved bundle
        Domain->>Idempotency: store(key, serialized_response)
        Idempotency-->>Domain: Stored
        Domain-->>HTTP: UpsertResponse (is_replayed = false)
    else DuplicateKey race
        Idempotency-->>Domain: DuplicateKey
        Domain->>Idempotency: lookup(key)
        alt Payloads match
            Idempotency-->>Domain: stored response (matching)
            Domain-->>HTTP: UpsertResponse (is_replayed = true)
        else Conflicting payload
            Idempotency-->>Domain: stored response (conflict)
            Domain-->>HTTP: Error(Conflict)
        end
    end
    HTTP-->>Client: JSON response
```

*Figure: Offline bundle upsert sequence showing idempotency lookup,
persistence, and replay/conflict outcomes.*

For screen readers: The following sequence diagram shows authenticated walk
session creation, including ownership checks when a session identifier already
exists.

```mermaid
sequenceDiagram
    autonumber
    actor Client
    participant HTTP as "HTTP Handler"
    participant Auth as "Session Context"
    participant Domain as "WalkSession Service"
    participant WalkRepo as "Walk Session Repo"
    Client->>HTTP: POST /api/v1/walk-sessions (authenticated)
    HTTP->>Auth: Resolve user_id from session
    Auth-->>HTTP: UserId
    HTTP->>HTTP: Parse & validate payload (UUIDs, timestamps, stat kinds)
    HTTP->>Domain: create_session(request)
    Domain->>WalkRepo: find_by_id(session_id)
    alt Existing session found
        WalkRepo-->>Domain: Some(session)
        Domain->>Domain: Validate ownership (user_id)
        alt Owner mismatch
            Domain-->>HTTP: Error(Forbidden)
        else Owner matches
            Domain-->>HTTP: CreateWalkSessionResponse (existing)
        end
    else New session
        WalkRepo-->>Domain: None
        Domain->>WalkRepo: persist(new session)
        WalkRepo-->>Domain: Persisted session
        Domain-->>HTTP: CreateWalkSessionResponse
    end
    HTTP-->>Client: JSON response
```

*Figure: Walk session creation sequence showing session-authenticated parsing,
ownership validation, and create-or-return behaviour.*

#### Driving ports (services and queries)

- `ExploreCatalogueQuery` composes catalogue and descriptor repositories into
  a single Explore snapshot.
- `UserPreferencesCommand` replaces interest-only updates with preference
  updates that include safety toggles and units.
- `RouteAnnotationsCommand` handles note upserts and progress updates with
  idempotency checks.
- `OfflineBundleCommand` creates, updates, and deletes bundle manifests.
- `WalkSessionCommand` records walk sessions and returns completion summaries.
- `OsmIngestionCommand` executes the `ingest-osm` workflow and returns
  executed/replayed outcomes for deterministic reruns.

`GET/POST/DELETE /api/v1/offline/bundles` is backed by `OfflineBundleQuery`/
`OfflineBundleCommand`, and `POST /api/v1/walk-sessions` is backed by
`WalkSessionCommand`. This keeps transport parsing, domain orchestration, and
persistence concerns separated across inbound adapters, driving ports, and
driven ports.

All ports retain the existing rules: domain types enforce invariants,
localizations are stored as `EntityLocalizations`, and adapters map infra
errors into domain enums. Adapters must never introduce UI-layer data such as
CSS classes; instead, use semantic identifiers like `icon_key` and let the PWA
resolve them.

#### Catalogue and user state diagrams

For screen readers: The following entity-relationship diagram shows how
catalogue entities, descriptors, and user state relate to routes and users.
`localizations` columns store the `EntityLocalizations` shape defined in
`docs/wildside-pwa-data-model.md`.

Generated migration-backed snapshots are version-controlled for traceability:

- Mermaid source: `docs/diagrams/er/schema-baseline.mmd`
- Rendered SVG: `docs/diagrams/er/schema-baseline.svg`

```mermaid
erDiagram
  Users {
    uuid id PK
    text email
  }

  Routes {
    uuid id PK
    uuid user_id FK
  }

  RouteSummaries {
    uuid id PK
    uuid route_id FK
    uuid category_id FK
    uuid theme_id FK
    jsonb localizations
  }

  RouteCategories {
    uuid id PK
    text slug
    jsonb localizations
  }

  Themes {
    uuid id PK
    text slug
    text icon_key
    jsonb localizations
  }

  RouteCollections {
    uuid id PK
    text slug
    text icon_key
    jsonb localizations
  }

  TrendingRouteHighlights {
    uuid id PK
    uuid route_summary_id FK
    timestamptz highlighted_at
  }

  CommunityPicks {
    uuid id PK
    uuid route_summary_id FK
    uuid user_id FK
    timestamptz picked_at
  }

  Tags {
    uuid id PK
    text slug
    text icon_key
    jsonb localizations
  }

  Badges {
    uuid id PK
    text slug
    text icon_key
    jsonb localizations
  }

  SafetyToggles {
    uuid id PK
    text slug
    text icon_key
    jsonb localizations
  }

  SafetyPresets {
    uuid id PK
    text slug
    text icon_key
    jsonb localizations
  }

  RouteNotes {
    uuid id PK
    uuid route_id FK
    uuid user_id FK
    int revision
    text body
    timestamptz created_at
    timestamptz updated_at
  }

  RouteProgress {
    uuid id PK
    uuid route_id FK
    uuid user_id FK
    int revision
    jsonb progress_payload
    timestamptz updated_at
  }

  OfflineBundles {
    uuid id PK
    uuid user_id FK
    text device_id
    jsonb bounds
    int min_zoom
    int max_zoom
    text status
    numeric progress
    timestamptz created_at
    timestamptz updated_at
  }

  WalkSessions {
    uuid id PK
    uuid user_id FK
    uuid route_id FK
    jsonb completion_summary
    timestamptz started_at
    timestamptz ended_at
  }

  Users ||--o{ Routes : owns
  Routes ||--|| RouteSummaries : summarized_by
  RouteCategories ||--o{ RouteSummaries : categorizes
  Themes ||--o{ RouteSummaries : themed_by
  RouteCollections ||--o{ RouteSummaries : collected_in
  RouteSummaries ||--o{ TrendingRouteHighlights : can_be_trending
  RouteSummaries ||--o{ CommunityPicks : can_be_picked
  Users ||--o{ CommunityPicks : picks

  Routes ||--o{ RouteNotes : annotated_by
  Users ||--o{ RouteNotes : writes

  Routes ||--o{ RouteProgress : progressed_by
  Users ||--o{ RouteProgress : tracks

  Users ||--o{ OfflineBundles : owns

  Users ||--o{ WalkSessions : walks
  Routes ||--o{ WalkSessions : completed_on
```

For screen readers: The following sequence diagram shows the idempotent
preference update flow, including how idempotency keys are reserved and how
conflicts are reported.

```mermaid
sequenceDiagram
  actor User
  participant PWA as PWA_client
  participant API as PreferencesEndpoint
  participant Cmd as UserPreferencesCommand
  participant IdRepo as IdempotencyRepository
  participant PrefRepo as UserPreferencesRepository

  User->>PWA: Change preferences (interests, safety, units)
  PWA->>API: PUT /api/v1/users/me/preferences (Idempotency-Key header)
  API->>Cmd: updatePreferences(userId, preferences, idempotencyKeyHeader)

  Cmd->>IdRepo: reserveKey(userId, idempotencyKey, requestFingerprint)
  alt key_seen_with_same_fingerprint
    IdRepo-->>Cmd: stored_response
    Cmd-->>API: replay stored_response
    API-->>PWA: 200 OK (replayed, deterministic body)
  else key_conflict_different_fingerprint
    IdRepo-->>Cmd: conflict
    Cmd-->>API: raise conflict_error
    API-->>PWA: 409 Conflict
  else key_new
    IdRepo-->>Cmd: reserved
    Cmd->>PrefRepo: putUserPreferences(userId, preferences, expectedRevision)
    PrefRepo-->>Cmd: updated_preferences
    Cmd->>IdRepo: storeResponse(userId, idempotencyKey, responseEnvelope)
    Cmd-->>API: updated_preferences
    API-->>PWA: 200 OK (new revision)
  end
```

> **Design decision (2025-12-28):** Introduce a shared `IdempotencyRepository`
> port that scopes idempotency keys by `MutationType` enum (routes, notes,
> progress, preferences, bundles). The composite primary key
> `(key, user_id, mutation_type)` allows clients to reuse the same UUID across
> different
> mutation types without collision. TTL is configurable via
> `IDEMPOTENCY_TTL_HOURS` (default 24 hours, clamped between 1 hour and 10
> years) and read at application start through the
> `crate::config::idempotency` adapter's `idempotency_config_from_env`, which
> takes an injected `IdempotencyEnv` (see
> [ADR 002](adrs/adr-0002-environment-seam-taxonomy.md)). The domain holds only
> the
> pure `IdempotencyConfig` value object. The domain defines `MutationType` with
> `FromStr`, `Display`, and serde traits for consistent serialization. The
> Diesel adapter `DieselIdempotencyRepository` stores the mutation type as a
> TEXT column with a CHECK constraint. This design unifies idempotency handling
> for all outbox-backed mutations while remaining open to per-mutation-type TTL
> overrides in the future.

#### WebSocket Message Contracts

The `/ws` endpoint upgrades authenticated requests using the session cookie.
All frames are JSON objects with a `type` discriminator.

- **Server → Client `route_generation_status`:**
  - `requestId` (UUID string) links to the HTTP request.
  - `status` enumerates `queued`, `running`, `succeeded`, or `failed`.
  - `progress` reports completion percentage (0–100).
  - `routeId` appears when `status == "succeeded"`.
  - `error` is a short machine-parsable string when `status == "failed"`.
  - `timestamp` records an ISO 8601 instant for observability.
- **Client → Server `update_location` (future navigation mode):**
  - `routeId` identifies the active walk.
  - `location` supplies a GeoJSON `Point`.

Messages are rejected if they fail JSON schema validation; the server echoes
`trace_id` values in error replies so clients can report issues accurately.

#### Session Configuration and Rotation

Wildside relies on `actix-session` with `CookieSessionStore` to keep session
state entirely client-side. The production configuration must observe the
following rules:

- Load the signing key from `SESSION_KEY_FILE`; require ≥64 bytes in release
  builds and zeroize the raw bytes after deriving `Key`.
- Abort start-up unless a key is available. Development builds may fall back
  to an ephemeral key; release builds require `SESSION_ALLOW_EPHEMERAL=0` and
  fail fast if the toggle is missing or malformed.
- Default cookie attributes: `Secure=true`, `HttpOnly=true`,
  `SameSite=Strict`, path `/`, two-hour TTL via `PersistentSession`. Override
  with `SESSION_SAMESITE` and `SESSION_COOKIE_SECURE` when working with preview
  domains or identity-provider redirects. `SameSite=None` demands `Secure=true`.
- Release builds require explicit `SESSION_COOKIE_SECURE` and
  `SESSION_SAMESITE` values; missing or invalid settings abort start-up.

Sessions intentionally avoid Redis or database storage, keeping the web tier
stateless and allowing horizontal scaling without stickiness.

##### Key fingerprinting

On startup, the backend logs a truncated SHA-256 fingerprint of the active
signing key for operational visibility. The fingerprint is the first 8 bytes of
the hash encoded as 16 hexadecimal characters. Example log entry:

```json
{"level":"INFO","message":"session signing key loaded","fingerprint":"a1b2c3d4e5f67890"}
```

Operators use fingerprints to verify which key is active across replicas and to
confirm rotation completed successfully. The fingerprint module is located at
`backend/src/inbound/http/session_config/fingerprint.rs`.

##### Key rotation procedure

Rotation relies on **rolling deployment overlap** rather than in-app dual-key
validation. During rotation:

1. Publish the new key to the Kubernetes Secret.
2. Trigger a rolling deployment (`kubectl rollout restart`).
3. New pods start with the new key; old pods continue with the old key.
4. After all old pods terminate, only the new key is active.

The 2-hour session TTL means existing sessions expire naturally within the
overlap window. Users routed to new pods during rotation receive new sessions.

###### Requirements for zero-downtime rotation

- At least 2 replicas must be running.
- The Helm chart's `sessionSecret.enabled` must be `true`.
- The deployment must use `maxUnavailable: 0` (the default).

**Automation:** Use `scripts/rotate_session_key.py` to automate the rotation
procedure. The script generates a new key, updates the secret, triggers the
rollout, and outputs fingerprints for audit logging.

**Runbook:** See `docs/runbooks/session-key-rotation.md` for the complete
rotation procedure, post-rotation verification, rollback steps, and
troubleshooting guidance.

*Figure: Session key rotation sequence showing the operator-initiated workflow
from key generation through rolling deployment and fingerprint verification.*

```mermaid
sequenceDiagram
  actor Operator
  participant Script as RotateSessionKeyScript
  participant Kubectl
  participant K8sAPI
  participant Deployment as wildside-backend
  participant Pod as BackendPods

  Operator->>Script: Run rotate_session_key_py with namespace, secret, deployment

  Script->>Kubectl: get secret wildside-session-key
  Kubectl->>K8sAPI: HTTP GET secret
  K8sAPI-->>Kubectl: Base64 session_key
  Kubectl-->>Script: session_key bytes
  Script->>Script: compute old_fingerprint

  Script->>Script: generate new 64-byte key
  Script->>Script: compute new_fingerprint

  Script->>Kubectl: patch secret wildside-session-key with new key
  Kubectl->>K8sAPI: HTTP PATCH secret
  K8sAPI-->>Kubectl: 200 OK
  Kubectl-->>Script: Patch success

  Script->>Kubectl: rollout restart deployment/wildside-backend
  Kubectl->>K8sAPI: Trigger rolling restart
  K8sAPI-->>Deployment: Start new pods, terminate old pods

  loop For each new pod
    Deployment->>Pod: Start pod with updated secret volume
    Pod->>Pod: Read session_key file
    Pod->>Pod: compute fingerprint via key_fingerprint
    Pod->>Pod: log "session signing key loaded" with fingerprint
  end

  Script->>Kubectl: rollout status deployment/wildside-backend
  Kubectl->>K8sAPI: Watch rollout
  K8sAPI-->>Kubectl: Rollout complete
  Kubectl-->>Script: status success

  Script-->>Operator: Print old and new fingerprints and verification steps
```

**Hexagonal perspective:** In hexagonal terms, Actix Web is an **outer
adapter** – it converts external inputs (HTTP requests, WebSocket messages)
into calls to the core domain. It should contain no business decision-making;
instead it delegates to application services in the domain or to other adapters
(e.g. calling the persistence port for data). The routes and handlers are kept
thin. For example, the `POST /api/v1/routes` handler simply constructs a domain
`GenerateRouteJob` request and hands it off to the **job dispatch port**, then
returns a tracking
ID([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L135-L143)).
Similarly, WebSocket message handlers (if clients can send messages) would
parse the input and invoke domain logic or respond with domain-provided data.
By following this pattern, we ensure that the web layer can be modified (or
even replaced with a different framework or a gRPC interface) without impacting
core business logic.

**OpenAPI integration:** To guarantee that the API interface is well-defined
and to enable downstream clients, Wildside uses **OpenAPI** for API
documentation. Using the `utoipa` crate, the backend automatically derives an
OpenAPI spec from endpoint definitions and data
models([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L30-L38)).
This spec can be served at runtime (e.g. via an endpoint like
`/api-docs/openapi.json`) and is used to generate TypeScript API clients via
**Orval** in the frontend build
process([2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L6-L8)
)(
[2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L32-L40)).
In development mode, a Swagger UI is available at `/docs` for interactive API
exploration(
[5](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/backend/src/main.rs#L80-L88)
)(
[2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L42-L46)).
The OpenAPI documentation ensures that interface contracts remain clear and
versioned (the API is versioned under `/api/v1` prefix), and it aids in testing
and client generation.

**WebSocket AsyncAPI:** Similarly, the events and messages sent over the
WebSocket channel are documented using **AsyncAPI**
specifications([2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L6-L8)).
An AsyncAPI document (found in the `spec/asyncapi.yaml`) describes the message
schema for server-to-client events (like `UserCreated` or
`route_generation_status`) and any client-to-server messages. This serves as a
contract for real-time interactions, ensuring clients know how to handle
asynchronous messages. In practice, the server might generate or validate
against this spec for consistency. For example, when a route generation job
updates progress, the server broadcasts a message conforming to the
`route_generation_status` schema (including fields like `request_id`, `status`,
`progress` percentage,
etc.)([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L200-L209)
)(
[1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L232-L240)).
By maintaining the AsyncAPI spec, we can use tools or codegen for WebSocket
event handling in clients, and we guarantee that as the real-time API evolves
(new event types, etc.), it remains well-documented.

**Example – Route Generation via API & WS:** To illustrate the interplay: when
a client wants to generate a walking route, it sends an HTTP POST to
`/api/v1/routes` with parameters (start location, duration, interests). The
Actix API handler checks authentication, validates the JSON body, and
immediately enqueues a `GenerateRouteJob` to the background worker
queue([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L135-L143)).
It responds with `202 Accepted` and a JSON containing a new `request_id` (as a
UUID)(
[1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L176-L184)).
The client can then either poll `GET /api/v1/routes/{request_id}` for the
result or, more efficiently, listen on the WebSocket for a
`route_generation_status` message. The WebSocket connection (which the client
would have opened earlier) will receive events as the job progresses – e.g.
<!-- markdownlint-disable-next-line MD013 -->
`{"type": "route_generation_status", "request_id": "...", "status": "running", "progress": 50}` –
and ultimately a `status: "succeeded"` with `progress: 100` or a
`status: "failed"` with an error if something went
wrong([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L232-L240)
)(
[1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L234-L239)).
Once completed, the client can fetch or will receive the final route data (a
series of coordinates or POIs composing the path). This design decouples the
immediate request/response from the long-running process, improving
responsiveness.

**Additional API considerations:** The API layer also implements cross-cutting
concerns such as **idempotency** and **rate limiting** for certain endpoints.
For example, the route generation endpoint supports an `Idempotency-Key`
header: if a client retries a request with the same key, within a configurable
window, the server will return the originally generated `request_id` (or result
if ready) instead of duplicating
work([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L153-L161)).
If the payload differs for the same key, the server rejects it with a
`409 Conflict`, ensuring
consistency([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L155-L162)).
The key persistence (with TTL) is backed by the database to survive restarts.
Additionally, API calls are subject to rate limits per user (e.g. 60 route
requests per minute) to protect the
system([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L159-L162)).
These policies are enforced at the web layer, using middleware or simple
counters, and configuration for limits is adjustable.

**Observability (API & WS):** The Actix Web layer is instrumented with
middleware to collect **HTTP metrics** for every
request([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L81-L89)).
We use `actix-web-prom` (Prometheus middleware) to automatically count
requests and measure latency, partitioned by endpoint and status code (e.g.
counters like `http_requests_total{path,method,status}` and histograms like
`http_request_duration_seconds` )([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L81-L89)).
A global `/metrics` endpoint on the server exposes these metrics for Prometheus
scraping([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L82-L90)).
WebSocket usage is also tracked: we maintain a gauge of active WebSocket
connections and perhaps counters for messages sent/received. Each WebSocket
event type can be counted as well (e.g. number of `route_generation_status`
messages broadcast). These help ensure that real-time features are performing
as expected and to alert if, say, the number of connected clients spikes or
drops
suddenly([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L736-L744)).

In addition to metrics, the API layer leverages structured **tracing logs**.
Each incoming HTTP request or WS message is associated with a unique **trace
ID** (often the same as the request ID for route jobs, or a correlation ID
header) which is logged in all messages related to that
flow([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L712-L720)).
If a request triggers a background job, the trace ID is passed along so that
logs from the worker can be correlated with the original API call. This
end-to-end tracing is crucial for debugging complex interactions across
asynchronous boundaries. For example, if a user’s route generation failed, an
operator can search logs by the request’s trace ID and see the timeline: API
received request, job queued, job started, engine logs, error occurred, job
aborted, and failure event sent via WS – all tied
together([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L712-L720)).

Finally, **analytics events** are emitted from the API layer to a product
analytics service (PostHog). For significant user actions or outcomes, the
backend sends a custom event to PostHog’s API – e.g. an event `RouteGenerated`
with properties like route_length, number_of_pois, and perhaps the user’s
anonymized
ID([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L260-L266)).
Similarly, a `POIClicked` event might be recorded when a user views a point of
interest. These events feed into product metrics (funnel analysis, feature
adoption, etc.) and complement the low-level Prometheus metrics with high-level
usage
data([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L88-L95)).
The web layer has hooks or simply makes HTTP calls to PostHog asynchronously
(or the frontend sends these events; in either case the design accounts for
capturing such analytics).

### Domain Layer and Route Generation Engine

The **domain layer** encapsulates Wildside’s core business logic and rules. It
is implemented in the `backend/src/domain` module and related library crates.
This layer includes things like user domain logic (e.g. validating profile
data), route planning logic, and any other critical decision-making that is
independent of technical infrastructure. The domain layer is written in plain
Rust with no Actix, Diesel, or other framework specifics – instead it defines
**services** and **operations** as regular functions or methods, and it defines
**port** traits to abstract over external dependencies (for example, a
`RouteRepository` trait for saving/fetching routes, or a `JobQueue` trait to
enqueue jobs). In practice, those traits are implemented by adapters in the
`infra` layer (Diesel, Apalis, etc.), but the domain only depends on the trait,
not the concrete
implementation([2](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/repository-structure.md#L262-L265)).
This ensures the domain logic is easily testable and not tightly coupled to,
say, a SQL database or a web framework.

A key part of Wildside’s domain is the **Route Generation Engine**. This is
encapsulated in a separate Rust crate (`wildside-engine`), which the backend
uses as a
library([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L60-L63)).
The engine is responsible for computing the “most interesting” walking route
for a user given a start location, time budget, and interest preferences. Under
the hood, this engine tackles an Orienteering Problem (an NP-hard problem) by
scoring points of interest (POIs) and constructing an optimal path that
maximizes “interestingness” while fitting within the time/distance
constraints([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L125-L133)).
It uses heuristics and algorithms to evaluate which POIs to include and in
what order.

**Integration of engine:** The domain requests route computation through a
backend-owned inference port. An outbound adapter translates to the engine
crate API; engine types and provider I/O stay outside the backend domain. The
planned integration and persistence contract is specified in the
[tile delivery design](backend-tile-delivery-design.md). Because this
computation is CPU-intensive and can take significant time for non-trivial
inputs, the design offloads this to a background worker rather than running it
on the main Actix thread
pool([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L135-L143)).
The domain defines a job (e.g. `GenerateRouteJob`) which essentially wraps the
input parameters for route generation. When executed by a worker, the job’s
handler function will invoke the `wildside-engine` library’s API to actually
compute the
route([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L664-L671)).
By isolating it in a job, the API remains responsive and avoids blocking the
async runtime.

The same [`wildside-engine`](https://github.com/leynos/wildside-engine)
repository also provides offline ingestion capabilities. For roadmap task
`3.4.1`, the backend reuses the `wildside-data` library APIs (which also power
`wildside-cli ingest`) instead of reimplementing OSM parsing from scratch. In
this design, backend-owned ingestion concerns remain explicit:

- launch geofence filtering.
- provenance persistence in PostgreSQL.
- rerun determinism guarantees keyed by geofence and input digest.

The engine consumes POIs and travel times through its own library interfaces.
Backend outbound adapters supply compatible stores and providers; Diesel and
PostGIS access remain backend persistence concerns. The engine roadmap already
records a travel-time provider and native solver. The current public route
result contains endpoints, ordered POIs, and duration, but no walkable line
geometry. The [tile delivery design](backend-tile-delivery-design.md) records
upstream evidence and the proposed geometry and identity contract amendments.

The worker maps engine results into backend-owned values and persists route
geometry, ordered POIs, revision, and provenance atomically through the route
repository. Completion events are published through ports after commit, with
WebSocket delivery handled by an adapter. Persist request/job identity for
retry deduplication without assuming that the current `routes` table still
contains the historical `request_id` column. Tile requests read persisted
results and never run inference.

**On-demand data enrichment:** Backend application policy may use inference
outcomes or candidate counts to identify sparse data and dispatch an
`EnrichmentJob` through its queue port. This is backend orchestration, not an
engine dependency on Apalis, Overpass, or application tables. The proposed
engine failure contract must distinguish insufficient feasible data from
provider failures before automatic retry or enrichment decisions are enabled.
This enrichment job uses the **Overpass API** (a read API for OpenStreetMap
data) to query for more points of interest (e.g. all amenities or landmarks
within the bounding box of the
area)([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L666-L674)).
The results from Overpass are then inserted into our database (into the `pois`
table) so that future route requests in this area have more data to work with.
The enrichment is done asynchronously and can be prioritized lower (in a
separate queue) so it doesn’t block primary route
requests([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L654-L662)).
This hybrid approach (seed the database with known data, then enrich
on-the-fly when needed) ensures decent coverage without upfront importing
absolutely all OSM data. It also keeps the database size manageable by only
adding data where users actually go. The system respects Overpass usage
policies – e.g., rate limiting requests, adding a proper User-Agent and Contact
info, and backing off if the service returns 429 Too Many
Requests([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L380-L388)).
We also implement caching and deduplication for Overpass queries to avoid
redundant fetches. This enrichment mechanism runs in the background and updates
the DB, and we can emit events or logs when it completes (for monitoring).

**Domain model and other modules:** Besides route generation, the domain layer
includes other modules like **user management** (creating accounts, updating
profiles), **preferences** (storing user interest tags), and any
domain-specific rules (e.g., limiting how frequently a user can request routes,
or business rules about POI selection). These domain rules are kept in the
domain layer, while any database schema or web-specific code is kept out. Data
now flows exclusively through types defined in `backend::domain`, replacing the
previous `models` module. Each type exposes constructor functions (e.g.
`User::try_from_strings`) that validate invariants such as UUID formats or
non-empty display names, ensuring adapters cannot introduce invalid state. The
domain may add lighter convenience wrappers (for example `User::from_strings`)
when the inputs are compile-time constants, but runtime code is expected to
call the fallible constructors and propagate the domain errors. These
invariants mirror the validation rules captured in the AsyncAPI spec we
maintain for events (e.g., the display name regex and length documented in the
spec)(
[6](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/spec/asyncapi.yaml#L190-L198)).

> **Design decision (2025-10-30):** Establish a `backend::domain` module that
> owns all primitives previously exposed from `backend::models`. Domain types
> now enforce invariants in their constructors (`try_from_strings`/
> `try_with_*`) and
> expose read-only accessors instead of public fields. Adapters interact with
> these types via the validated constructors, keeping state immutable once
> created. HTTP error envelopes use the same pattern, guaranteeing that blank
> messages or trace identifiers never enter the system. This decision underpins
> future port introductions by ensuring every domain primitive is immutable and
> validated at the boundary.
>
> **Design decision (2025-11-09):** Establish `backend::domain::ports` as the
> canonical home for outbound port traits and their error enums. The module now
> exposes `RouteRepository`, `RouteCache`, `RouteQueue`, and `UserRepository`,
> each guarded by strongly typed errors such as `RoutePersistenceError` and
> `UserPersistenceError`. The initial design also listed a `RouteMetrics` port;
> that unused placeholder was removed on 2026-10-13, and route-cache metrics
> should be designed with the cache implementation. Introducing
> `RouteCacheKey` keeps cache identifiers validated inside the domain so caches
> cannot rely on ad hoc string keys. Driven adapters must map their backend
> failures into these enums, eliminating the previous `anyhow::Result` usage
> that obscured root causes and complicated retries. Contract tests exercise
> the new ports against ephemeral PostgreSQL instances provided by
> `pgtestkit`. The `pgtestkit` release archive ships a matching `pg_worker`
> helper, which every cluster lifecycle launches; root test environments use
> the helper to drop privileges safely when spinning up embedded clusters.
> [ADR-0008](adrs/adr-0008-embedded-postgres-harness-as-a-normal-dependency.md)
> records why `pgtestkit` is a normal `backend` dependency: the production
> `er-snapshots` binary also starts an embedded cluster for schema snapshots.
> Architecture-lint rejects `pgtestkit` imports in the domain and inbound
> layers, keeping the harness out of those hexagonal boundaries.

#### Domain Models and Invariants

Every inbound adapter converts wire-friendly DTOs into validated domain types
before invoking a port. Canonical examples include:

- `RouteRequest` — wraps the raw JSON payload, enforces coordinate range
  validation, duration bounds, and non-empty interest selections.
- `InterestThemeId` and `UserId` — newtypes around UUIDs guaranteeing correct
  namespace usage and enabling compile-time distinction between identifiers.
- `RouteCacheKey` — owns canonical cache-key derivation for route requests
  via `RouteCacheKey::for_route_request`, which applies namespacing and request
  normalization inside the domain layer. The outbound adapter
  (`backend/src/outbound/cache/redis_route_cache.rs`, type `RedisRouteCache`)
  only stores and retrieves pre-derived `RouteCacheKey` values; handlers and
  the Redis adapter never canonicalize payloads themselves. Derivation can
  return `CoordinateOutOfRange` when a coordinate-keyed number exceeds the
  supported magnitude and `RoundedCoordinateNotRepresentable` if the rounded
  number cannot be represented as JSON.
- `LoginCredentials` — trims usernames, zeroizes passwords via the `zeroize`
  crate, and exposes `LoginCredentials::try_from_parts` so `POST /api/v1/login`
  handlers never poke at DTO fields directly.

> **Design decision (2025-11-17):** The login endpoint now converts inbound
> payloads into `LoginCredentials` using the domain factory
> `LoginCredentials::try_from_parts`. This keeps username/password
> validation (trimming whitespace, rejecting blank inputs, zeroizing the secret
> when dropped) inside the domain and prevents adapter code from constructing
> domain structs by hand. The change also unblocks future work that will swap
> the hard-coded credential check for a real `UserRepository` because the
> adapter already deals with a validated domain object.
>
> **Design decision (2025-12-10):** Introduce `backend::outbound` as the home
> for driven adapter implementations. The module contains three sub-modules:
> `persistence` (Diesel/PostgreSQL), `cache` (Redis), and `queue`
> (Apalis/PostgreSQL plus the retained stub adapter for tests). The
> persistence adapter provides `DieselUserRepository` implementing
> `UserRepository` with async support via `diesel-async` and `bb8` connection
> pooling. The cache adapter now provides `RedisRouteCache`, which implements
> `RouteCache` with `bb8-redis` connection pooling and JSON payloads stored as
> raw Redis bytes. The queue adapter provides the PostgreSQL-backed
> `RouteQueue` implementation in
> `backend/src/outbound/queue/apalis_route_queue.rs`, while `StubRouteQueue`
> remains available for tests that do not need PostgreSQL. Internal Diesel,
> Redis, and Apalis details remain private to the adapters; only domain types
> cross the boundary. Migrations reside in `backend/migrations/` and define
> the PostgreSQL schema including audit timestamps and auto-update triggers.
>
> **Design decision (2025-12-19):** Introduce driving ports
> `UserProfileQuery` and `UserInterestsCommand` plus domain types
> `InterestThemeId` and `UserInterests` to support session-authenticated
> profile and interest updates. HTTP handlers for
> `/api/v1/users/me` and `/api/v1/users/me/interests` now require the session
> helper and delegate to these ports, keeping stateful behaviour behind the
> domain boundary while still emitting trace identifiers through the Trace
> middleware.

Adapters may not call domain services until a `Result<DomainType, DomainError>`
has been handled. This keeps invariants inside the hexagon and prevents
transport-specific representations (JSON strings, query params) from leaking
into the core. Outbound adapters perform the inverse mapping, translating
domain models and error enums into SQL records, Redis payloads, or HTTP bodies.

**Observability (Domain & Engine):** We measure the performance and outcomes of
the core route generation logic closely. The system records a **histogram
metric** for route computation duration (e.g.
`wildside_engine_route_duration_seconds`) to understand how long the engine
takes for various
requests([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L254-L262)).
We also count successes vs failures of route jobs
(`jobs_total{type="GenerateRoute",status="success|failure"}` )([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L729-L737)).
Provider calls and job outcomes are observed through backend metrics ports and
implemented by outbound telemetry adapters. Engine diagnostics are returned as
values; exporter dependencies do not enter the domain or engine interfaces. The
current synchronous solver API does not expose cancellation. A backend request
timeout alone cannot stop its work or release the occupied capacity. Bound
worker concurrency and retain capacity until completion, or isolate inference
in a process that can be terminated. A cooperative cancellation contract is
proposed in the engine roadmap follow-up. Timeout events reach clients through
the same event ports as other job failures; adapter-owned alerts can detect
sustained failures.

From a product standpoint, we also track the results of the route generation.
For example, when a route is successfully created, the system (or client) could
send a PostHog event “RouteGenerated” with properties like the number of POIs
in the route, the total distance, the categories of POIs included,
etc.([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L260-L265)).
This helps the team analyse what kinds of routes are popular and adjust the
engine’s heuristics over time.

In logs, because the engine runs inside a job which is traced, we include the
trace ID in any warnings/errors from the engine. If the engine crate is
developed by us, we can instrument it with `tracing` spans so that, for
example, we see sub-span timings for “fetch POIs from DB”, “compute optimal
path”, etc., in a structured way.

### Data Persistence Layer (PostgreSQL with Diesel & PostGIS)

Wildside stores transactional and spatial data in PostgreSQL. The current
baseline uses native `POINT` and `PATH`; roadmap section 6.1 adds PostGIS
geometry read models and provisions the extension explicitly. A single database
keeps spatial queries, JSONB enrichment, and transactional guarantees for user
data, routes, and enrichment provenance together.

#### Schema Overview

The diagram below summarizes the core entities and relationships. PostGIS types
are annotated using Mermaid-friendly labels; the actual schema uses the
canonical `GEOGRAPHY` and `GEOMETRY` column declarations.

```mermaid
erDiagram
    users {
        UUID id PK
        TIMESTAMPTZ created_at
        TIMESTAMPTZ updated_at
    }

    interest_themes {
        UUID id PK
        TEXT name UK
        TEXT description
    }

    user_interest_themes {
        UUID user_id PK, FK
        UUID theme_id PK, FK
    }

    pois {
        TEXT element_type PK
        BIGINT id PK
        GEOGRAPHY location "Point, 4326"
        JSONB osm_tags
        TEXT narrative
        REAL popularity_score
    }

    poi_interest_themes {
        TEXT poi_element_type PK, FK
        BIGINT poi_id PK, FK
        UUID theme_id PK, FK
    }

    routes {
        UUID id PK
        UUID user_id FK
        GEOMETRY path "LineString, 4326"
        JSONB generation_params
        TIMESTAMPTZ created_at
    }

    route_pois {
        UUID route_id PK, FK
        TEXT poi_element_type PK, FK
        BIGINT poi_id PK, FK
        INTEGER position
    }

    users ||--o{ user_interest_themes : "has"
    interest_themes ||--o{ user_interest_themes : "is chosen in"
    pois ||--o{ poi_interest_themes : "has"
    interest_themes ||--o{ poi_interest_themes : "is assigned to"
    users ||--o{ routes : "generates"
    routes ||--o{ route_pois : "contains"
    pois ||--o{ route_pois : "is part of"
```

#### Core Tables and Constraints

- `users` — UUID primary key with `gen_random_uuid()`, `created_at`, and
  `updated_at` timestamps. Additional profile columns live alongside these
  basics.
- `interest_themes` — catalogue of selectable themes. `name` is unique, and
  descriptions remain optional so copy can evolve without schema churn.
- `user_interest_themes` — join table enforcing one row per
  `(user_id, theme_id)` pair via a composite primary key.
- `pois` — mirror of OpenStreetMap entities. Composite primary key
  `(element_type, id)` stops duplicates. `location` is `GEOGRAPHY(Point, 4326)`
  with a GiST index; `osm_tags` uses JSONB with a GIN index where filter
  performance matters. `narrative` and `popularity_score` support enrichment.
- `poi_interest_themes` — associates POIs with themes through a composite
  primary key and foreign key back to `pois`.
- `routes` — stores generated walks. Includes optional `user_id`, a
  `GEOMETRY(LineString, 4326)` `path`, JSONB `generation_params`, and
  `created_at`. Clean-up jobs delete expired rows (default 24 hours).
- `route_pois` — ordered list of POIs per route. Enforces uniqueness on
  `(route_id, position)` to maintain deterministic ordering.

#### PWA catalogue and user state extensions

The PWA data model introduces catalogue read models, descriptor registries, and
local-first user state. The planned persistence additions include:

- `route_summaries`, `route_categories`, `themes`, `route_collections`,
  `trending_route_highlights`, and `community_picks` for Explore and Discover.
- `tags`, `badges`, `safety_toggles`, and `safety_presets` as descriptor
  registries, each with `localizations` stored as JSONB or translation tables.
- `route_notes` and `route_progress` for user annotations with `revision`
  counters and audit timestamps.
- `offline_bundles` for bundle manifests (bounds, zoom range, status, and
  progress), excluding tile bytes.
- `walk_sessions` for completion summaries and highlighted points of
  interest.

#### Offline bundle and walk completion persistence model

The following E-R diagram captures how offline bundle manifests and walk
completion records link back to users, routes, and highlighted POIs.

**Caption (text alternative):** E-R diagram showing that `User` owns
`OfflineBundle` records and completes `WalkSession` records. Each `WalkSession`
belongs to one `Route`, has many primary and secondary stats, and has many
highlighted POI links through `HighlightedPoi`, which references
`PointOfInterest`.

```mermaid
erDiagram
    User ||--o{ OfflineBundle : owns
    User ||--o{ WalkSession : completes
    Route ||--o{ WalkSession : is_walked_on

    OfflineBundle {
        uuid id
        uuid owner_user_id
        string device_id
        string kind
        uuid route_id
        string region_id
        float min_lng
        float min_lat
        float max_lng
        float max_lat
        smallint min_zoom
        smallint max_zoom
        bigint estimated_size_bytes
        timestamptz created_at
        timestamptz updated_at
        string status
        real progress
    }

    WalkSession {
        uuid id
        uuid user_id
        uuid route_id
        timestamptz started_at
        timestamptz ended_at
    }

    WalkPrimaryStat {
        uuid session_id
        string kind
        double value
    }

    WalkSecondaryStat {
        uuid session_id
        string kind
        double value
        string unit
    }

    HighlightedPoi {
        uuid session_id
        uuid poi_id
    }

    WalkSession ||--o{ WalkPrimaryStat : has_primary
    WalkSession ||--o{ WalkSecondaryStat : has_secondary
    WalkSession ||--o{ HighlightedPoi : highlights

    PointOfInterest ||--o{ HighlightedPoi : is_referenced

    User {
        uuid id
    }

    Route {
        uuid id
    }

    PointOfInterest {
        uuid id
    }
```

#### Walk session save and summary read sequence

The sequence below documents the write and read path for completed walks in the
hexagonal architecture.

**Caption (text alternative):** Sequence diagram showing two flows. In the
write flow, the user completes a walk, the PWA posts a session payload, the
domain validates `WalkSessionDraft`, invalid input returns HTTP 400, and valid
input is saved through the repository adapter into Postgres with HTTP 201. In
the read flow, the PWA requests summaries, the repository queries Postgres,
builds `WalkCompletionSummary` values, and returns HTTP 200.

```mermaid
sequenceDiagram
    actor user
    participant pwa as PWA
    participant http as BackendHttpApi
    participant domain as WalkSessionDomain
    participant repo as WalkSessionRepositoryAdapter
    participant db as PostgresDB

    user->>pwa: Complete walk on route
    pwa->>http: POST /walk_sessions with stats and highlighted_poi_ids

    http->>domain: Build WalkSessionDraft
    domain->>domain: WalkSession::new(draft)
    alt invalid session
        domain-->>http: Err WalkValidationError
        http-->>pwa: 400 Bad Request with validation error
    else valid session
        domain->>repo: save(&WalkSession)
        repo->>db: INSERT walk_sessions and stats
        db-->>repo: OK
        repo-->>domain: Ok
        domain-->>http: Ok
        http-->>pwa: 201 Created
    end

    user->>pwa: View past walks
    pwa->>http: GET /walk_summaries
    http->>repo: list_completion_summaries_for_user(&UserId)
    repo->>db: SELECT completed sessions and stats
    db-->>repo: rows
    repo->>domain: Build WalkCompletionSummary instances
    repo-->>http: Vec WalkCompletionSummary
    http-->>pwa: 200 OK with summaries
```

All catalogue and descriptor tables retain semantic identifiers (for example
`icon_key`) and avoid presentation-layer classes so the frontend can map tokens
locally.

Refer to the Diesel migrations for authoritative column definitions and
indices. All migrations are idempotent and ship with down scripts to enable
reproducible preview environments.

#### Migration and Async Access Strategy

`diesel` with `diesel_async` provides compile-time query safety while allowing
non-blocking handlers. Connections are pooled via `bb8` with a configurable
maximum (default 20). Each request borrows a connection, executes its queries,
and returns it immediately; domain services must never hold pooled connections
across `await` points.

Migrations run automatically in CI and on application start (guarded by an
`ALLOW_AUTOMIGRATE` toggle). Production deployments apply migrations via the
GitOps pipeline before new pods roll out, ensuring the binary always sees the
expected schema. Spatial indices (GiST on `location`, GIN on `osm_tags`) are
created after bulk imports to avoid slowdown during ingestion.

#### Data Seeding and Enrichment Workflow

Wildside uses a three-layer data strategy to keep POI coverage fresh:

1. **Foundational seeding:** A Rust CLI (`ingest-osm`) wraps ingestion
   primitives from
   [`wildside-engine`](https://github.com/leynos/wildside-engine)
   (`wildside-cli ingest` and `wildside-data`) to load curated `.osm.pbf`
   extracts into `pois`. `wildside-engine` currently provides deterministic POI
   extraction from OSM plus idempotent persistence in its SQLite artefacts. The
   backend import layer maps those results into PostGIS and adds launch
   geofence filtering plus provenance persistence (`source_url`, input digest,
   imported timestamp, geofence ID, and computed bounding box) so reruns remain
   deterministic and auditable per launch region.
2. **On-demand enrichment:** When the routing domain detects sparse POI
   coverage for a request, it enqueues an `EnrichmentJob`. The worker queries
   Overpass with a descriptive `User-Agent` and `Contact` header, enforces the
   published quotas (≤10 000 requests/day, ≤1 GiB transfer, default 180 s
   timeout), and serializes access via a semaphore (default two concurrent
   calls). Retries use jittered exponential backoff, and a circuit breaker
   pauses requests after repeated failures. Responses merge into `pois` through
   the same `UPSERT` path.
3. **Route caching:** Completed routes persist in PostgreSQL and are cached in
   Redis using canonicalized keys. The canonical form sorts the three theme
   arrays (`themes`, which holds slug-style names, plus `themeIds` and
   `interestThemeIds`, which hold UUID identifiers), rounds coordinates to five
   decimal places, serializes JSON with stable key ordering, and hashes the
   payload with SHA-256. Cache keys follow `route:v1:<sha256>`; anonymous
   routes expire after 24 hours with ±10 % jitter while saved routes remove the
   TTL. Rotate the namespace (`v2`, `v3`, …) whenever schema or engine changes
   invalidate cached content. The canonicalization seam lives in
   `backend/src/domain/ports/cache_key.rs`, which performs the array sorting
   and coordinate rounding before hashing. Coordinate-keyed numbers with
   magnitude above 180 are rejected with `CoordinateOutOfRange`; within that
   bound, rounding is a projection under LEM-1, not geographic validation. The
   contract is supported by a hand proof, example-based and property-based
   tests, the dense-boundary regression, and the scoped mutation check in
   `backend/src/domain/ports/cache_key/`;
   `backend/src/outbound/cache/redis_route_cache.rs` only persists the derived
   key and never re-canonicalizes payloads.

This workflow ensures first-run requests succeed quickly while the dataset
improves automatically for subsequent users.

##### 3.4.2 Implementation Decision (2026-02-26)

Roadmap item 3.4.2 is implemented with a domain-owned
`OverpassEnrichmentWorker` and explicit ports so infrastructure concerns remain
inside outbound adapters:

- `EnrichmentSource` defines the domain port; `OverpassHttpSource` is the
  outbound implementation for Overpass HTTP transport and response decoding.
- `OsmPoiRepository` remains the single persistence path for POI `UPSERT`s.
- `EnrichmentJobMetrics` records enrichment outcomes without exposing
  Prometheus types to the domain.

Worker policy defaults are set to two concurrent outbound calls (semaphore),
10,000 requests/day plus 1 GiB/day transfer quota, three retry attempts with
jittered exponential backoff, and a circuit breaker that opens after three
consecutive failures before allowing a half-open probe after cooldown.

##### 3.4.3 Design Decision (2026-02-28)

Roadmap item 3.4.3 introduces a dedicated enrichment provenance contract rather
than reusing ingestion provenance storage. The design keeps the same hexagonal
boundary discipline as 3.4.2:

- `OverpassEnrichmentWorker` remains domain-owned and writes enrichment
  provenance through a dedicated driven port.
- The persistence adapter owns PostgreSQL shape details and stores
  `{source_url, imported_at, bounds_min_lng, bounds_min_lat, bounds_max_lng, bounds_max_lat}`
  in PostgreSQL. Deterministic newest-first behaviour is a read-time guarantee
  provided by the listing query and repository response
  (`ORDER BY imported_at DESC, id DESC`), not by row storage order.
- Admin reporting is exposed through an inbound HTTP handler at
  `GET /api/v1/admin/enrichment/provenance`, with query parameters `limit`
  (default 50, max 200) and optional `before` (Request for Comments 3339 (RFC
  3339) `RFC3339|UUID` composite cursor; legacy RFC3339 is accepted as
  `RFC3339|ffffffff-ffff-ffff-ffff-ffffffffffff`). The endpoint requires an
  authenticated admin session and returns a response payload shaped as
  `{ records, nextBefore? }` where `nextBefore` is emitted in `RFC3339|UUID`
  form.

Failure policy for this endpoint is explicit: unauthenticated requests return
`401`, `limit` and `before` decoding or validation failures return `400`, and
provenance repository availability failures return `503` so operators can
distinguish transport availability from client input errors.

This section records the design contract implemented for roadmap item 3.4.3.

##### Shared pagination foundation crate (Roadmap 4.1.1)

Roadmap 4.1.1 introduces a standalone workspace crate at
`backend/crates/pagination` for shared pagination primitives. The root Cargo
workspace now includes `backend/crates/*` in its autodiscovery globs, so the
crate remains present when workspace-member sync rewrites the generated members
list.

The crate boundary is intentionally narrow:

- `Cursor<K>` provides opaque base64url JSON cursor encoding and decoding for
  stable ordered keys.
- `PageParams` normalizes the shared pagination query contract with defaults of
  `limit=20` and `max=100`, while leaving endpoint-specific narrower guardrails
  to inbound adapters.
- `Paginated<T>` and `PaginationLinks` provide transport-neutral response
  envelopes containing `self`, `next`, and `prev` links derived from a request
  URL.

Hexagonal boundary rules for this crate are explicit:

- It must not depend on Actix, Diesel, or backend domain modules.
- Inbound adapters remain responsible for HTTP error mapping and any endpoint-
  specific query aliases.
- Outbound adapters remain responsible for turning decoded cursor keys into
  repository-specific keyset filters and ordering clauses.

This foundation crate is intentionally generic and additive. Direction-aware
cursors (roadmap 4.1.2) are now implemented with a `Direction` enum supporting
`Next` and `Prev` variants. Endpoint adoption and admin provenance
compatibility work remain separate roadmap items in section 4.2.

Crate-level documentation (roadmap 4.1.3) now provides a self-contained
reference for developers integrating the pagination primitives. The
documentation covers ordering requirements (total ordering via composite
database indexes with UUID tie-breaking), default and maximum limits
(DEFAULT_LIMIT=20, MAX_LIMIT=100), error mapping guidelines (HTTP 400 for
client errors, HTTP 500 for serialization failures), and scope boundaries
(explicit statement of what the crate does not provide: Diesel filters, Actix
extractors, connection pooling, OpenAPI schema generation). The crate's module-
level documentation in cursor.rs, envelope.rs, and params.rs was expanded to
clarify integration contracts, including cursor encoding format (base64url
JSON), backward-compatibility behaviour of the `dir` field, link construction
query parameter preservation, and automatic limit normalization via the
Deserialize implementation.

Roadmap 4.2.2 adds the pagination-aware error contract for endpoint adoption.
The pagination crate now distinguishes unsupported decoded cursor directions
from generic deserialization failures with `CursorError::UnsupportedDirection`.
Inbound HTTP adapters map malformed cursor tokens to `invalid_cursor` and
unsupported directions to `unsupported_direction`, both as HTTP
`400 Bad Request` responses in the existing Wildside error envelope.

Repository and query ports may also surface pagination-aware errors when an
adapter detects an invalid page boundary below the HTTP parser. For the users
listing path, `UserPersistenceError::Pagination` carries `UserPaginationError`,
and the outbound query adapter maps those failures to HTTP-safe invalid-request
errors. Connection failures remain `503`, and ordinary database query failures
remain redacted `500` responses. Inbound adapters must not import Diesel or
outbound modules to make this mapping; the semantic error travels through the
port surface.

Pagination error mapping records structured `info` logs with the current
`traceId` when available. When the `metrics` feature is enabled, the server
also exposes `wildside_pagination_errors_total{code,source}` so maintainers can
track malformed cursor and unsupported-direction rates by adapter source.

Roadmap 4.2.3 records successful users-page deliveries through the
`PaginationPageMetrics` domain port and its `PrometheusPaginationPageMetrics`
outbound adapter. With the `metrics` feature enabled, the adapter exposes
`wildside_pagination_pages_total{endpoint,traversal,outcome,limit_source}` and
`wildside_pagination_rows_returned_total{endpoint,traversal}`. Their closed
label sets keep series cardinality bounded; neither metric changes the cursor
wire format or response envelope.

###### Public metrics ingress protection

The Helm chart protects the public `/metrics` path with an exact route to a
guard Service that selects the backend pods but targets privileged port 1. The
chart's default container security context runs the backend non-root with all
capabilities dropped, and the pod sets `net.ipv4.ip_unprivileged_port_start` to
`1024`. When ingress is enabled, the chart rejects root, privileged mode, and
any capability additions, privilege escalation, a capability drop list without
`ALL`, a conflicting `PORT`, path-rewriting annotations, and ingress paths
other than `/` with `Prefix`. The guard copies the allowlisted ingress
annotations, so it matches the same entrypoints and TLS mode as the main route,
and it holds `MaxInt-1000`, the highest priority Traefik accepts.

This boundary is live-verified against Traefik v3.8. Other ingress controllers
rely on exact-path precedence and the chart's render checks rather than a live
test. The in-cluster ServiceMonitor scrapes the backend ClusterIP service
directly and is rendered only when the Prometheus Operator API is available.
The accepted decision is recorded in
[ADR 006](adrs/adr-0006-public-metrics-ingress-guard.md); the
[ExecPlan](execplans/backend-4-2-3-enforce-pagination-telemetry.md) records its
evolution and live evidence.

##### 3.4.3 Pagination Compatibility Requirements (Phase 4, Future Work)

Opaque pagination remains deferred future work. The current public contract for
the 3.4.3 enrichment provenance endpoint is the `before`/`nextBefore` model
described above; no `cursor` query parameter or `nextCursor` response field is
implemented yet.

When Phase 4 work starts, the migration must preserve compatibility for
existing clients that currently use `before` and `nextBefore`.

Future compatibility requirements:

- Keep deterministic ordering on `(imported_at DESC, id DESC)` in both
  repository queries and supporting SQL indexes. Any future cursor filters must
  use the same composite key so page traversal remains lossless.
- Introduce `cursor` only as an additive transition on top of the existing
  `before` contract.
- Treat `before` and `cursor` as mutually exclusive once dual-mode support
  lands. Requests that provide both must return `400` with a validation error
  payload.
- Preserve endpoint-specific limit guardrails (`default 50`, `max 200`) even
  when the shared pagination crate defaults differ.
- Add any future cursor-mode response data without removing legacy fields
  during the transition. Existing clients must continue to parse
  `{ records, nextBefore? }` until deprecation is complete.
- Map future pagination decoding and direction errors to HTTP `400` and keep
  repository transport failures mapped to `503`.

Future implementation stages:

1. Introduce dual-mode request handling in domain and inbound adapters.
2. Implement strict composite keyset filtering for cursor mode while preserving
   legacy `before` behaviour.
3. Add transitional response fields such as `nextCursor` while retaining
   `nextBefore`.
4. Expand behavioural and integration tests to cover legacy and cursor flows,
   including identical `imported_at` tie boundaries.
5. Deprecate and remove legacy `before` support in a later release once
   clients have migrated.

### Map Tile Service (Martin)

Martin delivery is planned work tracked in backend roadmap section 6.1. The
[backend tile delivery design](backend-tile-delivery-design.md) specifies the
Helm resources, PostGIS migration, engine integration, function signature,
protected request path, and observability acceptance criteria.
[ADR 0007](adrs/adr-0007-protected-route-tile-delivery.md) records the proposed
choice to validate route grants in a backend adapter before forwarding to
Martin.

Public POI requests reach an allowlisted Martin source. Private route requests
reach the backend validator first; no public path exposes Martin's internal
route source. Martin uses read-only database credentials and the function
`get_route_tile(z integer, x integer, y integer, query_params json)` returning
MVT bytes. The backend supplies authorized route and revision parameters. JWT
verification does not run in PostGIS, and tile serving and telemetry remain
adapter concerns. Domain services use event and metrics ports only.

The current chart uses standard Kubernetes Ingress, restricted to `/` with
`Prefix` by the `/metrics` guard, and the current schema uses native PostgreSQL
`POINT` and `PATH`, not PostGIS geometry. Implementation must add explicit
geometry read models and inferred route persistence before enabling route
tiles, and must serve them from a tile host or Ingress object that keeps the
guard protections. The engine currently returns ordered POIs and duration; the
linked design proposes a separate engine roadmap PR for walkable geometry,
identity, and inference failure contracts. Neither a sequence of POIs nor a
legacy placeholder path is sufficient evidence of a walkable route.

### Background Job Execution (Apalis Workers)

Wildside uses a background job processing system to handle tasks that are too
slow or heavy to perform inline with an HTTP request. We chose **Apalis** – a
Rust background job framework – to manage this. The **background workers** run
as a separate process (or separate set of processes) from the main Actix Web
server, though they share the same codebase. The intended deployment shape is
to run the same binary in different roles, selected by bootstrap configuration
such as `WILDSIDE_MODE=worker` or a CLI flag, so the API server and worker
fleet can be deployed independently. The current `backend/src/main.rs`,
however, still boots only the Actix HTTP server; it does not yet switch into an
Apalis worker bootstrap path. Roadmap item 5.2.1 therefore covers only the
PostgreSQL-backed `RouteQueue` adapter, not request-path dispatch into
`RouteQueue` or the route-worker consumption flow.

**Job queue and Apalis config:** Apalis supports multiple backends for queues;
the current implementation uses **PostgreSQL** as the job broker (roadmap item
5.2.1). The choice of PostgreSQL over Redis for queue storage was made to
leverage existing PostgreSQL infrastructure and test harnesses (`pgtestkit`),
eliminating the need for an additional Advanced Message Queuing Protocol (AMQP)
broker service in production and testing. The hexagonal boundary – specifically
the `QueueProvider` trait and the domain-owned `RouteQueue` port – ensures that
migrating to an AMQP backend (e.g., RabbitMQ) is a contained adapter change if
queue throughput or routing requirements outgrow PostgreSQL
`NOTIFY`/`SKIP LOCKED` capabilities.

Each job family has a queue-specific retry policy. The implemented
`RetryingJobService` classifies a failure and, while the worker owns the row,
either writes its next `run_at` for a retryable failure or records the terminal
dead-letter classification, before returning the error for acknowledgement.
PostgreSQL makes the row eligible after that durable delay; waiting does not
occupy a worker slot. The polling interval limits timing precision, and load
can delay delivery further. `max_attempts` bounds deliveries across worker
leases, with one exception: a worker crash between its in-memory attempt
increment and acknowledgement can lose that in-flight attempt.

Orphan recovery can return a retired row to the fetcher, so the wrapper also
refuses a delivery whose attempt count already exceeds the stored
`max_attempts`, and a worker is built over `AttemptBoundStorage`. The claim
step then admits a row only while it still names the fetching worker, still
holds the attempt count the fetch captured, and still carries the
`wildside.retry.requeue_count` that fetch read; it stamps a fresh
`wildside.retry.claim_token`, and the acknowledgement binds the attempt count
the row stored during the delivery together with that token. The token is what
separates a stale delivery from a successor produced by a dead-letter requeue,
which resets `attempts` to zero and so makes the attempt count useless as a
generation, while the captured requeue counter stops that same stale delivery
from claiming the requeued row in the first place. Together the guards keep a
spent delivery from starting a handler and a stale delivery from claiming or
rewriting the replacement's row. Neither guard stops a handler that is already
running: its side effects can still overlap with a replacement delivery's work,
so handlers must remain idempotent. See
[ADR 0004](adrs/adr-0004-durable-retry-scheduling-for-apalis-jobs.md).

Fatal failures and exhausted retry budgets leave dead rows in `apalis.jobs`. The
`DeadLetterQueue` port lists them and provides guarded requeue and discard
operations. Requeue restores the current queue budget and records bounded
provenance in namespaced metadata. The
[operator runbook](runbooks/queue-retry-and-dead-letter-operations.md)
describes the SQL fallback. ADRs
[004](adrs/adr-0004-durable-retry-scheduling-for-apalis-jobs.md) and
[005](adrs/adr-0005-dead-letters-as-apalis-rows-behind-a-domain-port.md) record
the storage and retry decisions.

Worker composition, queue priorities, and job timeouts remain part of the
future deployment work. At the pinned Apalis release candidates, item 5.3.1
must use the durable wrapper without installing in-process retry middleware;
the fetcher and that middleware race at these versions. Re-evaluate the rule
with the V8 canaries during the 1.0 upgrade tracked by
[issue #550](https://github.com/leynos/wildside/issues/550).

**Roadmap item 5.2.1 scope:** As of roadmap item 5.2.1, the backend includes an
Apalis-backed `RouteQueue` driven adapter with PostgreSQL storage
(`backend/src/outbound/queue/apalis_route_queue.rs`). This adapter implements
the `RouteQueue` port trait using `apalis-postgres` (`PostgresStorage`) for job
persistence and maps infrastructure failures to domain-owned `JobDispatchError`
variants. The adapter uses a dedicated `sqlx::PgPool` for `PostgresStorage`,
independent of the Diesel `bb8` pool used by repository adapters even when both
connect to the same PostgreSQL instance. The Apalis job tables are managed by
`PostgresStorage::setup()`, not by Diesel migrations.

Importantly, 5.2.1 delivers the driven adapter itself but does not yet enable
request-path queue dispatch or worker consumption. The `TODO(#276)` markers in
`backend/src/domain/route_submission/mod.rs` (lines 241 and 295) remain
unchanged. Roadmap item 5.2.2 now supplies the job struct definitions;
request-path dispatch remains deferred. Item 5.2.3 supplies retry and
dead-letter handling, item 5.2.4 adds trace propagation, and item 5.3.1 adds
worker consumption and deployment. The roadmap's reference to replacing the
stub applies to the production queue implementation; the stub adapter
(`StubRouteQueue`) remains available for tests that do not require PostgreSQL.

**Job definitions:** Roadmap item 5.2.2 defines the durable domain payloads in
`backend/src/domain/jobs`. Both job families use a `#[serde(tag = "v")]`
versioning envelope with a current `"v1"` variant. Existing V1 variants use
`deny_unknown_fields`: adding any field, even an optional field, requires a new
variant such as V2 and a reviewed snapshot update.

- The HTTP `RouteRequest` DTO in
  `backend/src/inbound/http/routes/request.rs` converts into the typed
  `RouteSubmissionPayload` boundary in
  `backend/src/domain/ports/route_submission.rs`. That payload owns
  `RouteLocation`, `RouteCoordinates`, and `RoutePreferences`; the domain job
  boundary does not recover route fields from untyped JSON.
- `GenerateRouteJob` lives in
  `backend/src/domain/jobs/generate_route.rs`. V1 carries `request_id`, optional
  `idempotency_key`, `user_id`, typed `origin` and `destination`, optional
  typed `preferences`, and `enqueued_at`. Its typed
  `GenerateRouteJob::v1(GenerateRouteJobV1)` and
  `GenerateRouteJob::try_from_submission` constructors take typed inputs and
  construct the V1 job directly. They are infallible; malformed persisted
  envelopes are rejected during Serde decoding at the queue boundary.
- `EnrichmentJob` lives in
  `backend/src/domain/jobs/enrichment.rs`. V1 carries `job_id`, optional
  `idempotency_key`, a validated `BoundingBox`, sorted and deduplicated tags,
  and `enqueued_at`. `EnrichmentJob::to_enrichment_request` produces the
  vendor-neutral `EnrichmentRequest { job_id, bounding_box, tags }` owned by the
  `EnrichmentSource` port. An outbound adapter such as the Overpass HTTP
  source converts that contract into its provider-specific query and maps
  provider failures to `EnrichmentSourceError`; the domain does not name the
  provider request type.
- `BoundingBox` lives in `backend/src/domain/bounding_box.rs` and is the sole
  WGS84 bounding-box validator for jobs and offline ingestion. Its ordinary
  object-shaped Serde contract is retained for offline APIs; enrichment jobs
  use an explicit array-wire adapter for
  `[min_lng, min_lat, max_lng, max_lat]`. V1 rejects antimeridian-wrapped
  boxes, so callers spanning the dateline must split them first.
- `GeofenceBounds` in `backend/src/domain/osm_ingestion.rs` wraps
  `BoundingBox` and adds only inclusive `contains` and `as_array` compatibility
  for ingestion callers. It does not introduce a parallel WGS84 validation
  policy.

The idempotency key remains in the job payload as the durable wire-level source
of truth. Although the resolved dependency graph includes an `apalis-core`
release with framework-native task identity, queue dispatch builds a task with
the queue's attempt limit and calls `storage.push_task(task)`; it does not map
the V1 field into that task identity. Adapter mapping is deferred, and V1
`idempotency_key` remains authoritative until that future integration makes an
explicit source-of-truth decision.

Trace identifiers are deliberately absent from the V1 payloads. Roadmap item
5.2.4 owns trace propagation and will decide whether trace data travels in the
job payload, Apalis task metadata, or OpenTelemetry context. Until that work
lands, `request_id`/`job_id` provide stable identifiers but are not a complete
trace-propagation mechanism.

The `#[serde(tag = "v")]` envelope is V1-only today. V1-only consumers reject
unsupported versions (for example `"v": "v2"`) at the queue boundary rather
than producing a variant a handler could match. Producer and consumer rollout
must therefore be compatible: producers continue emitting V1 until every
consumer in the rollout understands the newer version, and consumers that
understand a newer version are deployed before producers begin emitting it.
`decode_job` is pure: it never logs payloads, emits warnings, or records decode
metrics. Roadmap item 5.2.2 defines no decode metric; the future 5.3.1
worker/consumer boundary owns safe warning and rejection metrics, 5.2.3 owns
retry/dead-letter handling, and 5.2.4 owns trace propagation. Worker handlers
then operate only on successfully deserialized envelope variants. Neither the
dispatch boundary nor the handlers may panic or silently drop a job on an
unsupported version.

This boundary is implemented by `decode_job` in
`backend/src/outbound/queue/job_decode.rs`. It reads the raw persisted
`serde_json::Value`, checks the `"v"` discriminant, and decodes into the
requested versioned job type. A missing or non-string version, or any
unreadable or structurally invalid payload, returns
`JobDispatchError::Rejected` with the fixed diagnostic `malformed job payload`.
Only a readable unsupported string version receives a diagnostic containing the
version; that value is control-escaped and capped at 64 UTF-8 bytes. The raw
payload is never included because it can contain user data. The consumer added
in 5.3.1 owns safe warning and rejection metrics for these results; the decoder
itself remains pure. The queue-processing error path then applies the
retry/dead-letter policy owned by 5.2.3.

**Communication between workers and API:** The workers operate asynchronously
from the API, so how does the API know to send WebSocket updates to the right
client? We implement a mechanism for the worker to notify the API server when a
job has progress or is done. One approach is for the worker to publish messages
to a Redis pub/sub channel or a side channel that the API server subscribes to.
For example, as the worker’s job runs, it could periodically publish a JSON
message like `{"request_id": X, "status": "running", "progress": 50}` to Redis.
The API server, which is subscribed (perhaps via a small background task in
Actix) to these channels, will then forward that to the appropriate WebSocket
client (we track which user/socket is waiting on that request_id). If direct
pub/sub is too complex, we could opt for a simpler approach: the client relies
on polling the GET route status endpoint for now (which reads from DB), and
only final completion is pushed via WS. However, the design intent is to have
real-time updates, so a pub/sub or direct push is preferable(
[3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L69-L77)
)(
[3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L72-L78)).
Ensuring thread-safe communication between the worker process and the Actix
server is crucial – using Redis as an intermediary decouples them nicely.

Because the API and worker share a database, another mechanism is possible: the
worker updates a `route_requests` table row with a status and progress, and the
Actix server could periodically query for changes. But this is less real-time
and adds load to DB. So, we lean towards the Redis channel approach for
immediate WS notifications.

**Scaling and mode switching:** With this design, we can scale the backend
horizontally. We could run, say, 2 replicas of the API server (behind the
ingress load balancer) to handle more concurrent users, and 4 replicas of the
worker to process jobs in parallel. The workers will compete for jobs from the
PostgreSQL-backed Apalis queue tables, and Apalis will ensure each job is only
taken by one worker. If load increases (lots of route requests), we can
increase the number of worker pods independently of the API pods, which is a
nice scalability feature enabled by our decoupling. In local development, the
intended shape is still to run the server in one terminal and a worker in
another. A future `WILDSIDE_MODE` environment variable or command-line flag can
select that role, but `backend/src/main.rs` does not yet implement the worker
bootstrap. Later roadmap work must add that startup path alongside the
request-path `RouteQueue` dispatch flow.

**Observability (Jobs):** The job execution system is instrumented with metrics
and tracing as well. We count all jobs executed and their outcomes using
Prometheus counters: e.g., `jobs_total{type="GenerateRoute", status="success"}`
increments when a route job
succeeds([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L729-L737)),
and similarly with status="failed" for exceptions. The histogram for route
duration (mentioned earlier) specifically measures how long the route
computation took inside the job
handler([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L254-L262)).
We could also measure end-to-end time from request to completion, though that
might be inferred. For enrichment, 3.4.2 wires outcomes to both
`jobs_total{type="Enrichment", status="success|failure"}` and
`enrichment_jobs_total{status="success|failure"}` so dashboards can aggregate
across all jobs or inspect enrichment-specific behaviour. If needed, a gauge
for active jobs could be maintained (though Apalis can likely report if workers
are busy).

Apalis integrates with the `tracing` crate, so each job run can emit tracing
spans. Roadmap item 5.2.4 will choose the trace carrier for queued work: the
originating trace ID may travel in Apalis task metadata or tracing context, and
only a future payload variant should add it to the job body. When the worker
picks up a job, it attaches that ID to its logging
context([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L712-L720)).
In practice, we might log an event like “GenerateRouteJob started
(request_id=…, trace=X)” and use `tracing::info_span!(..., trace_id = X)`
around the job execution. This way, if a user request triggered multiple jobs,
all of them carry the same trace_id in logs.

Queue depth and worker health monitoring can be achieved by querying the Apalis
PostgreSQL tables (e.g.,
`SELECT COUNT(*) FROM apalis.jobs WHERE state = 'pending'`) and exporting
metrics (e.g., `job_queue_length{queue="route_generation"}`) via custom
Prometheus exporters or Apalis' built-in metrics if available. Growing queue
length indicates workers are falling behind. Alerts can be configured for job
timeouts or dead-letter queue entries (indicating repeated failures).

Finally, any exceptions in job processing (like if the engine panics or an API
call fails) are caught by Apalis and can be logged. We ensure that those errors
are logged with context (job type, parameters, maybe a snippet of the error).
For example, if Overpass is down and enrichment jobs keep failing, we’d see
error logs and the failure count metric rising, which would alert us to disable
or adjust that feature.

### Caching Layer (Redis)

Wildside’s backend uses **Redis** as an in-memory caching layer to improve
response times and reduce load on the database for frequently accessed or
computationally heavy data. The Redis service is a single instance or managed
service that the backend connects to, separate from the Postgres database.

#### Use cases for caching

- **Route result caching:** After the expensive process of generating a route,
  the result can be cached in Redis for a short period (e.g. 24
  hours)([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L342-L350)).
  We compute a cache key derived from the route request parameters –
  essentially a hash of the JSON input (start location, duration, preferences).
  A stable, canonical representation of the request is used (sorted keys,
  rounded coordinates to some precision, etc.) to ensure that semantically
  identical requests yield the same
  key([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L393-L400)).
  Before enqueuing a new route job, the API handler will first check Redis: if
  a result for that exact request parameters is already cached, it returns it
  immediately, avoiding duplicate
  computation([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L359-L367)).
  If not, it proceeds to enqueue the job and, when the job finishes, the
  worker writes the result to the cache for future
  hits([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L359-L367)).
  This is particularly useful if multiple users ask for popular routes (e.g.,
  a famous tour route) or if a user repeats a request.

- **POI and static data caching:** Although the database is quite capable, we
  may cache certain read-heavy queries. For instance, if the home screen loads
  a list of “top 10 POIs in your area” or some summary statistics, those could
  be cached. Or if we have relatively static reference data (like lists of
  categories or translations), caching avoids hitting the DB. The design notes
  mention caching “frequently accessed, slow-changing data (e.g., popular
  POIs)”(
  [3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L681-L688)).

- **Session caching (if needed):** We are using signed cookies for sessions, so
  we don’t store session state in Redis. If we had chosen server-side sessions,
  Redis could have been used for that, but here it’s not needed aside from
  maybe storing a token blacklist or similar, which hasn’t been specified.

- **Job queue backend:** The Apalis job queue uses PostgreSQL as the broker
  (roadmap item 5.2.1), managed via `apalis-postgres` with a separate
  `sqlx::PgPool` connection pool. This is independent of the Redis cache and
  the Diesel repository pool, providing isolation between cache, queue, and
  persistence concerns. The Apalis tables are managed by
  `PostgresStorage::setup()` and coexist with Diesel-managed schema.

**Implementation:** The backend uses a Redis client library (`bb8-redis` for
connection pooling). We initialize a Redis connection pool during
startup([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L686-L694)).
This pool is made available to parts of the application that need it (e.g. via
Actix application state or passed into domain services that require cache).

For route caching, the `RedisRouteCache` adapter implements the `RouteCache`
port and stores JSON-encoded plans in Redis with a time-to-live (TTL). Each
cached entry is written using `SET cache:<hash> <route_json> EX <ttl>` with a
jittered TTL derived from a 24-hour base. The jitter applies uniform random
variation of +/- 10% to the base TTL, spreading expiry times across a window of
approximately 21.6 to 26.4 hours. This prevents thundering herd problems where
many keys expiring simultaneously would cause a spike of concurrent cache
misses([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L343-L350)).
Cache reads are performed by calling `RouteCache::get`, which the
`RedisRouteCache` adapter fulfils by issuing a Redis `GET cache:<hash>` command
internally. The JSON stored is the same that would be returned to the client,
so the API can just forward it if found.

We carefully design the key hashing to avoid both collisions and unnecessary
differences. As mentioned, we create a stable JSON string of the route request
input with sorted keys and trimmed numeric precision, then hash (SHA-256
truncated or base64) to get a fixed-length
key([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L393-L400)).
We use that as the Redis key. This ensures that minor numerical differences
(like a coordinate that differs only in the 7th decimal place) don't prevent
cache hits, while different requests (different preferences or location)
reliably yield different keys.

The cache TTL policy balances result reuse against serving stale data. The base
TTL of 24 hours is suitable for route plans where the underlying map data
changes
infrequently([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L146-L149)).
To prevent cache expiry storms (thundering herd), the adapter applies +/- 10%
uniform random jitter to each TTL on write, spreading expirations across a
~4.8-hour window centred around the 24-hour base. This jitter is computed
per-`put` invocation using an injectable RNG (a `SmallRng` seeded from entropy
at cache construction), ensuring that batch writes of related keys do not share
identical expiry times. The jitter computation uses saturating arithmetic and
clamps the result to at least 1 second to avoid overflow or zero-TTL edge
cases. The jitter approach is transparent to the domain layer—the `RouteCache`
port signature remains unchanged, keeping TTL concerns isolated to the outbound
adapter.

**Cache invalidation:** In this MVP design, we assume data doesn’t change
frequently (POIs don’t vanish or change often in a day), so caching route
results for a day is fine. If we ever needed to invalidate (say a POI was
closed and we want to avoid routes using it), we might flush related keys or
use versioning in keys. For now, the simple TTL suffices.

**Observability (Cache):** We deploy a **Redis exporter** for Prometheus which
provides metrics like `redis_up`, `redis_memory_used_bytes`, `redis_keys`, as
well as operation
counts([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L771-L778)).
Particularly useful are `redis_keyspace_hits_total` and
`redis_keyspace_misses_total` to calculate the cache hit
ratio([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L780-L788)).
We will monitor that our cache hit rate is healthy for route requests – a low
hit rate might mean most requests are unique or our caching isn’t effective.
Also, `redis_evicted_keys_total` indicates if keys are being evicted due to
memory pressure, which would signal to increase the cache size or adjust
TTLs([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L780-L788)).
The backend application can also log cache events at debug level (like “route
cache hit for key X”).

We include cache metrics in our Grafana dashboards, and set an alert if, for
example, Redis memory usage goes near the configured max memory, or if any
errors connecting to Redis occur. The application should handle Redis failures
gracefully (if Redis is down, the app can still function by just not caching –
returning misses and computing fresh results).

The job queue uses PostgreSQL (roadmap item 5.2.1), so queue availability is
tied to the PostgreSQL database health rather than Redis. If PostgreSQL is
unavailable, job enqueuing will fail with `JobDispatchError::Unavailable`, and
background processing will be blocked. Monitoring PostgreSQL connectivity and
the Apalis job table metrics is essential for ensuring queue reliability.

### Observability and Telemetry

*(Note: Many observability aspects have been noted alongside each component
above. This section summarizes and ensures coverage of all mechanisms.)*

Wildside’s backend has been designed with observability as a first-class
concern. We implement **structured logging, metrics, tracing, and analytics**
to gain insight into every part of the system in both development and
production.

**Logging and Tracing:** We use the `tracing` crate for structured logging.
Every service start initializes a `tracing_subscriber` with JSON output and an
environment-based filter (to control log
level)([5](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/backend/src/main.rs#L29-L33)).
Each incoming HTTP request is wrapped in a tracing span that attaches a unique
`traceId` (UUID) to that request’s
context([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L712-L720)).
This trace ID is included in all log entries produced during the handling of
the request, and it’s propagated to any spawned tasks or background jobs. For
propagation, when enqueuing an Apalis job, the code will include the trace ID
(e.g., in the job metadata or context) so that when the job runs in a worker,
the first thing it does is join a tracing span with that same
ID([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L712-L720)).
This way, if one searches logs for a particular trace ID, one can see the
entire flow: e.g. “HTTP POST /routes” → “Enqueued GenerateRouteJob [id=abc]” →
“Worker picked up job [abc]” → “Route computation logs…” → “Job completed” →
“WebSocket event sent to user”. We also log important events with structured
fields. For example, if route generation fails due to a specific error, we log
an error with fields like `error.kind = "NoPOIsFound"`, `request_id = ...`,
`user_id = ...`. This structured approach makes it easier to filter and analyse
logs in **Loki** (our log aggregation system, fed via
FluentBit)([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L50-L58)).
Logs are kept relatively concise but with enough context to diagnose issues.
In production, sensitive data is omitted or sanitized in logs.

**Metrics (Prometheus):** We have a mix of **automated** and **custom metrics**
exposed via Prometheus. On the automated side, the Actix Web Prometheus
middleware gives us standard HTTP metrics without much
code([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L82-L90)).
We also run exporters:

- *Postgres exporter* to gather DB metrics (transaction rate, cache hits,
  connections,
  etc.)([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L303-L311)).

- *Redis exporter* for cache metrics (memory, ops, hits/misses)(
  [3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L771-L779)).
  Queue metrics are obtained from PostgreSQL via the Postgres exporter or
  custom queries against the Apalis job tables.

- (Additionally, if using Kubernetes, we leverage the Prometheus Operator’s
  ServiceMonitor to scrape these on a 15s interval with proper
  labels([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L720-L728)).)

We define **custom application metrics** for domain-specific
monitoring([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L727-L735)):

Application metrics use injected ports, `NoOp` defaults, and Prometheus
adapters in `outbound::metrics`. Pagination uses `PaginationErrorMetrics` for
rejected cursors and `PaginationPageMetrics` for delivered pages.

- **Job Durations:** Histogram `route_generation_duration_seconds` for route
  computation
  time([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L729-L737)).

- **Job Counts:** Counter `jobs_total{type, status}` covering each job type.
  Current enrichment wiring emits `status="success|failure"` with
  `type="Enrichment"`, and route generation continues to use the wider status
  set where
  needed([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L730-L738)).
  This helps to alert on excessive failures.

- **WebSocket Connections:** Gauge `websocket_connections_active` for number of
  currently connected
  clients([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L736-L743)).

- **Enrichment outcomes:** Counter `enrichment_jobs_total{status}` for
  enrichment jobs with `status="success|failure"` to mirror the domain worker
  outcome
  contract([3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L738-L741)).

- **POI Count:** Gauge `pois_total` to track how many POIs are in our
  database(
  [3](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/wildside-backend-design.md#L741-L744)),
  indicating data growth (this can be updated after each enrichment job or
  during nightly metrics collection).

- **Pagination errors:** Counter `wildside_pagination_errors_total{code,source}`
  records cursor errors mapped by inbound and persistence adapters.
- **Pagination pages:** Counter
  `wildside_pagination_pages_total{endpoint,traversal,outcome,limit_source}`
  counts delivered pages, and
  `wildside_pagination_rows_returned_total{endpoint,traversal}` counts rows
  returned. The users endpoint records these through the pagination metrics
  port.
- **Idempotency requests:** Counter
  `wildside_idempotency_requests_total{outcome,user_scope,age_bucket}` records
  idempotency hits, misses, and conflicts.
- **Route queue enqueue:** Counter `route_queue_enqueue_total{outcome}` counts
  enqueue attempts; histogram `route_queue_enqueue_latency_seconds{outcome}`
  records their duration.

These metrics are updated in code via the `prometheus` crate or similar, and
the metrics endpoint aggregates them. We implement alerting rules based on
these. For instance, if `jobs_total{status="failed"}` increases rapidly for
GenerateRoute, it could trigger an alert that something is wrong with route
computation. Or if `websocket_connections_active` drops to 0 unexpectedly
(during a time we expect users), that might indicate an outage in WS.

**Analytics (PostHog):** Separately from Prometheus, we integrate **PostHog**
for product analytics. Throughout the code, on certain user actions or system
events, we fire PostHog events. For example, after successfully creating a user
account, we might send a `UserSignedUp` event. After a route is generated, a
`RouteGenerated` event with properties (route length, POI count, etc.) is
sent([1](https://github.com/leynos/wildside/blob/9aa9fcecfdec116e4b35b2fde63f11fa7f495aaa/docs/backend-design.md#L260-L265)).
PostHog captures these events for analysis of user behaviour. We ensure not to
send personally identifiable information without consent – events are either
anonymous or use a user ID that PostHog can map (depending on our privacy
approach). The integration is done either by backend sending an HTTP request to
PostHog’s collection API or by collecting events on the frontend. In our
design, we consider backend-sent events for server-side actions that the
frontend might not know about. We might batch these or send them asynchronously
so as not to block main logic.

**Dashboard and Alerts:** We expect to have **Grafana** dashboards combining
data from Prometheus (technical metrics) and possibly PostHog (via its API for
high-level metrics). Key graphs: request rates, error rates (e.g. 5xx count),
latency distributions, active users, average route gen time, DB CPU and
connections, cache hit ratio, etc. Alerts might include:

- API latency or error rate spikes (could indicate a regression or external
  dependency issue).

- No jobs being processed (could mean the workers are down) or job failures
  surge.

- Database connection saturation or slow queries (maybe alert if any single
  query exceeds e.g. 5 seconds consistently).

- High memory usage on Redis (to pre-empt eviction).

- WebSocket disconnect storm (if many disconnects happen might indicate network
  issues).

**Tracing (future):** While we use trace IDs internally, we could integrate a
distributed tracing system (like Jaeger or OpenTelemetry) in the future. This
would allow us to see spans for each part of a request across services. For
now, with a monolith, the need is less (since everything is in one process and
we have structured logs), but as we scale or add external calls, adding an
OpenTelemetry collector could be considered. The code is structured in a way
that adding such spans would be straightforward around major operations.

**Profiling and Testing:** In non-prod environments, we might enable extra
observability like Actix’s performance counters or Diesel’s trace feature to
fine-tune queries. We also have extensive tests (unit tests for domain with
mocked ports, integration tests hitting the API and checking DB state) to
ensure correctness. These are part of the pipeline but also serve as an
executable spec of the system’s behaviour.

In conclusion, each component of Wildside’s backend is built to be observable:
from an HTTP request down to a DB query, we can trace what happened, measure
how long it took, and see its effect on system state and user experience. This
holistic observability will aid in both debugging issues and iterating on the
product with data-driven insights.

## Deployment and Operations (Kubernetes + GitOps)

Wildside ships as container images orchestrated on Kubernetes with GitOps
workflows ensuring declarative, reproducible environments.

### Workloads and Scaling

- Build a single backend image that can eventually run in `server` or
  `worker` mode via `WILDSIDE_MODE`. Deploy two `Deployment` objects so API
  replicas and Apalis workers scale independently once the worker bootstrap
  path lands.
- Configure resource requests/limits and horizontal pod autoscalers based on
  CPU and queue depth metrics. Keep at least two API replicas for high
  availability.
- Mount configuration via `ConfigMap`s and secrets via `Secret` volumes or
  Vault. Secrets include database DSNs, Redis URLs, session keys, and Martin
  credentials.

### Networking and Ingress

- Use standard Kubernetes Ingress with controller-specific overlays maintained
  in Nile Valley. Terminate TLS with cert-manager and Let’s Encrypt. Route
  `/api`, `/ws`, and protected `/tiles/routes` requests to the backend; expose
  only the public POI source directly through Martin. Route static assets to
  the frontend hosting solution (CDN or object storage). The current chart
  renders its guard-limited Ingress only for `/` with `Prefix`, so tile paths
  need a separate host or Ingress object that preserves the same metrics
  protections; see the [tile delivery design](backend-tile-delivery-design.md)
  for that constraint, path rewriting, and source allowlisting.
- Expose `/health/live` and `/health/ready` endpoints for liveness and
  readiness probes. Keep timeouts conservative to avoid restarting pods during
  normal start-up.
- Enforce network policies limiting backend pods to required services (Postgres,
  Redis, Martin).

### Data Services

- Prefer managed PostgreSQL with PostGIS for MVP to reduce operational toil.
  When self-hosting, use CloudNativePG to manage primary/replica sets, backups,
  and failover.
- Run Redis as a managed service or stateful in-cluster deployment with AOF
  enabled for job durability.
- Document migration procedures and ensure GitOps pipelines apply database
  migrations before new pods roll out.

### GitOps and Environments

- Manage deployment manifests and environment overrides in the Nile Valley
  repository, which applies GitOps automation to this Helm chart. Changes land
  through pull requests, enabling audit trails and easy rollbacks.

### Platform Observability

- Install the Prometheus Operator, Grafana, and Loki via GitOps. Define
  `ServiceMonitor`s for the API, workers, Redis, Postgres exporter, and Martin.
- Configure Alertmanager to notify on latency spikes, job failure rates, queue
  backlogs, or infrastructure saturation. Rehearse incident response with
  runbooks that link directly to Grafana dashboards.
- Capture release provenance by annotating deployments with the Git commit,
  container digest, and change request URL.

## Testing Strategy

The reference materials require every port to have at least two adapters: one
real and one used in tests. Wildside follows this rule through three layers of
tests:

- **Domain unit tests:** Pure Rust tests exercise services with in-memory
  doubles implementing outbound ports (`RouteRepository`, `RouteCache`, and
  `RouteQueue`). Builders live beside the port traits so each test can inject
  deterministic behaviour.
- **Adapter contract tests:** Each driven adapter (Diesel repository, Redis
  cache, Apalis dispatcher, Martin client) ships a contract suite ensuring it
  obeys the port semantics, including error mapping. Postgres-backed suites use
  embedded PostgreSQL; the Redis cache suite starts a local `redis-server`
  process from `backend/src/test_support/redis.rs` so the adapter runs against
  a real Redis protocol server in local and CI environments.
- **End-to-end smoke tests:** Using the same bootstrapping code as production,
  we spin up the Actix server plus workers, inject the test adapters, and hit
  the HTTP/WebSocket APIs to verify routing, session handling, and telemetry
  wiring.

CI must run all three layers. Pull requests that add new ports must also add
matching doubles and update `tests/README.md` with usage notes. When adapters
gain new behaviour (e.g. caching policies), extend the contract suite first to
reflect the desired semantics, then adjust implementations until the suite
passes. The active delivery roadmap is maintained separately in
`docs/roadmap.md`.

## Hexagonal refactor guide

The backend already follows ports-and-adapters concepts, but the refactor plan
below keeps the transition deliberate and testable.

### Target Structure

- `backend/src/domain/` — pure business logic, entities, and port traits.
- `backend/src/inbound/` — driving adapters (HTTP, WebSocket).
- `backend/src/outbound/` — driven adapters (persistence, cache, messaging).
- `backend/src/app.rs` — composition root wiring ports to adapters.

### Refactor Steps

1. **Carve out the domain core**
   - Move business entities (e.g. `User`, `RoutePlan`) into `domain`.
   - Define driving ports (`RouteService`, `UserService`) and driven ports
     (`RouteRepository`, `JobDispatcher`, `Clock`).
   - Provide thin domain services that depend on trait objects, not concrete
     adapters.
2. **Introduce adapter modules**
   - Relocate Actix handlers into `inbound::http` with state injection of
     `Arc<dyn RouteService>`.
   - Wrap WebSocket flows in `inbound::ws`, translating AsyncAPI payloads into
     domain commands.
   - Implement repositories in `outbound::persistence` (Diesel) and caches in
     `outbound::redis`, returning domain types only.
3. **Create the composition root**
   - Add a builder that constructs adapters, wraps them in `Arc`, and exposes
     the application context to Actix and worker binaries.
   - Keep configuration parsing here so domain modules remain framework free.
   - Hide third-party types (Actix, Diesel pools, Redis clients) behind
     Wildside-owned structs so integration tests and binaries share the same
     construction path.
4. **Backfill tests**
   - Unit-test domain services with stubbed ports (e.g. in-memory repositories).
   - Integration-test adapters against fixtures (e.g. Diesel with test
     databases, Actix endpoints with TestServer).

```rust
// backend/src/app.rs
pub struct Application {
    http: actix_web::App<ServiceFactory>,
    worker: WorkerRuntime,
}

impl Application {
    pub async fn build(config: &Config) -> anyhow::Result<Self> {
        let repo = Arc::new(diesel_repository(config).await?);
        let cache = Arc::new(redis_cache(config).await?);
        let queue = Arc::new(apalis_dispatcher(config).await?);

        let route_service = Arc::new(RouteServiceImpl::new(
            Arc::clone(&repo),
            Arc::clone(&cache),
            Arc::clone(&queue),
        ));

        let http = http_server(route_service.clone(), config)?;
        let worker = worker_runtime(route_service, config)?;
        Ok(Self { http, worker })
    }
}
```

`main` simply loads configuration, calls `Application::build`, and runs the
returned runtimes. Tests can call the same builder, replacing adapters with
test doubles when needed, keeping bootstrapping logic in one place.

### Sample Ports, Errors, and Adapters

Route-cache metrics are intentionally absent from this example. The former
`RouteMetrics` placeholder had no implementations or call sites. Introduce a
metrics port with the cache itself, once hit and miss semantics can be based on
the concrete cache and service flows.

```rust
// backend/src/domain/ports.rs
use async_trait::async_trait;
use std::sync::Arc;
use thiserror::Error;

use crate::domain::route::{RoutePlan, RouteRequest, RouteRequestError};

#[derive(Debug, Error)]
pub enum RoutePersistenceError {
    #[error("database error: {0}")]
    Db(String),
}

#[derive(Debug, Error)]
pub enum RouteCacheError {
    #[error("redis error: {0}")]
    Backend(String),
}

#[derive(Debug, Error)]
pub enum JobDispatchError {
    #[error("route queue is unavailable: {message}")]
    Unavailable { message: String },
    #[error("route job was rejected: {message}")]
    Rejected { message: String },
}

#[derive(Debug, Error)]
pub enum RouteServiceError {
    #[error(transparent)]
    Invalid(#[from] RouteRequestError),
    #[error(transparent)]
    Persistence(#[from] RoutePersistenceError),
    #[error(transparent)]
    Cache(#[from] RouteCacheError),
    #[error(transparent)]
    Queue(#[from] JobDispatchError),
}

#[async_trait]
pub trait RouteRepository: Send + Sync {
    async fn save(&self, plan: &RoutePlan) -> Result<(), RoutePersistenceError>;
    async fn find(
        &self,
        request_id: &str,
    ) -> Result<Option<RoutePlan>, RoutePersistenceError>;
}

#[async_trait]
pub trait RouteCache: Send + Sync {
    async fn get(&self, key: &CacheKey) -> Result<Option<RoutePlan>, RouteCacheError>;
    async fn put(&self, key: &CacheKey, plan: &RoutePlan) -> Result<(), RouteCacheError>;
}

#[async_trait]
pub trait RouteQueue: Send + Sync {
    type Plan: Send + Sync;

    async fn enqueue(&self, plan: &Self::Plan) -> Result<(), JobDispatchError>;
}

#[async_trait]
pub trait RouteService: Send + Sync {
    async fn request_route(
        &self,
        request: RouteRequest,
    ) -> Result<RoutePlan, RouteServiceError>;
}

pub struct RouteServiceImpl<R, C, Q>
where
    R: RouteRepository,
    C: RouteCache,
    Q: RouteQueue<Plan = RoutePlan>,
{
    repo: Arc<R>,
    cache: Arc<C>,
    queue: Arc<Q>,
}

impl<R, C, Q> RouteServiceImpl<R, C, Q>
where
    R: RouteRepository,
    C: RouteCache,
    Q: RouteQueue<Plan = RoutePlan>,
{
    pub fn new(repo: Arc<R>, cache: Arc<C>, queue: Arc<Q>) -> Self {
        Self { repo, cache, queue }
    }
}

#[async_trait]
impl<R, C, Q> RouteService for RouteServiceImpl<R, C, Q>
where
    R: RouteRepository,
    C: RouteCache,
    Q: RouteQueue<Plan = RoutePlan>,
{
    async fn request_route(
        &self,
        request: RouteRequest,
    ) -> Result<RoutePlan, RouteServiceError> {
        let key = CacheKey::from(&request);
        if let Some(plan) = self.cache.get(&key).await? {
            return Ok(plan);
        }

        let plan = RoutePlan::from_request(request)?;
        self.repo.save(&plan).await?;
        self.cache.put(&key, &plan).await?;
        self.queue.enqueue(&plan).await?;
        Ok(plan)
    }
}
```

```rust
// backend/src/inbound/http/routes.rs
use actix_web::{post, web, HttpResponse};
use std::sync::Arc;

use crate::domain::{ports::RouteService, route::RouteRequest};

#[post("/routes")]
pub async fn create_route(
    service: web::Data<Arc<dyn RouteService>>,
    payload: web::Json<RouteRequest>,
) -> actix_web::Result<HttpResponse> {
    let request = payload.into_inner();
    match service.request_route(request).await {
        Ok(plan) => Ok(HttpResponse::Accepted().json(plan)),
        Err(error) => {
            // convert RouteServiceError into transport error response
            Err(map_domain_error(error))
        }
    }
}
```

Adapters remain thin translators and the domain owns all behaviour. Command
handlers call only `RouteService`; the service then coordinates every outbound
port, ensuring cache, persistence, job dispatch, and error conversion stay
inside the hexagon. Follow the same pattern for user management, tile
preparation, and analytics ports to complete the migration.

### Outbound Adapter Class Diagram

The following diagram shows the relationship between domain ports (interfaces),
domain types, and their concrete outbound adapter implementations:

```mermaid
classDiagram
    %% Domain ports (interfaces)
    class UserRepository {
        <<interface>>
        +async upsert(user User) Result~(), UserPersistenceError~
        +async find_by_id(id UserId) Result~Option~User~~, UserPersistenceError~
    }

    class RouteCache {
        <<interface>>
        +Plan
        +async get(key RouteCacheKey) Result~Option~Plan~~, RouteCacheError~
        +async put(key RouteCacheKey, plan Plan) Result~(), RouteCacheError~
    }

    class RouteQueue {
        <<interface>>
        +Plan
        +async enqueue(plan Plan) Result~(), JobDispatchError~
    }

    %% Domain types used at the boundary
    class User {
        +UserId id
        +DisplayName display_name
        +new(id UserId, display_name DisplayName) User
        +id() UserId
        +display_name() DisplayName
    }

    class UserId {
        +new(raw String) Result~UserId, DomainError~
        +as_uuid() Uuid
    }

    class DisplayName {
        +new(raw String) Result~DisplayName, DomainError~
        +as_ref() String
    }

    class RouteCacheKey {
        +new(raw String) Result~RouteCacheKey, DomainError~
    }

    %% Outbound persistence adapter
    class DieselUserRepository {
        +DbPool pool
        +new(pool DbPool) DieselUserRepository
        +async upsert(user User) Result~(), UserPersistenceError~
        +async find_by_id(id UserId) Result~Option~User~~, UserPersistenceError~
    }

    class DbPool {
        -Pool_AsyncPgConnection_ inner
        +async new(config PoolConfig) Result~DbPool, PoolError~
        +async get() Result~PooledConnection_AsyncPgConnection_, PoolError~
    }

    class PoolConfig {
        -String database_url
        -u32 max_size
        -Option~u32~ min_idle
        -Duration connection_timeout
        +new(database_url String) PoolConfig
        +with_max_size(max_size u32) PoolConfig
        +with_min_idle(min_idle Option~u32~) PoolConfig
        +with_connection_timeout(timeout Duration) PoolConfig
        +database_url() String
    }

    class PoolError {
        <<enum>>
        Checkout
        Build
        +checkout(message String) PoolError
        +build(message String) PoolError
    }

    class UserRow {
        +Uuid id
        +String display_name
        +DateTime created_at
        +DateTime updated_at
    }

    class NewUserRow {
        +Uuid id
        +String display_name
    }

    %% Outbound cache adapter
    %% Note: new() is test-support only; production code uses connect()
    class RedisRouteCache~P~ {
        +new(pool RedisPool) RedisRouteCache~P~
        +async connect(redis_url str) Result~RedisRouteCache~P~~, RouteCacheError~
        +async get(key RouteCacheKey) Result~Option~P~~, RouteCacheError~
        +async put(key RouteCacheKey, plan P) Result~(), RouteCacheError~
    }

    class StubPlan {
    }

    %% Outbound queue stub
    class StubRouteQueue {
        +new() StubRouteQueue
        +async enqueue(plan StubPlan) Result~(), JobDispatchError~
    }

    %% Relationships
    UserRepository <|.. DieselUserRepository
    RouteCache <|.. RedisRouteCache~P~
    RouteQueue <|.. StubRouteQueue

    DieselUserRepository o-- DbPool
    DbPool --> PoolConfig
    DbPool --> PoolError

    DieselUserRepository --> UserRow
    DieselUserRepository --> NewUserRow
    DieselUserRepository --> User
    DieselUserRepository --> UserId
    DieselUserRepository --> DisplayName

    RedisRouteCache~P~ --> RouteCacheKey
    RedisRouteCache~P~ --> P : generic plan type
    StubRouteQueue --> StubPlan
```

### User Repository Sequence Diagram

The following sequence diagram illustrates the flow when a service queries the
`DieselUserRepository` for a user by ID, showing connection pool checkout,
database interaction, and error handling paths:

```mermaid
sequenceDiagram
    actor Service
    participant Repo as DieselUserRepository
    participant Pool as DbPool
    participant DB as PostgreSQL

    Service->>Repo: find_by_id(user_id)
    Repo->>Pool: get()
    Pool-->>Repo: PooledConnection or PoolError
    alt pool error
        Repo-->>Service: Err(UserPersistenceError::connection)
    else pool ok
        Repo->>DB: SELECT FROM users WHERE id = user_id
        DB-->>Repo: UserRow or NotFound or Error
        alt query error
            Repo-->>Service: Err(UserPersistenceError::query)
        else not found
            Repo-->>Service: Ok(None)
        else row found
            Repo->>Repo: row_to_user(UserRow)
            Repo-->>Service: Ok(Some(User))
        end
    end
```

## Route ownership for recorded walks

`WalkSessionCommandService` checks the route before saving a session. The
session and annotation repositories share the Diesel `owns_route` query,
which only checks the route and user identifiers. Each repository retains
its own connection and query error mapping.

For offline manifests, `OfflineBundleCommandService` checks any supplied
route through the same query before attempting idempotency replay. A
manifest carries at most one route identifier. A region-only manifest
requires no route lookup.
