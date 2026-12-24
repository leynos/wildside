"""Behavioural contracts for `make prepare-pg-worker`.

The recipe is the repository's only provisioning path for `pgtestkit` and its
sibling `pg_worker`. Static assertions cannot prove that it rejects a drifted
setup binary, requires an executable sibling worker, or copies the verified
pair into `PG_WORKER_PATH`. These cases drive the real GNU Make recipe against
stub executables on `PATH`, with a temporary `HOME`, `CARGO_HOME`, and
`PG_WORKER_PATH`, and observe the exit status, diagnostics, and copied files.
"""

from __future__ import annotations

import os
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the contract has to run make to observe it.
import tomllib
import typing as typ
from pathlib import Path
from shutil import which
from tempfile import TemporaryDirectory

import pytest
from hypothesis import given, settings
from hypothesis import strategies as st

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
MAKEFILE = REPOSITORY_ROOT / "Makefile"
LOCKFILE = REPOSITORY_ROOT / "Cargo.lock"

EXPECTED_STRATEGY = "--strategies crate-meta-data,quick-install"


class StubTools(typ.NamedTuple):
    """Paths and environment for a temporary stub-tool directory."""

    bin_dir: Path
    env: dict[str, str]
    worker_path: Path
    cargo_log: Path
    binstall_log: Path


def _lockfile_version() -> str:
    """Return the pgtestkit version recorded in Cargo.lock."""
    document = tomllib.loads(LOCKFILE.read_text(encoding="utf-8"))
    packages = document.get("package", [])
    for package in packages:
        if package.get("name") == "pgtestkit":
            version = package.get("version")
            assert isinstance(version, str), "pgtestkit package needs a version"
            return version
    message = "Cargo.lock must contain pgtestkit"
    raise AssertionError(message)


def _write_executable(path: Path, source: str) -> None:
    """Write an executable shell stub."""
    path.write_text(source, encoding="utf-8")
    path.chmod(0o755)


def _pgtestkit_stub(version: str) -> str:
    """Return a pgtestkit setup-binary stub claiming ``version``."""
    return (
        "#!/bin/sh\n"
        'if [ "$1" = "--version" ]; then\n'
        f"  printf 'pgtestkit {version}\\n'\n"
        "  exit 0\n"
        "fi\n"
        "exit 1\n"
    )


def _stub_tools(tmp_path: Path, setup_version: str | None) -> StubTools:
    """Create isolated stub binaries and the environment Make will see."""
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    home = tmp_path / "home"
    home.mkdir()
    cargo_home = tmp_path / "cargo-home"
    cargo_home.mkdir()
    worker_path = tmp_path / "target" / "pg_worker"
    cargo_log = tmp_path / "cargo.log"
    binstall_log = tmp_path / "binstall.log"
    if setup_version is not None:
        _write_executable(bin_dir / "pgtestkit", _pgtestkit_stub(setup_version))
    env = {
        "HOME": str(home),
        "CARGO_HOME": str(cargo_home),
        "PATH": os.pathsep.join([str(bin_dir), "/usr/bin", "/bin"]),
        "LC_ALL": "C",
        "CARGO_LOG": str(cargo_log),
        "BINSTALL_LOG": str(binstall_log),
    }
    return StubTools(bin_dir, env, worker_path, cargo_log, binstall_log)


def _run_make(
    tools: StubTools, target: str, *extra_args: str
) -> subprocess.CompletedProcess[str]:
    """Run a Make target with the stub environment."""
    make = which("make")
    assert make is not None, "make must be available for the contract"
    command = [
        make,
        "--no-print-directory",
        "-f",
        str(MAKEFILE),
        f"PG_WORKER_PATH={tools.worker_path}",
        *extra_args,
        target,
    ]
    return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the resolved make executable is trusted.
        command,
        cwd=REPOSITORY_ROOT,
        env=tools.env,
        text=True,
        capture_output=True,
        check=False,
        timeout=30,
    )


def _add_sibling_worker(bin_dir: Path, payload: str = "#!/bin/sh\nexit 0\n") -> Path:
    """Create an executable pg_worker beside the stub setup binary."""
    worker = bin_dir / "pg_worker"
    _write_executable(worker, payload)
    return worker


def _add_binstall_guard(bin_dir: Path) -> None:
    """Create a guard that records an unexpected cargo-binstall lookup."""
    _write_executable(
        bin_dir / "cargo-binstall",
        '#!/bin/sh\nprintf "%s\\n" "$*" >> "$BINSTALL_LOG"\nexit 97\n',
    )


def _add_noop_cargo_binstall(bin_dir: Path) -> None:
    """Shadow host installers while leaving the recipe's post-check active."""
    _write_executable(
        bin_dir / "cargo",
        '#!/bin/sh\nprintf "%s\\n" "$*" >> "$CARGO_LOG"\nexit 0\n',
    )
    _write_executable(bin_dir / "cargo-binstall", "#!/bin/sh\nexit 0\n")


def _add_installing_cargo(bin_dir: Path, expected: str) -> None:
    """Create a cargo stub that simulates a successful pgtestkit install."""
    _write_executable(
        bin_dir / "cargo",
        "#!/bin/sh\n"
        'printf "%s\\n" "$*" >> "$CARGO_LOG"\n'
        'if [ "$1" != "binstall" ]; then exit 99; fi\n'
        'mkdir -p "$CARGO_HOME/bin"\n'
        "cat > \"$CARGO_HOME/bin/pgtestkit\" <<'PGSETUP'\n"
        "#!/bin/sh\n"
        f"printf 'pgtestkit {expected}\\n'\n"
        "PGSETUP\n"
        "cat > \"$CARGO_HOME/bin/pg_worker\" <<'PGWORKER'\n"
        "#!/bin/sh\n"
        "exit 0\n"
        "PGWORKER\n"
        'chmod 0755 "$CARGO_HOME/bin/pgtestkit" "$CARGO_HOME/bin/pg_worker"\n'
        "exit 0\n",
    )
    _write_executable(bin_dir / "cargo-binstall", "#!/bin/sh\nexit 0\n")


def test_print_pgtestkit_version_matches_the_lockfile(tmp_path: Path) -> None:
    """The Make variable is derived from Cargo.lock rather than a second pin."""
    expected = _lockfile_version()
    tools = _stub_tools(tmp_path, setup_version=None)
    completed = _run_make(tools, "print-pgtestkit-version")
    assert completed.returncode == 0, completed.stderr
    assert completed.stdout.strip() == expected, (
        f"expected lockfile version {expected}, got {completed.stdout!r}"
    )


@settings(max_examples=30, deadline=None)
@given(
    packages=st.permutations(("pgtestkit", "pgtestkit-extra", "other-pgtestkit")),
    version=st.lists(st.integers(0, 999), min_size=3, max_size=3),
    suffix=st.sampled_from(("", "-rc.1", "+build.2", "-beta.3+build.4")),
)
def test_version_reader_selects_the_exact_package(
    packages: list[str], version: list[int], suffix: str
) -> None:
    """The real Make target selects the locked release in any package order."""
    expected = ".".join(map(str, version)) + suffix
    with TemporaryDirectory() as directory:
        root = Path(directory)
        tools = _stub_tools(root, setup_version=None)
        versions = dict.fromkeys(packages, "9999.0.0")
        versions["pgtestkit"] = expected
        entries = [
            f'[[package]]\nname = "{name}"\nversion = "{versions[name]}"\n'
            for name in packages
        ]
        (root / "Cargo.lock").write_text(
            "version = 4\n\n" + "\n".join(entries), encoding="utf-8"
        )
        result = _run_make(tools, "print-pgtestkit-version", "-C", directory)
        assert result.returncode == 0, result.stderr
        assert result.stdout.strip() == expected, (
            f"expected {expected} for pgtestkit in {packages}, got {result.stdout!r}"
        )


def test_matching_setup_and_executable_sibling_are_copied_without_binstall(
    tmp_path: Path,
) -> None:
    """A verified setup binary and executable sibling are copied verbatim."""
    expected = _lockfile_version()
    tools = _stub_tools(tmp_path, setup_version=expected)
    _add_binstall_guard(tools.bin_dir)
    worker = _add_sibling_worker(tools.bin_dir, "#!/bin/sh\n# sibling worker\n")
    completed = _run_make(tools, "prepare-pg-worker")
    assert completed.returncode == 0, completed.stderr
    assert tools.worker_path.is_file(), "the worker must be copied to PG_WORKER_PATH"
    assert os.access(tools.worker_path, os.X_OK), "the copied worker must be executable"
    assert tools.worker_path.read_text(encoding="utf-8") == worker.read_text(
        encoding="utf-8"
    ), "the copied worker must be the verified sibling"
    assert not tools.binstall_log.exists(), (
        "a matching setup binary and sibling must not invoke cargo-binstall"
    )


def test_drifted_setup_version_fails_without_copying(tmp_path: Path) -> None:
    """A setup binary reporting another release must not be accepted."""
    expected = _lockfile_version()
    drifted = "0.0.0-test"
    tools = _stub_tools(tmp_path, setup_version=drifted)
    _add_noop_cargo_binstall(tools.bin_dir)
    _add_sibling_worker(tools.bin_dir)
    completed = _run_make(tools, "prepare-pg-worker")
    assert completed.returncode != 0, "a drifted setup version must fail closed"
    assert not tools.worker_path.exists(), "a rejected setup must not copy a worker"
    message = (
        f"the failure must name the expected version {expected!r}, "
        f"got: {completed.stderr}"
    )
    assert expected in completed.stderr, message
    assert "binstall" in tools.cargo_log.read_text(encoding="utf-8"), (
        "the isolated no-op installer must handle the rejected pair"
    )


@pytest.mark.parametrize("worker_kind", ["missing", "not-executable"])
def test_missing_or_non_executable_sibling_worker_fails(
    tmp_path: Path, worker_kind: str
) -> None:
    """A setup binary without an executable sibling worker is not usable."""
    expected = _lockfile_version()
    tools = _stub_tools(tmp_path, setup_version=expected)
    _add_noop_cargo_binstall(tools.bin_dir)
    if worker_kind == "not-executable":
        worker = tools.bin_dir / "pg_worker"
        worker.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        worker.chmod(0o644)
    completed = _run_make(tools, "prepare-pg-worker")
    assert completed.returncode != 0, f"a {worker_kind} sibling worker must fail closed"
    assert not tools.worker_path.exists(), "a rejected setup must not copy a worker"
    assert "pg_worker" in completed.stderr, (
        f"the failure must name the missing worker, got: {completed.stderr}"
    )
    assert "binstall" in tools.cargo_log.read_text(encoding="utf-8"), (
        "the isolated no-op installer must handle the rejected pair"
    )


def test_mismatched_install_triggers_forced_binstall_and_copies_verified_pair(
    tmp_path: Path,
) -> None:
    """A rejected installed pair triggers the fail-closed reinstall."""
    expected = _lockfile_version()
    tools = _stub_tools(tmp_path, setup_version="0.0.0-old")
    _add_installing_cargo(tools.bin_dir, expected)
    _add_sibling_worker(tools.bin_dir)
    completed = _run_make(tools, "prepare-pg-worker")
    assert completed.returncode == 0, completed.stderr
    log = tools.cargo_log.read_text(encoding="utf-8")
    assert "binstall" in log, f"the recipe must invoke cargo binstall, got: {log}"
    assert expected in log, (
        f"the recipe must install the locked version {expected!r}, got: {log}"
    )
    assert "--force" in log, f"the reinstall must force replacement, got: {log}"
    assert EXPECTED_STRATEGY in log, (
        f"the reinstall must forbid source compilation, got: {log}"
    )
    assert tools.worker_path.is_file(), "the verified installed worker must be copied"
    assert os.access(tools.worker_path, os.X_OK), "the copied worker must be executable"


def test_install_without_verified_pair_fails_closed(tmp_path: Path) -> None:
    """An install that leaves no matching pair still fails and copies nothing."""
    expected = _lockfile_version()
    tools = _stub_tools(tmp_path, setup_version="0.0.0-old")
    _write_executable(
        tools.bin_dir / "cargo",
        '#!/bin/sh\nprintf \'%s\\n\' "$*" >> "$CARGO_LOG"\nexit 0\n',
    )
    _write_executable(tools.bin_dir / "cargo-binstall", "#!/bin/sh\nexit 0\n")
    completed = _run_make(tools, "prepare-pg-worker")
    assert completed.returncode != 0, (
        "an install leaving no matching setup/worker pair must fail closed"
    )
    assert not tools.worker_path.exists(), (
        "no worker may be copied after failed verification"
    )
    message = (
        f"the failure must report the expected version {expected!r}, "
        f"got: {completed.stderr}"
    )
    assert expected in completed.stderr, message
