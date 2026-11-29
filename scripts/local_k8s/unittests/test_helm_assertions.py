"""Shared Helm render helpers for the local and production chart tests.

The helpers keep subprocess invocation, YAML walking, and the metrics-guard
shape assertions in one place so each test module stays focused on its
contract and below the repository's source-file limit.
"""

from __future__ import annotations

import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - tests drive helm via subprocess.
from pathlib import Path

import pytest
import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
CHART_DIR = REPO_ROOT / "deploy" / "charts" / "wildside"
HELM_TEMPLATE_TIMEOUT_SECONDS = 120

type YamlScalar = str | int | float | bool | None
type YamlValue = YamlScalar | list[YamlValue] | dict[str, YamlValue]
type Manifest = dict[str, YamlValue]


def manifests_of(rendered: str) -> list[Manifest]:
    """Return the rendered multi-document YAML as a list of manifest mappings."""
    return [doc for doc in yaml.safe_load_all(rendered) if isinstance(doc, dict)]


def first_of_kind(manifests: list[Manifest], kind: str) -> Manifest:
    """Return the first rendered manifest with the given ``kind``."""
    return next(manifest for manifest in manifests if manifest.get("kind") == kind)


def dig(mapping: dict[str, YamlValue], *keys: str) -> YamlValue:
    """Walk nested YAML mappings by ``keys``, asserting each level is a mapping."""
    value: YamlValue = mapping
    for key in keys:
        assert isinstance(value, dict), (
            f"expected a mapping while walking to {key!r} via {keys!r}, "
            f"got {type(value).__name__}"
        )
        value = value[key]
    return value


def render_chart(*extra_args: str) -> subprocess.CompletedProcess[str]:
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


def require_success(completed: subprocess.CompletedProcess[str]) -> str:
    """Return the rendered manifests, failing the test on a render error."""
    assert completed.returncode == 0, (
        f"helm template failed: {completed.stderr.strip()}"
    )
    return completed.stdout


def metrics_ingress(manifests: list[Manifest]) -> Manifest:
    """Return the rendered ingress that protects the metrics path."""
    return next(
        manifest
        for manifest in manifests
        if manifest.get("kind") == "Ingress"
        and isinstance(metadata := manifest.get("metadata"), dict)
        and str(metadata.get("name", "")).endswith("-metrics-ingress")
    )


def service_named(manifests: list[Manifest], name: str) -> Manifest:
    """Return the rendered Service with the given metadata name."""
    return next(
        manifest
        for manifest in manifests
        if manifest.get("kind") == "Service"
        and isinstance(metadata := manifest.get("metadata"), dict)
        and metadata.get("name") == name
    )


def guard_service_spec(manifests: list[Manifest]) -> Manifest:
    """Return the guard service spec, asserting its closed-port routing."""
    guard = service_named(manifests, "wildside-metrics-guard")
    spec = dig(guard, "spec")
    assert isinstance(spec, dict), "the guard service must render a spec mapping"
    assert dig(spec, "selector") == {
        "app.kubernetes.io/name": "wildside",
        "app.kubernetes.io/instance": "wildside",
    }, "the guard service must select the backend pods so live endpoints exist"
    ports = dig(spec, "ports")
    assert isinstance(ports, list), "the guard ports must be a list"
    assert len(ports) == 1, "the guard service must expose one port"
    port = ports[0]
    assert isinstance(port, dict), "the guard port must be a mapping"
    assert port["targetPort"] == 1, (
        "the guard service must forward to a privileged port "
        "the non-root backend cannot bind"
    )
    labels = dig(guard, "metadata", "labels")
    assert isinstance(labels, dict), "the guard labels must be a mapping"
    assert "app.kubernetes.io/name" not in labels, (
        "the guard service must not match the ServiceMonitor service selector"
    )
    return spec


def ingress_paths(ingress: Manifest) -> list[Manifest]:
    """Return every rendered HTTP path in an ingress, asserting its shape."""
    rules = dig(ingress, "spec", "rules")
    assert isinstance(rules, list), "ingress rules must be a list"
    paths: list[Manifest] = []
    for rule in rules:
        assert isinstance(rule, dict), "each ingress rule must be a mapping"
        rule_paths = dig(rule, "http", "paths")
        assert isinstance(rule_paths, list), "ingress paths must be a list"
        for path in rule_paths:
            assert isinstance(path, dict), "each ingress path must be a mapping"
            paths.append(path)
    return paths
