"""Guard against a regression to the unpatched Zod array validator."""

from pathlib import Path

import bun_lockfile as lock
from repository_reading import read_text


def test_all_resolved_zod_versions_include_the_array_fix() -> None:
    """Check every installation, including nested copies, for GHSA-mrhx-c7xc-m3w5."""
    lockfile = Path(__file__).resolve().parents[2] / "bun.lock"
    packages = lock.parse_packages(read_text(lockfile))
    versions = lock.resolved_versions(packages, "zod")
    assert versions, "expected the workspace's Zod dependency in bun.lock"
    assert all(version >= (4, 6, 6) for version in versions), (
        f"expected only patched Zod versions, found {versions}"
    )
