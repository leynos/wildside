# Architecture Decision Record (ADR) 006: Guard the public metrics path with an exact route to a closed port

## Status

Accepted — 2026-12-03: route the exact public `/metrics` path to a guard
Service that selects the backend pods but targets privileged port 1, and reject
chart configurations that would let the non-root backend bind that port.

## Date

2026-12-03

## Context

The production backend image enables the `metrics` feature and serves
Prometheus exposition on the same HTTP listener as the API. The chart's public
ingress is a `PathPrefix("/")` catch-all, so an unprotected `/metrics` would be
reachable from outside the cluster. A route that depends on a separately
resolved middleware can fail open: if the middleware object is missing, the
router may skip the route and let the catch-all serve the request instead. An
ingress controller may also skip a route whose Service has no endpoints;
Traefik's `allowEmptyServices` defaults to false in the verified v3.8
configuration, so the guard must not rely on an empty backend to refuse traffic.

## Decision

When ingress is enabled, the chart renders:

- an exact `Path("/metrics")` Ingress with the highest priority Traefik
  accepts (`MaxInt-1000`), targeting a guard Service; and
- a guard Service that selects the backend pods, so every controller sees
  live endpoints, but forwards to privileged port 1, which the non-root backend
  cannot bind.

The alternative middleware-rewrite route was rejected because it depended on a
second object resolving correctly and could fail open. A selector-less guard
Service was rejected because controllers may skip a route with no endpoints and
fall back to the catch-all.

The chart enforces the rest of the boundary when ingress is enabled: the
backend runs non-root with privilege escalation disabled and all capabilities
dropped; the pod's `net.ipv4.ip_unprivileged_port_start` must be at least
`1024` (the chart default is `1024`); `PORT` is chart-owned and cannot resolve
to the guard port; ingress annotations are limited to non-rewriting TLS and
certificate keys; and every path is exactly `/` with `PathType: Prefix`. The
guard copies the allowlisted main-ingress annotations so both routes use the
same entrypoints and TLS mode. The in-cluster ServiceMonitor scrapes the
backend ClusterIP service directly and is rendered only when the Prometheus
Operator API is available.

## Consequences

- The public `/metrics` request fails closed on the verified Traefik v3.8
  controller. Other ingress controllers rely on exact-path precedence and the
  chart's render checks rather than a live test.
- A route managed in a separate Ingress is outside this guard. A separate
  `/api` route with `StripPrefix` can forward `/api/metrics` to the backend as
  `/metrics`, so such a route needs equivalent protection and verification.
- The chart rejects incompatible values instead of silently weakening the
  boundary; operators must keep the non-root, capability, `PORT`, path, and
  annotation constraints.
- The decision is verified live against Traefik v3.8 and by render tests; see
  the
  [pagination telemetry ExecPlan](../execplans/backend-4-2-3-enforce-pagination-telemetry.md)
  for the evidence history.

## References

- [Wildside backend architecture](../wildside-backend-architecture.md),
  section "Public metrics ingress protection".
- [Helm chart migration guide](../chart-migration-guide.md).
