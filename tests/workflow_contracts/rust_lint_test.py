"""Exercise the workspace lint contract through Make and the CI entry point."""

import os
import re
import tomllib
from pathlib import Path

import pytest
import workflow_inventory as inv
from tooling_doubles import (
    REPOSITORY_ROOT,
    build_fake_tool_environment,
    read_invocations,
    run_make,
)


def test_every_member_inherits_lints() -> None:
    """A local lint table must not disconnect a member from shared policy."""
    root = tomllib.loads((REPOSITORY_ROOT / "Cargo.toml").read_text("utf8"))
    for member in root["workspace"]["members"]:
        manifest = REPOSITORY_ROOT / member / "Cargo.toml"
        assert tomllib.loads(manifest.read_text("utf8")).get("lints") == {
            "workspace": True
        }, member


def test_ci_lints_once_after_installation() -> None:
    """The build installs the pinned tool before running the aggregate."""
    workflow = inv.load_workflow("ci.yml")
    steps = workflow["jobs"]["build"]["steps"]
    (installer,) = [
        step for step in steps if "/install-whitaker@" in step.get("uses", "")
    ]
    assert re.search(r"@[a-f0-9]{40}$", installer["uses"])
    assert re.fullmatch(r"\d+\.\d+\.\d+", workflow["env"]["WHITAKER_INSTALLER_VERSION"])
    assert (
        installer["with"]["installer-version"]
        == "${{ env.WHITAKER_INSTALLER_VERSION }}"
    )
    lint = re.compile(
        r"\b(?:lint-(?:rust|rustdoc|clippy|whitaker)|cargo +(?:doc|clippy)|whitaker)\b"
    )
    (gate,) = [step for step in steps if lint.search(step.get("run", ""))]
    assert gate["run"].strip() == "make lint-rust"
    assert steps.index(installer) < steps.index(gate)


@pytest.mark.parametrize("failure", ["", "doc", "clippy", "whitaker"])
def test_rust_lint_commands(tmp_path: Path, failure: str) -> None:
    """Run each tool once, stopping on any warning or tool failure."""
    env, log = build_fake_tool_environment(tmp_path)
    bin_dir = Path(env["PATH"].split(os.pathsep)[0])
    for name in ("cargo", "whitaker"):
        (bin_dir / name).symlink_to(bin_dir / "tool")
    env["FAIL_STAGE"] = failure
    env["WHITAKER"] = "whitaker"
    with (bin_dir / "tool").open("a", encoding="utf8") as script:
        script.write("""
case "$(basename "$0"):$1" in
    cargo:doc) test "$RUSTDOCFLAGS" = "--cfg docsrs -D warnings" || exit 2
               stage=doc ;;
    cargo:clippy) stage=clippy ;;
    whitaker:*) test "$RUSTFLAGS" = "-D warnings" || exit 2
                stage=whitaker ;;
    *) exit 3 ;;
esac
test "$stage" != "$FAIL_STAGE"
""")
    result = run_make("lint-rust", env)
    assert (result.returncode != 0) == bool(failure), result.stderr
    expected = [
        ("cargo", "doc --workspace --all-features --no-deps"),
        (
            "cargo",
            "clippy --locked --workspace --all-targets --all-features -- -D warnings",
        ),
        (
            "whitaker",
            (
                "--lib whitaker_suite --fail-on-no-libraries "
                "-- --manifest-path Cargo.toml --workspace --all-targets --all-features"
            ),
        ),
    ]
    end = {"doc": 1, "clippy": 2}.get(failure, 3)
    assert [(row[0], " ".join(row[-1])) for row in read_invocations(log)] == expected[
        :end
    ]
