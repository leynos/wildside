"""Helm render smoke checks for the local preview chart values.

These render the wildside chart with ``values.local.yaml`` and assert the
session-secret mount path and session-key environment survive templating.
Production metrics contracts live in ``test_helm_metrics_guard.py``.
"""

from __future__ import annotations

import pytest
from test_helm_assertions import (
    CHART_DIR,
    Manifest,
    dig,
    first_of_kind,
    manifests_of,
    render_chart,
    require_success,
)

LOCAL_VALUES = CHART_DIR / "values.local.yaml"
SESSION_MOUNT_PATH = "/var/run/secrets/wildside-session"


@pytest.fixture(scope="module")
def local_preview_render() -> str:
    """Render the wildside chart with the local preview values."""
    return require_success(render_chart("--values", str(LOCAL_VALUES)))


def test_local_render_mounts_session_secret_path(local_preview_render: str) -> None:
    """Verify the rendered manifests mount the local session secret path."""
    assert f"mountPath: {SESSION_MOUNT_PATH}" in local_preview_render, (
        "local preview render must mount the session secret at the configured path"
    )


def test_local_render_wires_session_key_env(local_preview_render: str) -> None:
    """Verify the backend resolves SESSION_KEY_FILE to the mounted session key."""
    manifests = manifests_of(local_preview_render)
    deployment = first_of_kind(manifests, "Deployment")
    config_map = first_of_kind(manifests, "ConfigMap")

    containers = dig(deployment, "spec", "template", "spec", "containers")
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
    config_map_key = dig(session_env, "valueFrom", "configMapKeyRef", "key")
    assert isinstance(config_map_key, str), (
        "SESSION_KEY_FILE valueFrom.configMapKeyRef.key must be a string"
    )

    data = dig(config_map, "data")
    assert isinstance(data, dict), "ConfigMap 'data' must be a mapping"
    assert data[config_map_key] == f"{SESSION_MOUNT_PATH}/session_key", (
        "SESSION_KEY_FILE must resolve to the mounted session key path"
    )


def test_local_render_omits_service_monitor_without_operator_api(
    local_preview_render: str,
) -> None:
    """Do not render a custom resource when its CRD is not advertised."""
    manifests = manifests_of(local_preview_render)
    assert not any(
        manifest.get("kind") == "ServiceMonitor" for manifest in manifests
    ), "ServiceMonitor must be conditional on the Prometheus Operator API"


def test_non_default_config_port_sets_the_container_port() -> None:
    """Derive the named HTTP port from config.PORT so routing stays aligned."""
    rendered = require_success(render_chart("--set", "config.PORT=9000"))
    manifests = manifests_of(rendered)
    deployment = first_of_kind(manifests, "Deployment")

    containers = dig(deployment, "spec", "template", "spec", "containers")
    assert isinstance(containers, list), "the Deployment must declare containers"
    container = containers[0]
    assert isinstance(container, dict), "each container must be a mapping"
    ports = container.get("ports")
    assert isinstance(ports, list), "the backend container must declare its ports"
    port = ports[0]
    assert isinstance(port, dict), "each container port must be a mapping"
    assert port.get("name") == "http", "the listener port must keep its name"
    assert port.get("containerPort") == 9000, (
        "the container port must follow config.PORT"
    )

    service = first_of_kind(manifests, "Service")
    service_ports = dig(service, "spec", "ports")
    assert isinstance(service_ports, list), "the Service must declare ports"
    service_port = service_ports[0]
    assert isinstance(service_port, dict), "each Service port must be a mapping"
    assert service_port.get("targetPort") == "http", (
        "the Service must follow the container's named HTTP port"
    )


def test_leading_zero_config_port_is_decimal() -> None:
    """Parse config.PORT as decimal, matching the backend listener."""
    rendered = require_success(render_chart("--set-string", "config.PORT=08080"))
    deployment = first_of_kind(manifests_of(rendered), "Deployment")

    containers = dig(deployment, "spec", "template", "spec", "containers")
    assert isinstance(containers, list), "the Deployment must declare containers"
    container = containers[0]
    assert isinstance(container, dict), "each container must be a mapping"
    ports = container.get("ports")
    assert isinstance(ports, list), "the backend container must declare its ports"
    port = ports[0]
    assert isinstance(port, dict), "each container port must be a mapping"
    assert port.get("containerPort") == 8080, (
        "a leading-zero PORT must be parsed as decimal, not octal or zero"
    )


def test_invalid_or_zero_config_port_falls_back_to_8080() -> None:
    """Never render a container port outside the Kubernetes range."""
    for value in ("70000", "0", "not-a-port"):
        rendered = require_success(render_chart("--set-string", f"config.PORT={value}"))
        deployment = first_of_kind(manifests_of(rendered), "Deployment")

        containers = dig(deployment, "spec", "template", "spec", "containers")
        assert isinstance(containers, list), "the Deployment must declare containers"
        container = containers[0]
        assert isinstance(container, dict), "each container must be a mapping"
        ports = container.get("ports")
        assert isinstance(ports, list), "the backend container must declare its ports"
        port = ports[0]
        assert isinstance(port, dict), "each container port must be a mapping"
        assert port.get("containerPort") == 8080, (
            f"config.PORT={value} must fall back to the backend default 8080"
        )
