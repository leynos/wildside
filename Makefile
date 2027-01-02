SHELL := bash
# `.ONESHELL` (declared further down) is global, not target-scoped, so every
# multi-line recipe reaches the shell as one script. Under make's default
# `.SHELLFLAGS` of `-c` that script's status is its LAST command's status and
# every earlier failure is discarded, so `make lint-python` printed its Ruff
# findings and still exited zero.
#
# Both options earn their place, and neither covers the other:
#
#   * `-e` aborts at the first failing command, which catches a tool that is
#     not the recipe's last line.
#   * `-o pipefail` gives a pipeline its first failing stage's status. Without
#     it a failure at a pipeline's HEAD is still discarded, and this Makefile
#     pipes into the tool that does the checking: `lint-actions` feeds
#     `find` into yamllint and actionlint. A head that dies produces an empty
#     list and the gate passes having examined nothing.
#
# `-c` stays last: make appends the recipe as the shell's command string.
#
# A recipe that needs a command to be allowed to fail must say so itself, with
# `|| true`, an `if`, or a captured status. Make's `-` line prefix is not an
# option here: under `.ONESHELL` it applies to the first recipe line only. Do
# not weaken this flag to accommodate one recipe.
.SHELLFLAGS := -eo pipefail -c
BUN_PATH := $(HOME)/.bun/bin:$(PATH)
CARGO ?= cargo
WHITAKER ?= whitaker
KUBE_VERSION ?= 1.31.0
export PATH := $(HOME)/.cargo/bin:$(HOME)/.bun/bin:$(HOME)/.local/bin:$(HOME)/go/bin:$(CURDIR)/node_modules/.bin:$(PATH)
# RUSTSEC-2023-0071 is in SQLx's optional MySQL support; this workspace only
# enables PostgreSQL.
# RUSTSEC-2026-0258 (h2 unbounded empty DATA frames) is fixed for the hyper
# path, which Cargo.lock pins at 0.4.16. The remaining instance is
# actix-http 3.x's h2 ^0.3, which has no patched release. The server binds
# plaintext with no TLS listener and no bind_auto_h2c, so actix's HTTP/2
# path is unreachable in the deployed configuration. Review by 2026-10-03,
# and remove this ignore rather than renew it if the server ever terminates
# TLS or enables h2c: https://github.com/leynos/wildside/issues/472
# RUSTSEC-2026-0459 (C SQLite CVE-2026-119375) is fixed in libsqlite3-sys
# 0.39. Cargo.lock holds 0.30.1 through rusqlite 0.32 in wildside-core and
# wildside-data (the wildside-engine git dependency pinned in
# backend/Cargo.toml), so the fix needs an engine release on a newer rusqlite;
# that is not available to this repository yet. The backend links the library
# through wildside-data but never calls persist_pois_to_sqlite or opens a
# SQLite database itself; it uses only ingest_osm_pbf_report. Review by
# 2026-12-10, and end this ignore when wildside-engine moves to rusqlite with
# libsqlite3-sys 0.39 or later (diesel is not in this path: its libsqlite3-sys
# cap, which blocked mxd, does not apply because wildside uses diesel with
# PostgreSQL only): https://github.com/leynos/wildside/issues/600
# RUSTSEC-2026-0594 (cookie private-jar nonces can repeat in processes that
# fork) is fixed in cookie 0.18.3, but actix-web 4.20.0 and awc 3.11.0, the
# latest releases, still depend on cookie ^0.16, so no patched version is
# reachable. The session cookie is a private (AES-256-GCM) cookie under the
# configured session key, so its integrity depends on nonce uniqueness: a
# nonce repeated under the same key would let an attacker forge cookies. The
# advisory needs a forked child to inherit the nonce generator. The server runs
# one process with worker threads and never forks after startup, so that
# condition does not hold here; review this exception if the process ever forks
# after the generator is seeded. Review by 2026-12-23, and end this ignore when
# actix-web moves to cookie 0.18.3 or later.
CARGO_AUDIT_IGNORES := --ignore RUSTSEC-2023-0071 --ignore RUSTSEC-2026-0258 --ignore RUSTSEC-2026-0459 --ignore RUSTSEC-2026-0594

define ensure_tool
	@command -v $(1) >/dev/null 2>&1 || { \
	  printf "Error: '%s' is required, but not installed\n" "$(1)" >&2; \
	  exit 1; \
	}
endef

# Prefer PATH-installed tools but fall back to `bun x` for ephemeral runs.
#
# Parameters:
#   $(1) - command name to execute (e.g. `biome`)
#   $(2) - arguments passed to the command
#   $(3) - optional npm package spec for the Bun fallback
define exec_or_bunx
	if command -v $(1) >/dev/null 2>&1; then \
	  $(1) $(2); \
	else \
	  bun x $(if $(3),--package=$(3) ,)$(1) $(2); \
	fi
endef

# Run Biome through $(BIOME_VERSION), whatever the PATH happens to hold.
#
# Formatter output differs between Biome releases, and the differences are
# not upward-compatible: code shaped by 2.5.1 is reported as unformatted by
# 2.4.13 and vice versa. Preferring a PATH binary therefore makes `check-fmt`
# fail on files that CI, which resolves the pin through `bun x`, accepts.
#
# Parameters:
#   $(1) - arguments passed to Biome
define biome_cmd
	if biome --version 2>/dev/null | grep -qxF 'Version: $(BIOME_VERSION)'; then \
	  biome $(1); \
	else \
	  bun x --package=@biomejs/biome@$(BIOME_VERSION) biome $(1); \
	fi
endef

RUSTFLAGS_STRICT := -D warnings
RUST_FLAGS ?= $(RUSTFLAGS_STRICT)
# The build standard (Concordat `rust-build-defaults`): the parallel `rustc`
# frontend and, on Linux, the `mold` linker. An assigned `RUSTFLAGS` replaces
# every `rustflags` source in `.cargo/config.toml`, so each gate recipe that
# assigns it restates both through `GATE_RUST_FLAGS_ENV`, keeping any inherited
# value (CI's setup-rust exports one). `RUST_FLAGS_ENV` stays free of them for
# Whitaker, which builds its lint driver on a different toolchain that must not
# inherit development flags.
BUILD_HOST_OS := $(shell uname -s)
STANDARD_RUSTFLAGS := -Zthreads=8$(if $(filter Linux,$(BUILD_HOST_OS)), -Clink-arg=-fuse-ld=mold)
# The linker flag is chosen from the host, so a gate that compiles for another
# target would get the wrong one. Refuse that rather than guess; run a
# cross-compiling build with `cargo` directly.
STANDARD_TARGET_GUARD = $(if $(strip $(CARGO_BUILD_TARGET)),$(error the build standard picks `mold` from the host; unset CARGO_BUILD_TARGET, or run cargo directly))
RUST_FLAGS_ENV := RUSTFLAGS="$(RUST_FLAGS)"
GATE_RUST_FLAGS_ENV = $(STANDARD_TARGET_GUARD)RUSTFLAGS="$${RUSTFLAGS:+$$RUSTFLAGS }$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)"
RUSTDOC_FLAGS ?= --cfg docsrs -D warnings

ASYNCAPI_CLI_VERSION ?= 3.4.2
REDOCLY_CLI_VERSION ?= 2.19.0
# Keep in step with frontend-pwa's orval devDependency: this is the version
# the ephemeral `bun x` fallback runs when orval is not on PATH, and 8.22.0
# is the first release clearing the September 2026 advisory cluster.
ORVAL_VERSION ?= 8.27.0
BIOME_VERSION ?= 2.5.1
TSC_VERSION ?= 5.9.2
MARKDOWNLINT_CLI2_VERSION ?= 0.14.0
YAMLLINT_VERSION ?= 1.38.0
RUFF_VERSION ?= 0.16.8
# Every uv call goes through the vendored helper, which cleans the environment,
# uses the global uv cache, runs offline first and goes online at most once. See
# https://github.com/leynos/shared-actions/tree/main/uv_gate for the contract.
# Called directly: typos-config-builder at a release tag, which the spelling
# baseline requires.
UV_GATE ?= python3 scripts/uv_gate.py
UV ?= uv
# The helper finds uv on PATH, so a caller's UV=/path/to/uv is honoured by putting
# that uv's directory first on PATH for every recipe.
export PATH := $(if $(findstring /,$(UV)),$(patsubst %/,%,$(dir $(UV))):)$(PATH)
TYPOS_CONFIG_BUILDER_VERSION ?= v0.1.3
TYPOS_CONFIG_BUILDER = $(UV) tool run --python 3.14 --from \
	"git+https://github.com/leynos/typos-config-builder.git@$(TYPOS_CONFIG_BUILDER_VERSION)" \
	typos-config-builder
PYTHON_NO_BYTECODE_ENV := PYTHONDONTWRITEBYTECODE=1
OPENAPI_SPEC ?= spec/openapi.json

# Python quality tooling (rule sets live in pyproject.toml; ported from
# leynos/lading and leynos/prosidy-darn so Python is held to the same
# standard). RUFF_VERSION is pinned above so `make` invokes the same Ruff as
# CI; bump every site together — a version mismatch causes version-skew lint
# failures because rule sets differ between Ruff releases.
RUFF ?= $(UV_GATE) tool --from ruff==$(RUFF_VERSION) -- ruff
TY_VERSION ?= 0.0.59
# Drives both the .venv interpreter and ty's analysis target so the resolved
# standard library always matches the version the sources are checked against.
# Keep in step with requires-python, ruff's target-version, and
# [tool.ty.environment] python-version in pyproject.toml.
PY_TYPECHECK_VERSION ?= 3.13
INTERROGATE_VERSION ?= 1.7.0
# Interrogate scans these targets recursively, subject to its default exclusions.
INTERROGATE_TARGETS ?= scripts tests
INTERROGATE_FLAGS ?= -vv --fail-under 100
# Pylint runs on PyPy for speed; uv downloads the managed PyPy 3.12 when none
# is installed. The minor version is pinned so a new PyPy release cannot change
# the parsed grammar without a commit here.
PYLINT_PYTHON ?= pypy@3.12
PYLINT_VERSION ?= 4.0.9
PYLINT_TARGETS ?= scripts tests
PYLINT = $(UV_GATE) tool --managed-python --python $(PYLINT_PYTHON) --from 'pylint==$(PYLINT_VERSION)' -- pylint
PY_SOURCES := $(sort $(shell find scripts tests -type f -name '*.py' -print))
# Test-dependency pins shared by typecheck-python and test-scripts so both
# resolve the same interpreter-visible packages; bump them together. PyYAML
# stays a range because nothing here needs a particular 6.x, but the upper
# bound keeps a 7.0 release from arriving without review.
PYTEST_VERSION ?= 9.1.1
PYTEST_MOCK_VERSION ?= 3.15.1
HYPOTHESIS_VERSION ?= 6.157.2
CRYPTOGRAPHY_VERSION ?= 49.0.0
TOMLI_VERSION ?= 2.4.1
CYCLOPTS_VERSION ?= 4.10.1
PLUMBUM_VERSION ?= 1.9.0
# The scripting standards name cuprum as the process runner; cmd-mox supplies
# the external executables its tests mock. Both are new to this repository.
CUPRUM_VERSION ?= 0.1.0
CMD_MOX_VERSION ?= 0.2.0
# What `test-scripts` collects: the local_k8s package, whose unit tests and
# doctests both live under it, and each helper script beside it that carries
# examples, plus the session rotation tests. Kept as one variable so the contract in
# tests/workflow_contracts/doctest_collection_test.py can read the list rather
# than restate it.
PY_DOCTEST_PATHS = scripts/local_k8s scripts/check_redoc_ignore.py \
	scripts/lint_actions.py scripts/sync_workspace_members.py \
	scripts/tests/test_rotate_session_key.py
PY_TEST_DEPS = pytest==$(PYTEST_VERSION) pytest-mock==$(PYTEST_MOCK_VERSION) \
	hypothesis==$(HYPOTHESIS_VERSION) 'pyyaml>=6,<7' \
	cyclopts==$(CYCLOPTS_VERSION) plumbum==$(PLUMBUM_VERSION) \
	cryptography==$(CRYPTOGRAPHY_VERSION) cuprum==$(CUPRUM_VERSION)
# Runtime and test dependencies the helper scripts import. ty resolves
# imports from a materialized virtual environment (`uv run --with` builds a
# layered environment ty cannot discover), so typecheck-python installs these
# into .venv and points ty at it. Versions mirror the test-scripts target and
# the inline metadata in scripts/local_k8s.py; tomli and cryptography cover
# imports in sync_workspace_members.py and rotate_session_key.py.
PY_TYPECHECK_DEPS = $(PY_TEST_DEPS) tomli==$(TOMLI_VERSION) cmd-mox==$(CMD_MOX_VERSION)

# Place one consolidated PHONY declaration near the top of the file
.PHONY: check-fmt-markdown all clean be fe fe-build openapi gen docker-up docker-down
.PHONY: local-k8s-up local-k8s-down local-k8s-status local-k8s-logs
.PHONY: fmt lint docs-check test test-rust test-frontend test-workflow-contracts test-scripts test-lint-actions typecheck deps lockfile
.PHONY: lint-specs audit audit-node rust-audit
.PHONY: check-fmt markdownlint markdownlint-docs mermaid-lint nixie yamllint
.PHONY: spelling
.PHONY: lint-rust lint-clippy lint-whitaker lint-frontend lint-asyncapi lint-openapi lint-makefile
.PHONY: lint-actions lint-architecture workspace-sync prepare-pg-worker print-pgtestkit-version
.PHONY: lint-python interrogate typecheck-python check-fmt-python fmt-python

# `make fmt` and `make check-fmt` call mdtablefix directly. `--git` selects the
# Markdown files Git tracks and `--include-untracked` adds the untracked files
# Git does not ignore, so a new document is formatted before it is staged.
# Both modes need mdtablefix 0.6.0 or later; CI pins the version at the
# install-mdtablefix step.
# markdownlint-cli2 on PATH, else the bun global install that the estate uses.
MDLINT ?= $(shell command -v markdownlint-cli2 2>/dev/null || printf '%s' "$$HOME/.bun/bin/markdownlint-cli2")
MDTABLEFIX ?= mdtablefix
MDTABLEFIX_SELECT = --git --include-untracked
MDTABLEFIX_RULES = --wrap --renumber --breaks --ellipsis --fences

workspace-sync:
	./scripts/sync_workspace_members.py

all: check-fmt lint docs-check test spelling

clean:
	cargo clean --manifest-path backend/Cargo.toml
	rm -rf frontend-pwa/node_modules packages/tokens/node_modules

be:
	cargo run --manifest-path backend/Cargo.toml

fe:
	# Long-running dev server
	cd frontend-pwa && bun dev

fe-build:
	pushd frontend-pwa && bun install && popd
	cd frontend-pwa && bun run build

openapi: workspace-sync
	$(call ensure_tool,jq)
	mkdir -p $(dir $(OPENAPI_SPEC))
	./scripts/generate_openapi.sh $(OPENAPI_SPEC)

gen: openapi
	cd frontend-pwa && $(call exec_or_bunx,orval,--config orval.config.cjs,orval@$(ORVAL_VERSION))

docker-up:
	cd deploy && docker compose up --build -d

docker-down:
	cd deploy && docker compose down

local-k8s-up:
	$(UV_GATE) script -- scripts/local_k8s.py up

local-k8s-down:
	$(UV_GATE) script -- scripts/local_k8s.py down

local-k8s-status:
	$(UV_GATE) script -- scripts/local_k8s.py status

local-k8s-logs:
	$(UV_GATE) script -- scripts/local_k8s.py logs

fmt: workspace-sync
	cargo fmt --all
	$(call biome_cmd,format --write frontend-pwa packages)
	$(MDTABLEFIX) --in-place $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)
	$(MDLINT) --fix "**/*.md"
	$(MAKE) fmt-python

# Split to keep the `fmt` target within checkmake's body-length rule, matching
# the existing `check-fmt-python` seam.
fmt-python:
	$(RUFF) format
	$(RUFF) check --select I --fix

lint: workspace-sync yamllint-tracked actionlint
	$(MAKE) lint-rust
	$(MAKE) lint-architecture
	$(MAKE) lint-frontend
	$(MAKE) lint-specs
	$(MAKE) lint-python lint-makefile lint-actions

lint-rust:
	RUSTDOCFLAGS="$(RUSTDOC_FLAGS)" cargo doc --workspace --no-deps
	$(MAKE) lint-clippy
	$(MAKE) lint-whitaker

# Strict-union of the previous Makefile and CI clippy calls:
#   * --locked (matches CI; fails on lockfile drift)
#   * --workspace (broader than CI's --manifest-path backend/Cargo.toml; covers
#     example-data, pagination, architecture-lint, and other workspace members)
# CI invokes this target so both surfaces stay in lockstep.
lint-clippy:
	cargo clippy --locked --workspace --all-targets --all-features -- $(RUST_FLAGS)

# Whitaker is expected to be on PATH; install with `whitaker-installer`
# (CI installs it in a separate step with the shared
# install-whitaker action). Runs under RUSTFLAGS="-D warnings" so a
# workspace warning fails the lint, matching the clippy gate. CI invokes
# this target so both surfaces stay in lockstep.
#
# `--lib whitaker_suite` selects the aggregated library explicitly. The
# installer's prebuilt archive can stage the suite beside the constituent
# libraries it already contains; `--all` would load both copies of the same
# lint and rustc aborts with "duplicate specification of lint". The pinned
# installer (0.2.11) predates the pruning fix, so name the suite instead.
# `--fail-on-no-libraries` keeps the gate honest: an install that does not
# stage the named library fails instead of running no lints at all.
lint-whitaker:
	$(RUST_FLAGS_ENV) $(WHITAKER) --lib whitaker_suite --fail-on-no-libraries -- --manifest-path Cargo.toml --workspace --all-targets --all-features
	$(RUST_FLAGS_ENV) $(WHITAKER) --lib whitaker_suite --fail-on-no-libraries -- --manifest-path backend/Cargo.toml --all-targets --all-features

lint-frontend:
	$(call biome_cmd,ci --formatter-enabled=true --reporter=github frontend-pwa packages)
	pnpm --filter frontend-pwa lint


lint-specs: lint-asyncapi lint-openapi

# Python lint tier: Ruff (style and correctness), interrogate (docstring
# coverage over every Python tree, tests included), and Pylint (second-tier
# rule families) over all Python.
lint-python:
	$(RUFF) check
	$(MAKE) interrogate
	$(PYLINT) $(PYLINT_TARGETS)

# Level 2 prints a MISSED row per undocumented definition, which this target
# fails on: interrogate rounds its percentage to one decimal, so the threshold
# alone can pass a lone gap in a large repository. `grep` reads the whole report
# (no `-q`), so `printf` is never cut off by a SIGPIPE under `pipefail`.
interrogate:
	report="$$($(UV_GATE) tool --from interrogate==$(INTERROGATE_VERSION) -- interrogate $(INTERROGATE_FLAGS) $(INTERROGATE_TARGETS))" || status=$$?
	printf '%s\n' "$$report"
	test "$${status:-0}" -eq 0 || exit "$$status"
	if printf '%s\n' "$$report" | grep '| *MISSED *|' >/dev/null; then printf '%s\n' 'interrogate: undocumented definitions remain; see the MISSED rows above' >&2; exit 1; fi

lint-architecture:
	$(GATE_RUST_FLAGS_ENV) cargo run -p architecture-lint --quiet

# Lint AsyncAPI spec if present. Split to keep `lint` target concise per checkmake rules.
lint-asyncapi:
	if [ -f spec/asyncapi.yaml ]; then \
	  pnpm dlx @asyncapi/cli@$(ASYNCAPI_CLI_VERSION) validate spec/asyncapi.yaml --fail-severity=info; \
	fi

# Lint OpenAPI spec with Redocly CLI
define LINT_OPENAPI_CMD
$(call ensure_tool,python3)
@if ! grep -F -q "$(OPENAPI_SPEC):" .redocly.lint-ignore.yaml; then \
	echo "OpenAPI ignore file missing entry for $(OPENAPI_SPEC)" >&2; \
	exit 1; \
fi
@python3 scripts/check_redoc_ignore.py
bun x --package=@redocly/cli@$(REDOCLY_CLI_VERSION) redocly lint $(OPENAPI_SPEC)
endef

lint-openapi:
	$(LINT_OPENAPI_CMD)

# Validate Makefile style and structure
lint-makefile:
	command -v checkmake >/dev/null || { echo "checkmake is not installed" >&2; exit 1; }
	command -v mbake >/dev/null || { echo "mbake is not installed" >&2; exit 1; }
	checkmake Makefile
	mbake validate Makefile

define LINT_ACTIONS_CMD
$(call ensure_tool,uv)
$(call ensure_tool,action-validator)
$(call ensure_tool,actionlint)
$(UV_GATE) script -- scripts/lint_actions.py --yamllint-version $(YAMLLINT_VERSION)
endef

lint-actions:
	$(LINT_ACTIONS_CMD)

PG_WORKER_PATH ?= $(CURDIR)/target/pg_worker
# Derive the pgtestkit setup-binary version from the lockfile so it cannot
# drift from the library the tests link against. `pg_worker` has no version
# query in 0.9.1, so the recipe checks only that an executable sibling exists.
PGTESTKIT_VERSION := $(shell awk '$$0 == "name = \"pgtestkit\"" { found = 1; next } found && /^version = / { gsub(/"/, "", $$3); print $$3; exit }' Cargo.lock)
# `NEXTEST_TEST_THREADS` is intentionally not given a Makefile default.
# Linux derives a cluster root by default. For concurrent tests on macOS
# and Windows, set PG_EMBED_ROOT or configure embed_root. On all platforms,
# leave PG_DATA_DIR and data_dir unset so each process gets its own slot.
# The `pg-embed` nextest group bounds PostgreSQL concurrency at four test
# processes; a whole-run Makefile default would serialize every suite and
# defeat that grouping. Callers can still set `NEXTEST_TEST_THREADS` to cap the
# whole run.

# Embedded PostgreSQL configuration is composed by the runner, not mutated
# in-process by test support (issue #464). Make supplies the stable test
# password only to `test-rust`; Cargo supplies the non-secret version and
# release-mirror defaults from `.cargo/config.toml`. Caller-provided values
# remain intact in both cases.
#
# PG_PASSWORD supplies a deterministic disposable superuser password to every
# per-process `pgtestkit` cluster; test support never sets it in-process (issue
# #464). Cargo pins POSTGRESQL_RELEASES_URL to the Theseus binaries mirror so
# the download source cannot drift with crate defaults.
#
# The test recipe exports both settings once in its `.ONESHELL` script, keeping
# Make's target namespace unique and the default password out of unrelated
# recipes. `shell_quote` preserves caller values containing spaces, quotes,
# dollar signs, or shell metacharacters.
PG_PASSWORD ?= wildside_embedded_test
POSTGRESQL_RELEASES_URL ?= https://github.com/theseus-rs/postgresql-binaries
shell_quote = '$(subst ','"'"',$(value $(1)))'


# Zero-tolerance documentation gate: TypeDoc's notDocumented validation over
# the frontend-pwa, packages/types, and packages/tokens surfaces (their
# typedoc.json files). Emits no documentation artefacts.
#
# `deps` is a prerequisite because TypeDoc runs from the workspace install:
# without it a clean checkout fails with a missing binary rather than a
# documentation verdict.
docs-check: deps
	pnpm run docs:check

test: test-rust test-frontend test-workflow-contracts test-scripts test-lint-actions

test-rust: workspace-sync prepare-pg-worker
	export PG_PASSWORD=$(call shell_quote,PG_PASSWORD) POSTGRESQL_RELEASES_URL=$(call shell_quote,POSTGRESQL_RELEASES_URL)
	cargo fetch --locked
	PG_EMBEDDED_WORKER=$(PG_WORKER_PATH) $(if $(strip $(NEXTEST_TEST_THREADS)),NEXTEST_TEST_THREADS=$(NEXTEST_TEST_THREADS),) $(GATE_RUST_FLAGS_ENV) cargo nextest run --workspace --all-targets --all-features --no-fail-fast \
		-E 'not (binary(declare_test_support_compile_fail) | binary(compile_fail_tests) | binary(sha2_digest_formatting_compile_fail) | binary(retry_const_api_ui) | binary(pagination_labels_compile_fail))'
	$(GATE_RUST_FLAGS_ENV) cargo test -p backend --all-features --test declare_test_support_compile_fail --test sha2_digest_formatting_compile_fail --test retry_const_api_ui --test pagination_labels_compile_fail

test-frontend: deps typecheck
	pnpm run test
	pnpm run test:workspaces

# Validate the mutation-testing caller workflow contract. This runner stays
# deliberately minimal — pytest and PyYAML only — so it sits outside
# PY_TEST_DEPS. Both requirements carry an upper bound so a new major cannot
# arrive without review. pytest's ceiling is <10 rather than <9 on purpose:
# PYTEST_VERSION pins 9.1.1 for every other Python target, so <9 would pin
# this suite back to pytest 8 and split the repository across two majors.
test-workflow-contracts:
	$(PYTHON_NO_BYTECODE_ENV) $(UV_GATE) tool --from 'pytest==$(PYTEST_VERSION)' --with 'pyyaml>=6,<7' \
		--with 'hypothesis>=6,<7' --with 'pytest-xdist>=3,<4' \
		-- python -m pytest --doctest-modules tests/workflow_contracts -q -n auto --dist loadfile

# Python unit tests for the local Kubernetes preview helper
# (scripts/local_k8s), and the doctests in the helper scripts beside it. Run
# from the repository root so the make-target smoke test can resolve the real
# `local-k8s-*` targets, with the package exposed on PYTHONPATH. Test
# dependencies are supplied through uv's `--with`, mirroring the inline
# dependency declaration in scripts/local_k8s.py; tomli is added because
# collecting sync_workspace_members.py imports it.
#
# The collection names the package directory rather than its `unittests`
# subdirectory, and names each helper script that carries examples, because
# `scripts` as a whole cannot be collected: `scripts/local_k8s.py` and
# `scripts/local_k8s/` share a name, and the `*_test.py` files beside them
# belong to other targets. `doctest_collection_test.py` holds that list to the
# files that actually carry examples, so a new one cannot be added without
# either being collected or failing the contract.
test-scripts:
	PYTHONPATH=scripts $(UV_GATE) tool --from 'pytest==$(PYTEST_VERSION)' \
		$(foreach dep,$(PY_TEST_DEPS),--with $(dep)) --with tomli==$(TOMLI_VERSION) \
		--with cuprum==$(CUPRUM_VERSION) \
		-- python -m pytest --doctest-modules $(PY_DOCTEST_PATHS)

# cmd-mox intercepts a command by putting a shim on PATH. That shim sometimes
# stalls instead of returning, with the server logging `IPC received malformed
# JSON`, and it ignores its own CMOX_IPC_TIMEOUT while it waits, so the symptom
# is a run that never finishes (leynos/cmd-mox#249). It is intermittent and
# load-related rather than tied to one environment.
LINT_ACTIONS_TEST_DEPS = pytest==$(PYTEST_VERSION) cyclopts==$(CYCLOPTS_VERSION) \
	cuprum==$(CUPRUM_VERSION) cmd-mox==$(CMD_MOX_VERSION) \
	hypothesis==$(HYPOTHESIS_VERSION)

test-lint-actions:
	PYTHONPATH=scripts $(UV_GATE) tool --python 3.13 --from 'pytest==$(PYTEST_VERSION)' \
		$(foreach dep,$(LINT_ACTIONS_TEST_DEPS),--with $(dep)) -- python -m pytest \
		scripts/tests/test_lint_actions.py -p cmd_mox.pytest_plugin \
		-c /dev/null --rootdir=.

# `.ONESHELL` is a global special target: GNU make ignores the prerequisite
# list, so naming `prepare-pg-worker` here documents which recipe needed it but
# turns one-shell recipes on for the whole file. `.SHELLFLAGS` at the top is
# what keeps that from swallowing failures.
.ONESHELL: prepare-pg-worker
# The pgtestkit release archive carries both the `pgtestkit` setup binary and
# the `pg_worker` helper every cluster lifecycle launches. The setup binary
# lands in the cargo bin directory, which the CI tool archives already own, so
# no cache of its own is needed.
#
# `pgtestkit --version` reports the setup binary's crate version to compare
# with Cargo.lock. `pg_worker` has no version flag, so the recipe can check
# only that an executable sibling exists; an older or foreign worker beside a
# matching setup binary still passes the check (upstream issue #522). The
# sibling is copied to `target/pg_worker`, which `test-rust` exports as
# `PG_EMBEDDED_WORKER`.
#
# A binary restored under an older pin, or a missing sibling worker, triggers a
# fail-closed cargo-binstall of `pgtestkit@<locked version>`. CI never compiles
# the helper from source.
define PREPARE_PG_WORKER_CMD
set -euo pipefail
expected="$(PGTESTKIT_VERSION)"
if [ -z "$$expected" ]; then
  echo "pgtestkit is missing from Cargo.lock" >&2
  exit 1
fi
mkdir -p "$$(dirname "$(PG_WORKER_PATH)")"
cargo_bin="$${CARGO_HOME:-$$HOME/.cargo}/bin"
check_pair() {
  setup_path="$$1"
  if [ -z "$$setup_path" ] || [ ! -x "$$setup_path" ]; then
    return 1
  fi
  actual="$$("$$setup_path" --version 2>/dev/null || true)"
  if [ "$$actual" != "pgtestkit $$expected" ]; then
    return 1
  fi
  worker="$$(dirname "$$setup_path")/pg_worker"
  if [ ! -x "$$worker" ]; then
    return 1
  fi
  return 0
}
setup="$$(command -v pgtestkit 2>/dev/null || true)"
if check_pair "$$setup"; then
  install -m 0755 "$$worker" "$(PG_WORKER_PATH)"
elif command -v cargo-binstall >/dev/null 2>&1; then
  # --force because we only get here when the check rejected the installed
  # state, and binstall otherwise trusts the same manifest the check rejected:
  # a matching manifest with a missing or mismatched binary would be a no-op.
  cargo binstall --no-confirm --force \
    --strategies crate-meta-data,quick-install \
    "pgtestkit@$$expected"
  setup="$$cargo_bin/pgtestkit"
  if check_pair "$$setup"; then
    install -m 0755 "$$worker" "$(PG_WORKER_PATH)"
  else
    actual="$$("$$setup" --version 2>/dev/null || true)"
    echo "pgtestkit install did not produce the expected binaries (found '$${actual:-pgtestkit missing}'); expected pgtestkit $$expected with an executable sibling pg_worker" >&2
    exit 1
  fi
else
  echo "pgtestkit $$expected with an executable sibling pg_worker not found. Install cargo-binstall so the pinned release can be fetched, or install the pgtestkit archive for $$expected on PATH." >&2
  exit 1
fi
endef

prepare-pg-worker:
	$(PREPARE_PG_WORKER_CMD)

print-pgtestkit-version:
	@printf '%s\n' "$(PGTESTKIT_VERSION)"

TS_WORKSPACES := frontend-pwa packages/tokens packages/types
PNPM_LOCK_FILE := pnpm-lock.yaml
PNPM_LOCK_HASH := $(shell \
  if [ -f $(PNPM_LOCK_FILE) ]; then \
    if command -v sha256sum >/dev/null 2>&1; then \
      sha256sum $(PNPM_LOCK_FILE) | awk '{print $$1}'; \
    else \
      shasum -a 256 $(PNPM_LOCK_FILE) | awk '{print $$1}'; \
    fi; \
  else \
    echo "MISSING_LOCKFILE"; \
  fi)
NODE_MODULES_STAMP := node_modules/.pnpm-install-$(PNPM_LOCK_HASH)


deps: $(NODE_MODULES_STAMP)

$(NODE_MODULES_STAMP): $(PNPM_LOCK_FILE) package.json
	@[ -f $(PNPM_LOCK_FILE) ] || { echo "Error: pnpm-lock.yaml missing. Generate it locally (pnpm i) and commit it."; exit 1; }
	pnpm install --frozen-lockfile
	@rm -f node_modules/.pnpm-install-*
	@touch $@

typecheck: deps typecheck-python ; for dir in $(TS_WORKSPACES); do $(call exec_or_bunx,tsc,--noEmit -p $$dir/tsconfig.json,typescript@$(TSC_VERSION)) || exit 1; done

# Typecheck the Python helper scripts with ty, in a tool environment that holds
# the scripts' dependencies so third-party imports (cyclopts, plumbum, etc.)
# resolve. The scripts/ search path lives in [tool.ty.environment] in
# pyproject.toml. The interpreter is pinned so that the standard library matches
# the version ty analyses the sources as.
typecheck-python:
	$(UV_GATE) tool --python $(PY_TYPECHECK_VERSION) --from ty==$(TY_VERSION) \
		$(foreach dep,$(PY_TYPECHECK_DEPS),--with $(dep)) -- ty check --python-version $(PY_TYPECHECK_VERSION) $(PY_SOURCES)


audit: deps audit-node rust-audit

audit-node: deps
	pnpm -r --if-present run audit
	pnpm run audit:validate
	pnpm run audit:bun

rust-audit:
	$(call ensure_tool,cargo-audit)
	# Ignored advisories and their reasons live with CARGO_AUDIT_IGNORES above.
	# Install cargo-audit with: cargo binstall --no-confirm cargo-audit@0.22.1
	$(CARGO) audit --file Cargo.lock $(CARGO_AUDIT_IGNORES)

lockfile:
	pnpm install --lockfile-only
	git diff --exit-code pnpm-lock.yaml

define CHECK_FMT_CMD
@if cargo fmt --help | grep -q -- '--workspace'; then \
	cargo fmt --workspace --all -- --check; \
else \
	cargo fmt --all -- --check; \
fi
$(call biome_cmd,ci --formatter-enabled=true --reporter=github frontend-pwa packages)
$(RUFF) format --check
endef

check-fmt: check-fmt-markdown
	$(CHECK_FMT_CMD)

check-fmt-markdown:
	$(MDTABLEFIX) --check $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)

# Standalone Python formatting gate so CI can report it as a discrete step.
check-fmt-python:
	$(RUFF) format --check

markdownlint: spelling
	@if PATH="$(BUN_PATH)" command -v markdownlint-cli2 >/dev/null 2>&1; then \
	  PATH="$(BUN_PATH)" markdownlint-cli2 '**/*.md'; \
	else \
	  PATH="$(BUN_PATH)" bun x --package=markdownlint-cli2@$(MARKDOWNLINT_CLI2_VERSION) markdownlint-cli2 '**/*.md'; \
	fi

nixie:
	$(call ensure_tool,nixie)
	$(call ensure_tool,merman-cli)
	nixie --renderer merman

spelling:
	$(TYPOS_CONFIG_BUILDER) gate --repository . --scope all

yamllint:
	$(call ensure_tool,helm)
	$(call ensure_tool,uv)
	set -o pipefail; helm template wildside ./deploy/charts/wildside --kube-version $(KUBE_VERSION) | $(UV_GATE) tool --from "yamllint==$(YAMLLINT_VERSION)" -- yamllint -f parsable -

YAMLLINT := $(UV_GATE) tool --from "yamllint==$(YAMLLINT_VERSION)" -- yamllint
ACTIONLINT ?= actionlint

# Every tracked YAML file; the `yamllint` target above checks rendered Helm
# manifests. `.yamllint.yml` resolves its base against the working directory.
.PHONY: yamllint-tracked actionlint
yamllint-tracked:
	git ls-files --cached -- '*.yml' '*.yaml' >/dev/null
	git ls-files -z '*.yml' '*.yaml' | xargs -0 -r $(YAMLLINT) --strict --

actionlint:
	$(ACTIONLINT)
