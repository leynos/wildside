"""Keep the typedoc `minimatch` audit exceptions honest.

typedoc 0.28.20, the latest release, calls `minimatch.matchOne`, which
`minimatch` 11 removed, so `pnpm.overrides` pins `typedoc>minimatch` to 10.2.5
while everything else (glob 14, markdownlint-cli) resolves 11. That 10.x copy
carries GHSA-g3hv-75wg-m249 (fixed in 11.0.1) and GHSA-c859-jr93-m5j4 (fixed in
11.0.8). The entries argue that no fixed typedoc exists, so these tests fail
once `pnpm-lock.yaml` no longer resolves a vulnerable `minimatch`. The shared
checks over the whole ledger stay in `audit_exception_test.py`.
"""

from __future__ import annotations

import json
import typing as typ
from pathlib import Path

import bun_lockfile as lock
import pytest
import yaml

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
LEDGER_PATH = REPOSITORY_ROOT / "security" / "audit-exceptions.json"
PNPM_LOCK_PATH = REPOSITORY_ROOT / "pnpm-lock.yaml"

#: Each exception's first fixed `minimatch` release, from its own advisory.
FIRST_PATCHED_MINIMATCH = {
    "TYPEDOC_MINIMATCH_GLOBPARTS_2026_12": (11, 0, 1),
    "TYPEDOC_MINIMATCH_ESCAPE_2026_12": (11, 0, 8),
}
MINIMATCH_TRACKING_ISSUE = "https://github.com/leynos/wildside/issues/576"


@pytest.fixture(scope="module")
def ledger_ids() -> frozenset[str]:
    """Return the identifiers of every entry in the audit exception ledger."""
    ledger: list[dict[str, typ.Any]] = json.loads(
        LEDGER_PATH.read_text(encoding="utf-8")
    )
    return frozenset(entry["id"] for entry in ledger)


def _pnpm_resolved_versions(package: str) -> list[lock.Version]:
    """Return the versions of `package` resolved by the pnpm lockfile.

    The audit gate checks both lockfiles, so an exception that is void for one
    is not necessarily void for the other. pnpm records resolutions as
    `<name>@<version>` keys in `snapshots`, which is enough to answer "is it
    still here, and at what version" without a full graph.
    """
    snapshots: dict[str, typ.Any] = yaml.safe_load(
        PNPM_LOCK_PATH.read_text(encoding="utf-8")
    )["snapshots"]
    versions: list[lock.Version] = []
    for key in snapshots:
        name, _, version = key.rpartition("@")
        if name != package:
            continue
        parsed = lock.parse_specifier(f"{name}@{version}")
        if parsed[1] is not None:
            versions.append(parsed[1])
    return sorted(versions)


@pytest.mark.parametrize("exception_id", sorted(FIRST_PATCHED_MINIMATCH))
def test_the_minimatch_exceptions_are_void_once_no_vulnerable_release_resolves(
    exception_id: str, ledger_ids: frozenset[str]
) -> None:
    """Each entry rests on typedoc holding `minimatch` below its own fix.

    bun.lock resolves only 11.x because Bun cannot scope the override, so
    pnpm-lock.yaml is the lockfile that shows the exposure. The day it
    resolves nothing below the entry's fix release, typedoc has caught up and
    the entry is unnecessary.
    """
    if exception_id not in ledger_ids:
        pytest.skip(f"{exception_id} is no longer excepted")

    resolved = _pnpm_resolved_versions("minimatch")
    first_patched = FIRST_PATCHED_MINIMATCH[exception_id]
    assert any(version < first_patched for version in resolved), (
        f"{exception_id} excepts a minimatch advisory, but pnpm-lock.yaml now "
        f"resolves only {resolved}, all of which carry the fix "
        f"({first_patched}). Remove the entry and close "
        f"{MINIMATCH_TRACKING_ISSUE}."
    )
