"""Helm render smoke checks for local and production chart contracts.

These render the wildside chart with ``values.local.yaml`` and assert the
session-secret mount path and session-key environment survive templating. They
also verify pagination metrics stay private at ingress while a ServiceMonitor
can scrape the in-cluster service.
"""

from __future__ import annotations

import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - test drives helm via subprocess.
from pathlib import Path

import pytest
import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
CHART_DIR = REPO_ROOT / "deploy" / "charts" / "wildside"
LOCAL_VALUES = CHART_DIR / "values.local.yaml"
SESSION_MOUNT_PATH = "/var/run/secrets/wildside-session"
HELM_TEMPLATE_TIMEOUT_SECONDS = 120

type YamlScalar = str | int | float | bool | None
type YamlValue = YamlScalar | list[YamlValue] | dict[str, YamlValue]
type Manifest = dict[str, YamlValue]


def _manifests(rendered: str) -> list[Manifest]:
    """Return the rendered multi-document YAML as a list of manifest mappings."""
    return [doc for doc in yaml.safe_load_all(rendered) if isinstance(doc, dict)]


def _first_of_kind(manifests: list[Manifest], kind: str) -> Manifest:
    """Return the first rendered manifest with the given ``kind``."""
    return next(manifest for manifest in manifests if manifest.get("kind") == kind)


def _dig(mapping: dict[str, YamlValue], *keys: str) -> YamlValue:
    """Walk nested YAML mappings by ``keys``, asserting each level is a mapping."""
    value: YamlValue = mapping
    for key in keys:
        assert isinstance(value, dict), (
            f"expected a mapping while walking to {key!r} via {keys!r}, "
            f"got {type(value).__name__}"
        )
        value = value[key]
    return value


def _render_chart(*extra_args: str) -> subprocess.CompletedProcess[str]:
    """Render the wildside chart with the fixed test kube version."""
    helm = shutil.which("helm")
    if helm is None:
        pytest.skip("helm is required to render the wildside chart")
    return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - argv is fixed by the test.
        [
            helm,
            "template",
            "wildside",
            str(CHART_DIR),
            "--kube-version",
            "1.31.0",
            *extra_args,
        ],
        capture_output=True,
        text=True,
        check=False,
        timeout=HELM_TEMPLATE_TIMEOUT_SECONDS,
    )


def _require_success(completed: subprocess.CompletedProcess[str]) -> str:
    """Return the rendered manifests, failing the test on a render error."""
    assert completed.returncode == 0, (
        f"helm template failed: {completed.stderr.strip()}"
    )
    return completed.stdout


def _metrics_ingress(manifests: list[Manifest]) -> Manifest:
    """Return the rendered ingress that protects the metrics path."""
    return next(
        manifest
        for manifest in manifests
        if manifest.get("kind") == "Ingress"
        and isinstance(metadata := manifest.get("metadata"), dict)
        and str(metadata.get("name", "")).endswith("-metrics-ingress")
    )


def _service_named(manifests: list[Manifest], name: str) -> Manifest:
    """Return the rendered Service with the given metadata name."""
    return next(
        manifest
        for manifest in manifests
        if manifest.get("kind") == "Service"
        and isinstance(metadata := manifest.get("metadata"), dict)
        and metadata.get("name") == name
    )


def _guard_service_spec(manifests: list[Manifest]) -> Manifest:
    """Return the guard service spec, asserting its closed-port routing."""
    guard = _service_named(manifests, "wildside-metrics-guard")
    spec = _dig(guard, "spec")
    assert isinstance(spec, dict), "the guard service must render a spec mapping"
    assert _dig(spec, "selector") == {
        "app.kubernetes.io/name": "wildside",
        "app.kubernetes.io/instance": "wildside",
    }, "the guard service must select the backend pods so live endpoints exist"
    ports = _dig(spec, "ports")
    assert isinstance(ports, list), "the guard ports must be a list"
    assert len(ports) == 1, "the guard service must expose one port"
    port = ports[0]
    assert isinstance(port, dict), "the guard port must be a mapping"
    assert port["targetPort"] == 1, (
        "the guard service must forward to a privileged port "
        "the non-root backend cannot bind"
    )
    labels = _dig(guard, "metadata", "labels")
    assert isinstance(labels, dict), "the guard labels must be a mapping"
    assert "app.kubernetes.io/name" not in labels, (
        "the guard service must not match the ServiceMonitor service selector"
    )
    return spec


def _ingress_paths(ingress: Manifest) -> list[Manifest]:
    """Return every rendered HTTP path in an ingress, asserting its shape."""
    rules = _dig(ingress, "spec", "rules")
    assert isinstance(rules, list), "ingress rules must be a list"
    paths: list[Manifest] = []
    for rule in rules:
        assert isinstance(rule, dict), "each ingress rule must be a mapping"
        rule_paths = _dig(rule, "http", "paths")
        assert isinstance(rule_paths, list), "ingress paths must be a list"
        for path in rule_paths:
            assert isinstance(path, dict), "each ingress path must be a mapping"
            paths.append(path)
    return paths


@pytest.fixture(scope="module")
def local_preview_render() -> str:
    """Render the wildside chart with the local preview values."""
    return _require_success(_render_chart("--values", str(LOCAL_VALUES)))


@pytest.fixture(scope="module")
def pagination_metrics_render() -> str:
    """Render the chart with ingress and the Prometheus Operator API enabled."""
    return _require_success(
        _render_chart(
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


def test_local_render_mounts_session_secret_path(local_preview_render: str) -> None:
    """Verify the rendered manifests mount the local session secret path."""
    assert f"mountPath: {SESSION_MOUNT_PATH}" in local_preview_render, (
        "local preview render must mount the session secret at the configured path"
    )


def test_local_render_wires_session_key_env(local_preview_render: str) -> None:
    """Verify the backend resolves SESSION_KEY_FILE to the mounted session key."""
    manifests = _manifests(local_preview_render)
    deployment = _first_of_kind(manifests, "Deployment")
    config_map = _first_of_kind(manifests, "ConfigMap")

    containers = _dig(deployment, "spec", "template", "spec", "containers")
    assert isinstance(containers, list), (
        "Deployment spec.template.spec.containers must be a list"
    )
    env_by_name: dict[str, Manifest] = {}
    for container in containers:
        assert isinstance(container, dict), (
            "each Deployment container must be a mapping"
        )
        env = container.get("env", [])
        assert isinstance(env, list), "container 'env' must be a list of env entries"
        for entry in env:
            assert isinstance(entry, dict), "each container env entry must be a mapping"
            name = entry["name"]
            assert isinstance(name, str), (
                "each container env entry 'name' must be a string"
            )
            env_by_name[name] = entry
    session_env = env_by_name["SESSION_KEY_FILE"]
    config_map_key = _dig(session_env, "valueFrom", "configMapKeyRef", "key")
    assert isinstance(config_map_key, str), (
        "SESSION_KEY_FILE valueFrom.configMapKeyRef.key must be a string"
    )

    data = _dig(config_map, "data")
    assert isinstance(data, dict), "ConfigMap 'data' must be a mapping"
    assert data[config_map_key] == f"{SESSION_MOUNT_PATH}/session_key", (
        "SESSION_KEY_FILE must resolve to the mounted session key path"
    )


def test_local_render_omits_service_monitor_without_operator_api(
    local_preview_render: str,
) -> None:
    """Do not render a custom resource when its CRD is not advertised."""
    manifests = _manifests(local_preview_render)
    assert not any(
        manifest.get("kind") == "ServiceMonitor" for manifest in manifests
    ), "ServiceMonitor must be conditional on the Prometheus Operator API"


def test_pagination_service_monitor_scrapes_the_cluster_ip_service(
    pagination_metrics_render: str,
) -> None:
    """Scrape the backend service directly, bypassing the public ingress."""
    manifests = _manifests(pagination_metrics_render)
    service_monitor = _first_of_kind(manifests, "ServiceMonitor")
    service = _service_named(manifests, "wildside")

    endpoints = _dig(service_monitor, "spec", "endpoints")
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
    assert _dig(service_monitor, "spec", "namespaceSelector", "matchNames") == [
        "wildside"
    ], "the ServiceMonitor must select the release namespace only"
    assert _dig(service, "spec", "type") == "ClusterIP", (
        "the metrics scrape target must remain a cluster-only service"
    )


def test_public_metrics_ingress_routes_to_the_guard_service(
    pagination_metrics_render: str,
) -> None:
    """Keep the public metrics path from reaching the Prometheus handler."""
    manifests = _manifests(pagination_metrics_render)
    metrics_ingress = _metrics_ingress(manifests)
    guard_spec = _guard_service_spec(manifests)
    main_ingress = _first_of_kind(manifests, "Ingress")

    assert not any(manifest.get("kind") == "Middleware" for manifest in manifests), (
        "metrics protection must not depend on a separately resolved middleware"
    )
    assert guard_spec["type"] == "ClusterIP", (
        "the guard service must remain cluster-internal"
    )
    annotations = _dig(metrics_ingress, "metadata", "annotations")
    assert annotations == {
        "traefik.ingress.kubernetes.io/router.priority": "9223372036854774807"
    }, "the guard route must hold the maximum accepted controller priority"

    paths = _ingress_paths(metrics_ingress)
    assert len(paths) == 1, "the protected ingress must contain one exact metrics path"
    assert paths[0]["path"] == "/metrics", "the protected path must be /metrics"
    assert paths[0]["pathType"] == "Exact", (
        "an exact path must outrank the catch-all prefix rule"
    )
    assert _dig(paths[0], "backend", "service", "name") == "wildside-metrics-guard", (
        "the exact metrics route must target the endpoint-less guard service"
    )

    main_paths = _ingress_paths(main_ingress)
    assert main_paths, "the catch-all ingress must render at least one path"
    assert all(
        path.get("path") == "/" and path.get("pathType") == "Prefix"
        for path in main_paths
    ), "the catch-all ingress must continue to serve the API from the prefix rule"


def test_ingress_renders_with_any_controller_class() -> None:
    """The guard route does not depend on a Traefik-specific controller."""
    rendered = _require_success(
        _render_chart(
            "--set",
            "ingress.enabled=true",
            "--set",
            "ingress.className=nginx",
        )
    )
    manifests = _manifests(rendered)
    metrics_ingress = _metrics_ingress(manifests)
    _guard_service_spec(manifests)

    assert _dig(metrics_ingress, "spec", "ingressClassName") == "nginx", (
        "the metrics ingress must follow the configured controller class"
    )


def test_service_rejects_external_exposure_of_the_metrics_port() -> None:
    """Keep the backend's shared API and metrics port cluster-only."""
    completed = _render_chart("--set", "service.type=LoadBalancer")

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


def test_ingress_rejects_a_reserved_router_priority() -> None:
    """Do not let another chart-managed route outrank the guard."""
    completed = _render_chart(
        "--set",
        "ingress.enabled=true",
        "--set",
        "ingress.className=traefik",
        "--set-json",
        'ingress.annotations={"traefik.ingress.kubernetes.io/router.priority":"100"}',
    )

    assert completed.returncode != 0, (
        "a user priority on the main ingress must not render"
    )
    assert "must not set traefik.ingress.kubernetes.io/router.priority" in (
        completed.stderr
    ), "the chart failure must explain the reserved priority"


def test_ingress_rejects_a_guard_port_conflict() -> None:
    """The backend must not be able to listen on the guard port."""
    completed = _render_chart(
        "--set",
        "ingress.enabled=true",
        "--set",
        "ingress.className=traefik",
        "--set",
        "config.PORT=1",
    )

    assert completed.returncode != 0, (
        "a backend listener on the guard port must not render"
    )
    assert "config.PORT must not be 1" in completed.stderr, (
        "the chart failure must identify the conflicting listener port"
    )


def test_ingress_rejects_root_for_the_guard_boundary() -> None:
    """The guard relies on the backend being unable to bind privileged ports."""
    completed = _render_chart(
        "--set",
        "ingress.enabled=true",
        "--set",
        "ingress.className=traefik",
        "--set",
        "securityContext.runAsNonRoot=false",
    )

    assert completed.returncode != 0, "a root backend must not render behind the guard"
    assert "securityContext.runAsNonRoot must be true" in completed.stderr, (
        "the chart failure must explain the non-root requirement"
    )


def test_ingress_rejects_net_bind_service_for_the_guard_boundary() -> None:
    """Do not grant the capability that would make the guard port bindable."""
    completed = _render_chart(
        "--set",
        "ingress.enabled=true",
        "--set",
        "ingress.className=traefik",
        "--set",
        "securityContext.capabilities.add[0]=NET_BIND_SERVICE",
    )

    assert completed.returncode != 0, (
        "a backend with NET_BIND_SERVICE must not render behind the guard"
    )
    assert "must not include NET_BIND_SERVICE" in completed.stderr, (
        "the chart failure must explain the capability requirement"
    )
