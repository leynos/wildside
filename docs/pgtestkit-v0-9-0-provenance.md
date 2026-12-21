# pgtestkit v0.9.0 documentation provenance

The two guides below are imported from the `pg-embed-setup-unpriv` repository
at release `v0.9.0` with the documentation-vendoring tool. Contributors read
them beside the consumer code so that the published API contract and migration
notes are available without a network fetch. Wildside-specific guidance stays
in Wildside's own documents; the imported text is never edited by hand.

The generated import notice at the top of each file names the upstream
repository and tag. This record adds the resolved commit, tool revision,
invocation and verified digests required for reproducibility, and records
Wildside errata for known defects in the immutable upstream text.

## Source revision

- Upstream repository: <https://github.com/leynos/pg-embed-setup-unpriv>
- Release tag: `v0.9.0`
- Annotated tag object: `4092e89d3529cdf75c8140f19a6d421fbd01eab0`
- Peeled commit: `30f421f5ffa9647fd730bff33cf708223d4b7815`
- Imported: 2026-12-17
- Published crate: `pgtestkit` 0.9.0 from crates.io, checksum
  `be1bf85a822b7a7798c052977ab1936f4a7c945784401cb2a168e02ef46bd5b0`. The
  published crate's `src/` is byte-identical to the tagged checkout.

The release was resolved from the annotated tag rather than from `main` or a
latest-documentation URL.

## Vendoring tool

- Tool repository: <https://github.com/leynos/agent-helper-scripts>
- Tool revision: `170c087825e98aae753c671ecee79a262264aa64` (2026-12-16), on
  the repository's `origin/main` at the time of import.
- Script: `scripts/vendor_tagged_guides_cli.py` (reported application version
  `0.0.0`)
- Original verification used clean local checkouts of both repositories at the
  recorded revisions; any checkouts at those commits are equivalent. The
  commands below read their locations from `PGTESTKIT_UPSTREAM_SRC` and
  `AGENT_HELPER_SCRIPTS`.

Obtain the recorded revisions, or point the environment variables at existing
checkouts at those commits:

```shell
scratch="$(mktemp -d)"
git clone https://github.com/leynos/pg-embed-setup-unpriv.git \
    "$scratch/pg-embed-setup-unpriv"
git -C "$scratch/pg-embed-setup-unpriv" fetch --tags origin
git -C "$scratch/pg-embed-setup-unpriv" checkout \
    30f421f5ffa9647fd730bff33cf708223d4b7815
git clone https://github.com/leynos/agent-helper-scripts.git \
    "$scratch/agent-helper-scripts"
git -C "$scratch/agent-helper-scripts" checkout \
    170c087825e98aae753c671ecee79a262264aa64

export PGTESTKIT_UPSTREAM_SRC="${PGTESTKIT_UPSTREAM_SRC:-$scratch/pg-embed-setup-unpriv}"
export AGENT_HELPER_SCRIPTS="${AGENT_HELPER_SCRIPTS:-$scratch/agent-helper-scripts}"
```

Invocation, run from the Wildside repository root:

```shell
uv run --script \
    "$AGENT_HELPER_SCRIPTS/scripts/vendor_tagged_guides_cli.py" \
    --tag v0.9.0 \
    --repository leynos/pg-embed-setup-unpriv \
    --source "$PGTESTKIT_UPSTREAM_SRC/docs" \
    --output docs \
    --map users-guide.md=pgtestkit-users-guide.md \
    --map v0-9-0-migration-guide.md=pgtestkit-v0-9-0-migration-guide.md
```

The annotated tag object, peeled commit and tool revision are checked directly
from those checkouts:

```shell
git -C "$PGTESTKIT_UPSTREAM_SRC" cat-file -t v0.9.0
# tag
git -C "$PGTESTKIT_UPSTREAM_SRC" rev-parse v0.9.0
# 4092e89d3529cdf75c8140f19a6d421fbd01eab0
git -C "$PGTESTKIT_UPSTREAM_SRC" rev-parse 'v0.9.0^{commit}'
# 30f421f5ffa9647fd730bff33cf708223d4b7815
git -C "$AGENT_HELPER_SCRIPTS" rev-parse HEAD
# 170c087825e98aae753c671ecee79a262264aa64
```

The published crate source was also compared with the tagged checkout
independently of the vendoring tool.

## Imported files

| Upstream path                    | Destination                                | Upstream SHA-256                                                   | Imported SHA-256                                                   |
| -------------------------------- | ------------------------------------------ | ------------------------------------------------------------------ | ------------------------------------------------------------------ |
| `docs/users-guide.md`            | `docs/pgtestkit-users-guide.md`            | `a5543f8b025f232db9b6697a385e7d92483878784feca23d8bc06b0b195fc997` | `57580a5475a6c61dac4a912dfbbb4591cf788e4e6576eed87861be794aac213b` |
| `docs/v0-9-0-migration-guide.md` | `docs/pgtestkit-v0-9-0-migration-guide.md` | `67f51f03ce150ef3b22db82ea00823b227e023b56bc51baf3c51a6c777764398` | `081f2226e979b9f6de50b7b8630687bba237b9da8291a4edaadeab66a1986384` |

_Table 1: Imported pgtestkit documents and their verified digests._

The imported digests differ from the upstream source digests because the tool
adds the canonical provenance notice and rewrites cross-document links using
its standard conventions. Code examples, link fragments, protected Markdown
regions, attribution and substantive upstream content are preserved. Links
between the two vendored guides resolve locally; other references point at
revision-pinned upstream URLs for tag `v0.9.0`.

The two superseded `pg-embed-setup-unpriv` guides were retired from `docs/` by
the adoption change. Historical ExecPlans that linked to them remain records of
the state at the time they were written.

## Errata for upstream documentation

The imported files are immutable copies of tag `v0.9.0`, and the digests above
record that content. Known defects in the upstream text are recorded here
rather than edited in place; a future upstream tag can correct them and be
re-imported with the same tool.

- **Nextest failure scope.** The "Transient bootstrap failures in CI" section
  of `docs/pgtestkit-users-guide.md` says a shared cluster remembers a failed
  bootstrap for the rest of the test process, so every later test in that
  binary reports the same failure, and that under `cargo nextest` each test
  binary runs in its own process. In fact nextest runs each test in its own
  process, not each test binary, so a cached bootstrap failure affects only the
  test process that observed it and does not poison later tests from the same
  binary. The warning applies to shared-process runners such as `libtest`.
- **Second-person wording.** The migration checklist in
  `docs/pgtestkit-v0-9-0-migration-guide.md` says "Review whether your recorder
  maps the five new extension metrics by name". Wildside's documentation style
  avoids second-person pronouns; read this as "Review whether the project's
  recorder maps the five new extension metrics by name". The upstream wording
  is preserved to keep the import verbatim.

## Verification

Set `PGTESTKIT_UPSTREAM_SRC` and `AGENT_HELPER_SCRIPTS` to checkouts at the
recorded revisions, as described under [Vendoring tool](#vendoring-tool), then
re-import into a temporary directory and compare the imported digests:

```shell
git -C "$PGTESTKIT_UPSTREAM_SRC" rev-parse HEAD
# 30f421f5ffa9647fd730bff33cf708223d4b7815
git -C "$AGENT_HELPER_SCRIPTS" rev-parse HEAD
# 170c087825e98aae753c671ecee79a262264aa64

(
  set -euo pipefail
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  uv run --script \
      "$AGENT_HELPER_SCRIPTS/scripts/vendor_tagged_guides_cli.py" \
      --tag v0.9.0 \
      --repository leynos/pg-embed-setup-unpriv \
      --source "$PGTESTKIT_UPSTREAM_SRC/docs" \
      --output "$tmp" \
      --map users-guide.md=pgtestkit-users-guide.md \
      --map v0-9-0-migration-guide.md=pgtestkit-v0-9-0-migration-guide.md
  sha256sum "$tmp"/*.md
  diff -q docs/pgtestkit-users-guide.md "$tmp/pgtestkit-users-guide.md"
  diff -q docs/pgtestkit-v0-9-0-migration-guide.md \
      "$tmp/pgtestkit-v0-9-0-migration-guide.md"
)
```

The committed files reproduced byte-for-byte on 2026-12-17.
