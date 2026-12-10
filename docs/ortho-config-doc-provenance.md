# OrthoConfig documentation provenance

The five guides under `docs/ortho-config/docs/` are imported verbatim from the
OrthoConfig project. Contributors read them beside the consumer code so that
the published configuration contract and the migration notes are available
without a network fetch. Wildside-specific guidance stays in Wildside's own
documents; the imported text is never edited.

The rest of `docs/ortho-config/` consists of redirect stubs, not imported text:
each stub names the pinned upstream document it points at. The guides keep
their upstream names inside the mirror, so the relative links between them
resolve without rewriting their text. Targets that were not imported are mapped
to the pinned commit URL below.

## Source revision

- Upstream repository: <https://github.com/leynos/ortho-config>
- Release tag: `v0.12.0`
- Annotated tag object: `33317381aeab22b4639aa1733658b1c23e2baa2a`
- Peeled commit: `00d273c3bf3fa0b8009195c67be354df907c4a41`
- Imported: 2026-12-07

The release was resolved from the annotated tag rather than from `main`, a
development branch, or a latest-documentation URL.

## Imported files

Each destination was written from the upstream blob and checked with
`sha256sum`; the digest below is both the upstream blob digest and the
destination digest.

| Upstream path                     | Destination                                         | SHA-256                                                            |
| --------------------------------- | --------------------------------------------------- | ------------------------------------------------------------------ |
| `docs/users-guide.md`             | `docs/ortho-config/docs/users-guide.md`             | `cf9bfb6f8d1b51a6153cca43d1c3b11d1ce9078a62e1163e7d889772bd5e7eaf` |
| `docs/v0-9-0-migration-guide.md`  | `docs/ortho-config/docs/v0-9-0-migration-guide.md`  | `c174c424f91c055201d6a8ec644b0a3b2c7aa681ffbd052d9d6152d78eb2f49d` |
| `docs/v0-10-0-migration-guide.md` | `docs/ortho-config/docs/v0-10-0-migration-guide.md` | `b5331aa6cfcc07b3dcd188c620db98d0a1a1f13b0c8ef96d88913d701bca25bf` |
| `docs/v0-11-0-migration-guide.md` | `docs/ortho-config/docs/v0-11-0-migration-guide.md` | `b19d19d05c644829585e5e78f7972d7d68487ff35501695890ea4fddad5f98da` |
| `docs/v0-12-0-migration-guide.md` | `docs/ortho-config/docs/v0-12-0-migration-guide.md` | `1df1d8a62835f0208af65ea88121fb4c6a8a2c174bfe1e8a679077a9d77447e1` |

_Table 1: Imported OrthoConfig documents and their verified digests._

The four migration guides are retained as historical records. The users' guide
is replaced in place when a newer release is imported, because it describes the
current release rather than a past one.

## Relative-link mapping

The imported files keep upstream's relative links so their text stays
byte-identical. The mirror layout makes every referenced target resolvable:
links between the imported guides resolve inside `docs/ortho-config/docs/`, and
links to unimported paths land on redirect stubs under `docs/ortho-config/`.
Table 2 maps each target to its local path.

| Upstream link target                      | Local resolution                                           |
| ----------------------------------------- | ---------------------------------------------------------- |
| `users-guide.md`, `docs/users-guide.md`   | `docs/ortho-config/docs/users-guide.md`                    |
| `v0-9-0-migration-guide.md`               | `docs/ortho-config/docs/v0-9-0-migration-guide.md`         |
| `v0-10-0-migration-guide.md`              | `docs/ortho-config/docs/v0-10-0-migration-guide.md`        |
| `v0-11-0-migration-guide.md`              | `docs/ortho-config/docs/v0-11-0-migration-guide.md`        |
| `v0-12-0-migration-guide.md`              | `docs/ortho-config/docs/v0-12-0-migration-guide.md`        |
| `adrs/*.md`, `cargo-orthohelp-*.md`       | Redirect stubs under `docs/ortho-config/docs/`             |
| `developers-guide.md`, `../CHANGELOG.md`  | Redirect stubs under `docs/ortho-config/`                  |
| `../README.md`, `../ortho_l10n/README.md` | Redirect stubs under `docs/ortho-config/`                  |
| `../examples/hello_world/`                | Redirect stub at `docs/ortho-config/examples/hello_world/` |

_Table 2: Relative-link targets in the imported guides and their local mapping._

A redirect stub points at the pinned upstream copy:

```plaintext
https://github.com/leynos/ortho-config/blob/00d273c3bf3fa0b8009195c67be354df907c4a41/<path>
```

## Verification

Re-import into a temporary directory and compare digests before accepting a
documentation update:

```plaintext
REF=00d273c3bf3fa0b8009195c67be354df907c4a41
gh api "repos/leynos/ortho-config/contents/docs/users-guide.md?ref=${REF}" \
  --jq .content | base64 -d | sha256sum
sha256sum docs/ortho-config/docs/users-guide.md
```

The two digests must match. Repeat for each row in the imported-files table.
