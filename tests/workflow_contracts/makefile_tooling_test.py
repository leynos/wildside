"""Command-level contracts for repository tooling targets."""

from __future__ import annotations

import os
import re
from pathlib import Path

import pytest
from tooling_doubles import (
    build_fake_tool_environment,
    makefile_variable,
    read_invocations,
    run_make,
    tool_arguments,
)


@pytest.fixture
def fake_tool_environment(tmp_path: Path) -> tuple[dict[str, str], Path]:
    """Provide command doubles, an isolated invocation log, and a known TMPDIR."""
    return build_fake_tool_environment(tmp_path)


def _commands(log_path: Path) -> list[tuple[str, str, tuple[str, ...]]]:
    """Return each invocation's command, TMPDIR and arguments."""
    return [
        (command, temporary, arguments)
        for command, temporary, _cache, _tools, arguments in read_invocations(log_path)
    ]


def test_nixie_invokes_the_installed_merman_renderer(
    fake_tool_environment: tuple[dict[str, str], Path],
) -> None:
    """Nixie invokes its installed Merman renderer without setup commands."""
    env, log_path = fake_tool_environment

    completed = run_make("nixie", env)

    assert completed.returncode == 0, completed.stderr
    assert _commands(log_path) == [("nixie", env["TMPDIR"], ("--renderer", "merman"))]


def test_nixie_stops_before_validation_without_merman(
    fake_tool_environment: tuple[dict[str, str], Path],
) -> None:
    """A missing installed renderer prevents Nixie from running."""
    env, log_path = fake_tool_environment
    fake_bin = Path(env["PATH"].split(os.pathsep, maxsplit=1)[0])
    (fake_bin / "merman-cli").unlink()
    env["PATH"] = str(fake_bin)

    completed = run_make("nixie", env)

    assert completed.returncode != 0
    invocations = read_invocations(log_path)
    assert not invocations, f"unexpected tool invocations: {invocations!r}"


def test_lint_asyncapi_uses_pnpm_cli_runner(
    fake_tool_environment: tuple[dict[str, str], Path],
) -> None:
    """The AsyncAPI target selects pnpm and passes the validation contract."""
    env, log_path = fake_tool_environment

    completed = run_make("lint-asyncapi", env)

    assert completed.returncode == 0, completed.stderr
    expected_invocation = (
        "pnpm",
        env["TMPDIR"],
        (
            "dlx",
            "@asyncapi/cli@3.4.2",
            "validate",
            "spec/asyncapi.yaml",
            "--fail-severity=info",
        ),
    )
    assert _commands(log_path) == [expected_invocation]


def test_lint_asyncapi_skips_absent_spec(
    fake_tool_environment: tuple[dict[str, str], Path],
    tmp_path: Path,
) -> None:
    """An absent specification must skip validation without starting pnpm."""
    env, log_path = fake_tool_environment

    completed = run_make("lint-asyncapi", env, cwd=tmp_path)

    assert completed.returncode == 0, completed.stderr
    assert not read_invocations(log_path), "no validator should run without a spec"


# A requirement's leading name, before any `==` pin or `>=` floor.
_REQUIREMENT_NAME = re.compile(r"[A-Za-z0-9._-]+")

TYPECHECK_DEPENDENCIES = frozenset({
    "pytest",
    "pytest-mock",
    "hypothesis",
    "pyyaml",
    "cyclopts",
    "plumbum",
    "cryptography",
    "tomli",
    # `scripts/lint_actions.py` imports cuprum, the process runner the
    # scripting standards name, and its tests import cmd-mox. ty resolves
    # imports against this environment, so an omission here reads as an
    # unresolved-import error rather than a missing dependency.
    "cuprum",
    "cmd-mox",
})


def _requirement_name(requirement: str) -> str:
    """Return the distribution name from a requirement specifier."""
    match = _REQUIREMENT_NAME.match(requirement)
    assert match is not None, f"unparsable requirement: {requirement!r}"
    return match.group()


def _assert_bounded(requirement: str) -> None:
    """Fail unless *requirement* is an exact pin or a bounded range."""
    if "==" in requirement:
        return
    assert ">=" in requirement, (
        f"{requirement!r} must be an exact pin or a bounded range"
    )
    assert "<" in requirement, (
        f"{requirement!r} needs an upper bound: an open-ended floor admits a"
        " future major release without review"
    )


def test_check_fmt_python_verifies_formatting_without_rewriting(
    fake_tool_environment: tuple[dict[str, str], Path],
) -> None:
    """The format gate checks Ruff formatting rather than applying it."""
    env, log_path = fake_tool_environment

    completed = run_make("check-fmt-python", env)

    assert completed.returncode == 0, completed.stderr
    (arguments,) = tool_arguments(log_path, "uv")
    assert arguments[:3] == ("tool", "run", "--from")
    assert arguments[3].startswith("ruff=="), "the format gate must run a pinned Ruff"
    assert arguments[4:] == ("ruff", "format", "--check"), (
        "check-fmt-python must verify formatting without writing files"
    )


def test_lint_python_runs_ruff_interrogate_and_pylint(
    fake_tool_environment: tuple[dict[str, str], Path],
) -> None:
    """The Python lint gate runs all three configured tiers, in order."""
    env, log_path = fake_tool_environment

    completed = run_make("lint-python", env)

    assert completed.returncode == 0, completed.stderr
    ruff, interrogate, pylint = tool_arguments(log_path, "uv")

    assert ruff[:3] == ("tool", "run", "--from")
    assert ruff[3].startswith("ruff==")
    assert ruff[4:] == ("ruff", "check")

    assert interrogate[:3] == ("tool", "run", "--from")
    assert interrogate[3].startswith("interrogate==")
    assert interrogate[4:] == (
        "interrogate",
        "-vv",
        "--fail-under",
        "100",
        "scripts",
        "tests",
    ), "interrogate must demand total docstring coverage of scripts and tests"

    assert pylint[:5] == ("tool", "run", "--managed-python", "--python", "pypy@3.12"), (
        "Pylint must run on managed PyPy pinned to its minor version"
    )
    assert pylint[5] == "--from"
    assert pylint[6].startswith("pylint=="), "Pylint must run a pinned release"
    assert pylint[7:] == ("pylint", "scripts", "tests"), (
        "Pylint must cover both configured target trees"
    )


# The root pyproject.toml carries tooling configuration only, so every uv
# invocation opts out of project discovery to keep its resolution isolated.


def test_lint_frontend_runs_biome_before_the_package_linter(
    fake_tool_environment: tuple[dict[str, str], Path],
) -> None:
    """The front-end lint target runs the pinned Biome check, then Oxlint."""
    env, log_path = fake_tool_environment

    completed = run_make("lint-frontend", env)

    assert completed.returncode == 0, completed.stderr
    assert [invocation[0] for invocation in read_invocations(log_path)] == [
        "biome",
        "pnpm",
    ], "lint-frontend must run Biome first and the package linter second"
    (biome,) = tool_arguments(log_path, "biome")
    assert biome == (
        "ci",
        "--formatter-enabled=true",
        "--reporter=github",
        "frontend-pwa",
        "packages",
    ), "the formatter gate must run the pinned Biome check over both workspaces"
    (oxlint,) = tool_arguments(log_path, "pnpm")
    assert oxlint == ("--filter", "frontend-pwa", "lint"), (
        "the pinned Oxlint profiles must run through the workspace script"
    )


def test_lint_frontend_uses_the_pin_when_the_path_biome_differs(
    fake_tool_environment: tuple[dict[str, str], Path],
) -> None:
    """A PATH Biome at another version is replaced by the pinned release.

    Biome's formatter output is not stable across releases, so a developer
    machine with a different Biome must not decide whether the gate passes.
    """
    env, log_path = fake_tool_environment
    env["FAKE_BIOME_VERSION"] = "0.0.0-not-the-pin"

    completed = run_make("lint-frontend", env)

    assert completed.returncode == 0, completed.stderr
    assert [invocation[0] for invocation in read_invocations(log_path)] == [
        "bun",
        "pnpm",
    ], "a mismatched PATH Biome must be replaced by the pinned release"
    (bun,) = tool_arguments(log_path, "bun")
    assert bun == (
        "x",
        f"--package=@biomejs/biome@{makefile_variable('BIOME_VERSION')}",
        "biome",
        "ci",
        "--formatter-enabled=true",
        "--reporter=github",
        "frontend-pwa",
        "packages",
    ), "the fallback must run the pinned Biome check over both workspaces"


def test_lint_frontend_rejects_a_path_biome_sharing_the_pin_prefix(
    fake_tool_environment: tuple[dict[str, str], Path],
) -> None:
    """A PATH Biome whose version merely starts with the pin is replaced.

    ``grep -F`` would accept ``Version: 2.3.10`` when the pin is ``2.3.1``,
    because the pin is a substring of the longer version. The whole-line match
    must reject it and fall back to the pinned release.
    """
    env, log_path = fake_tool_environment
    pin = makefile_variable("BIOME_VERSION")
    env["FAKE_BIOME_VERSION"] = f"{pin}0"

    completed = run_make("lint-frontend", env)

    assert completed.returncode == 0, completed.stderr
    assert [invocation[0] for invocation in read_invocations(log_path)] == [
        "bun",
        "pnpm",
    ], "a PATH Biome sharing the pin's prefix must be replaced by the pin"
    (bun,) = tool_arguments(log_path, "bun")
    assert bun[:2] == ("x", f"--package=@biomejs/biome@{pin}")
