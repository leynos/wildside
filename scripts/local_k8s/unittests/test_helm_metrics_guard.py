"""Helm render contracts for pagination metrics privacy and scraping.

The chart must expose a ServiceMonitor for in-cluster scraping while the
public exact `/metrics` route can never reach the backend's Prometheus
handler. These tests render the chart with the Prometheus Operator API and
cover the guard service, its matching annotations, and the configuration
rejections that keep the guard port closed.
"""

from __future__ import annotations

import pytest
from test_helm_assertions import (
    Manifest,
    dig,
    first_of_kind,
    guard_service_spec,
    ingress_paths,
    manifests_of,
    metrics_ingress,
    render_chart,
    require_success,
    service_named,
)

GUARD_PRIORITY = "9223372036854774807"
TRAEFIK_ROUTER = "traefik.ingress.kubernetes.io/router"


@pytest.fixture(scope="module")
def pagination_metrics_render() -> str:
    """Render the chart with ingress and the Prometheus Operator API enabled."""
    return require_success(
        render_chart(
            "--namespace",
            "wildside",
            "--api-versions",
            "monitoring.coreos.com/v1",
            "--set",
            "ingress.enabled=true",
            "--set",
            "ingress.className=traefik",
        )
    )


def _ingress_with_class(controller: str) -> str:
    """Render the chart with ingress enabled for the given controller class."""
    return require_success(
        render_chart(
            "--set",
            "ingress.enabled=true",
            "--set",
            f"ingress.className={controller}",
        )
    )


def _guard_annotations(manifests: list[Manifest]) -> Manifest:
    """Return the guard ingress annotations, asserting they are a mapping."""
    annotations = dig(metrics_ingress(manifests), "metadata", "annotations")
    assert isinstance(annotations, dict), "guard annotations must be a mapping"
    return annotations


def test_pagination_service_monitor_scrapes_the_cluster_ip_service(
    pagination_metrics_render: str,
) -> None:
    """Scrape the backend service directly, bypassing the public ingress."""
    manifests = manifests_of(pagination_metrics_render)
    service_monitor = first_of_kind(manifests, "ServiceMonitor")
    service = service_named(manifests, "wildside")

    endpoints = dig(service_monitor, "spec", "endpoints")
    assert isinstance(endpoints, list), "ServiceMonitor endpoints must be a list"
    assert len(endpoints) == 1, "the ServiceMonitor must define one scrape endpoint"
    endpoint = endpoints[0]
    assert isinstance(endpoint, dict), "the ServiceMonitor endpoint must be a mapping"
    assert endpoint["path"] == "/metrics", "the scrape path must be /metrics"
    assert endpoint["interval"] == "15s", (
        "scrapes must use the documented 15-second interval"
    )
    assert endpoint["port"] == "http", (
        "the scrape must use the backend HTTP service port"
    )
    assert dig(service_monitor, "spec", "namespaceSelector", "matchNames") == [
        "wildside"
    ], "the ServiceMonitor must select the release namespace only"
    assert dig(service, "spec", "type") == "ClusterIP", (
        "the metrics scrape target must remain a cluster-only service"
    )


def test_public_metrics_ingress_routes_to_the_guard_service(
    pagination_metrics_render: str,
) -> None:
    """Keep the public metrics path from reaching the Prometheus handler."""
    manifests = manifests_of(pagination_metrics_render)
    guard_spec = guard_service_spec(manifests)
    main_ingress = first_of_kind(manifests, "Ingress")

    assert not any(manifest.get("kind") == "Middleware" for manifest in manifests), (
        "metrics protection must not depend on a separately resolved middleware"
    )
    assert guard_spec["type"] == "ClusterIP", (
        "the guard service must remain cluster-internal"
    )
    assert _guard_annotations(manifests) == {
        f"{TRAEFIK_ROUTER}.priority": GUARD_PRIORITY
    }, "the guard route must hold the maximum accepted controller priority"

    paths = ingress_paths(metrics_ingress(manifests))
    assert len(paths) == 1, "the protected ingress must contain one exact metrics path"
    assert paths[0]["path"] == "/metrics", "the protected path must be /metrics"
    assert paths[0]["pathType"] == "Exact", (
        "an exact path must outrank the catch-all prefix rule"
    )
    assert dig(paths[0], "backend", "service", "name") == "wildside-metrics-guard", (
        "the exact metrics route must target the closed-port guard service"
    )

    main_paths = ingress_paths(main_ingress)
    assert main_paths, "the catch-all ingress must render at least one path"
    assert all(
        path.get("path") == "/" and path.get("pathType") == "Prefix"
        for path in main_paths
    ), "the catch-all ingress must continue to serve the API from the prefix rule"


def test_guard_inherits_the_main_ingress_routing_annotations() -> None:
    """Match the same TLS mode and entrypoints as the main route."""
    rendered = require_success(
        render_chart(
            "--set",
            "ingress.enabled=true",
            "--set",
            "ingress.className=traefik",
            "--set-json",
            'ingress.annotations={"traefik.ingress.kubernetes.io/router.tls":"true",'
            '"traefik.ingress.kubernetes.io/router.entrypoints":"websecure"}',
        )
    )
    manifests = manifests_of(rendered)
    annotations = _guard_annotations(manifests)

    assert annotations[f"{TRAEFIK_ROUTER}.tls"] == "true", (
        "the guard must match the main ingress TLS mode"
    )
    assert annotations[f"{TRAEFIK_ROUTER}.entrypoints"] == "websecure", (
        "the guard must match the main ingress entrypoints"
    )
    assert annotations[f"{TRAEFIK_ROUTER}.priority"] == GUARD_PRIORITY, (
        "the chart must keep ownership of the guard priority"
    )


def test_ingress_renders_with_any_controller_class() -> None:
    """The guard route does not depend on a Traefik-specific controller."""
    manifests = manifests_of(_ingress_with_class("nginx"))
    guard_service_spec(manifests)

    assert dig(metrics_ingress(manifests), "spec", "ingressClassName") == "nginx", (
        "the metrics ingress must follow the configured controller class"
    )


def test_ingress_omits_an_unconfigured_controller_class() -> None:
    """Leave the class unset so Kubernetes can apply its default class."""
    rendered = require_success(render_chart("--set", "ingress.enabled=true"))
    ingresses = [
        manifest
        for manifest in manifests_of(rendered)
        if manifest.get("kind") == "Ingress"
    ]

    assert len(ingresses) == 2, "the chart must render the main and guard ingresses"
    for ingress in ingresses:
        spec = ingress.get("spec")
        assert isinstance(spec, dict), "an ingress spec must be a mapping"
        assert "ingressClassName" not in spec, (
            "an unconfigured class must be omitted rather than rendered empty"
        )


def test_pod_keeps_privileged_ports_unbindable(
    pagination_metrics_render: str,
) -> None:
    """The backend must not be able to bind the guard port."""
    manifests = manifests_of(pagination_metrics_render)
    deployment = first_of_kind(manifests, "Deployment")
    sysctls = dig(deployment, "spec", "template", "spec", "securityContext", "sysctls")
    assert isinstance(sysctls, list), "pod sysctls must be a list"
    values = {
        entry["name"]: entry["value"] for entry in sysctls if isinstance(entry, dict)
    }
    assert values.get("net.ipv4.ip_unprivileged_port_start") == "1024", (
        "the pod must refuse privileged-port binding below 1024"
    )

    containers = dig(deployment, "spec", "template", "spec", "containers")
    assert isinstance(containers, list), "the Deployment must declare containers"
    container = containers[0]
    assert isinstance(container, dict), "each container must be a mapping"
    container_security = dig(container, "securityContext")
    assert isinstance(container_security, dict), (
        "the container security context must be a mapping"
    )
    assert container_security.get("allowPrivilegeEscalation") is False, (
        "the container must disable privilege escalation"
    )
    capabilities = dig(container_security, "capabilities")
    assert isinstance(capabilities, dict), "capabilities must be a mapping"
    dropped = capabilities.get("drop")
    assert isinstance(dropped, list), "capabilities.drop must be a list"
    assert "ALL" in dropped, "the container must drop all capabilities"


def test_service_rejects_external_exposure_of_the_metrics_port() -> None:
    """Keep the backend's shared API and metrics port cluster-only."""
    completed = render_chart("--set", "service.type=LoadBalancer")

    assert completed.returncode != 0, (
        "a public load balancer must not expose the shared metrics port"
    )
    # Helm's schema error names the path as `service/type`; the template's own
    # guard (used when schema validation is skipped) spells it `service.type`.
    assert "service/type" in completed.stderr or "service.type" in completed.stderr, (
        "the chart failure must identify the rejected service setting"
    )
    assert "ClusterIP" in completed.stderr, (
        "the chart failure must explain the ClusterIP-only service requirement"
    )


@pytest.mark.parametrize(
    ("setting", "expected_error"),
    [
        pytest.param(
            (
                "--set-json",
                'ingress.annotations={"traefik.ingress.kubernetes.io/router.priority":"100"}',
            ),
            "must not set traefik.ingress.kubernetes.io/router.priority",
            id="reserved-priority",
        ),
        pytest.param(
            ("--set", "config.PORT=1"),
            "config.PORT must not resolve to 1",
            id="listener-port",
        ),
        pytest.param(
            ("--set-string", "config.PORT=01"),
            "config.PORT must not resolve to 1",
            id="listener-port-leading-zero",
        ),
        pytest.param(
            ("--set-json", 'secretEnvFromKeys={"PORT":"port"}'),
            "secretEnvFromKeys must not supply PORT",
            id="secret-listener-port",
        ),
        pytest.param(
            ("--set", "securityContext.privileged=true"),
            "securityContext.privileged must be false",
            id="privileged-mode",
        ),
        pytest.param(
            (
                "--set-json",
                (
                    'securityContext={"runAsNonRoot":true,"runAsUser":0,'
                    '"capabilities":{"drop":["ALL"]}}'
                ),
            ),
            "securityContext.runAsUser must not be 0",
            id="numeric-root-user",
        ),
        pytest.param(
            (
                "--set-json",
                (
                    'ingress.annotations={"traefik.ingress.kubernetes.io/router.middlewares":'
                    '"metrics-rewrite@kubernetescrd"}'
                ),
            ),
            "path-rewriting annotations could bypass the metrics guard",
            id="rewrite-annotation",
        ),
        pytest.param(
            (
                "--set-json",
                'ingress.hosts=[{"paths":[{"path":"/api","pathType":"Prefix"}]}]',
            ),
            "paths must be exactly / with pathType Prefix",
            id="extra-path",
        ),
        pytest.param(
            ("--set", "securityContext.runAsNonRoot=false"),
            "securityContext.runAsNonRoot must be true",
            id="root-backend",
        ),
        pytest.param(
            ("--set", "securityContext.capabilities.add[0]=ALL"),
            "securityContext.capabilities.add must be empty",
            id="all-capabilities",
        ),
        pytest.param(
            ("--set", "securityContext.capabilities.add[0]=NET_BIND_SERVICE"),
            "securityContext.capabilities.add must be empty",
            id="bind-capability",
        ),
        pytest.param(
            ("--set", "securityContext.capabilities.add[0]=NET_ADMIN"),
            "securityContext.capabilities.add must be empty",
            id="network-admin-capability",
        ),
        pytest.param(
            ("--set", "securityContext.allowPrivilegeEscalation=true"),
            "securityContext.allowPrivilegeEscalation must be false",
            id="privilege-escalation",
        ),
        pytest.param(
            ("--set-json", 'securityContext.capabilities.drop=["CHOWN"]'),
            "securityContext.capabilities.drop must include ALL",
            id="capability-drop",
        ),
        pytest.param(
            (
                "--set-json",
                (
                    "podSecurityContext.sysctls=["
                    '{"name":"net.ipv4.ip_unprivileged_port_start","value":"0"}]'
                ),
            ),
            "net.ipv4.ip_unprivileged_port_start to at least 1024",
            id="privileged-port-sysctl",
        ),
    ],
)
def test_guard_boundary_rejections(
    setting: tuple[str, str], expected_error: str
) -> None:
    """Fail closed when a setting would open the guard boundary."""
    completed = render_chart(
        "--set",
        "ingress.enabled=true",
        "--set",
        "ingress.className=traefik",
        *setting,
    )

    assert completed.returncode != 0, (
        f"{setting!r} must not render a chart behind the guard"
    )
    assert expected_error in completed.stderr, (
        "the chart failure must explain the rejected guard condition"
    )


def test_listener_port_is_chart_controlled(
    pagination_metrics_render: str,
) -> None:
    """An image ENV must not choose the backend listener port."""
    manifests = manifests_of(pagination_metrics_render)
    data = dig(first_of_kind(manifests, "ConfigMap"), "data")
    assert isinstance(data, dict), "the config map data must be a mapping"
    assert data["PORT"] == "8080", "the chart must own the default listener port"

    containers = dig(
        first_of_kind(manifests, "Deployment"),
        "spec",
        "template",
        "spec",
        "containers",
    )
    assert isinstance(containers, list), "containers must be a list"
    container = containers[0]
    assert isinstance(container, dict), "the container must be a mapping"
    env = dig(container, "env")
    assert isinstance(env, list), "container env must be a list"
    port = next(
        entry for entry in env if isinstance(entry, dict) and entry["name"] == "PORT"
    )
    assert port["value"] == "8080", (
        "the pod must override any image PORT with the chart value"
    )
