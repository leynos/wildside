"""Exercise session key rotation without contacting a Kubernetes cluster."""

from __future__ import annotations

import base64
import json
from unittest import mock

import pytest
import rotate_session_key as rotation
from plumbum import ProcessExecutionError

OLD = base64.b64encode(bytes(range(64))).decode("ascii")
NEW = bytes(reversed(range(64)))
DEPLOY = ["rotate", "-n", "preview", "-d", "api", "-s", "cookies", "-k", "signing"]


@pytest.fixture
def kubectl(monkeypatch: pytest.MonkeyPatch) -> mock.MagicMock:
    """Replace Plumbum before lookup so a local kubectl can never run."""
    command = mock.MagicMock()
    monkeypatch.setattr(rotation, "local", {"kubectl": command})
    monkeypatch.setattr(rotation, "generate_session_key", lambda: NEW)
    return command


def test_rotation_and_restart(
    kubectl: mock.MagicMock, capsys: pytest.CaptureFixture[str]
) -> None:
    """Patch the selected secret before restarting and waiting for the deployment."""
    kubectl.__getitem__.return_value.side_effect = ["2", OLD, "", "", ""]
    assert rotation.main(DEPLOY) == 0
    calls = [call.args[0] for call in kubectl.__getitem__.call_args_list]
    replicas, read, patch, restart, status = calls
    assert replicas == (
        "get",
        "deployment",
        "api",
        "-n",
        "preview",
        "-o",
        "jsonpath={.spec.replicas}",
    )
    assert read == (
        "get",
        "secret",
        "cookies",
        "-n",
        "preview",
        "-o",
        "jsonpath={.data.signing}",
    )
    assert patch[:-1] == (
        "patch",
        "secret",
        "cookies",
        "-n",
        "preview",
        "--type=merge",
        "-p",
    )
    encoded = base64.b64encode(NEW).decode("ascii")
    assert json.loads(patch[-1]) == {"data": {"signing": encoded}}
    assert restart == ("rollout", "restart", "deployment/api", "-n", "preview")
    assert status == (
        "rollout",
        "status",
        "deployment/api",
        "-n",
        "preview",
        "--timeout=300s",
    )
    output = capsys.readouterr()
    assert (
        f"Old fingerprint: {rotation.compute_fingerprint(bytes(range(64)))}"
        in output.out
    )
    assert f"New fingerprint: {rotation.compute_fingerprint(NEW)}" in output.out
    assert OLD not in output.out + output.err
    assert encoded not in output.out + output.err


@pytest.mark.parametrize("replicas", ["1", "0", "", "invalid"])
def test_decline_before_mutation(
    replicas: str, kubectl: mock.MagicMock, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Default refusal stops before reading or patching the secret."""
    kubectl.__getitem__.return_value.return_value = replicas
    monkeypatch.setattr("builtins.input", lambda: "")
    assert rotation.main(DEPLOY) == 1
    kubectl.__getitem__.assert_called_once()
    assert kubectl.__getitem__.call_args.args[0][:2] == ("get", "deployment")


def test_without_deployment(
    kubectl: mock.MagicMock, capsys: pytest.CaptureFixture[str]
) -> None:
    """Missing old material and manual rollout still allow a new fingerprint."""
    kubectl.__getitem__.return_value.side_effect = ["", ""]
    assert rotation.main(["rotate"]) == 0
    read, patch = [call.args[0] for call in kubectl.__getitem__.call_args_list]
    assert read[:5] == ("get", "secret", "wildside-session-key", "-n", "default")
    assert patch[0] == "patch"
    assert "session_key" in json.loads(patch[-1])["data"]
    output = capsys.readouterr().out
    assert "Old fingerprint: (none" in output
    assert "kubectl rollout restart" in output


@pytest.mark.parametrize(
    ("stage", "exit_code"),
    [("patch", 1), ("restart", 1), ("status", 0)],
)
def test_command_failure(
    stage: str,
    exit_code: int,
    kubectl: mock.MagicMock,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Stop failed mutations, but report manual recovery after a failed status check."""
    completed = {"patch": [], "restart": [""], "status": ["", ""]}
    error = ProcessExecutionError(["kubectl", stage], 1, "", "unavailable")
    kubectl.__getitem__.return_value.side_effect = ["2", OLD, *completed[stage], error]
    assert rotation.main(DEPLOY) == exit_code
    last = kubectl.__getitem__.call_args.args[0]
    assert stage in last
    output = capsys.readouterr()
    assert "unavailable" in output.err
    assert "Rollout completed successfully" not in output.out
    if stage == "status":
        assert "kubectl rollout status deployment/api -n preview" in output.out
    else:
        assert "Post-Rotation Verification" not in output.out
