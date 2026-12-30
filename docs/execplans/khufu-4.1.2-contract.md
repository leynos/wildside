# Declare Wildside's minimum preview for Khufu (4.1.2)

Status: Approved for draft implementation. Live acceptance pending.

## Purpose and conformance basis

Discover Wildside and reject an incompatible node before deployment. Follow
Khufu at `bf4d5c3`, roadmap 4.1.2 and 4.1.3, design sections 3.2, 6.2 and 12.2,
terms of reference and accepted decisions 0001 to 0004. Use discovery from
Khufu #94 at `b4c5f4a` and distinguish validation in #84 at `73991ed` from a
published platform lock.

## Context and orientation

At Wildside `7365676`, read `docs/local-k8s-preview-design.md`, the chart in
`deploy/charts/wildside`, its local values and the users list example in
`docs/users-guide.md`. The Makefile uses Kubernetes 1.31.0 for chart checks.
The chart accepts versions from 1.26 up to but excluding 1.32. The Khufu
creation experiment observed 1.36.1. No previous contract exists here.

## Constraints

Keep rootless kind, the chart range, the file-mounted session key and the
existing preview helper unchanged. Never add a database or cache. Tasks 4.1.1
and 3.1.1 remain prerequisites for acceptance.

## Tolerances (exception triggers)

Use `git diff --numstat 7365676` after staging. Count additions minus deletions
by purpose, excluding this plan. Allow 60 configuration lines for the schema
and bindings, 90 documentation lines for runnable acceptance checks and zero
production or test code lines. These bounds cover the illustrated v1 contract
and two render cases. No prior budget revision for this contract is known. Stop
for a schema extension, chart widening or a breached limit.

## Risks

A render can hide a wrong Secret path behind the chart default. Override the
name with a distinct marker and verify the resulting volume, key, read-only
mount and configured file together. A named check cannot establish a working
job runner.

## Milestones and verification plan

M1 covers discovery and compatibility. Before adding the contract run the Khufu
users' guide discovery example against this checkout with an isolated
installation of #94. Expect missing input. Add `.khufu.toml`, then repeat to
observe application `wildside`. Given local values and Kubernetes 1.31.0, when
running the following command, then inspect both probes, the image, the Secret
projection and disabled ingress. Repeat with 1.36.1 and require explicit
refusal. Change only the binding path and require the marker check to fail.

```sh
helm template wildside deploy/charts/wildside --kube-version 1.31.0 \
  -f deploy/charts/wildside/values.local.yaml -f deploy/charts/wildside/values.khufu.yaml \
  --set sessionSecret.name=marker
```

Assume Helm honours chart metadata and Khufu validates checkout-relative paths.
Neither verifies a running Pod. These are finite integration examples with no
separate mathematical lemma. Run `make check-fmt-markdown`, `make markdownlint`
and `make nixie` for the plan and guide. Check `git diff --cached --check`.
Revert the contract, overlay and guide together. Rendering and discovery create
no cluster state.

M2 requires a qualified lock and generated key support. Exercise live probes,
mounted key reuse and the declared users operation through the shared worker.
Authenticate with a disposable session and require a paginated envelope with a
data array and self link. Treat absent execution as blocked. Only if the actual
lock conflicts, evaluate 4.1.3 separately with real node tests.

## Progress

- [x] 2026-12-30 12:15 UTC. Reconcile chart and observed node.
- [x] 2026-12-30 12:19 UTC. M1. Discover the contract and verify both render
      outcomes.
- [ ] M2. Qualify against the approved platform.

## Surprises and discoveries

Helm refused 1.36.1 using the existing chart metadata.

## Decision log

Review identified default ingress and pull policy mismatches. Override both
only in the Khufu overlay. Retain the chart range until qualification.

## Outcomes and retrospective

The range mismatch is reproducible. Live acceptance remains outstanding.

### Revision after M1

Before the contract, discovery raised `ContractError`. After adding it the
isolated CPython 3.14 installation returned `wildside`. Khufu #94 at
`b4c5f4a362432c412d511a04492a9ff02e419c3c` produced wheel SHA-256
`becd10512f8444779bcb6edbcb36f734cc32ed24c650e67da594e3736c4e5d5c`. Helm 4.1.1
rendered the marker at 1.31.0. The wrong path retained the default name and
1.36.1 failed the version check. M2 still requires real execution.
