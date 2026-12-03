# Helm chart migration guide (from `wildside` 0.1.0)

This guide covers the breaking changes in `deploy/charts/wildside` that
accompany roadmap item 4.2.3, which enables pagination telemetry in the shipped
backend image and protects the public `/metrics` path. As with the repository's
other migration guides, breaking changes come first, followed by the new
behaviour an operator needs to understand.

## Scope and audience

This guide is for operators who install or upgrade the `wildside` Helm chart.
It assumes the current chart values and a Kubernetes cluster with a Traefik
ingress controller when ingress is enabled. The chart is pre-1.0; incompatible
values fail rendering with an explicit message rather than being silently
ignored.

## Quick upgrade checklist

- Set `service.type: ClusterIP` (the only accepted value).
- Review `ingress.annotations` against the allowlist below and point every
  ingress path at `/` with `pathType: Prefix`.
- Keep the listener port in `config.PORT`; remove any `PORT` entry from
  `secretEnvFromKeys`.
- Keep the backend non-root and unprivileged; do not lower
  `net.ipv4.ip_unprivileged_port_start` below `1024`.
- If you use the Prometheus Operator, expect a `ServiceMonitor` named after the
  release; otherwise it is not rendered.

## Breaking changes

### `service.type` must be `ClusterIP`

The API and the metrics endpoint share the container port, so exposing the
Service as `NodePort` or `LoadBalancer` would publish `/metrics` outside the
cluster. The schema accepts only `ClusterIP`, and the Service template fails
rendering for any other value.

Migration: change `service.type` to `ClusterIP` and reach the API through the
ingress or a port-forward. If an external load balancer is required, terminate
it at the ingress rather than at the Service.

### Ingress annotations and paths are restricted

Public protection depends on the exact `/metrics` route reaching the chart's
guard Service, which selects the backend pods but forwards to privileged port
1, so the non-root backend cannot serve that route. A path rewrite could
forward a different public path to the backend as `/metrics`, so the chart
accepts only non-rewriting annotations:

- `cert-manager.io/*`
- `traefik.ingress.kubernetes.io/router.tls`
- `traefik.ingress.kubernetes.io/router.tls.options`
- `traefik.ingress.kubernetes.io/router.entrypoints`
- `nginx.ingress.kubernetes.io/ssl-redirect`
- `nginx.ingress.kubernetes.io/force-ssl-redirect`

Any other annotation, including a middleware, snippet, or rewrite annotation,
fails rendering. `ingress.annotations` also must not set
`traefik.ingress.kubernetes.io/router.priority`; the chart reserves it for the
guard route.

Every entry in `ingress.hosts[].paths` must be exactly `/` with
`pathType: Prefix`. The chart fails rendering for any other path or path type.

Migration: remove rewrite and middleware annotations, including
`traefik.ingress.kubernetes.io/router.middlewares`,
`nginx.ingress.kubernetes.io/rewrite-target`, and any `configuration-snippet` or
`server-snippet`. Collapse additional paths into the `/` prefix rule.

A route managed in a separate Ingress is outside this chart's guard. A separate
`/api` route with a `StripPrefix` middleware can forward `/api/metrics` to the
backend as `/metrics`, bypassing the exact-path guard. Give any separate route
that can reach the backend equivalent protection and verify it on the target
controller before relying on this guard. Certificate issuance and TLS settings
remain supported through the allowlisted keys.

### `PORT` is chart-owned

The chart always sets the pod's `PORT` from `config.PORT` (default `8080`), so
an image environment cannot choose the listener. The Deployment derives its
container port from the same value, and the Service and health probes target
the named `http` port, so a non-default `config.PORT` routes traffic and passes
probes without further changes. When ingress is enabled, a `PORT` entry in
`secretEnvFromKeys` fails rendering, and `config.PORT` must not resolve to `1`,
the privileged port reserved by the metrics guard.

Migration: move any `PORT` setting into `config.PORT` and remove a `PORT` entry
from `secretEnvFromKeys`. Operators who relied on an image-level `PORT` should
set `config.PORT` explicitly.

### Pod security is part of the guard boundary

The guard Service targets privileged port 1, which the backend must not be able
to bind. When `ingress.enabled` is true, the chart's ingress validation fails
rendering unless the pod security settings preserve that boundary. The chart
therefore:

- requires `securityContext.runAsNonRoot: true` and a non-zero `runAsUser`;
- rejects `securityContext.privileged: true`;
- rejects adding `ALL`, `NET_BIND_SERVICE`, or `CAP_NET_BIND_SERVICE` to
  `securityContext.capabilities.add`;
- requires `securityContext.allowPrivilegeEscalation: false`;
- requires `securityContext.capabilities.drop` to include `ALL`;
- sets `net.ipv4.ip_unprivileged_port_start` to `1024` in
  `podSecurityContext.sysctls` and fails rendering if it is absent or lower.

These rejections are conditional on the ingress being enabled. The chart's
default security context and sysctl remain available when ingress is disabled,
but operators can override them without these render checks. Migration: remove
root, privileged, privilege-escalation, and capability-drop overrides, and keep
the default sysctl. When ingress is enabled, the pods cannot start until the
cluster permits that namespaced sysctl; do not lower the value. With ingress
disabled, setting `podSecurityContext.sysctls` to an empty list omits the
sysctl from the Deployment, so the cluster does not need to permit it.

## Metrics ingress and scraping

When ingress is enabled, the chart renders an exact `/metrics` route to a guard
Service that selects the backend pods but forwards to port 1. Traefik returns
an error for the public request instead of reaching the Prometheus handler,
while the in-cluster ClusterIP service still serves `/metrics`. The guard
copies the allowlisted ingress annotations, so it follows the main route to the
same entrypoints and TLS mode; it holds the highest router priority Traefik
accepts.

When the Prometheus Operator API is available, the chart also renders a
15-second `ServiceMonitor` for the backend ClusterIP service. It is not
rendered on clusters without that API.

The boundary is verified live against Traefik v3.8; other ingress controllers
rely on exact-path precedence and the chart's render checks rather than a live
test. A live Prometheus Operator installation discovers the ServiceMonitor and
scrapes the two pagination counter families.
