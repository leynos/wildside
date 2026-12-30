# Developers' guide

This guide is the canonical reference for day-to-day contributor workflows in
this repository. It explains how tests are structured, how behavioural tests
with `rstest-bdd` are written, and which quality gates must pass before commit.

Use this guide with the [Wildside testing guide](wildside-testing-guide.md).
The testing guide is an operations quick reference, while this document defines
strategy and usage conventions.

## Testing strategy

The test suite combines unit, integration, and behavioural tests:

- Unit tests cover pure domain logic and edge-case handling in small scopes.
- Integration tests verify adapter behaviour against real infrastructure, such
  as embedded PostgreSQL.
- Behavioural tests describe user-visible flows in Gherkin features and bind
  them to Rust step definitions.
- Property tests exercise domain invariants across generated inputs and values.

All suites run through the same quality gateways:

- `make check-fmt`
- `make lint`
- `make docs-check`
- `make audit`
- `make test`

### Floating-point precision evidence

Kani does not establish IEEE-754 precision claims in this repository. The
cache-key coordinate-rounding contract uses a written argument, generated
properties, and a deterministic slice of 100,000 representable values inside
each ±180-degree boundary. That finite slice is regression evidence; it does
not prove the full admitted domain. Bounded Kani spikes for a JSON-number
wrapper and the scalar rounding kernel exceeded 30 minutes without a verdict.
The ExecPlan records their logs, resource measurements, and the full argument.

### Rust property-testing conventions

- Keep property tests in `tests/properties.rs` and group them in child modules
  by invariant.
- Write strategies as free functions that compose valid values. Do not filter
  structural constraints with `prop_assume!` or narrow a generator to avoid a
  counter-example.
- Use `prop_assert*` assertions in property bodies. Commit
  `proptest-regressions/` files, and prune them only when a property's expected
  outcome changes.
- Promote shrunk failures to named `rstest` cases. Run scoped
  `cargo mutants --file` checks to detect vacuous properties.
- Record floating-point proof limits and finite-test fallbacks with the test
  guidance, as in the cache-key ExecPlan.

### Where the backend suite runs in CI

A pull request executes the backend test suite once. Which job runs it depends
on who opened the pull request:

| Actor                 | Lane                                      | Selection                                                  |
| --------------------- | ----------------------------------------- | ---------------------------------------------------------- |
| Anyone but Dependabot | `ci.yml`'s `coverage` job                 | workspace, `example-data metrics test-support`, 1788 tests |
| `dependabot[bot]`     | `ci.yml`'s `build` job, `Rust tests` step | backend manifest, `--all-features`, 1643 tests             |

Both lanes ran on every pull request until 2026-09-17. The two selections were
compared with `cargo nextest list --list-type full` under each invocation: the
build job's 1643 tests were a strict subset of the coverage job's 1788, with
nothing in the build job alone. The extra 145 are the `example-data`,
`pagination` and `architecture-lint` workspace members, which the coverage
action reaches because it appends `--workspace` to the manifest it detects.

So the build job's step became redundant for everyone the coverage job runs
for, and only for them. The coverage job carries
`github.actor != 'dependabot[bot]'`, deliberately, to keep dependency automerge
off the expensive coverage path. Deleting the build job's step outright would
have left a Dependabot pull request running no backend tests at all and then
merging itself on green. The step and the four that serve it therefore carry
the inverse guard, `github.actor == 'dependabot[bot]'`, and run only on the
lane the coverage job declines.

**When removing a duplicate test lane elsewhere, copy this contract.** A
test-list comparison cannot find a hole in an actor clause: both lanes list the
same tests on the event measured. Enumerate every condition on the lane to be
kept, not just its triggers, and write the contract between the two conditions
rather than pinning each alone. Two conditions that each look reasonable can
still exclude the same actor from both.

Neither invocation passes `--profile` and neither declares `NEXTEST_PROFILE` at
step, job or workflow level, so both run `profile.default` with its 60 s slow
timeout and its `pg-embed` test group. That equality of profile is what makes
the two runs comparable at all.

The compile-fail suites are the exception and always were. Neither run executes
them: the guarded step excludes both binaries by name, and the coverage run
never enables `trybuild-tests`. They run in the `build` job's
`Compile-fail tests` step under plain `cargo test`, unconditionally, for
everyone.

`tests/workflow_contracts/duplicate_test_lane_test.py` holds all of it: the
coverage lane's reachability, features, and profile; that the two lanes'
conditions are complementary; that every build step which runs the suite,
installs test tooling or restores a database archive carries the Dependabot
guard; and that the compile-fail step cannot be skipped or have its verdict
discarded at either job or step scope.

Four reader modules support it, each answering one question:

| Module                  | Question it answers                                                                                                          |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| `ci_lane_reading.py`    | What does the workflow declare, and where? Jobs, steps, cache paths, and the one function that opens a file                  |
| `shell_commands.py`     | What does this script *execute*? Commands cut at shell operators, with comments, quoting, assignments, and wrappers resolved |
| `ci_step_predicates.py` | What does this step *do*? Whether it runs the suite or acquires test tooling                                                 |
| `nextest_profile.py`    | Which scope declares `NEXTEST_PROFILE` for a step                                                                            |

`ci_lane_reading.py` takes its path and its documents as arguments and never
reaches for a module constant, so no query is quietly fallible or quietly
file-touching; the contract module loads `ci.yml` once through a fixture, which
names the read in every test's signature. `ci_step_predicates.py` compares Make
targets as whole tokens, so `make test-rust` is the Rust suite and
`make test-workflow-contracts` is not. `nextest_profile.py` decides by key
membership rather than by value, because `NEXTEST_PROFILE: ""` and a valueless
`NEXTEST_PROFILE:` are both declarations that mask an outer scope and the
second parses to `None`.

The `pagination-image` job sits outside both test lanes. It builds
`deploy/docker/backend.Dockerfile` with the metrics feature, runs the
container, waits for `/health/live`, and asserts that `GET /metrics` contains
`wildside_pagination_pages_total`. It is the only check that exercises the
shipped image rather than a `--all-features` test build.

### Read a command, not the text around it

`shell_commands.py` is the answer to a defect this branch shipped and the
review caught. The predicates matched `cargo test` as a substring and treated
any whitespace-delimited `make` word as an invocation, so `# cargo test`,
`echo cargo test` and `grep "cargo test"` all reported that a step ran the
backend suite.

That direction is the dangerous one, and it is worth stating why. The lane
contract asserts that some build step runs the suite. Under a text search that
assertion is satisfied by a commented-out command, so the contract stays green
through exactly the regression it exists to catch. The opposite error is safe:
a spelling the reader fails to recognize makes the same contract fail loudly,
because it then finds no lane at all.

So a command is read at its executable position. Continuations are joined, each
line is lexed with `shlex` so quoting and `#` comments are honoured, the words
are cut at the operators that end one command, and leading `NAME=value`
assignments and transparent wrappers are peeled away. `env`, `timeout`, `nice`
and the rest are transparent; `echo`, `printf` and `grep` are not, and that
distinction is the whole reader.

Four test modules cover it, and the division between them is deliberate:

| Module                            | What it covers                                                                                                                                                   |
| --------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `suite_command_property_test.py`  | Generated scripts, compared against an oracle with its own tokenizer and its own restated constants                                                              |
| `shell_command_test.py`           | The spellings a generator has to be told about one at a time: comments, `echo`, quoting, wrappers, path-qualified executables, and steps with no readable script |
| `lane_predicate_property_test.py` | The `NEXTEST_PROFILE` scope walk, against a list-walking oracle                                                                                                  |
| `ci_lane_reading_test.py`         | Every `WorkflowShapeError` path, which the lane contracts never reach                                                                                            |

The oracle earned its independence immediately. Its first version split a
script into commands before removing comments, and disagreed with the reader on
`# make test && make test`, where the `#` takes the rest of the line including
the `&&`. The reader was right. An oracle that had reused the reader's
tokenizer would have agreed with it and reported nothing.

### Python docstring examples

Every `>>>` example in a Python module here is executed.
`make test-workflow-contracts` and `make test-scripts` both pass
`--doctest-modules`, so an example that states a result the code does not
produce fails the suite that owns it.

This matters more than it sounds. Until the flag was added, all forty-three
example lines in the repository were documentation nothing ran, and five of
them were wrong: two claimed a double-quoted `repr` that Python has never
produced, one continued from a `+SKIP` line and so raised `NameError`, one
over-escaped its input until the function under demonstration returned an empty
list, and one shelled out to `kubectl` against whatever host read it. An
example is a claim about behaviour, and an unexecuted one is the only kind of
claim in the repository that nothing can falsify.

Thirteen examples are skipped rather than executed, each carrying an explicit
`# doctest: +SKIP`. Skipping is for an example that would touch the world:
reading the ignore file from disk, running `kubectl`, writing a manifest. Mark
the whole example, not its first line, because a later line that uses a name
the skipped line was to bind fails with `NameError` rather than being skipped
with it.

`make test-scripts` cannot simply collect `scripts`: `scripts/local_k8s.py` and
`scripts/local_k8s/` share a name, and the `*_test.py` files beside them belong
to other targets. It therefore names the package and each helper script that
carries examples, in `PY_DOCTEST_PATHS`. A named list goes stale in silence, so
`tests/workflow_contracts/doctest_collection_test.py` reads that variable out
of the Makefile and fails if any file carrying an example lies outside it. A
script added with an example fails that contract until it is collected.

The same target collects `scripts/tests/test_rotate_session_key.py` explicitly.
The tests substitute the Plumbum command boundary so they cannot contact a
cluster. The script suite and type checker share the pinned `cryptography` and
`cuprum` dependencies for rotation and action linting respectively.

## Fetching dependencies before tests

The backend and pagination compile-fail tests start their own `cargo`. Cargo
resolves dependencies while it holds the package-cache lock in `$CARGO_HOME`,
so a nested `cargo` that resolves cold can wait on another repository's build
for many minutes. The fix is to fetch once, before any test starts:

- `make test-rust` runs `cargo fetch --locked` first. A failed fetch stops the
  run.
- The `ci.yml` build and coverage jobs, and `coverage-main.yml`, run the same
  command as an unconditional step before their first test or coverage step,
  with no `|| true`.

Prepare a direct or offline run with `cargo fetch --locked` first. The estate
lint rule `nested-cargo-offline-tests` checks both.

## Workflow pins and Dependabot

Dependabot owns the upgrade of GitHub Actions and reusable workflows, including
calls into `leynos/shared-actions`. Contract tests that assert a caller's exact
commit SHA create a lockstep dependency: every time Dependabot opens a bump PR,
the test fails until a human edits the pinned constant to match. That defeats
the purpose of automated dependency updates and turns a routine bump into a
manual chore.

Contract tests may still verify the *shape* of a reusable-workflow caller. They
must not verify the specific SHA value.

- Do assert the workflow references the correct reusable workflow path.
- Do assert the ref is pinned to a full 40-character commit SHA, not a
  mutable branch such as `main` or `rolling`.
- Do assert the expected `on:` triggers, least-privilege `permissions:`, and
  the inputs the caller relies on.
- Do not hard-code the current SHA value as an expected string. Match it with
  a pattern instead.
- Do not fail a test purely because Dependabot bumped the pinned SHA.

```python
import re

SHA_RE = re.compile(r"^[0-9a-f]{40}$")

def test_uses_pinned_full_sha(caller_step):
    ref = caller_step["uses"].split("@")[-1]
    assert SHA_RE.fullmatch(ref), f"expected a 40-hex commit SHA, got {ref!r}"
```

If a workflow's behaviour genuinely depends on a feature only present from a
particular commit onwards, express that as a comment or a changelog note, not
as a test assertion on the SHA string.

## CI runners, installers, and cache ownership

The Ubicloud jobs (`build` and `coverage` in `ci.yml`, `coverage-baseline` and
`coverage-warmup` in `coverage-main.yml`) run the shared `ci-telemetry-start`
action first and `ci-telemetry-finish` last. The pair prints busy cores, peak
memory, least free disk and, where the job starts `sccache`, its statistics as
one line in the job log, which the estate's CI collector reads.

Three rules govern the workflow estate. Contract tests in
`tests/workflow_contracts/cache_ownership_test.py`,
`tests/workflow_contracts/tool_installation_test.py`,
`tests/workflow_contracts/pg_worker_provisioning_test.py` and
`tests/workflow_contracts/runner_placement_test.py` enforce all three, and they
run through `make test-workflow-contracts`.

### Job placement

Build and test work runs on the managed `ubicloud-standard-4` label: `ci.yml`'s
`build` and `coverage` jobs, and `coverage-main.yml`'s `coverage-warmup` job.
Every managed job declares `timeout-minutes`.

`coverage-main.yml` runs on every push to `main` as three jobs:

- `coverage-upload` measures coverage and uploads it to CodeScene on a
  GitHub-hosted `ubuntu-24.04` runner, which is free on a public repository. It
  saves no cache and no baseline (`publish-baseline: never`), because a hosted
  runner writes GitHub's cache store and the Ubicloud pull-request lanes never
  read it. It hands the figures on as the `coverage-baseline-handover` artefact.
- `coverage-baseline` runs on `ubicloud-standard-2`, only when `coverage-upload`
  passed. It checks the figures against the stored baseline and saves them
  under the key the pull-request ratchet restores. It compiles nothing.
- `coverage-warmup` runs on `ubicloud-standard-4`, the lane's own shape, and
  depends on nothing. It compiles the instrumented tests without running them
  (`build-only`, with the lane's feature selection) so the lane's
  compiler-cache reads hit, and it is the only writer of the Cargo registry,
  coverage-tool and PostgreSQL archives below.

A pull request from a fork cannot obtain an Ubicloud runner, so a job that
named one unconditionally would have no runner at all and would fail for a
reason with nothing to do with the change under review. The two jobs in
`ci.yml` therefore key their label on the event, falling back to a hosted
runner for a fork and for a pull request Dependabot opened, and keeping the
managed one for everything else:

```yaml
runs-on: >-
  ${{ (github.event.pull_request.head.repo.fork
  || github.event.pull_request.user.login == 'dependabot[bot]')
  && 'ubuntu-latest' || 'ubicloud-standard-4' }}
```

The Dependabot test reads the pull request's author, not `github.actor`,
because the actor is whoever triggered the run, so a person pushing to a
Dependabot branch would flip the runner. Dependabot opens many pull requests,
and GitHub-hosted minutes are free on a public repository, so the fallback
costs only its own wall clock: a Dependabot pull request builds cold on the
hosted pool. `github.event.pull_request` is absent outside a pull request, so
its properties are empty strings (falsy) and a push and a manual dispatch both
take the trusted arm.

`coverage-main.yml` is deliberately outside the rule. It fires on a push to
`main`, which a fork cannot perform, so a fallback there would be a branch that
can never be taken. `runner_placement_test.py` enforces that distinction rather
than assuming it: it selects every Ubicloud lane in a workflow a fork can
trigger, so giving `coverage-main.yml` a `pull_request` trigger makes its
correct bare label a finding.

Two details of that contract are worth knowing before editing a label. It
parses the whole `runs-on` rather than searching it, because a substring test
would pass on an expression that named the fork field and then ignored it, and
on one with its two arms the wrong way round. And it rejects a line break in
the value: `>-` folds a continuation into a space only while the continuation
is indented no deeper than the line it continues, and indenting it further
leaves a newline inside the expression. GitHub evaluates the broken value
regardless, so a green run is not evidence that the label is well formed. Keep
the continuation at the same indent as the line it continues.

The shape is `-4` on measurement, taken on 2026-10-17 with a sampler that read
`/proc/stat` every 10 seconds on a measurement branch (the sampler is not
merged). The jobs were previously on `ubicloud-standard-8`, a shape that was
inherited rather than measured.

| Job        | Cache state                | Wall time | Busy cores (avg / p95 / max) | Peak memory | sccache hits |
| ---------- | -------------------------- | --------- | ---------------------------- | ----------- | ------------ |
| `build`    | warm                       | 21m03s    | 1.41 / 2.20 / 2.85 of 4      | 2,423 MiB   | 99.78%       |
| `build`    | cold (no cache to restore) | 86m46s    | 0.88 / 1.74 / 3.88 of 4      | 5,650 MiB   | 7.81%        |
| `coverage` | warm                       | 8m15s     | 1.70 / 3.99 / 4.00 of 4      | 4,060 MiB   | 99.87%       |
| `coverage` | cold                       | 17m02s    | 1.46 / 2.64 / 3.49 of 4      | 3,394 MiB   | 0.38%        |

*Table: `ubicloud-standard-4` trial runs, warm
([39038438142](https://github.com/leynos/wildside/actions/runs/39038438142))
and cold
([39061927189](https://github.com/leynos/wildside/actions/runs/39061927189)).*

Ubicloud bills per vCPU, so a job that keeps fewer than half of its cores busy
gains little from a larger shape; none of these did. Minimum free disk was at
least 65 GiB throughout. The cold `build` is the longest run the job will ever
have, because the first run on a new generation misses almost everything, so its
`timeout-minutes` is 120 rather than the 90 it had on eight vCPU. The cold
`coverage` run is far inside its 120 minutes and its 5,400 second cargo
watchdog.

Everything else stays on GitHub-hosted `ubuntu-latest`. Scheduled, delayed,
metadata, label, review-bot, and release-orchestration work sits off the
developer feedback path, so the queue contention that justifies a managed
runner does not apply to it. That covers the weekly dependency audit, the
delayed pull-request comment job, nightly mutation testing, and Dependabot
automerge. The last two call reusable workflows in `leynos/shared-actions`; the
callee chooses the runner and the caller must not override it.

Register any new managed label in `.github/actionlint.yaml`, and check required
status-check contexts before changing a label that appears in a matrix job name.

Every placement contract reads a job's labels through
`tests/workflow_contracts/runner_shapes.py`. It models the three `runs-on`
forms GitHub accepts: a label or an expression naming labels, a list of those,
and a mapping with `group`, `labels` or both, with a group reported as
`group:<name>`. It refuses anything else, including an expression naming no
label such as `${{ matrix.os }}`, with `UnreadableRunnerError`. An expression
is read by `runner_expressions.py` the way GitHub evaluates it, and every
result it can take must be a quoted label, so
`${{ matrix.os || 'ubuntu-latest' }}` is refused rather than read as
`ubuntu-latest`. An empty result is what a reusable-workflow caller with no
`runs-on` looks like. A reader that returned it for a shape it did not model
would hide a paid label from every placement contract, which is what the old
reader did for the mapping form. Extend the reader, with a case in
`runner_labels_test.py`, before using a new shape.

### Mutation testing

`mutation-testing.yml` runs daily and on dispatch, as a thin caller of the
shared `mutation-cargo.yml` reusable workflow. Its `detect` job looks for
changed Rust source under the configured paths. The `mutants` job runs only when
`detect` finds some, so a window with no Rust changes shows `mutants` and
`summarize` as skipped, which is expected and green.

When `mutants` does run, an empty mutant set fails the lane. The caller leaves
`allow-no-mutants` at the shared workflow's default of false, because
`cargo-mutants` exits 0 whether it enumerated a thousand mutants or none. A
change that touches the configured paths but mutates nothing in them would
otherwise report a green lane having tested nothing. So a skipped `mutants` job
means no Rust changed, and a failed one with no mutants means the paths or
exclusions need attention.

`tests/workflow_contracts/mutation_testing_test.py` compares the caller's whole
`with` block for equality. Restoring `allow-no-mutants: true`, or writing the
default out as `false`, both fail it.

### Installers

CI installs prebuilt, version-pinned distributions. A tool installer that
compiles from source is a policy failure, not a fallback.

- Every tool pin lives in the workflow-level `env` block of `ci.yml`, and the
  same block feeds the tool cache key. Bump the pin there and the archive
  holding the old binary is invalidated automatically.
- `cargo binstall` must carry `--strategies crate-meta-data,quick-install`.
  Without an explicit strategy list it falls back to compiling the crate.
- `taiki-e/install-action` must set `fallback: none`.
- Whitaker comes from `leynos/shared-actions`' `install-whitaker` action,
  which downloads a digest-verified release. Nixie and Merman come from the
  same repository's `install-nixie` action.
- `actionlint` is downloaded from its GitHub release and verified against a
  SHA-256 digest recorded in the workflow, per architecture.
- Global Bun and uv installs name an exact version. Note that the published
  `action-validator` command is the `@action-validator/cli` package; the
  unscoped `action-validator` package on npm is an unrelated project that ships
  no executable.
- Every installer is guarded by a version probe, so a warm tool cache skips
  the download instead of repeating it.

There are no exceptions. `pgtestkit` publishes checksum-verified release
archives that carry both the `pgtestkit` setup binary and `pg_worker`, so
`make prepare-pg-worker` installs that archive with `cargo binstall` and the
same fail-closed strategy list as every other tool. Both binaries land in the
cargo bin directory, which the tool archives already own, so they need no cache
of their own and `target/pg-worker-root` is gone.

The Makefile derives the expected `pgtestkit` version from `Cargo.lock` (the
`PGTESTKIT_VERSION` variable; `make -s print-pgtestkit-version` prints it).
`pgtestkit --version` reports `pgtestkit <version>`, which the recipe compares
with that locked version. `pg_worker` has no `--version` flag in 0.9.1, so the
recipe cannot verify its version: it checks only that an executable sibling
`pg_worker` exists beside the version-matched setup binary before copying it to
`target/pg_worker`. An older or foreign `pg_worker` placed beside a matching
`pgtestkit` therefore passes the check, and worker-version drift remains
possible until upstream issue #522 adds a version query. A `pgtestkit` version
mismatch or missing sibling triggers a forced, fail-closed `cargo binstall` of
`pgtestkit@<locked version>`, after which the setup binary and sibling are
checked again. If neither a matching setup binary with an executable sibling nor
`cargo-binstall` is available, the target fails; it never falls back to an
unchecked binary on `PATH`.

### The compiler cache

No `target` tree is archived, so sccache is the only thing standing between a
warm run and a full recompile. Each Rust job lets `setup-rust` own it, through
one reviewed call (pinned at `6cec89ba`, shared-actions PR 546, which sits on
PR 523) with three inputs and an id:

- `cache-provider: external`, because this job owns `~/.cargo/registry`,
  `~/.cargo/bin` and the uv layers;
- `expect-cache`: `any` for the two `ci.yml` jobs, which have a fork arm on a
  GitHub-hosted runner, and for `coverage-main.yml`'s `coverage-upload`, which
  runs only on a hosted runner where `ubicloud` would fail closed; and
  `ubicloud` for its `coverage-warmup`, which runs only on the managed runner
  and fails if the proxy is missing;
- `use-sccache` left at its default of `true`;
- `id: setup-rust`, which the statistics step reads outputs through.

`setup-rust` installs sccache, selects the backend by runner, exports the cache
proxy's credentials itself on the managed runner, starts the server with a 60 s
startup timeout (sccache's own is a fixed 10 s that the proxy intermittently
outlasts) and names sccache as the wrapper. If the server still will not start,
it does not fail the job: it clears `RUSTC_WRAPPER`, so Cargo compiles
uncached, and raises a `sccache-fallback` warning annotation, a summary line
and the `sccache-status` output (`fallback`, or `started`).

This repository used to wire all of that by hand: job-level `RUSTC_WRAPPER` and
`SCCACHE_GHA_ENABLED`, an `actions/github-script` credential export, and
`scripts/start-compiler-cache.sh` (a pinned, digest-verified sccache install
that started the server), with `setup-rust` called with `use-sccache: 'false'`
to avoid the sccache-action overwriting the proxy export. #523 made
`setup-rust` handle that, and two owners would start two servers, so the
contract refuses each retired piece.

The statistics step reads `sccache-status` and `cache-backend`. A server that
fell back never started and has no statistics. With no server,
`sccache --show-stats` prints empty default statistics. The fallback guard
prevents an uncached job from publishing those statistics, so the step runs
under `always() && steps.setup-rust.outputs.sccache-status != 'fallback'`. It
prints the backend `setup-rust` chose, because `Cache location` reads `ghac`
for the proxy and for GitHub's own service alike. Zero compile requests means
the wrapper never engaged: a failed integration, not a cold cache.

`tests/workflow_contracts/compiler_cache_test.py` holds this: the reviewed pin
by value, the inputs and id, none of the retired pieces, setup before the
statistics, and the guard and backend wiring on each report step.

### Cache ownership

Every mutable path has exactly one owner, and every key has exactly one writer.
Caching goes through `actions/cache/restore` and `actions/cache/save`, both
pinned to the same full commit SHA. The deprecated `ubicloud/cache` fork is not
used: it reads variables that only a managed VM supplies, so a workflow
carrying it cannot move between runner providers unchanged.

Table 1 names every cache archive, the single job that writes it, and the
inputs its key is built from.

| Archive                      | Owner                   | Key inputs                           |
| ---------------------------- | ----------------------- | ------------------------------------ |
| pnpm store                   | `setup-node` in `build` | the action's own lockfile hash       |
| Workspace `node_modules`     | `build`                 | the pnpm and Bun lock hashes         |
| Bun download cache           | `build`                 | both Bun lock hashes                 |
| Global tools                 | `build`                 | tool pins, `Makefile`, `dylint.toml` |
| Cargo registry and Git index | `coverage-warmup`       | `rust-toolchain.toml`, `Cargo.lock`  |
| Coverage-lane tools          | `coverage-warmup`       | shared-actions pin, `Makefile`       |
| Embedded PostgreSQL binaries | `coverage-warmup`       | the PostgreSQL version               |

The archives above cover these paths:

- Workspace `node_modules`: `node_modules`, `frontend-pwa/node_modules`, and
  `packages/tokens/node_modules`.
- Bun download cache: `~/.bun/install/cache`.
- Global tools: `~/.cargo/bin`, `~/.cargo/.crates2.json`,
  `~/.cache/cargo-binstall`, `~/.cache/merman`, `~/.cache/uv`, `~/.local/bin`,
  `~/.local/share/uv`, `~/.local/share/whitaker`, `~/.bun/bin`,
  `~/.bun/install/global`, `.uv-cache`, and `.uv-tools`.
- Cargo registry and Git index: `~/.cargo/registry` and `~/.cargo/git`.
- Coverage-lane tools: `~/.cargo/bin`, `~/.cargo/.crates2.json`,
  `~/.cache/uv`, `~/.local/bin`, and `~/.local/share/uv`.
- Embedded PostgreSQL binaries: `~/.theseus/postgresql` and
  `~/.cache/pg-embedded/binaries`.

Both archives keep the cargo-binstall installation records in
`~/.cargo/.crates2.json` alongside `~/.cargo/bin`. The `prepare-pg-worker`
recipe checks `pgtestkit --version` against `Cargo.lock` and requires an
executable sibling `pg_worker`. It does not read the manifest or verify the
worker version independently.

The archives serve different jobs with different tool sets. Each job restores
only one archive, so each path has one owner per job. Both keys include the
`Makefile` digest so a pin change invalidates both archives.

Every key also carries the runner operating system, architecture, environment,
and image line. The image line decides which glibc is available, so a prebuilt
binary is never restored onto an image that cannot run it, and the environment
separates managed archives from GitHub-hosted ones.

Four consequences follow from the table.

- **Shared actions must not own a path a job already owns.** `setup-rust`,
  `generate-coverage`, and `install-whitaker` are all called with
  `cache-provider: external` wherever the calling job mounts the paths they
  would otherwise cache.
- **The uv layers travel together.** Restoring the environment store without
  `~/.local/bin` leaves `uv tool install` reporting success while the command
  it installed is missing.
- **No `target` tree is archived.** A cached `target` duplicates the
  compiler's own output ownership, dwarfs the registry it would travel with,
  and is invalidated far more often.
- **A restore fallback needs a corrector.** `restore-keys` is used only where
  something downstream repairs a stale archive: a version probe for the tool
  archive, `pnpm install --frozen-lockfile` for `node_modules`, or the warm-up
  script for the PostgreSQL binaries. The coverage-lane tools have no such
  corrector, so they match on their exact key or miss.
- **Trunk is the only writer.** Pull requests restore the trusted generation
  and never reserve a key, which removes both the wasted upload and the "Unable
  to reserve cache" races. `ci.yml` therefore also runs on pushes to `main`,
  where its `coverage` job is skipped because `coverage-main.yml` already
  covers that branch.

## Cognitive complexity

Cognitive complexity is not gated by Clippy. Clippy's `cognitive_complexity`
scores code after macro expansion, so it counts branching a macro generated,
and neither `Cargo.toml` nor `clippy.toml` enables it. Whitaker's experimental
`macro_aware_cognitive_complexity` gates it at `max_complexity = 9`,
CodeScene's ceiling. `dylint.toml` opts in with
`experimental = ["macro_aware_cognitive_complexity"]` in its `[whitaker]` table.
`make lint-whitaker` runs under `-D warnings`, so a finding fails the build.
Fix a finding by extracting named helpers, never by raising the threshold. A
Whitaker suite installed before the lint existed does not register it and
silently leaves the gate inactive, so rerun `whitaker-installer` to refresh the
suite after updating a checkout.

## Rust build standard and development build footprint

Two Concordat rules set the estate's Rust build defaults, and
`.cargo/config.toml` carries both, so a bare `cargo build` gets them.

### Development build footprint

The `rust-dev-build-footprint` rule keeps default development builds small.
`[profile.dev]` sets `incremental = false` and `debug = 0`, so builds keep no
incremental compilation state and no debug information. The trade-off is that a
debugger sees no source-level debug information or line tables in a default
development build and every rebuild recompiles whole crates. To debug, run with
`CARGO_PROFILE_DEV_DEBUG=true`; to rebuild incrementally, set
`CARGO_INCREMENTAL=1`. `[unstable] embed-metadata = false` is the native Cargo
key for dated nightlies from 2026-07-31, so Cargo coordinates metadata output
itself. No raw `rustc` metadata flags are used.

### Rust build standard

The `rust-build-defaults` rule sets the compiler and linker defaults:

- Every `rustflags` source enables the parallel `rustc` frontend with
  `-Zthreads=8`.
- The `cfg(target_os = "linux")` source also links with `mold`. macOS and
  Windows keep their platform linker. CI installs `mold` through `setup-rust`'s
  `install-mold` input, and through the mutation workflow's input of the same
  name.
- The production image in `deploy/docker/backend.Dockerfile` follows the same
  standard: it installs Debian's `mold` package because `.cargo/config.toml`
  links Linux builds with `-fuse-ld=mold`, and it builds the binary with
  `--features metrics` so the Prometheus adapters are present in the shipped
  image. The gates build with `--all-features`, so omitting the feature here
  would compile the counters out of production while CI stayed green.

Cargo applies a single `rustflags` source rather than merging them, and an
assigned `RUSTFLAGS` replaces every source. So each source repeats the frontend
flag, and the places that assign `RUSTFLAGS` restate both flags:

- The Makefile's `lint-architecture` and `test-rust` recipes go through
  `GATE_RUST_FLAGS_ENV`, which composes `-D warnings`, any inherited
  `RUSTFLAGS` and the standard flags. It refuses `CARGO_BUILD_TARGET`, because
  the linker flag is chosen from the host; run `cargo` directly to
  cross-compile.
- The `build` job's `setup-rust` step exports the same value through its
  `rustflags` input, and the Dependabot `Rust tests` step restates it. The
  mutation workflow's `setup-commands` writes it to `GITHUB_ENV`, because
  `setup-rust` exports `-D warnings` alone there.
- The Whitaker recipes keep `RUST_FLAGS_ENV` (`-D warnings` only), because
  Whitaker builds its lint driver on a different toolchain that must not
  inherit these flags. The coverage jobs also assign `-D warnings` alone, so a
  measurement stays on the platform linker.
- `make lint-whitaker` runs Whitaker once for the root workspace and once for
  `backend/Cargo.toml`, and each run selects the suite with
  `--lib whitaker_suite`. `--fail-on-no-libraries` turns an empty selection
  into a failure, so a renamed, uninstalled, or filtered-out lint library fails
  the gate instead of passing after linting nothing.

The first run after this change misses the compiler cache for every crate,
because the flags are part of the cache key, so it takes as long as a cold
build (about 87 minutes on `ubicloud-standard-4`, within the 120-minute
ceiling). `tests/workflow_contracts/build_standard_test.py` holds the
configuration, the footprint settings, the Makefile composition, the target
refusal and the CI provisioning.

### OrthoConfig configuration library

The `backend` crate requires `ortho_config = "0.12.0"` with its default
`serde_json` and `toml` features. It derives the `er-snapshots` command-line
parser and implements the `ExampleDataSettings` layered loader by hand. Keep
the direct requirement and any `ortho_config_macros` requirement on the same
release.

`pgtestkit` 0.9.1 is the embedded PostgreSQL harness and uses the same
`ortho_config` 0.12.0 as the application, so `Cargo.lock` contains a single
`ortho_config` release. Keep the harness aligned with the application's
configuration library when either requirement moves.

Tests that exercise discovery or the environment layer inject a `MapEnv` through
`ConfigDiscoveryBuilder::env_source` or `CsvEnv::with_source`. They never
mutate the process environment or working directory. An injected map must pin
`with_current_dir` to a temporary directory and set `XDG_CONFIG_HOME`,
`XDG_CONFIG_DIRS` and `HOME`; otherwise discovery can load a dotfile from the
process working directory or a candidate from the host configuration
directories.

#### Configuration loader internals

`backend/src/example_data/config.rs` builds the `EXAMPLE_DATA_` provider in
`env_provider(source)`: `CsvEnv::prefixed("EXAMPLE_DATA_")` with upper-cased
ASCII keys and `__` nesting over a `SharedScanEnvSource`. Production passes
`process_scan_env_source()`; tests pass an `Arc<MapEnv>`. Both go through the
same builder, so the provider tests exercise the production chain.

`backend/src/example_data/config_test_support.rs` holds the hermetic fixtures
shared by `config_tests.rs`, `config_discovery_tests.rs`, and
`config_env_tests.rs`. `hermetic_env` pins the working directory and the XDG
and HOME variables into a temporary directory, and `hermetic_discovery` wraps
it as the `SharedEnvSource` discovery input. `load_with_env_layer` loads
through the injected sources; `write_dotfile` plants the project
`.example_data.toml`; `write_config_file` and `write_nested_config_file` plant
named and nested candidates. `injected_env_provider` builds the production
`CsvEnv` over a `MapEnv`, and `csv_env_layer` extracts the layer it produces
for provider assertions. Use these helpers rather than mutating the process
environment or working directory.

`backend/src/main.rs` owns the runtime logging boundary. `DEFAULT_LOG_FILTER` is
`error,backend::example_data=warn`, so the deferred-discovery warning stays
visible while other targets keep the historical error level. `log_filter`
honours an explicit `RUST_LOG`, trims it, and falls back to the default for an
empty, whitespace-only, or malformed value; `report_invalid_rust_log` logs the
parse error at error level under that fallback. `main_log_filter_tests.rs`
asserts the visibility and diagnostic behaviour through the real `fmt`
subscriber.

`backend/tests/er_snapshots_cli.rs` runs the compiled binary as a child
process. It clears the child environment, points `HOME` and the XDG variables
into a temporary directory, forwards only the runner variables the embedded
cluster needs (`FORWARDED_PG_ENVIRONMENT`: the password, worker, version and
release settings plus `PG_BINARY_CACHE_DIR`, `PG_EMBED_ROOT` and the other
path/lifecycle overrides), and runs the two generations sequentially so one
cluster starts at a time. `forwarded_pgtestkit_paths_reach_the_child_process`
uses a stub worker to prove the cache and root paths cross the child boundary.
Cluster setup failures fail the test; there is no skip policy. The SVG case
requires the repository's `merman-cli` renderer.

The upstream user's guide, the four intervening migration guides, and their
provenance record are indexed from `docs/contents.md`. Read
`docs/ortho-config-doc-provenance.md` before re-importing them; the imported
text is kept byte-for-byte and new Wildside-specific notes belong in this guide
rather than in the imported copies.

### Cranelift is not the development backend

The Cranelift codegen backend is not part of this repository's standard,
because the repository's own suite does not pass under it. Measured on
2026-10-31 on the pinned `nightly-2026-10-28`, running `make test-rust` with
`CARGO_UNSTABLE_CODEGEN_BACKEND=true`,
`CARGO_PROFILE_DEV_CODEGEN_BACKEND=cranelift` and
`CARGO_PROFILE_TEST_CODEGEN_BACKEND=cranelift` and nothing else changed, a
Cranelift-compiled panic does not find its unwind handler. The run was stopped
at 1,218 of 1,849 tests: 52 tests aborted with `SIGABRT` (for example
`domain::ports::cache_key::tests::coordinate_bound_is_inclusive`,
`domain::offline_bundle_service::tests::upsert_persists_bundle_without_idempotency_key`
and the `inbound::http::offline` and `inbound::http::routes` rejection tests).
`domain::user::tests::new_panics_when_invalid_id` also failed; that test
observed the panic with `catch_unwind` and now uses `#[should_panic]`. A later
full-workspace run under Cranelift (2026-11-14, `nightly-2026-10-31`) passed
the whole `domain::user::tests` module. That later run does not repeat the
measurement above as a whole, and the cause of the earlier failure was not
isolated. The same suite passes on the LLVM backend. The pin is now
`nightly-2026-10-31`; the first measurement above was taken on
`nightly-2026-10-28` and has not been repeated in full on the newer pin, and
Dependabot moves the pin weekly, on Thursday. Re-measure on the next deliberate
toolchain bump or by 2026-11-30, whichever is first, and adopt the backend,
through `[unstable] codegen-backend` and
`[profile.dev] codegen-backend = "cranelift"`, when the suite passes under it.

## Local Kubernetes preview

Use the repository-local Kubernetes preview when validating the backend image
and Helm chart before handing values to Nile Valley. The preview workflow is
documented in
[Local Kubernetes preview and Nile Valley integration design](local-k8s-preview-design.md).

```bash
make local-k8s-up
make local-k8s-status
make local-k8s-logs
make local-k8s-down
```

The Makefile targets call `uv run scripts/local_k8s.py ...`. Keep helper logic
in `scripts/local_k8s/`, unit-test pure validation behaviour under
`scripts/local_k8s/unittests/`, and keep cluster creation idempotent. The
helper must fail before making changes when required tools for the selected
mode are missing.

Docker plus `k3d` remains the default local mode:

```bash
make local-k8s-up
```

Rootless Podman plus `kind` is a supported alternative local mode:

```bash
WILDSIDE_CONTAINER_ENGINE=podman WILDSIDE_K8S_PROVIDER=kind make local-k8s-up
```

The preferred configuration variables are `WILDSIDE_CONTAINER_ENGINE`,
`WILDSIDE_K8S_PROVIDER`, `WILDSIDE_K8S_CLUSTER`, and `WILDSIDE_K8S_PORT`.
`WILDSIDE_KIND_NODE_IMAGE` is an optional testing-only override for supported
Kubernetes upgrades; the default `kindest/node:v1.31.0` satisfies the chart's
kubeVersion range. `WILDSIDE_K3D_CLUSTER` and `WILDSIDE_K3D_PORT` remain legacy
aliases when the provider-neutral names are unset. In `kind` mode, use
`make local-k8s-status` to print the provider-specific `kubectl port-forward`
command before opening the preview port.

The helper also creates a `wildside-session-key` Secret when missing before
Helm installs the release, and reuses an existing key on later deploys.
`values.local.yaml` mounts that key at
`/var/run/secrets/wildside-session/session_key`, so local preview follows the
release-mode session-key path without committing secret material.

## Front-end development

The Wildside Progressive Web Application (PWA) lives under `frontend-pwa/`. The
current checked-in package is intentionally smaller than the full v2a target
stack. Contributors must treat `frontend-pwa/package.json` as the source of
truth for installed packages, and use `docs/v2a-front-end-stack.md` and
`docs/frontend-roadmap.md` for target-stack decisions that have not yet been
implemented.

Canonical front-end references:

- [Front-end source authority catalogue](frontend-source-authority-catalogue.md)
  identifies the authoritative source or reconciliation follow-up for each
  front-end platform, data, user experience, API, styling, accessibility,
  localization, and testing topic.
- [Front-end source contradictions catalogue](frontend-source-contradictions-catalogue.md)
  records concrete contradictions, duplicated requirements, and contract gaps.
  Pull requests that resolve a finding must update that row's `status` field.
- [v2a front-end stack](v2a-front-end-stack.md) documents the current package
  state and the target v2a stack boundary.
- [Wildside front-end roadmap](frontend-roadmap.md) is the implementation task
  catalogue and dependency map.
- [Wildside PWA design](wildside-pwa-design.md) documents the application
  shell, offline-first behaviour, routing, and platform requirements.
- [Wildside PWA data model](wildside-pwa-data-model.md) documents entity,
  outbox, offline bundle, and persistence contracts.
- [High-velocity accessibility-first component testing](high-velocity-accessibility-first-component-testing.md)
  documents the accessibility test strategy for component and browser tests.
- [Building accessible and responsive Progressive Web Applications](building-accessible-and-responsive-progressive-web-applications.md)
  documents PWA, responsive design, and Web Content Accessibility Guidelines
  (WCAG) expectations.
- [Semantic Tailwind with DaisyUI best practice](semantic-tailwind-with-daisyui-best-practice.md)
  and
  [Enforcing semantic Tailwind best practice](enforcing-semantic-tailwind-best-practice.md)
  document semantic styling and lint policy.
- [Frontend roadmap ExecPlan](execplans/frontend-roadmap.md) tracks overall
  roadmap execution, with phase-specific ExecPlans under `docs/execplans/`.

### Local setup

Use the repository Makefile entry points where possible. They keep Rust,
TypeScript, tokens, and documentation gates aligned:

```bash
make deps
make fmt
make lint
make docs-check
make audit
make test
```

`make audit` checks frontend and Rust dependencies. It expects Corepack to be
enabled so `pnpm` is available locally and in CI, and it requires `cargo-audit`
for the Rust dependency check.

The example-data seed registry encodes the decimal UTF-8 representation of a
seed using the EFF long word list from `diceware_wordlists`. Preserve the word
order and byte-to-radix conversion when changing its dependencies: existing
seed values must keep their generated names. The CLI does not need a general
compression library to generate these names.

The front-end package uses Bun-compatible workspace scripts, Vite `^7.3.8`,
React 19, React DOM 18, TanStack Query 5, Tailwind CSS `^3`, DaisyUI `^4`, Zod
3, TypeScript 5, Vitest `^4.1.12`, fast-check `^4.8.0` for property-based
tests, and Orval 8. Biome owns formatting and general lint; Oxlint applies the
pinned Unicorn and `ai-deslop` rule profiles to `frontend-pwa`. TanStack
Router, Radix UI, i18next, Fluent, MapLibre GL JS, Dexie, Tailwind CSS v4, and
DaisyUI v5 are target-stack items until a roadmap task adds them to
`frontend-pwa/package.json` and the lockfile.

### Build and preview workflow

Run front-end commands through workspace or Makefile targets unless debugging a
package-local failure:

```bash
make fe-build
make test-frontend
make lint-frontend
make typecheck
```

Package-local commands remain useful while iterating in `frontend-pwa/`:

```bash
bun run dev
bun run build
bun run preview
bun run test
```

Token generation runs before front-end development, build, and preview scripts
through package hooks. The source token package is `packages/tokens/`;
generated outputs are consumed by `frontend-pwa/tailwind.config.js` and
`frontend-pwa/src/index.css`.

Makefile targets are the canonical local and Continuous Integration (CI) entry
points. Package-local Bun commands are allowed for focused iteration, but a
change is not ready to commit until the relevant Makefile gates pass.

The repository's `rust-toolchain.toml` pins the dated nightly used by local and
CI builds. Its minimal profile installs `rustfmt`, Clippy, and `rust-analyzer`,
so editor analysis uses the same compiler toolchain as the repository gates.

### TypeDoc documentation gate

`make docs-check` is the zero-tolerance documentation gate for the repository's
JavaScript and TypeScript surfaces. It runs the root `docs:check` package
script and checks these workspaces in order:

- `frontend-pwa/src`, excluding generated Orval clients, declaration files,
  tests, and fixtures;
- `packages/types/src`, excluding declaration files and generated `dist`
  output; and
- the JavaScript under `packages/tokens/build`, `build-utils`, and `src/utils`,
  using `tsconfig.typedoc.json` with `allowJs` enabled and JavaScript type
  checking disabled.

Each workspace keeps its TypeDoc configuration beside its TypeScript
configuration. The gate requires every selected public declaration to be
documented, rejects a `{@link}` that resolves to nothing, rejects an unknown
block tag, which is usually a misspelled one, and uses `emit: "none"` so it
never writes documentation artefacts. Generated files must remain excluded
rather than receiving handwritten comments that would be overwritten.

TypeDoc 0.28.20 calls `minimatch.matchOne`, which `minimatch` 11 removed, so
`make docs-check` fails with `mini.matchOne is not a function` if `minimatch`
11 is forced onto it. The `typedoc>minimatch` pin in `pnpm.overrides` prevents
that, and issue #576 tracks its removal.

Three keys decide what fails, and each catches one thing:

| Key                        | What clearing it would admit                     |
| -------------------------- | ------------------------------------------------ |
| `validation.notDocumented` | An export with no doc comment.                   |
| `validation.invalidLink`   | A `{@link}` naming a symbol that does not exist. |
| `treatWarningsAsErrors`    | An unknown block tag.                            |

*Table 2: The TypeDoc keys that make the gate fail, and the defect each one
catches.*

`treatValidationWarningsAsErrors` is also set, but it is subsumed by
`treatWarningsAsErrors`, which promotes every warning rather than only the
validation ones. It stays because it carries the intent on its own if the
broader key is ever removed.

`requiredToBeDocumented` names the declaration kinds under the gate. The
TypeScript surfaces cover enums and their members, variables, functions,
classes, interfaces, properties, methods, accessors, and type aliases. The
tokens surface is JavaScript, so it omits the kinds that cannot appear there:
enums, enum members, interfaces, and type aliases. All three configurations
exclude private, protected, internal, and external declarations, so `@internal`
marks something the gate should ignore rather than something to document.

TypeDoc is pinned to an exact version in the root manifest and resolved to that
same version in both `pnpm-lock.yaml` and `bun.lock`. A caret range would let a
TypeDoc minor release change the gate's verdict without a reviewed commit.

#### Running the gate locally

```bash
make deps
make docs-check
```

`make deps` installs the workspace dependencies from the frozen lockfile;
`make docs-check` runs the three TypeDoc configurations in sequence and stops
at the first that reports a warning. A failing run names each undocumented
declaration and the file it lives in, so the output is the work list. The gate
also runs through `make all` and as an unconditional pull-request CI step, so
undocumented declarations cannot bypass the contributor workflow.

`tests/workflow_contracts/documentation_gate_test.py` pins the configuration:
the validation object compared whole, the declaration kinds each surface
requires, the entry points and exclusions, the exact TypeDoc pin and its
resolution in both lockfiles, and the `docs-check` target's `deps` prerequisite.

That proves the gate is configured, not that it catches anything.
`tests/workflow_contracts/documentation_gate_behaviour_test.py` runs the real
TypeDoc against each of the three surfaces' own configurations over a fixture,
overriding only the entry point, the TypeScript configuration and the project
name. All three are exercised rather than one representative, because they are
maintained separately: one can lose a key while the others keep it.

A documented fixture passes and writes no files; the three defects in the table
each fail with a diagnostic naming them; and clearing a key admits exactly its
own defect while the other two keep failing. That last part is what ties each
key to a defect rather than to an expectation of one.

#### Documenting an export

Write a JSDoc block immediately above the declaration. The configurations set
`commentStyle: "jsdoc"`, so only `/** ... */` blocks count; a `//` comment
above a declaration leaves it undocumented as far as the gate is concerned.

```ts
/** Runtime schema for a user record. */
export const UserSchema = z.object({
  /** Branded unique identifier for the user. */
  id: UserIdSchema,
  /** Human-readable name; trimmed and guaranteed non-empty by the schema. */
  displayName: z.string().trim().min(1),
});
```

Object properties and interface members are declaration kinds in their own
right, so each needs its own block rather than a single summary on the parent.
One sentence that says what the declaration is for is enough; the gate checks
for presence, not length. Where a declaration is genuinely not part of any
public surface, mark it `@internal` instead of writing a comment nobody reads.

### Architectural patterns

Front-end implementation follows the roadmap phase order:

- Phase 0 reconciles source documents, design tokens, and imported v2a lint
  policy before feature work expands.
- Phase 1 establishes the build spine, provider layout, route metadata, data
  validation boundary, local-first storage boundary, and accessibility gates.
- Phase 2 delivers catalogue-led onboarding and discovery.
- Phase 3 delivers route generation, map-led quick generation, and active
  navigation surfaces.
- Phase 4 delivers installability, offline bundles, safety preferences, and
  completion summaries.
- Phase 5 evaluates deferred product extensions such as entitlement, richer
  pagination, native wrappers, community features, and reporting.

Feature code should be grouped by product capability rather than by technical
layer. Route modules should own page-level composition, feature modules should
own user-facing behaviour, shared query hooks should own server-state access,
and durable offline writes should pass through the outbox boundary described in
`docs/wildside-pwa-data-model.md`.

### Shared API fetcher

`frontend-pwa/src/api/fetcher.ts` is the single boundary between the PWA and
the backend JSON API. Call it rather than `fetch` directly so request defaults,
body handling, and response validation stay consistent.

- `customFetch(input, init?)` sends the request and resolves with the validated
  `JsonValue` payload, or `undefined` when the response does not carry a JSON
  document. Only a JSON content type is parsed, so a successful response with a
  non-JSON or missing content type resolves to `undefined` even when it has a
  body; callers must not mistake that discarded content for an empty response.
  It serializes plain objects, arrays, and JSON scalar bodies, labels a string
  body as JSON only when it already parses as JSON, and forwards native
  `BodyInit` values unchanged. A `body: null` sends no body rather than JSON
  `null`; pass the string `'null'` to send an explicit JSON null. Cookies are
  sent because requests default to `credentials: 'include'`, and
  `Accept: application/json` is added unless the caller sets it. A JSON content
  type is added only when the body is JSON and the caller has not set one.
- Response bodies are validated before use. `204` and `205` responses, and
  bodies with an explicit zero `content-length`, resolve to `undefined`.
- Non-2xx responses reject with an `Error` naming the status and URL. Its
  `cause` carries the error detail: the JSON body when the response advertises
  JSON, otherwise the response text. An undecodable detail is omitted rather
  than masking the status.
- `customFetchParsed(input, schema, init?)` validates the payload with a Zod
  schema and resolves with the parsed value; a mismatch rejects.
- `customFetchParsedSafe(...)` returns Zod's safe-parse result instead, so
  callers can branch on schema failures while transport and non-2xx failures
  still reject.
- `customFetchOrval<ResponseType>(input, init?)` is the mutator that Orval's
  generated client calls. Orval emits a response type argument, so this adapter
  accepts one and delegates to `customFetch`; generated clients keep the same
  status and JSON validation. Handwritten code should call `customFetch`
  directly. `frontend-pwa/orval.config.cjs` names this export as the mutator
  and sets `override.fetch.includeHttpResponseReturnType` to `false`, so
  generated operations resolve to the bare body instead of an HTTP envelope
  that the adapter never returns.

The compile-time contract for these helpers is asserted by
`frontend-pwa/src/api/fetcher.type-contract.ts`, which `make typecheck`
compiles. Runtime behaviour is covered by unit tests and by
`fetcher.behaviour.test.ts`, which drives a real HTTP server rather than a
`fetch` mock.

#### Bounded fetch diagnostics

`frontend-pwa/src/api/diagnostics.ts` is the observation seam for that
boundary. The fetcher emits one `request` event when a logical request starts
and one `response` or `failure` event when the transport step ends. When
`customFetchParsed` or `customFetchParsedSafe` rejects a payload it emits one
further `failure` event with the `schema` category after the `response` event,
so a sink must count terminal events by kind and category rather than assuming
one per request. `setFetchDiagnostics(sink)` installs the application-wide
receiver; with no sink installed the fetcher behaves exactly as before.

An event carries only bounded fields: the method, a route template, whole
milliseconds elapsed, the status class (`2xx`, `5xx`), a failure category
(`transport`, `http`, `json`, or `schema`), and the backend `trace-id` header
when present. It never carries the URL, query string, body, credential, or a
free-form error message.

Every one of those fields is bounded at the seam rather than trusted. The
method is reduced to a known HTTP verb, or `OTHER` for anything else, so a
caller cannot choose a metric label. The route template must fit one of the
declared templates in `diagnostics.ts`, which mirror the paths in
`spec/openapi.json`; a `:id` position accepts exactly one segment, so
`/api/v1/users/alice@example.com` reports as `/api/v1/users/:id` while an
unlisted path reports the single `/unknown` fallback. Nothing is derived by
masking, so the set of labels a consumer can ever see is finite and reviewable;
add a template to `diagnostics.ts` when the API gains a route.
`diagnostics.test.ts` fails when a path in the OpenAPI document has no
template. The `trace-id` header is retained only when it is 128 characters or
fewer and contains nothing but letters, digits, `_`, `.`, `:`, and `-`; an
over-long or malformed value is discarded rather than truncated, because a
shortened identifier would no longer match the backend's records.

Duration is measured when an event is emitted, so each event covers the phase
it actually spans rather than a fixed portion of the request. A `response`
event follows a completed body read, and a `json` failure event follows the
read that failed, so both include body consumption. An `http` failure event is
emitted before the error body is parsed, so it stops at the response headers
and does not include reading or formatting that body. Caller-schema validation
runs after the `response` event has already been emitted, so validation time
appears only in the `schema` failure event; that event also carries the same
status class and trace identifier as the response it rejected, which pairs it
with that response's completion event for one logical operation. A
caller-initiated abort, recognized from the caller's signal and its abort
reason, is not reported as a `transport` or `json` failure, because the caller
chose to cancel the request; a timeout is still reported.

Timing reads go through an injectable clock. `setFetchClock(clock)` installs a
`() => number` millisecond source, `fetchClockNow()` reads it, and
`setFetchClock()` with no argument restores the platform `performance.now`. A
test installs a controlled clock and advances it from inside a stubbed body
read, so it can assert that a duration covers body consumption rather than only
the transport step; production code never sets the clock.

`customFetch`, `customFetchParsed`, and `customFetchParsedSafe` all report
through this seam; `customFetchOrval` reports via `customFetch`. A sink fault
is swallowed, because diagnostics must not change the outcome of a request.

`frontend-pwa/src/api/fetch-metrics.ts` is the bounded consumer.
`createFetchMetrics()` accumulates request counts, counts per failure category,
and latency aggregates per operation template, and keeps the fifty most recent
events for tracing. Trace identifiers stay in that recent buffer and never
become metric labels. `frontend-pwa/src/Main.tsx` installs the consumer,
publishes a snapshot accessor as `__wildsideFetchMetrics` for devtools, and
sends failure events to `reportError` so the browser's global error pipeline
observes them. Booting is exported as `boot(document)`, which resolves `#root`
through `requireRootElement` and fails loudly when the document has none; the
module calls it once at import, so the guard is testable without a live DOM.
The PWA has no telemetry destination yet; a future exporter replaces that
composition without touching the fetcher. Contracts are covered by
`diagnostics.test.ts`, the fetcher-side events by
`fetcher.diagnostics.test.ts`, and the consumer by `fetch-metrics.test.ts`. The
entrypoint wiring is exercised by `main.test.ts`, which mocks the React root,
the query client, and the application component, imports `Main` once, and
asserts the mount, the published accessor, the failure report, and the
missing-root guard. It emits through the real diagnostics seam rather than
mocking it, so the test also proves that `Main` installed a sink on the same
metrics instance it published. The consumer's contract is additionally checked
by `fetch-metrics.property.test.ts`, which generates random event sequences and
compares the consumer against an independent fold of the documented rules after
every event, including the operation and recent-buffer bounds. A second
property generates more operations than the admission bound can hold, so each
run provably crosses it, and then checks that an operation admitted before the
bound keeps accumulating.

Client spans are the tracing half of the same boundary.
`frontend-pwa/src/api/tracing.ts` starts one span per logical request and ends
it exactly once on every exit path: `ok` when the response was read, `error`
for a transport, HTTP, or decoding fault, and `cancelled` when the caller
aborted, matching the diagnostics rule that a deliberate cancellation is not a
fault. A span carries only the declared route template, the bounded method, the
status class, the bounded `trace-id`, and its start and duration readings from
the same injectable clock, so it cannot add request data the diagnostics seam
has not already bounded. A caller-schema rejection happens after the span has
ended, because that validation is application work rather than a network
crossing; the schema failure event still records it.

`frontend-pwa/src/api/span-log.ts` is the bounded consumer. `createSpanLog()`
retains the hundred most recent spans, discards the oldest beyond that, and
returns copies from `snapshot()`. `frontend-pwa/src/Main.tsx` installs its sink
and publishes `__wildsideClientSpans` for devtools, so the composition can be
replaced by a real exporter later without touching the fetcher. A sink fault is
swallowed, and ending a span twice is ignored so one request yields one span.
Contracts are covered by `tracing.test.ts`, `span-log.test.ts`, and
`fetcher.tracing.test.ts`.

### Quality gates

Documentation-only front-end planning changes must pass:

```bash
make fmt
make markdownlint
```

Changes that touch Mermaid diagrams must also pass:

```bash
make nixie
```

Nixie and its Merman rendering backend are required work-system tools. Install
the pinned versions before running the Mermaid gate:

```bash
uv tool install --python 3.14 "nixie-cli==1.1.0"
cargo binstall --locked merman-cli@0.7.0
```

The Nixie package provides the `nixie` command, while the Merman package
provides `merman-cli`. Continuous integration installs both tools before its
first call to `make nixie`.

Neither `make nixie` nor the separate ER-snapshot command
(`backend/src/bin/er_snapshots.rs`) needs a browser. Both render through
`merman-cli`: Nixie drives it through its Merman backend, and the ER snapshot
command invokes it directly, so the pinned `merman-cli` installation above is
the only prerequisite. No Puppeteer cache is primed and no browser download is
attempted; the repository resolves neither Puppeteer nor Mermaid CLI.

The Rust suite needs the same tool.
`the_default_renderer_renders_an_er_diagram_to_svg` in
`backend/src/er_snapshots_tests.rs` renders a two-table `erDiagram` through
`CommandMermaidRenderer::default()`, so the lane that runs the Rust tests must
install `merman-cli`. Continuous integration's `coverage` job does that with
the same pinned `install-nixie` action the build job uses, and the
`coverage-upload` job in `coverage-main.yml`, which repeats the suite on a push
to `main`, installs it too, and
`tests/workflow_contracts/nixie_toolchain_test.py` holds the installer, its
pinned versions, and its position before the suite. The test fails rather than
skips when `CI` is set and the tool is missing, so a dropped install is a red
build instead of a silent loss of coverage; on a developer machine without
`merman-cli` it prints `SKIP-TEST-RENDERER` and passes.

Code changes under `frontend-pwa/` or `packages/tokens/` must pass the relevant
front-end gates plus the repository-wide commit gates:

```bash
make check-fmt
make lint
make docs-check
make audit
make test
```

When a phase introduces a new lint, accessibility, Playwright, or semantic CSS
gate, update this guide and the corresponding phase ExecPlan under
`docs/execplans/` in the same change.

### Pinned front-end tool versions

`make check-fmt` and `make lint` run Biome through `BIOME_VERSION` (currently
`2.5.1`; `2.4.13` aborts with a native stack overflow on the repository's
TypeScript), not through whatever `biome` the `PATH` happens to hold. Formatter
output is not upward-compatible across Biome releases: code shaped by `2.5.1`
is reported as unformatted by `2.4.13` and vice versa, so preferring a `PATH`
binary makes local checks fail on files that CI, which resolves the pin,
accepts. The `biome_cmd` macro in the `Makefile` selects the pinned version and
falls back to `bun x --package=@biomejs/biome@$(BIOME_VERSION)` when no
matching binary is installed. The fallback needs network access the first time;
later runs reuse the Bun cache. Bump `BIOME_VERSION` and the formatter in the
same change, then reformat the whole front end so the diff shows only the
version's real effects.

### Dependency audit helper modules

The JavaScript dependency-audit flow is split by responsibility:

- `security/audit-utils.js` is the orchestration surface used by package
  scripts. It exports `runAuditJson(auditIo?)` and
  `collectAdvisories(auditJson)`, and re-exports the lower-level package-data
  and reporting helpers.
- `security/audit-package-data.js` owns pure JSON parsing, `pnpm ls` package
  tree handling, installed-version maps, and npm bulk-advisory normalization.
  Its public helpers are `parseJsonOutput(payloadText, commandLabel, options?)`,
  `loadPackageTrees(auditIo, assertCompletedProcess)`,
  `buildVersionMap(packageTrees)`,
  `collectInstalledPackageVersions(auditIo, assertCompletedProcess)`, and
  `normalizeBulkAdvisories(bulkPayload)`.
- `security/audit-reporting.js` owns advisory partitioning and stderr output.
  Its public helpers are `partitionAdvisoriesById(advisories, allowedIds)` and
  `reportUnexpectedAdvisories(unexpected, heading, reportingIo = defaultReportingIo)`.
  The optional `reportingIo` adapter must expose an `error(...args)` method;
  pass a custom adapter in tests to capture output without writing to stderr.
  When omitted, `defaultReportingIo` delegates to `console.error`.
- `security/audit-exception-policy.js` owns exception-ledger date policy. Its
  public helper is `assertNoExpired(entries, currentDate?, policyIo?)`.
- `security/validate-audit.js` applies repository policy to the parsed audit
  results and the exception ledger.

Effectful audit helpers must receive external dependencies through the
`auditIo` adapter rather than reading process state directly. The default
adapter wraps `spawnSync`, `execFileSync`, `fetch`, timers, and `getEnv(name)`;
tests should inject an adapter with the same methods when they need to control
command results, registry configuration, network responses, or timeout
behaviour.

## Embedded PostgreSQL integration tests

Backend integration and behavioural suites that require PostgreSQL use
`pgtestkit` 0.9.1 and the shared helpers under `backend/tests/support/`:

- `pgtestkit::fixtures::shared_cluster_handle()` provisions one shared
  embedded PostgreSQL cluster handle per test process. The library registers
  the process-exit shutdown hook and bounds its own retry and setup locking.
  Under `cargo nextest`, each test runs in its own process, so a failed shared
  cluster bootstrap is cached only in that test's process; the vendored users'
  guide's statement about a whole test binary applies to shared-process runners
  such as `libtest` (see the
  [provenance errata](pgtestkit-v0-9-0-provenance.md#errata-for-upstream-documentation)).
- `embedded_postgres::provision_template_database()` creates a per-test
  temporary database cloned from a migration-backed template through
  `ClusterHandle::ensure_template_exists` and
  `temporary_database_from_template`. The template name embeds the first eight
  characters of `pgtestkit::test_support::hash_directory`'s digest of
  `backend/migrations`, so a migration change selects a new template.
- `embedded_postgres_blocking::run_blocking_postgres()` is the one shared
  wrapper that runs blocking database and template helpers through
  `tokio::task::spawn_blocking`. Async tests call blocking `pgtestkit` helpers
  only through it until upstream async equivalents land (upstream issue #515).

There is no cluster-skip policy. A cluster setup failure fails the test; every
test helper returns `Result` or panics with the bootstrap error rather than
converting the failure into a skip. `backend/tests/er_snapshots_cli.rs` runs
the compiled `er-snapshots` executable against its own embedded cluster with
the same fail-closed expectation.

This strategy is the default because it keeps test runtime low while preserving
database-level isolation. Only use direct per-test cluster construction when a
suite truly needs cluster-level isolation (for example, server-wide settings or
lifecycle-specific assertions): `pgtestkit::TestCluster::new()` or
`TestCluster::new_split()` gives a cluster whose guard is not `Send`, so it can
be used synchronously or on one task.

With a derived root and no explicit data directory, `pgtestkit` 0.9.1 gives
each test cluster its own directory (`<root>/data/<pid>-<nanos>-<counter>/`),
password file and lock. Linux derives a root by default. On macOS and Windows,
tests without a configured root use the upstream default data directory. For
concurrent tests, set `PG_EMBED_ROOT` or configure `embed_root` and leave both
`PG_DATA_DIR` and `data_dir` unset. An explicit data directory selects a fixed
path and uses `<install>/.pgpass`.

For a test cluster with a library-allocated slot on Linux, the orphan watcher
uses `setsid` and `flock` to stop the server after its owner dies. If either
tool is missing (as on macOS) or `PG_EMBED_ORPHAN_WATCHER=off` is set, the
watcher does not start. An orphan can survive until a later bootstrap sweeps
the same root. An explicit `PG_DATA_DIR` or `data_dir` bypasses both the slot
watcher and the sweep. If the owner dies, the server may require a manual
shutdown.

Each lifecycle requires an executable `pg_worker`. Test support never mutates
the process environment.

There is no repository-side time-zone repair. `pgtestkit` 0.9.1 skips with a
warning and repairs a binary-cache entry written by releases 0.4.0–0.6.3 that
lacks `share/timezone/UTC` or `Etc/UTC`, without any action. An installation
directory in that state with no good cache entry to overwrite it is refused
with an error naming the directory; follow the 0.9.1 upgrade note's precautions
before deleting it: stop any server using the directory, move out retained data
and update `PG_DATA_DIR`, and preserve any password in `<install>/.pgpass` or
supply `PG_PASSWORD`. A tree that cannot be read is not called stale; the
bootstrap reports the I/O error, and the remedy is to fix access to it rather
than delete it. Preserve cluster data directories.

### pgtestkit 0.9.1 usage rules

- Keep the `pgtestkit` requirement pinned to the lockfile version and let
  `make prepare-pg-worker` supply an executable sibling `pg_worker`. The recipe
  cannot verify that the worker matches the setup binary's version.
- Keep `PG_TEST_BACKEND` at `postgresql_embedded` or unset. Other values are
  rejected by `pgtestkit` rather than silently falling back.
- Prefer `shared_cluster_handle()` plus template cloning for test isolation.
  Use `ensure_template_exists` with a content-hashed template name rather than
  creating templates by hand.
- Use `CleanupMode::None` only for explicit debugging sessions where retained
  files are required; keep deterministic cleanup defaults for normal runs.
- Do not re-implement shutdown, locking, password reuse or timezone repair in
  test support. Report defects upstream instead.

### Embedded PostgreSQL CI bootstrap stability

Continuous Integration (CI) warms the PostgreSQL binary cache with
`scripts/warm-pg-embedded-cache.sh` before running `cargo nextest`. Keep this
warm-up step ahead of every step that executes the Rust suite. Since 2026-09-17
there are three: the `Generate Rust coverage` step in `ci.yml`'s `coverage`
job, the one in `coverage-main.yml`, and `ci.yml`'s `build` job `Rust tests`
step on the Dependabot lane, which consumes the warm-up guarded by the same
`github.actor == 'dependabot[bot]'` condition. It turns PostgreSQL binary
acquisition into a short, explicit CI step instead of letting the first
integration test perform a cold download inside cluster bootstrap.

The warm cache layout is unchanged from the old harness (see the
[migration guide](pgtestkit-v0-9-0-migration-guide.md)); the script itself is
scheduled for replacement in issue #675, which upstream issue #519 blocks.
Until then do not extend the script or the cache paths; the CI cache steps keep
restoring `~/.theseus/postgresql` and `~/.cache/pg-embedded/binaries`. Do not
co-locate those paths inside the Cargo registry/cache archive: Cargo dependency
updates and `Cargo.lock` churn would evict the PostgreSQL binary cache and
force a fresh download during unrelated test changes.

The warm-up step pins:

- `POSTGRESQL_VERSION="=16.10.0"` so archive resolution does not need wildcard
  release discovery. `.cargo/config.toml` pins `PG_VERSION_REQ` to the same
  version for direct Cargo runs.
- `POSTGRESQL_RELEASES_URL=https://github.com/theseus-rs/postgresql-binaries`
  so the binary source cannot drift when crate defaults change.
- `GITHUB_TOKEN` so GitHub release requests use the Actions token and avoid
  anonymous rate limits.

Keep PostgreSQL-backed nextest binaries in the `pg-embed` test group in
`.config/nextest.toml`. The group bounds concurrency (`max-threads = 4`) rather
than serializing. With the per-cluster layout described above, locks and
serialized shared setup let several test processes run in parallel without
sharing a mutable cluster directory. On the adoption host, the full `pg-embed`
group took 290.5 s for 266 tests with `max-threads = 4` (272.2 s for the
preceding 265-test run) versus 1090.8 s serialized for 265 tests; four
concurrent clusters peaked at 184.4 MiB PostgreSQL RSS and 303.2 MiB
process-tree RSS in the 266-test run. After the review round added
`er_snapshots_cli`, the final 31-binary group passed 268 tests in 278.3 s with
peak 184.3 MiB PostgreSQL RSS and 291.5 MiB process-tree RSS. After moving
aside the stale cross-project `/var/tmp/pg-embed-1000` state identified in
issue #420, the retired harness ran the full suite unprivileged
(`2842 passed, 4 skipped` in 1251.3 s nextest; repeat 1294.4 s) and its
serialized `pg-embed` group summed to 1114.7 s for 1309 cases, 1126 of which
were duplicated support-module tests. The suites have different test membership
and concurrency, so whole-suite timings are not a like-for-like comparison; the
adoption postmortem records the methodology, environment and limitations (added
alongside the adoption change). `make test-rust` does not default
`NEXTEST_TEST_THREADS`; callers can still set it to cap the whole run.

If CI reports `error decoding response body`, treat it as a likely download
stall or timeout from `reqwest` rather than as JSON/body corruption. Check the
`Restore PostgreSQL embedded binaries` and
`Warm PostgreSQL embedded binary cache` steps first, then verify that the
failing suite step is still exporting `PG_EMBEDDED_WORKER`, `GITHUB_TOKEN`,
`PG_TEST_BACKEND`, `PG_PASSWORD`, `POSTGRESQL_VERSION` and
`POSTGRESQL_RELEASES_URL`. That step is `Generate Rust coverage` on a coverage
lane and `Rust tests` on the Dependabot lane; both carry the same six
variables, so a failure in either points at the same block.

## Rust behavioural tests with `rstest-bdd` v0.5.0

### Dependency contract

Behavioural suites pin `rstest-bdd` and macros to `0.5.0` in dev-dependencies.
The macros use strict compile-time validation:

```toml
[dev-dependencies]
rstest-bdd = "0.5.0"
rstest-bdd-macros = { version = "0.5.0", features = ["strict-compile-time-validation"] }
```

This enforces step and scenario consistency during compilation and prevents
feature files drifting away from local step definitions.

### Scenario binding conventions

Keep scenario fixture parameter names aligned with step fixture names. In this
repository, many suites use `world` as the shared fixture key.

Use explicit no-op bindings in scenario functions:

```rust
#[scenario(path = "tests/features/example.feature")]
fn example_scenario(world: ExampleWorld) {
    drop(world);
}
```

`drop(world);` is intentional. It preserves fixture-key compatibility for step
injection while keeping warning gates green under `RUSTFLAGS="-D warnings"`.

### State isolation model

Scenario state is isolated by default:

- Prefer per-scenario fixtures and `ScenarioState` data structures.
- Use `Slot<T>` from `rstest-bdd` to hold optional or late-bound values within
  one scenario.
- Use `rstest`'s `#[once]` fixture attribute only for expensive, effectively
  read-only infrastructure.
- Do not rely on scenario execution order or cross-scenario mutable state.

### Async step guidance

`rstest-bdd` v0.5.0 supports async step definitions. In this repository:

- Prefer synchronous step functions when the harness already owns a runtime and
  deterministic execution is more important than style changes.
- Use async steps when they materially reduce adapters/wrappers and do not
  create nested runtime issues.
- If a synchronous scenario must run async-only work, rely on `rstest-bdd`'s
  per-step Tokio current-thread fallback for async-only steps in synchronous
  scenarios rather than creating nested Tokio runtimes manually.

### Where behavioural tests live

- Backend scenarios and steps:
  - Feature files: `backend/tests/features/`
  - Scenario bindings: `backend/tests/*_bdd.rs`
  - Shared BDD helpers: `backend/tests/support/`
- Example-data scenarios and steps:
  - Feature files: `crates/example-data/tests/features/`
  - Scenario bindings: `crates/example-data/tests/*_bdd.rs`
- Shared workspace crate scenarios and steps:
  - Feature files: `backend/crates/<crate>/tests/features/`
  - Scenario bindings: `backend/crates/<crate>/tests/*_bdd.rs`
  - Shared fixtures: `backend/crates/<crate>/tests/common.rs`

### Test-support module wiring

Backend integration binaries compile as separate crates, so shared helpers under
`backend/tests/support/` are wired in per binary rather than linked once.
Three pieces cooperate here:

- **`declare_test_support!`** (`backend/tests/support/entrypoint.rs`) is a
  bang macro each binary invokes after `include!("support/entrypoint.rs")`. It
  expands to a `mod support { … }` that re-exports the shared helpers and pulls
  in only the named support submodules, for example:

  ```rust
  include!("support/entrypoint.rs");
  declare_test_support!(embedded_postgres);
  ```

  Each `@module` arm maps a name to a `#[path]`-included file, so a binary
  compiles only the support code it lists. Referencing an unregistered module
  name fails during macro expansion rather than expanding to nothing.

- **`postgres_error` marker** is opt-in. Declaring it in
  `declare_test_support!` exposes `format_postgres_error` from
  `backend/tests/support/mod.rs` to the binary, for example:

  ```rust
  declare_test_support!(embedded_postgres, postgres_error);
  ```

  Binaries that never format a PostgreSQL error must not declare the marker, so
  unused-import and dead-code warnings stay absent without lint suppressions.
  See the marker comment in
  [`entrypoint.rs`](../backend/tests/support/entrypoint.rs#L29).

- **`trybuild-tests` feature** (`backend/Cargo.toml`) gates the crate's
  compile-fail coverage: `backend/tests/declare_test_support_compile_fail.rs`
  asserts an unknown `@module` name produces a clear diagnostic, and
  `backend/tests/sha2_digest_formatting_compile_fail.rs` pins the `sha2` 0.11
  API break (see
  [cryptographic digest formatting](#cryptographic-digest-formatting)). The
  feature is off by default, so ordinary `cargo test` stays fast; `make test`
  and CI enable it via `--all-features`. Fixture `.stderr` files are blessed
  against the pinned toolchain in `rust-toolchain.toml`; re-bless with
  `TRYBUILD=overwrite cargo test -p backend --features trybuild-tests` after a
  deliberate toolchain bump. `backend/tests/retry_const_api_ui.rs` is the third
  suite. It requires the same feature, compiles
  `tests/support/ui/retry_const_api_const_context.rs` as a passing fixture, and
  requires `tests/support/ui/jitter_sample_private_constructor.rs` to fail with
  the committed `.stderr`. `backend/tests/pagination_labels_compile_fail.rs` is
  the fourth suite: its fixtures prove the pagination label enums reject
  free-form strings and any variant outside the declared vocabulary. Nextest
  never runs any of these binaries: `test-rust` and the CI `build` job exclude
  each by name in full, because the explicit compile-fail step is the only
  place these suites execute. Add a new compile-fail suite to both the
  exclusion expression and that step; a pattern in place of the enumerated list
  would silently absorb a suite and run it nowhere.

- **Shared embedded-PostgreSQL helpers** live in
  `backend/tests/support/embedded_postgres.rs`. The module creates and migrates
  the template through `pgtestkit::ClusterHandle::ensure_template_exists` and
  clones a `TemporaryDatabase` per test. Suites that need to simulate schema
  loss or call blocking helpers from async tests opt into
  `embedded_postgres_schema::drop_users_table()` and
  `embedded_postgres_blocking::run_blocking_postgres()` respectively, keeping
  each helper out of binaries that do not use it. The retired
  `atexit_cleanup.rs`, `stable_cluster_env.rs`, `password_state*.rs`,
  `postgres_timezone.rs` and `cluster_skip.rs` modules are gone; their
  responsibilities belong to `pgtestkit` 0.9.1 or failed closed.
- **Embedded PostgreSQL settings are composed by the runner**, not by test
  code. `.cargo/config.toml` supplies non-forcing defaults for `PG_VERSION_REQ`
  and `POSTGRESQL_RELEASES_URL` on direct Cargo runs from the workspace root or
  a member directory. It deliberately does not set `PG_PASSWORD`: Cargo applies
  this file to every command, including the non-test cluster initializer, which
  must receive an explicit operator-supplied secret. Make and CI set the
  disposable test-cluster password for test runs. The `PG_VERSION_REQ` default
  pins the test server to `=16.10.0`, matching the warmed archive version and
  the repository's PostgreSQL baseline; a fresh 16.10.0 extraction passed both
  raw and Diesel `SET TIME ZONE 'UTC'` checks even though the archive has no
  `share/timezone/UTC` or `UCT` directory. Explicit parent environment values
  take precedence. Make exports the password and release URL defaults only
  within the `test-rust` target scope. In CI, each step that runs the suite
  sets them in its `env:` block. These are the coverage steps in `ci.yml` and
  `coverage-main.yml`, plus `ci.yml`'s guarded `Rust tests` step, which is the
  Dependabot lane's only backend run and so the only producer of those values
  on a Dependabot pull request. `backend/tests/environment_policy_contract.rs`
  fails if the Make recipe stops doing so, and
  `tests/workflow_contracts/embedded_postgres_env_test.py` fails if any of
  those steps does.
- **Direct Cargo integration-test runs need an explicit test password.** Cargo
  supplies the pinned test-server version and release mirror before launching
  test processes, including scratch integration targets and Nextest. Run
  `make prepare-pg-worker` once, then launch the desired target with the
  disposable test-cluster password. With the root below and no explicit data
  directory, `pgtestkit` 0.9.1 derives a per-cluster data directory
  (`<root>/data/<pid>-<nanos>-<counter>/`) with its own lock and password file,
  so separate test processes can share one root without racing on a single
  cluster directory:

  ```sh
  pg_test_root="$(mktemp -d /var/tmp/wildside-pg.XXXXXX)"
  mkdir -p "$pg_test_root/tmp"
  PG_PASSWORD="${PG_PASSWORD:-wildside_embedded_test}" \
  POSTGRESQL_RELEASES_URL="${POSTGRESQL_RELEASES_URL:-https://github.com/theseus-rs/postgresql-binaries}" \
  PG_EMBEDDED_WORKER="$PWD/target/pg_worker" \
  PG_EMBED_ROOT="$pg_test_root/embed" \
  TMPDIR="$pg_test_root/tmp" \
    cargo test -p backend --test TEST_TARGET -- --nocapture
  ```

  Replace `TEST_TARGET` with the integration-test target. The worker path above
  assumes the workspace root. Keep the task-owned root until its test and
  PostgreSQL processes have exited, then remove it if it is no longer needed.
  Use this test-only password only for disposable embedded test clusters; the
  [pgtestkit v0.9.0 users' guide](pgtestkit-users-guide.md) requires a strong
  secret for non-test use. Explicit `PG_PASSWORD`, `PG_VERSION_REQ`, and
  `POSTGRESQL_RELEASES_URL` values remain supported. Cargo discovers workspace
  configuration from the current directory and its ancestors; invoking it from
  elsewhere with `--manifest-path` alone does not load the version and mirror
  defaults. Supply the environment explicitly in that case or when invoking a
  test binary directly.

  With no base root configured, `pgtestkit` derives its install and data
  directories under `/var/tmp/pg-embed-<uid>` on Linux, a per-user tree shared
  with other projects on the host. Set `PG_EMBED_ROOT` (or `PG_DATA_DIR` and
  `PG_RUNTIME_DIR`) to project-specific paths when several projects share a
  host. `pgtestkit` owns password reuse and stale-file handling for its derived
  roots: a password stored in `<root>/data/<name>.pgpass` or
  `<install>/.pgpass` is reused for an existing cluster, and an explicit
  `PG_PASSWORD` overrides the stored value. The retired local
  stable-environment repair is gone; report a data-directory diagnosis defect
  upstream (issue #518) rather than adding it back here. The environment policy
  contract tests guard the Makefile password and all non-forcing defaults.

## Environment seams

No code outside a composition root may read or write the process environment.
`clippy.toml` disallows `std::env::var`, `var_os`, `vars`, `vars_os`,
`set_var`, and `remove_var`, and also `set_current_dir`, which changes the
whole process's working directory (pass the directory in, or use
`Command::current_dir` for a child process). `clippy::disallowed_methods` is
denied, so `make lint-clippy` turns any such call into a build failure across
`--workspace --all-targets --all-features`.

The rule exists for two reasons. Ambient reads couple pure logic to a
process-global that a test cannot vary, and environment *writes* are unsound
once another thread exists, so any test that performs one has to serialize the
suite behind a lock or an ordering rule. That serialization is paid by every
run and costs continuous-integration throughput.

### Choosing a seam

Use the smallest shape that fits the boundary:

| Boundary                                      | Seam                                       | Example                                                   |
| --------------------------------------------- | ------------------------------------------ | --------------------------------------------------------- |
| One setting, one consumer                     | Pass the value                             | `resolve_database_url` in `backend/src/bin/ingest_osm.rs` |
| A few names, one module                       | `impl Fn(&str) -> Option<String>` reader   | `bind_addr` in `backend/src/main.rs`                      |
| Mocked across many tests, or expected to grow | A trait plus a tiny process-backed adapter | `SessionEnv`/`DefaultEnv`, `IdempotencyEnv`               |
| A spawned process                             | `Command::env_clear`, `env`, `env_remove`  | subprocess tests                                          |

*Seam shapes, and the boundary each one fits.*

Environment loading belongs in an adapter, never in `backend/src/domain`.
`backend/src/config/` holds the process-configuration adapters: each module
owns the variable names it reads, the parsing of their string values, and one
reader that application composition injects.

### The composition-root exception

A direct read may remain only at a genuine composition root. There are three: a
binary's `main` path; the single reader a test binary composes its support tree
with; and the one process-backed adapter behind an environment trait, such as
`DefaultEnv` or `DefaultIdempotencyEnv`, which application composition injects
and which domain and service code never reach for directly. Each must carry an
item-scoped attribute naming why:

```rust
#[expect(
    clippy::disallowed_methods,
    reason = "composition root: the binary reads its own process environment \
              once and injects the reader into the helpers below"
)]
fn process_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}
```

Use `expect`, never `allow`. An `expect` that stops firing is itself a warning,
so a site that later migrates off the ambient read cleans up its own exception.
An `#[allow]` would silence the call permanently, which is why `backend` and
`architecture-lint` deny `clippy::allow_attributes` and
`clippy::allow_attributes_without_reason` alongside the policy. Do not widen an
exception to a module, and do not let one spread into domain or service code.

### User state composition

`backend/src/server/state_builders/user_state.rs` owns the users HTTP state
assembly extracted from `state_builders.rs`. `UserStatePortsBundle` groups the
service ports that state needs: login, users query, profile, interests,
preferences, preferences query, and route annotations and query.
`compose_user_state_ports` builds the bundle from configuration and the
selected adapters, taking the pagination-error recorder because the Diesel
adapters report pagination failures through it. The parent
`build_http_state_with_metrics` composes that bundle and wires the pagination
page recorder separately through `HttpStateExtraPorts`. Keep new user-state
dependencies in this module rather than growing `state_builders.rs`.

### Moved idempotency configuration API

Environment loading for idempotency left the domain layer in the change that
introduced this policy. Callers of the old paths move as follows:

| Removed from `backend::domain::idempotency` | Replacement                                                                |
| ------------------------------------------- | -------------------------------------------------------------------------- |
| `IdempotencyConfig::from_env()`             | `config::idempotency::idempotency_config_from_env(&DefaultIdempotencyEnv)` |
| `IdempotencyConfig::from_env_with(&env)`    | `config::idempotency::idempotency_config_from_env(&env)`                   |
| `IdempotencyEnv`                            | `backend::config::idempotency::IdempotencyEnv`                             |
| `DefaultIdempotencyEnv`                     | `backend::config::idempotency::DefaultIdempotencyEnv`                      |
| `IDEMPOTENCY_TTL_HOURS_ENV`                 | `backend::config::idempotency::IDEMPOTENCY_TTL_HOURS_ENV`                  |

*Idempotency configuration API migration map.*

`IdempotencyConfig` stays in the domain and keeps `default()`, `with_ttl`, and
`ttl()`. It gains `from_ttl_hours(Option<u64>)`, which applies the default and
the one-hour to ten-year clamp to an already-parsed value; the adapter does the
string parsing. `IDEMPOTENCY_TTL_HOURS` itself is unchanged: absent,
non-numeric, and out-of-range values behave exactly as before.

### Tests

Tests never mutate the parent process. Where a value has to reach a third-party
library that reads the environment itself, the runner supplies it — see the
`test-rust` recipe in the `Makefile` and the `env:` blocks of the CI test and
coverage steps. Nothing in `backend/tests/` needs a process-wide environment
lock, and no nextest group exists to protect environment state.

`docs/adrs/adr-0002-environment-seam-taxonomy.md` records the decision and the
full list of sanctioned roots. Three contract targets guard the mechanism:
`backend/tests/environment_policy_contract.rs` asserts what the repository
declares, `backend/tests/environment_policy_lint.rs` runs `clippy-driver` over
probe sources to prove those declarations actually fire, and
`backend/tests/environment_policy_source_scan.rs` parses every workspace source
and rejects any `allow` of the policy's lint. Add a probe to the second when
the policy grows an entry.

Never suppress the policy with `allow`, in any of its forms. A crate-level
`#![allow(clippy::disallowed_methods)]` disarms the lint for a whole crate, and
`clippy::allow_attributes` does not fire on an inner attribute, so nothing else
would notice. Naming the lint is not the only route: Clippy places
`disallowed_methods` in the `style` group, so `clippy::style`, the wider
`clippy::all`, and `warnings` each switch it off just as effectively, and any
of them nested in a `cfg_attr` is honoured too. The source scan rejects all of
them, wherever the attribute sits, and it protects the guard as well as the
policy: `clippy::allow_attributes` and its companion live in the `restriction`
group, so allowing that group would let an `allow` stand in for an `expect`
unnoticed. Use an item-scoped `#[expect(..., reason = "...")]` at a composition
root instead: it warns once the site no longer needs it, where `allow` stays
silent forever.

An `expect` earns that exemption only while it is item-scoped. A crate-level
`#![expect(clippy::disallowed_methods)]` suppresses every prohibited call in
the crate and is fulfilled by the first one, so it never warns either; the scan
reports it. The scan also normalizes raw identifiers, since
`#![allow(clippy::r#style)]` names the same lint, and walks macro token streams
to any depth, since a `macro_rules!` arm expanding to a module with an inner
`allow` is invisible to both the syntax tree and Clippy's guard.

Two further routes were measured on 2026-09-14 and are closed. A `macro_rules!`
arm writing `#[$attribute]` over a prohibited call, invoked as
`forward!(allow(clippy::disallowed_methods))`, silences that call while neither
half is a suppression on its own; the invocation's argument names the lint, so
that is what the scan judges, and only when the lint is a protected one, which
leaves ordinary attribute-forwarding macros untouched. And `include!` makes
rustc parse its target as Rust whatever the extension, so an `allow` inside an
included `.rs.txt` takes effect unseen. An `include!` is therefore a finding
unless its target is a single string literal naming a file the scan already
reads. Two details make that test mean what it says. The literal's decoded
value is what is judged, not how it is written, so `r"support/entrypoint.rs"`
and `"support/entrypoint\x2Ers"` are the same target and neither is a finding.
And its extension is compared through the same `SOURCE_EXTENSION` constant the
workspace traversal selects sources with, rather than by matching the text
`.rs`, because those two disagree on `include!(".rs")`: the text ends with
`.rs`, but a bare extension is a file stem with no extension at all, so the
traversal would never collect it and the included source would go unread. A
third detail followed: the extension alone says nothing about where the file
sits, so the target is resolved against the file that includes it and required
to land inside the scanned roots. The resolution is by text, with no filesystem
call. A `..` is followed rather than refused outright, because one that stays
inside the roots still names a file the traversal collects and reporting it
would be a false finding; what is refused is a `..` that climbs out of the
roots, an absolute path, a Windows prefix, and a backslash, which is an
ordinary character in a Unix file name and a separator on Windows. Every
`include!` here names `support/entrypoint.rs`, so none of it costs anything
today.

Macro bodies are searched for `include!` as well as for attributes, and for the
same reason: `syn` leaves a macro body opaque, so an arm expanding to an
`include!` is a call the syntax tree never shows, while rustc parses its target
on expansion regardless. Discovery happens in the token walk and the judgement
is the one above, so the two passes cannot disagree about what is readable.
`include_str!` and `include_bytes!` remain untouched, since they embed a file
as data rather than as source.

The scan lives in five files. `environment_policy_source_scan.rs` holds the
measurements, the mutation record and the three tests that read the workspace;
`environment_policy_scan_cases.rs` declares two case modules out of
`environment_policy_scan_case_groups/`, one for the attribute judgement and one
for the inclusion rule; `environment_policy_scan_properties.rs` generates the
attribute space and checks the verdict against the rule; and
`backend/tests/environment_policy_scan/` holds the reading and the attribute
judgement. The probes are fixture files under
`backend/tests/fixtures/environment_policy_scan/`, carrying the `.rs.txt`
suffix so the scan does not read its own counterexamples as workspace sources.

## Adding or changing behavioural tests

When adding a new behaviour:

1. Add or update the Gherkin scenario under the correct `tests/features/`
   directory.
2. Add or update Rust step definitions with `#[given]`, `#[when]`, and
   `#[then]`.
3. Add or update the scenario binding function with `#[scenario(...)]`.
4. Keep fixture naming consistent across scenario binding and step functions.
5. Run all commit gates before commit:
   `make check-fmt`, `make lint`, `make audit`, and `make test`.

When migrating existing suites, prefer incremental edits that preserve scenario
intent and avoid broad rewrites that obscure regressions.

When validating generated `rstest-bdd` integration binaries, prefer running the
binary directly:

```bash
cargo test -p backend --test startup_mode_composition_bdd -- --nocapture
```

Name filters can miss generated scenario functions or select only support
module tests. Use filters only after confirming the generated scenario names
match the filter text.

## Shared workspace crate testing

Shared workspace crates (such as `backend/crates/pagination`) provide
domain-neutral primitives consumed only by adapters, not by the domain layer.
Domain modules must depend on domain ports and must not import
framework-specific types or `backend/src/models`. Test suites for these crates
follow a specific structure to keep individual files under the 400-line limit
and to validate both functional behaviour and documented invariants.

### File layout

Shared crate BDD suites live under `tests/` and scale by feature file count.
Each suite typically includes:

| File type                      | Purpose                                                        |
| ------------------------------ | -------------------------------------------------------------- |
| `common.rs`                    | Shared fixtures, world state, re-exports, and helpers          |
| `<crate>_bdd.rs`               | Core functional scenarios (one `#[scenario]` per feature file) |
| `<crate>_documentation_bdd.rs` | Scenarios verifying documented invariants (optional)           |

Additional `*_bdd.rs` files are created as needed when feature files are added.

For the pagination crate, this yields:

- `tests/common.rs` — `World` state struct, `FixtureKey`, and re-exports
- `tests/pagination_bdd.rs` — pagination foundation and direction-aware
  cursor scenarios
- `tests/pagination_documentation_bdd.rs` — documentation invariant
  scenarios (default limits, error variants, display strings)

### Fixture module pattern

The `common.rs` module contains:

- **Re-exports** of the crate's public API types, so step definitions import
  from `common::` rather than directly from the crate.
- **A `World` struct** deriving `ScenarioState` with `Slot<T>` fields for
  each piece of scenario state.
- **Domain-specific fixture types** (for example, a composite ordering key
  struct that mirrors the crate documentation examples).
- **Helper functions** that encapsulate multi-step setup shared across
  more than one step definition (for example, constructing a `PageParams` value
  from a raw limit). Helpers live in `common.rs` rather than a step binary so
  that both `<crate>_bdd.rs` and `<crate>_documentation_bdd.rs` can call them
  without duplicating logic.

Each BDD test binary declares `mod common;` and imports from it:

```rust
mod common;

use common::{Cursor, CursorError, Direction, FixtureKey, World};
```

When a step definition is needed by more than one test binary, define it in
both binaries rather than extracting it into the common module. `rstest-bdd`
step macros must appear in the same compilation unit as the `#[scenario]`
binding that references them.

When a setup action is needed by more than one step definition — across either
the same or different test binaries — extract it into a `pub fn` in
`common.rs`. Helper functions must not carry `#[given]`, `#[when]`, or
`#[then]` attributes; they are plain Rust functions called by step definitions.
Annotate helpers that use `.expect()` with
`#[expect(clippy::expect_used, reason = "BDD helpers use expect for clear failures")]`.
Prefer a helper over a duplicated step body as soon as the same boilerplate
appears in two or more places.

### Hexagonal consumption rules

Shared workspace crates sit below the adapter layer and must remain
transport-agnostic:

- **Inbound adapters** consume shared crate types for deserialization and
  response wrapping (for example, deserializing `PageParams` from query strings
  and wrapping results in `Paginated<T>`).
- **Outbound adapters** consume shared crate types for query construction
  (for example, using `Cursor` keys for keyset filtering in Diesel queries).
- **Domain code** does not depend on shared crate types directly. Ports
  define their own parameter and return types; adapters convert at the boundary.
- **Error mapping** is performed by inbound adapters, not by the shared
  crate. The crate documents recommended HTTP status codes and envelope `code`
  values, but the adapter layer owns the final mapping.
- **Pagination-aware repository errors** are modelled as semantic port errors
  rather than opaque query strings. For users pagination,
  `UserPersistenceError::Pagination` wraps `UserPaginationError`, allowing
  repository-originated invalid cursor and unsupported direction failures to
  map to HTTP `400` while connection failures remain `503` and unexpected query
  failures remain redacted `500` responses.
- **BDD cursor fixtures** that exercise invalid opaque cursor payloads should
  use static base64url tokens via `concat!` when the request helper expects a
  `'static` path. This keeps the behaviour explicit without adding test-only
  dependencies to an adapter crate.
- **Embedded PostgreSQL harness:** `pgtestkit` is a normal `backend` dependency
  for the `er-snapshots` binary and test support. It is forbidden in Domain and
  Inbound layers, and `tools/architecture-lint` rejects its imports there.
  [ADR-0008](adrs/adr-0008-embedded-postgres-harness-as-a-normal-dependency.md)
  records the decision.

### Documentation invariant testing

When a shared crate includes crate-level documentation that makes specific
claims (default values, error behaviour, normalization rules), create a
dedicated `*_documentation_bdd.rs` test file with scenarios that verify those
claims at runtime. This ensures documentation and implementation remain in sync
as a gating requirement.

### Integration guidance for new crates

When adding a new shared workspace crate:

1. Add the crate path to `[workspace].members` in the root `Cargo.toml`.
2. Run `make fmt` to synchronize the auto-discovered members list.
3. Verify the crate compiles and tests pass: `cargo test -p <crate-name>`.
4. Build and validate crate documentation from the repository root:
   `RUSTDOCFLAGS="--cfg docsrs -D warnings" cargo doc -p <crate-name> --no-deps`.
   This ensures doc comments, examples, and links are valid.
5. Run doctests to verify code examples: `cargo test --doc -p <crate-name>`.
6. Create `tests/common.rs` with a `World` struct and crate re-exports.
7. Create one `*_bdd.rs` file per feature file under `tests/features/`.
8. If the crate includes substantial documentation with testable claims,
   add a `*_documentation_bdd.rs` file with invariant scenarios.
9. Ensure all test files stay under 400 lines; split by feature when
   needed.
10. Run the repository quality gates before committing: `make check-fmt`
    to verify formatting, `make lint` to verify linting, `make audit` to
    verify dependency audits, and `make test` to run the test suites.
    Documentation build and validation is performed separately via the
    `RUSTDOCFLAGS="--cfg docsrs -D warnings" cargo doc -p <crate-name>
    --no-deps` command described in step 4 above.

## Redis cache adapter testing

The backend includes a Redis-backed `RouteCache` adapter for caching route
computation results. The adapter uses `bb8-redis` for connection pooling and
implements the hexagonal `RouteCache` port defined in the domain layer.

### Architecture and public API

Public production API:

- `RedisRouteCache<P>` – A type alias for the concrete Redis-backed cache
  implementation. This is the supported public entry point for production code.

Implementation details within `outbound::cache`:

- `GenericRedisRouteCache<P, C>` – Declared `pub` inside the private
  `redis_route_cache` module, but not re-exported from `outbound::cache`, so it
  is not part of the crate's supported public API. It parameterizes the adapter
  over the connection provider type `C` so tests can substitute doubles.
- `ConnectionProvider` – Declared `pub` inside the private
  `redis_route_cache` module, but not re-exported from `outbound::cache`, so it
  remains an implementation detail rather than a supported public extension
  point. Production uses `RedisPoolProvider`, while tests substitute
  `FakeProvider`.
- `RedisPoolProvider` – Declared `pub` inside the private `redis_route_cache`
  module, but not re-exported from `outbound::cache`. It backs
  `RedisRouteCache<P>` with `bb8-redis` pooling and remains an internal
  implementation detail.

Related domain helpers:

- `RouteCacheKey::for_route_request(...)` derives canonical
  `route:v1:<digest>` keys by normalizing route payloads before hashing.
  Numeric values under rounded coordinate keys must be finite and within the
  inclusive ±180 admission bound; this is a cache-key rounding constraint, not
  geographic validation.
- `RouteCacheKeyDerivationError` reports `Hash`, `Validation`,
  `CoordinateOutOfRange`, and `RoundedCoordinateNotRepresentable` failures.
  Coordinate errors retain the key and original JSON number for diagnosis.

#### Test infrastructure

Run the Redis route-cache behavioural tests with:

```bash
cargo test -p backend --test route_cache_redis_bdd
```

Live Redis scenarios require `redis-server` on `PATH` and skip when
`SKIP_REDIS_TESTS=1` or the binary is missing. The unreachable-backend scenario
still runs. This suite does not require PostgreSQL.

### RedisTestServer harness

Integration tests use `RedisTestServer` from
`backend/src/test_support/redis.rs`:

```rust
use backend::test_support::redis::RedisTestServer;

// Start a temporary redis-server process on an ephemeral port
let server = RedisTestServer::start().await?;

// Get a connection URL
let url = server.redis_url(); // e.g., "redis://127.0.0.1:12345/"

// Build a bb8-redis pool (requires test-support feature)
let pool = server.pool().await?;

// Or seed raw bytes for error-path testing
server.seed_raw_bytes("key", vec![0xff, 0xfe]).await?;
```

The harness spawns a real `redis-server` process with:

- Ephemeral port binding (`127.0.0.1:0`)
- Disabled persistence (`--save "" --appendonly no`)
- Temporary working directory (automatically cleaned up on drop)
- Process termination on drop (via `Drop` impl)

### Adapter boundaries

The hexagonal boundary is enforced via visibility:

| Component                      | Visibility                | Purpose                              |
| ------------------------------ | ------------------------- | ------------------------------------ |
| `RedisRouteCache<P>`           | `pub`                     | Public adapter for domain use        |
| `GenericRedisRouteCache<P, C>` | Internal; not re-exported | Generic adapter implementation       |
| `ConnectionProvider`           | Internal; not re-exported | Test seam for connection abstraction |
| `RedisPoolProvider`            | Internal; not re-exported | Production `ConnectionProvider` impl |
| `test_helpers::FakeProvider`   | `pub` (test-only)         | In-memory test double                |
| `RedisTestServer`              | `pub` (test-support)      | Live server harness                  |

Domain code depends only on the `RouteCache` port trait. The Redis adapter
implements this port without exposing `bb8-redis` types in the public API.

### Queue / Apalis dependencies

The queue adapter requires:

- `apalis-core` – Core Apalis job-queue primitives
- `apalis-postgres` – PostgreSQL storage backend for Apalis
- `sqlx` (features: `postgres`, `runtime-tokio-rustls`) – Async PostgreSQL
  pool used by `ApalisPostgresProvider`
- `serde` / `serde_json` – Payload serialization

## Queue adapter testing

The backend includes an Apalis-backed `RouteQueue` adapter that persists jobs
to PostgreSQL storage via `apalis-postgres` / `PostgresStorage`. The adapter
implements the hexagonal `RouteQueue` port defined in the domain layer.

### Retry scheduling and the injected clock

`PostgresRetryScheduler` computes a retry deadline from a `ClockSource` rather
than from the database's clock. `ClockSource::now` returns a UTC instant;
`SystemClock` is the production adapter, and
`PostgresRetryScheduler::with_clock` installs a fixed one in tests.
`schedule_retry` adds the policy's delay to that instant and binds the result
as the literal `run_at` value, so a test can infer the stored deadline from the
sample it injected without racing the server's `now()`.

This splits the two clocks deliberately. The application clock decides the
deadline, which makes the scheduled value reproducible and keeps the retry
policy's timing independent of the database host's time zone and load. The
database clock still decides when a row becomes eligible, because `apalis`
compares `run_at` with its own `now()` when it polls. The scheduling canaries
therefore read `run_at - now()` inside a single statement: comparing the
application's computed instant with a separately read database instant would
measure the gap between two clocks rather than the delay the scheduler stored.

One statement removes that sampling gap, not clock skew. The stored deadline is
an application-clock instant that Apalis compares with the database's `now()`,
so a worker clock behind the database makes a retry eligible early and a clock
ahead delays it. Time spent waiting for a pool connection after the deadline
was computed also shortens the effective delay. `SystemClock` reads the host
clock, so synchronize hosts with a time service and monitor clock offset; the
fixed-clock assertions verify the stored delay, not eligibility. ADR-004
records the accepted risk.

A requeue is the other case: `PostgresDeadLetterQueue::requeue` sets
`run_at = now()` inside its own transaction, so the row is due immediately
according to the clock that will poll it. There is no application-side delay to
reproduce, so no clock seam is injected there; the statement is the boundary.
That timestamp expression is held in `IMMEDIATELY_ELIGIBLE_RUN_AT`, so the
choice appears once, at the write site, rather than as an inline `now()`. The
dead-letter behaviour tests assert the consequence: after a requeue the stored
`run_at` is not later than the database's `now()`, read through the same
database clock that decides eligibility. A negative control stages a future
database deadline in a transaction that is rolled back, and requires the same
comparison to refuse it.

## Root-level script tests

Repository-level Node.js scripts under `scripts/` are tested with
[Vitest](https://vitest.dev/). The root `vitest.config.mjs` configures test
discovery:

- **Environment:** `node`
- **Test file pattern:** `scripts/**/*.test.mjs`

Run these tests with:

```sh
pnpm run test
```

Workspace package tests (frontend, etc.) are run separately:

```sh
pnpm run test:workspaces
```

`make test` runs both in sequence.

### Python script tests

Scripts that are better tested with Python use pytest. The test file lives
alongside the script and is named `scripts/<name>_test.py` (note: underscore,
not dot, so pytest can import it as a module).

**Test file pattern:** `scripts/**/*_test.py`

**Run all Python script tests:**

```sh
pytest scripts/
```

**Run a specific test file:**

```sh
pytest scripts/warm_pg_embedded_cache_test.py -v
```

Refer to `docs/scripting-standards.md` for Python tooling conventions,
dependency declarations (PEP 723 inline metadata), and style guidance.

### Adding tests for a new script

1. Create a test file alongside the script: `scripts/<name>.test.mjs`.
2. Use `vi.mock` / `vi.resetModules` from Vitest to isolate each import.
3. If the script has CLI side-effects, gate them behind a direct-invocation
   guard (see "Programmatic API" under "Override policy check") so the module
   can be imported cleanly in tests.

### How a Makefile recipe reports failure

The Makefile sets three things that together decide whether a failing command
fails its target:

| Setting       | Value             | What it decides                           |
| ------------- | ----------------- | ----------------------------------------- |
| `SHELL`       | `bash`            | Which shell runs every recipe.            |
| `.SHELLFLAGS` | `-eo pipefail -c` | Whether a failure reaches make at all.    |
| `.ONESHELL`   | declared          | Whether a recipe's lines share one shell. |

*Table 1: The three Makefile settings that decide whether a failing recipe
command fails its target.*

`.ONESHELL` is a global special target. GNU make ignores its prerequisite list,
so the declaration naming `prepare-pg-worker` documents which recipe needed it
but turns one-shell recipes on for the whole file. Every multi-line recipe
therefore reaches the shell as a single script.

That is what makes `.SHELLFLAGS` load-bearing. Under make's default of `-c`, a
one-shell recipe's status is its **last** command's status and every earlier
failure is discarded. The symptom is the worst one a gate can have: the tool
prints its findings, the target reports success, and the job goes green. Run
33939820204 passed with `make lint-python` printing Ruff findings, and
`make lint-openapi` had been passing for a week over an expired review-by
annotation in `.redocly.lint-ignore.yaml`.

Both options earn their place, and neither covers the other:

- `-e` aborts at the first failing command. This catches a tool that is not
  the recipe's last line.
- `-o pipefail` gives a pipeline the status of its first failing stage.
  Without it a failure at a pipeline's **head** is still discarded, and this
  Makefile pipes into the tool that does the checking: `lint-actions` feeds
  `find` into yamllint and actionlint. A head that dies produces an empty list,
  and the gate passes having examined nothing.

`-c` stays last, because make appends the recipe to `.SHELLFLAGS` as the
shell's command string.

The flag is the floor, not the whole story. Two shapes lose a command's status
on their own, and shell guards only paper over them. `lint-actions` had both:
`action-validator` in a loop over composite actions, where the loop reports its
last iteration's status, and `find | xargs yamllint` followed by
`find | xargs actionlint` in one `if`, where the second's status replaces the
first's.

The estate's [scripting standards](scripting-standards.md) say gate logic of
that size does not belong in a recipe at all. That recipe now invokes
`scripts/lint_actions.py` as a single command. The script builds the list of
invocations first and runs them in one loop, so "the first failure wins" is a
property of four lines rather than of control flow spread across a shell
fragment, and the ordering is testable without a shell.

`scripts/tests/test_lint_actions.py` places a failing tool first, a failing
tool last, and no failing tool at all, using `cmd-mox` for the executables.
`tests/workflow_contracts/makefile_lint_actions_test.py` asserts the recipe
still runs one command, carries the yamllint pin, and contains no `while`, `;`,
`&&` or `||`, since any of those reintroduces the defect.

This is the repository's first cuprum script. The scripting standards name
cuprum as the process runner and carry a plumbum-to-cuprum migration section,
so new scripts use it; the three existing plumbum scripts are that migration's
work and are untouched here.

Three notes for the next one, all learned here and reported upstream. cuprum
0.1.0 has no `Catalogue.from_programs`, which the standard shows: build a
`ProgramCatalogue` from a `ProjectSettings`, pass it to `sh.make`, and wrap
program names in `Program` (leynos/concordat#154). `run_sync(echo=True)`
mirrors a tool's output as it runs, which a gate needs; without it the output
is captured and a long linter looks hung. And a `cmd-mox` shim occasionally
stalls instead of returning, with the server logging
`IPC received malformed JSON`; it ignores its own `CMOX_IPC_TIMEOUT` while it
waits, so the symptom is a run that never finishes (leynos/cmd-mox#249). It is
intermittent and appears under load rather than in any particular environment.
`make test-lint-actions` uses a materialized virtual environment, which is
where the suite has been stable, and `typecheck-python` already needs one, so
the shape is not new.

A recipe that genuinely needs a command to be allowed to fail says so itself,
with `|| true`, an `if`, or a captured status. Make's `-` line prefix is not an
option here: under `.ONESHELL` it applies to the first recipe line only, so it
silently does nothing on every line after it. Do not weaken `.SHELLFLAGS`
either; that trades a local exception for a silent, repository-wide one.

`tests/workflow_contracts/makefile_failure_propagation_test.py` holds the
contract. It copies the repository's own `SHELL`, `.SHELLFLAGS` and `.ONESHELL`
lines into a scratch Makefile alongside two probe recipes, then drives GNU make
over each and asserts the target fails. `earlier-line` fails on a line that is
not the last; `pipeline-head` fails in a pipeline's first stage while its last
stage succeeds. Both probes end on a command that succeeds, so a probe that
passes is one whose status came from the wrong command.

Each probe is mutation-proved against the half-measure that would mask it:
substituting `-ec` alone lets `pipeline-head` pass, and `-o pipefail -c` alone
lets `earlier-line` pass. That is what stops anyone simplifying the flag to one
option later. A further test removes the `.SHELLFLAGS` line entirely and pins
make's default behaviour, and one more asserts the copied prologue still
declares `.ONESHELL`, without which make would run each line in its own shell
and the probes would pass under any flags at all.

### Makefile tooling contracts

Command-level Makefile coverage lives in
`tests/workflow_contracts/makefile_tooling_test.py` and runs through
`make test-workflow-contracts`, which is part of `make test`. The tests place
command doubles on `PATH` while executing the real recipes, so runner choice,
arguments, and environment propagation remain covered without downloading the
tools under test. The doubles and the invocation log those contracts share live
in `tests/workflow_contracts/tooling_doubles.py`.

UV-backed Makefile targets export repository-absolute `UV_CACHE_DIR` and
`UV_TOOL_DIR` values that point to the ignored `.uv-cache` and `.uv-tools`
directories. This keeps UV writes inside the worktree when a sandbox does not
permit writes to the user cache. Recipes rely on Make's exported environment
rather than expanding directory values as shell assignment text, preserving
literal worktree paths that contain spaces or shell metacharacters.

The `nixie` target checks for the installed `nixie` and `merman-cli` commands,
then validates the repository with Merman as its renderer. It does not perform
a Bun install, browser setup, or Git worklist discovery. Command-level
contracts verify the required tools and the exact renderer selection.

The `lint-asyncapi` target invokes AsyncAPI CLI 3.4.2 through `pnpm dlx` and
validates `spec/asyncapi.yaml` with `--fail-severity=info`. Keep this runner
form because it resolves the package's `asyncapi` binary reliably in the
workspace.

## Python quality gates

Python under `scripts/` and `tests/` is held to the same standard as the Rust
and TypeScript tiers. The rule sets live in the root `pyproject.toml` and the
Makefile owns the pinned tool versions, so bump a version there rather than
duplicating it elsewhere.

The repository requires Ruff 0.16.8, pinned as `RUFF_VERSION` in the Makefile
and run through `uv tool run --from ruff==$(RUFF_VERSION)`. Run the quality
gates through `make` so local runs use the pinned version and match CI; a Ruff
from `PATH` can differ in its rule set. Ruff 0.16 reports rule codes in
`pyproject.toml` selectors as `rule-codes-in-selectors` (RUF201) diagnostics,
which fail `ruff check`, so the root `pyproject.toml` is the single source of
the Ruff rules and uses rule names (for example `unsorted-imports`, not
`I001`). Write suppressions the same way, as `# ruff: ignore[rule-name]`
comments with a reason, rather than `# noqa: CODE`.

- `make check-fmt-python` verifies Ruff formatting without rewriting files.
- `make lint-python` runs three tiers: Ruff for style and correctness,
  interrogate for docstring coverage over `scripts/` and `tests/` (the
  `make interrogate` target, which fails on any `MISSED` row because
  interrogate rounds its percentage), and a pinned Pylint on uv-managed PyPy
  3.12 over `scripts/` and `tests/`. `syntax-error` stays enabled, so a module
  PyPy cannot parse fails the lint rather than being skipped. CI pins uv at
  0.12.19 or later, the first release that ships PyPy 3.12.
- `make typecheck-python` creates or reuses `.venv`, installs the declared
  typecheck dependencies into it, then runs ty against the configured Python
  sources. ty needs a real environment on disk to resolve imports, because the
  layered environment `uv run --with ...` builds is not discoverable.

`make lint` includes `lint-python` and `make typecheck` includes
`typecheck-python`, so the aggregate gates cover Python. CI runs the format,
lint, and typecheck gates as discrete steps.

### Isolated uv execution

The root `pyproject.toml` is tooling configuration only. It declares no
`[project]` table and sets `[tool.uv] managed = false`, so it is deliberately
not a managed uv project.

Helper-script and workflow-contract targets therefore invoke
`uv run --no-project`. Without that flag uv would discover the root
`pyproject.toml`, adopt the repository as a project, and change how those
invocations resolve — syncing an empty environment and writing a `uv.lock`.
Passing `--no-project` keeps each invocation resolving against the dependencies
it declares itself, whether through `--with` or PEP 723 inline script metadata.

### Rust-only coverage selection

Both Rust coverage workflows, `.github/workflows/ci.yml` and
`.github/workflows/coverage-main.yml`, pass `language: rust` to the shared
`generate-coverage` action.

That action's automatic detection reads any root `pyproject.toml` as a Python
project. Because this repository's is tooling-only, detection would classify
the repository as mixed, and mixed runs support only Cobertura. Selecting
`language: rust` explicitly keeps coverage Rust-only: it preserves the
`lcov.info` LCOV report CodeScene consumes and stops a Python coverage run that
would have no package to measure.

Contract tests in `tests/workflow_contracts/` protect this configuration,
including the immutable shared-action pins, alongside the Python gate steps and
the Makefile recipes described above.

### Where the coverage gate runs

CodeScene sees this repository's coverage from the trunk, never from a pull
request. `coverage-main.yml` runs on a push to `main`, generates ratcheted
coverage and uploads it; `ci.yml`'s `coverage` job generates the same
measurement on a pull request and ratchets it against the baseline that
publisher advanced. No pull-request workflow calls a CodeScene action, runs a
`cs-coverage` command, or receives `CS_ACCESS_TOKEN`.

A pull-request lane used to run CodeScene's changed-line gate directly. Two
things made that the wrong place for it:

- A CLI break stops every branch at once. The CodeScene CLI was unpinned in
  the shared action, and on 2026-09-16 a floating version broke Cobertura
  parsing and reddened every branch in several repositories on the same
  day.[^cs-cli] On the trunk lane that failure stops one run; on the
  pull-request lane it stops all of them, and no branch can merge its way out.

[^cs-cli]: [leynos/shared-actions#496](https://github.com/leynos/shared-actions/issues/496),
    "Restore deterministic CodeScene coverage CLI installation", opened
    2026-09-16, closed by
    [leynos/shared-actions#504](https://github.com/leynos/shared-actions/pull/504)
    which pins the CLI through a manifest and merged as `f68e8e2e` on
    2026-09-17.

- A fork cannot hold the secret. The step carried `env.CS_ACCESS_TOKEN != ''`
  so a forked pull request would skip it, which means the gate was never
  enforced for the contributors most likely to need it.

The protection is not lost. `generate-coverage` runs with `with-ratchet: true`
on both lanes, so a pull request that lowers coverage fails on the ratchet with
no CodeScene round trip.

Two further rules protect the baseline itself, and both exist because a
publisher that runs is not the same as a publisher that publishes the right
thing.

The upload step is guarded on `github.ref == 'refs/heads/main'` as well as on
the token. That clause is not redundant with the `push` branch filter.
`workflow_dispatch` is mandatory on this workflow, because a merge made by the
Dependabot automerge workflow's token fires no push event (see
[shared-actions issue 518](https://github.com/leynos/shared-actions/issues/518)),
and a dispatch runs from whichever branch it was started on. Without the ref
clause a dispatch from a feature branch uploads that branch's coverage to
CodeScene as the trunk's, and CodeScene then measures pull requests against it.
Nothing looks wrong: the upload succeeds. The ratchet baseline is not at risk
from the same dispatch, because the coverage action saves it only on a push to
`main`.

No `env` that the publisher workflow declares holds the token, whether at
workflow, job or step level. The token still enters one environment: the pinned
action binds `CS_ACCESS_TOKEN` from its `access-token` input in the `env` of
its own upload step, where `cs-coverage` reads it, and of its gate-check step,
which `mode: upload` skips. Only that nested step sees the token. A
`Check CodeScene token availability` step publishes only
`available=${{ secrets.CS_ACCESS_TOKEN != '' }}` to its outputs, the upload's
condition reads that output, and the upload takes the token directly as
`access-token: ${{ secrets.CS_ACCESS_TOKEN }}`. The upload is a composite
action, and a composite action's nested steps inherit the calling step's
environment, so a token placed in the step's `env` reached every one of them.

The workflow declares the concurrency group `coverage-main-${{ github.ref }}`
and does not cancel a run in progress. The baseline is a single value later
runs read, so two publishers writing at once is a lost update decided by runner
scheduling. `cancel-in-progress` is false deliberately: cancelling a publisher
abandons a baseline write half done, which is the same lost update arrived at
on purpose. A pull-request lane may cancel itself; a trunk publisher may not.
One consequence of queueing is worth knowing. Runs in the group never overlap,
and a newer trigger replaces an older pending run. GitHub does not promise to
start runs in trigger order, so the workflow makes no commit-order promise
either. CodeScene coverage and the ratchet baseline are published differently.
Every run on `main` uploads coverage to CodeScene, but the coverage action
saves the ratchet baseline only on a push, under a cache key naming the run. A
dispatch therefore uploads coverage but leaves the ratchet baseline where the
last completed push left it, and how far that trails `main` depends on how many
pushes were replaced while runs waited. A manual "Re-run jobs" on an older
`main` run keeps its `github.run_id`, so it republishes that commit's CodeScene
coverage but cannot replace a ratchet baseline already saved under that run's
key. Only a later push to `main` publishes a newer ratchet baseline.

`tests/workflow_contracts/codescene_coverage_baseline_test.py` holds the
absences and `codescene_publisher_test.py` holds what the publisher must do. And
`codescene_publisher_scenarios_test.py` runs the decision rather than reading
it. It executes the check step's own script with its secret expression rendered
as GitHub renders it, then evaluates the upload's declared `if:` through
`github_conditions.py` for each token, event and ref. So the upload happens
exactly when the token exists and the run is on `main`, and an absent token
skips it rather than failing. `github_conditions.py` reads
`steps.<id>.outputs.<name>` references as well as `github` fields for this.

Two readings make those contracts mean what they say. The publisher check scans
every workflow in the directory rather than the pull-request ones, because a
scheduled, dispatch-only or release workflow can hold the credential and upload
without any trigger the pull-request contracts inspect, and whatever it uploads
becomes the baseline. And `shell_invocations.py` splits a `run:` line into
commands before reading any of them, then peels assignments and wrappers
including the options that take an operand. Without the split,
`echo preparing && cs-coverage check` runs the CLI while the contract reports
nothing; without the operand arity, `sudo -u runner cs-coverage check` reads
`runner` as the executable and does the same. It asserts the three absences on
every workflow that runs on `pull_request` or `pull_request_target`, that the
publisher runs on push and is not itself a pull-request workflow and does
upload, and that both lanes ratchet against the same measurement. Each
assertion was proved by putting the element it forbids back: the credential,
the action, and the CLI in both its spellings. Two cases are expected to pass
and do, a comment naming the CLI and a step merely named after CodeScene,
because a contract that flagged those would be matching prose rather than
behaviour.

The last clause is the one worth keeping. Requiring a publisher that uploads,
rather than only requiring the absences, is what stops the baseline being
satisfied by deleting the upload entirely, which would leave the ratchet
comparing every pull request against a baseline nothing advances.

The credential search rests on `document_strings.py`, which walks a parsed
document and yields every string at any depth, keys included. Keys matter
because a credential reaches a step three ways, as an `env:` key, as a
`${{ secrets.X }}` value and as an action input, and a walk returning values
alone would find two of them. Non-string keys are skipped rather than coerced:
YAML 1.1 turns a bare `on` into the boolean `True`, so a document really does
carry them, and `str(True)` would put the word "True" into a credential search.

`document_strings_property_test.py` generates bounded trees mixing scalars,
lists, string-keyed and boolean-keyed mappings and empty containers, and
compares the walk against a stack-based oracle. The comparison is on the
sequence rather than on a set, because a walk that found every distinct string
but collapsed duplicates would satisfy a set comparison while under-reporting
which parts of a workflow name a credential. Six mutations are caught: keys
dropped, keys coerced, key and value swapped in order, lists not descended, a
non-string-keyed entry skipped whole, and duplicates collapsed.

Three more routes around those absences are closed in
`codescene_closure_test.py`. First, the set the absences are parametrized over
is a closure, not a trigger list. A workflow declaring only `workflow_call`
runs on every pull request whose workflow calls it, and `secrets: inherit`
hands it the credential, so `workflow_inventory.pull_request_workflows` starts
from the workflows a pull-request event triggers and follows job-level `uses:`
calls transitively through `workflow_calls.py`. A call is local when the
reference, less one of the two same-repository prefixes GitHub documents, `./`
or the self-repository `$/` that GitHub.com recommends, names a file directly
under `.github/workflows/`. A reference naming that directory with neither
prefix is refused, as is a local call naming a workflow that was not read,
rather than dropping out of the lane. Second, the CodeScene host
`codescene.io`, in any case, may not appear in a pull-request workflow, because
a step can curl the service naming neither the action, the CLI nor the
credential. Third, `secrets: inherit` on a call to another repository's
workflow is refused, because that callee is not in this tree; the same
forwarding to a local workflow is allowed, because the closure reads the callee
and holds it to every absence here.

Two readers carry all of this. `workflow_inventory.triggers_of` reads the
triggers as a name, a list or a mapping, under the string `on` key and the
boolean `True` YAML 1.1 makes of a bare `on`; a mapping-only reader would drop
`on: [push, pull_request]` from the pull-request set. And every contract loads
workflows through `strict_yaml.py`, a safe loader that refuses a mapping
repeating a key. PyYAML otherwise keeps the last of two `runs-on` keys without
a word, so a paid label in the discarded half reads as hosted. GitHub rejects
such a workflow anyway, so refusing it costs nothing. Two keys written with the
same text are a repeat too, whatever PyYAML constructs them to. A bare `on:`
and a quoted `"on":` become `True` and `"on"` under YAML 1.1, but GitHub reads
both as `on` and merges them, and a reader that saw one half would be blind to
the other.

The publisher's upload condition is asserted whole, by equality, so appending
`|| github.event_name == 'workflow_dispatch'` fails it without any clause
splitting the expression on `&&`.

### CodeScene rule overrides

`.codescene/code-health-rules.json` narrows CodeScene's rules for parts of the
repository where a default rule does not fit. Its schema is the one
`cs docs code-health-rules-template` prints: a top-level `rule_sets` array,
each entry naming a `matching_content_path`, and each rule named in prose with a
`weight` between 0.0, which disables it, and 1.0, which is the default.

Validate a change before pushing it:

```bash
cs rules-config validate
```

That command needs no CodeScene licence, so it works on any checkout. It is the
authoritative check, and it is worth running because the failure mode here is
silent: a rule set CodeScene cannot read is skipped, the verdicts carry on
without the override, and the only sign is a line on standard error that a
passing run buries. This repository's own overrides sat unread that way from
the pull request that added them until they were noticed by accident.

The command-line tool is a local check only. It is deliberately absent from CI
and from the Makefile: the GitHub integration already evaluates the same rule
set on every pull request, so running the CLI there would duplicate that work
and add a tool to pin and install for no extra coverage. Do not add it to a
gate target.

`tests/workflow_contracts/codescene_rules_test.py` therefore holds the line
where the gates run. It asserts the documented schema rather than merely that
the file is JSON, requires every rule set to justify itself in
`matching_content_path_doc`, and requires every `matching_content_path` to
still match a file, since a glob left behind by a rename is an exemption that
quietly stops applying.

## UX audit helpers

`scripts/audit-ux-state-graph.mjs` supports front-end source catalogue work by
checking a JSON UX state graph against routes cited in a Markdown sitemap. It
is review tooling only: it must not change runtime behaviour, generate
artefacts, or become a source of product requirements.

### Input contract

The graph file must be JSON with:

- `states` — an array of objects with a string `id` and optional string
  `route`.
- `transitions` — an array of objects with string `from` and `to` endpoint
  ids.
- `initialState` — optional string id for the state that is allowed to have no
  inbound transitions.

The sitemap file is Markdown. The helper extracts backtick-quoted absolute
routes such as `` `/cards` `` and compares state routes with exact, wildcard,
and hash-stripped matching.

### Output contract

A successful run writes one deterministic line per state:

```text
<state-id> in=<count> out=<count> route=<route-or-NONE> [ORPHAN]
```

The `route` field defaults to `NONE` when a state omits a route. A state is
marked `[ORPHAN]` when it is not the initial state and has no inbound
transitions, has no outbound transitions, or names a route absent from the
sitemap.

### Running locally

```sh
bun run scripts/audit-ux-state-graph.mjs \
  --graph docs/wildside-ux-state-graph-v0.1.json \
  --sitemap docs/sitemap.md
```

A passing run prints one deterministic line per state on stdout and exits with
code `0`:

```text
home in=0 out=2 route=/
cards in=1 out=1 route=/cards
detail in=1 out=0 route=/cards/:id [ORPHAN]
```

A failing run — missing `--graph`/`--sitemap` or an invalid input file — prints
a diagnostic to stderr and exits with code `1`.

## Override policy check

This repository pins certain security-sensitive dependencies with
`pnpm.overrides`. Keep these install-time dependency patches scoped to pnpm. Do
not add a top-level `overrides` block: npm consumes that block for ordinary
commands such as `npx`, and rejects overrides that conflict with direct
dependency ranges.

Bun does not consume `pnpm.overrides`. Mirror security fixes that Bun must
resolve in the top-level `resolutions` block, which Bun consumes without
exposing the fixes to npm's override handling. Regenerate both `pnpm-lock.yaml`
and `bun.lock` after changing a shared security pin.

A pin exists only to redirect a package that a lockfile still resolves. When a
change removes a package's last consumer from both lockfiles, remove its
`pnpm.overrides` entry and, where present, its `resolutions` entry in the same
change: a pin that binds nothing reads as protection that is no longer there.

`resolutions` accepts only bare package names. Bun silently ignores ranged keys
such as `picomatch@<2.3.2`, so the ranged form works in `pnpm.overrides` but
has no effect for Bun. Where a package is present at two majors that each need
a different patched release, there is no `resolutions` entry that fixes both: a
bare key collapses every consumer onto one version and breaks the consumers
that need the other major. Such advisories need a time-bound entry in
`security/audit-exceptions.json` rather than a resolution.

`pnpm.overrides` also carries one scoped key, `typedoc>minimatch`, which holds
TypeDoc on `minimatch` 10.2.5 while everything else resolves 11.0.10: TypeDoc
0.28.20 calls `minimatch.matchOne`, which `minimatch` 11 removed. Bun cannot
express a scoped override alongside pnpm's, because pnpm also reads
`resolutions` and rejects Bun's `typedoc/minimatch` form, so `bun.lock` resolves
`minimatch` 11.0.10 everywhere. That divergence is accepted until TypeDoc
supports `minimatch` 11; `pnpm audit` covers the residual copy through the two
`TYPEDOC_MINIMATCH_*` ledger entries.

Bun audit exceptions are handled by `runBunAudit()` in
`security/run-bun-audit.js`. It first calls `assertNoExpired()`, defined in
`security/audit-exception-policy.js` and also used by
`security/validate-audit.js`, which aborts the whole run if any entry in
`security/audit-exceptions.json` has expired. Once that check passes,
`buildBunAuditArgs()`, also in `security/run-bun-audit.js`, maps every entry's
advisory into an explicit `bun audit --ignore=<GHSA>` flag, with no further
filtering. This keeps Bun audit policy visible without changing npm's
dependency resolution surface. Prefer a patched Bun resolution; use an
exception only when no compatible patched release can be resolved.

The ledger's `package` field selects which pnpm workspace audit may honour the
entry, not the name of the vulnerable package. `security/run-bun-audit.js`
ignores the field and passes every entry's advisory to Bun, but
`frontend-pwa/scripts/run-audit.mjs` only honours entries whose `package`
matches its own workspace name, via the `workspaceKeys.has(entry.package)`
check inside `buildLedgerMaps()`. `workspaceKeys` is a Set built from the
workspace's own `package.json` `name`, plus the unscoped suffix when that name
is scoped. An advisory that both `pnpm audit` and `bun audit` report therefore
needs `"package": "frontend-pwa"`; record the vulnerable package in the optional
`introducedBy` field instead.

An entry's `expiresAt` date forces a decision on a date, but it cannot say
whether the reasoning still holds. That half lives in
`tests/workflow_contracts/audit_exception_test.py`, which runs in `make test`
rather than in `make audit-node`, so an exception that has quietly become
indefensible fails the test suite instead of waiting for its expiry:

- Every entry's `reason` must name an issue, bare (`#471`) or as a full
  URL. An exception nobody can close is a permanent one.
- Every entry's identifier must be registered against an invariant below. A
  tracking issue says who decides; an invariant says what settles it, and an
  entry with only the former silences a Bun advisory repository-wide with
  nothing in the gates watching for the day its argument lapses.
- Each argument-from-reachability exception fails once its reachability
  argument dies. The Picomatch entries hold only while `bun.lock` still
  resolves a version inside an advisory's range, which stops being true once
  Bun honours ranged `resolutions` keys or the last Picomatch 2 consumer leaves.
- An advisory with no patched release is removed by taking the package out of
  the graph, not by renewing its exception. The two `extract-zip` entries were
  retired that way: the browser-backed Mermaid tooling left both graphs, so the
  Puppeteer dependency that resolved `extract-zip` is gone (#491). Both
  `make nixie` and the ER snapshot command render through the browser-free
  `merman-cli`. `tests/workflow_contracts/extract_zip_absence_test.py` now
  asserts the package is absent from both lockfiles, unconditionally. If a
  later dependency brings it back, remove that dependency rather than restoring
  the exception.
- An exception taken out against a patched release fails once the patch is
  reachable. The Style Dictionary entry was of this kind and is gone: the
  patched release (5.4.4 and later) needs glob 13, so the repository-wide
  `glob` resolution moved to 13.0.6 in both the pnpm overrides and the Bun
  `resolutions` (it is 14.0.6 now, with `minimatch` 11.0.10, after the 13 line
  collected its own advisories), `packages/tokens` takes `^5.4.4`, and the
  exception was removed (#471). The glob CLI command-injection advisory the old
  pin existed for (GHSA-5j98-mcp5-4vw2) does not reach 13.x.
  `packages/tokens/test` holds the generated token files byte for byte, so a
  later Style Dictionary change that alters the CSS variables, the Tailwind
  preset or the daisyUI theme fails a test instead of passing unseen.
- The two `TYPEDOC_MINIMATCH_*` entries (expiring 2027-01-01, tracked in #576)
  cover the `minimatch` 10.2.5 copy that TypeDoc keeps. Each is void once
  `pnpm-lock.yaml` resolves no `minimatch` below its own fix: 11.0.1 for
  GHSA-g3hv-75wg-m249 and 11.0.8 for GHSA-c859-jr93-m5j4. The invariant lives in
  `tests/workflow_contracts/minimatch_glob_exception_test.py`; remove the
  entries and the `typedoc>minimatch` pin together when TypeDoc supports
  `minimatch` 11.
- Entries that rest on one argument stand or fall together. The two
  Picomatch entries are checked as a group, so a ledger holding one of a pair
  fails rather than quietly keeping an argument for one advisory that it
  discarded for the other.

The questions these invariants ask of `bun.lock`, which versions of a package
it resolves and which packages reach one, are answered by
`tests/workflow_contracts/bun_lockfile.py`. The same questions of
`pnpm-lock.yaml` are answered by `tests/workflow_contracts/pnpm_lockfile.py`,
which reads the `packages` and `snapshots` tables through
`tests/workflow_contracts/strict_yaml.py` so a repeated key is refused rather
than collapsed. Read either lockfile through these helpers rather than by
matching text, so that a new invariant asserts a dependency edge rather than
the presence of a name.

Failing there is the intended outcome of the fix landing: delete the entry and
close its issue. When adding an exception, add the matching invariant and prove
it by mutation, or the test records an intention rather than a condition.

The script `scripts/check-overrides-policy.mjs` verifies that `pnpm.overrides`
is present and that top-level overrides are absent. It is run automatically in
Continuous Integration (CI) after the lockfile step and before dependency
installation.

### Running locally

```sh
node ./scripts/check-overrides-policy.mjs
```

A passing run prints:

```text
pnpm override policy verified for basic-ftp, dompurify, ip-address, uuid.
```

A failing run prints a policy diagnostic to stderr and exits with code `1`.

### Resolving failures

When the check fails, open `package.json` and remove any top-level `overrides`
entries. Keep pnpm dependency patches under `pnpm.overrides` and put matching
Bun patches under `resolutions`. If Bun cannot resolve a compatible patched
release, add a time-bound entry to `security/audit-exceptions.json` and let
`pnpm run audit:bun` pass the corresponding advisory ID to Bun.

### CI integration

The check runs as a step in `.github/workflows/ci.yml`:

```yaml
- run: node ./scripts/check-overrides-policy.mjs
```

It appears after `make lockfile` and before `make deps`. A failure here means
an npm-visible override has been added or the pnpm override policy has been
removed; update `package.json` and recommit.

### Programmatic API

`scripts/check-overrides-policy.mjs` exports three functions for use in tests
or other tooling:

- **`checkOverridesPolicy(packageJson)`** — accepts a parsed `package.json`
  object and returns a structured report with `ok`, `pnpmOverridesToCheck`,
  `rootOverrides`, and `reason` fields. `ok` is the outcome flag, while
  `pnpmOverridesToCheck`, `rootOverrides`, and `reason` provide the policy
  details. It is a query helper and must not write to stdout or stderr.
- **`formatOverrideValue(value)`** — formats a single override value for
  human-readable diagnostics; returns `"<missing>"` for `undefined` and a
  JSON-stringified value otherwise.
- **`reportOverridesPolicy(report, outputIo?)`** — writes the structured report
  to a console-like adapter and returns process exit code `0` or `1`. The CLI
  entrypoint is the only production caller that uses the default `console`
  adapter.

Example import:

```js
import {
  checkOverridesPolicy,
  formatOverrideValue,
  reportOverridesPolicy,
} from './scripts/check-overrides-policy.mjs';
```

The CLI entry point is protected by a direct-invocation guard, so importing the
module does not trigger any file I/O or process side effects:

```js
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  // only runs when invoked directly as `node ./scripts/check-overrides-policy.mjs`
}
```

## Operational references

- For local command quick reference and embedded PostgreSQL worker setup:
  [Wildside testing guide](wildside-testing-guide.md)
- For `rstest-bdd` API details and migration notes:
  - [rstest-bdd users' guide](rstest-bdd-users-guide.md)
  - [rstest-bdd v0.5.0 migration guide](rstest-bdd-v0-5-0-migration-guide.md)
- For embedded PostgreSQL API details and migration notes:
  - [pgtestkit v0.9.0 users' guide](pgtestkit-users-guide.md)
  - [pgtestkit v0.9.1 upgrade note](https://github.com/leynos/pg-embed-setup-unpriv/blob/v0.9.1/docs/v0-9-1-migration-guide.md)
  - [pgtestkit v0.9.0 migration guide](pgtestkit-v0-9-0-migration-guide.md)
  - [pgtestkit v0.9.0 provenance](pgtestkit-v0-9-0-provenance.md)

### Apalis queue adapter boundaries

The hexagonal boundary is enforced via visibility:

| Component                            | Visibility               | Purpose                                         |
| ------------------------------------ | ------------------------ | ----------------------------------------------- |
| `ApalisRouteQueue<P>`                | `pub`                    | Public adapter for domain use                   |
| `ApalisPostgresProvider`             | `pub`                    | Production `QueueProvider` implementation       |
| `GenericApalisRouteQueue<P, Q>`      | `pub`                    | Generic adapter and BDD harness seam            |
| `decode_job<J>`                      | `pub`                    | Pure decoder with bounded rejection diagnostics |
| `QueueProvider`                      | `pub(crate)`             | Test seam for provider abstraction              |
| `test_helpers::FakeQueueProvider`    | `pub(crate)` (test-only) | In-memory test double                           |
| `test_helpers::FailingQueueProvider` | `pub(crate)` (test-only) | Always-failing test double                      |

Domain code depends only on the `RouteQueue` port trait. The Apalis adapter
implements this port without exposing `apalis-postgres` or `sqlx` types in the
public API.

The domain owns `JobRetryPolicy` and its validated `JobRetryPolicyConfig`,
`JobErrorKind`, and the payload-free, 1,024-byte-bounded `JobFailure`. The
`DeadLetterQueue` port exchanges `DeadJob`, `DeadJobId`, `DeadReason`, and
`DeadLetterError` values without exposing Apalis rows. `list_dead` returns a
`DeadLetterListing`: the represented jobs plus the `SkippedDeadJob` rows whose
stored attempt or requeue metadata cannot be represented, each labelled with a
`DeadJobSkip` cause. Storage conversion is therefore fallible in the open, and
the adapter, not the conversion, logs what it dropped. Callers read both parts
through accessors, so a listing cannot be consumed down to its jobs alone.
`PostgresDeadLetterQueue` implements that port and receives `RequeueBudgets`
built from the configured queue policies. A requeue restores the appropriate
policy limit and records its bounded count under
`wildside.retry.requeue_count`; terminal failures record
`wildside.retry.dead_reason`. Both updates preserve unrelated metadata. The
policy constructor validates delay parameters before jitter, so a configuration
with several invalid fields reports the same first error.

`PostgresDeadLetterQueue` has two listing controls for tests:
`with_listing_isolation` and `with_listing_page_probe`, in
`backend/src/outbound/queue/postgres_dead_letter/listing_controls.rs`. They
exist only under `cfg(any(test, feature = "test-support"))`. The first runs the
listing under a chosen isolation level, and the second observes page
boundaries, so a test can change the row set between two pages of the real
`list_dead` loop.

`RetryingJobService<J, F>`, configured with `RetryingJobServiceConfig`, applies
one policy to one queue. It decodes the stored payload into the queue's concrete
`v1` job type `J` before invoking `F`, so a handler never observes a body that
passed the version check but failed the type check. For a retryable failure it
schedules `run_at` with an ownership guard before returning the error for
Apalis to acknowledge; a terminal failure records its dead-letter
classification instead of scheduling another attempt.

All persistence goes through the `RetryPersistence` port: `schedule_retry` for
a durable retry, `record_terminal_failure` for a dead-letter classification, and
`clamp_terminal_cap` for the fallback described below.
`PostgresRetryScheduler` is its only production implementation, and the port
exists so unit tests can use a recording double to assert the at-most-one-write
contract without PostgreSQL. Do not add a second implementation speculatively;
extend the trait only when a real second backend exists.

`record_terminal_failure` takes a `TerminalRetryUpdate` value rather than its
five columns as positional arguments, and `schedule_retry` takes a
`RetryScheduleUpdate` for the same reason. A call site cannot transpose a task
identity, an attempt count, and a value that all describe the same row.

#### Attempt budget and policy decision

The domain owns the effective attempt budget for a delivery. `JobAttemptBudget`
and `BoundedAttempt`, in `backend/src/domain/jobs/retry/budget.rs`, hold the
job's stored limit and pair it with the attempt that just failed.
`JobRetryPolicy::decide` takes that `BoundedAttempt` and weighs it against the
policy ceiling, so the effective budget is the lower of the policy's ceiling
and the job's stored limit. No adapter computes an outcome or a delay of its
own; the wrapper applies what the policy returned.

Apalis Core 1.0.0-rc.9 backs off polling intervals. A delivery still needs
its own persisted deadline and attempt limits. Backon 1.6.0 adds a random
non-negative delay to the current interval. For a nominal ten seconds, a
jitter fraction of 0.2 and sample zero, Wildside requires eight seconds.
Retain the domain calculation and avoid a second middleware retry.

The Kani 0.68.0 harness calls the production terminal decision with arbitrary
positive attempts and policy ceilings, including the maximum, and any stored
limit. The independent Verus model counts remaining deliveries over natural
numbers. A restart cannot increase that count if both limits stay fixed and
the attempt never decreases. An operator requeue can change those premises.
Neither check establishes database durability or floating-point accuracy.
Run both checks from the workspace root on x86 Linux.

```sh
cargo kani -p backend --lib --harness retry_requires_room_under_both_limits
uv tool run --python 3.14 \
  --from git+https://github.com/leynos/rust-prover-tools@8529fbff81fc4d7f217f694551497abccf64d6b8 \
  prover-tools verus run --proof-file proofs/retry_budget.rs
```

#### Jitter source seam

`RetryingJobService` asks a `JitterSource` for exactly one `JitterSample` per
failed delivery. `ThreadRngJitter` is the production source: it draws from the
thread-local generator and falls back to `JitterSample::midpoint()`, which
leaves the nominal delay unchanged, if a draw cannot be represented.
`RetryingJobServiceConfig::new` installs it, and
`RetryingJobServiceConfig::with_jitter` replaces it.

Inject a fixed sample whenever a test asserts a scheduled delay. The usual
choice, `FixedJitter(JitterSample::midpoint())`, keeps the policy's nominal
delay so the expected `run_at` can be computed from the policy alone; another
sample exercises the jitter band. A zero jitter fraction is not a substitute: a
policy with no jitter would still pass if the wrapper never consulted the
source at all.

#### Delivery guards and the terminal-cap fallback

Every guarded write matches `id`, `lock_by`, `status = 'Running'`, `attempts`
equal to the count the delivery inherited, and the claim token its claim
stamped. Apalis increments the in-memory attempt on the first poll, so the row
holds one less than the delivery counts; `AttemptBounds` derives both values in
one place. Orphan recovery re-queues a stalled row with
`attempts = attempts + 1`, so a worker that stalled and later resumes holds the
same name but a stale counter, and its write is refused instead of overwriting
the decision of the delivery that replaced it. The attempt count alone is not a
delivery generation, because a dead-letter requeue resets it to zero: the token
is what separates the delivery that lost the row from the one that replaced it
under the same worker name. A delivery that never claimed binds no token, so
its write matches no row.

A terminal classification fails the delivery, which Apalis acknowledges as
`Failed`, and a failed row is fetched again while `attempts < max_attempts`. If
the terminal write itself fails, the wrapper therefore issues further guarded
writes through `clamp_terminal_cap`, which lowers `max_attempts` to the
terminating attempt with `LEAST(COALESCE(max_attempts, $cap), $cap)`. The
acknowledgement then leaves an unfetchable row, because the cap binds exactly
the value the acknowledgement stores as `attempts`. The fallback never raises a
cap and carries the same guards. It is idempotent, so a failed attempt is
retried up to three times with short waits: it runs only after another write
has failed, which usually means a transiently failing database, and one attempt
would leave the retired job fetchable for the rest of the delivery's life. A
refusal still ends the sequence, because the row is another actor's and a retry
would repeat their decision. Exhaustion logs `terminal_cap_clamp_exhausted` at
`ERROR`; nothing in a handler can protect a row whose writes the database
refuses. Parking `run_at` is deliberately not used: orphan recovery rewrites
`status` to `Pending`, which the fetch selects whatever the attempt count, so a
parked row would never run and would never be listed as dead either.

Backoff frees the worker slot, and the polling interval is a precision floor. A
crash between the in-memory attempt increment and its acknowledgement can lose
that one in-flight attempt. Do not install an in-process retry layer on these
pinned release candidates. See
[ADR-004](adrs/adr-0004-durable-retry-scheduling-for-apalis-jobs.md), [ADR-005](adrs/adr-0005-dead-letters-as-apalis-rows-behind-a-domain-port.md),
and the [operator runbook](runbooks/queue-retry-and-dead-letter-operations.md).

The queue BDD suites share `WorkerObservation` within their test worker harness
to run bounded polling and capture terminal and quiet-period counts. It is test
support, not a production worker abstraction. The environment-policy contract
similarly pairs each manifest's path and contents in a test-only `Manifest`
value so diagnostics refer to the source being checked.

#### Version-coupling canaries

`backend/tests/apalis_retry_canaries.rs` pins the behaviour the wrapper takes
from the pinned `apalis-postgres` release and its `apalis.get_jobs` function:
the scheduling columns and their names, which rows a fetch selects, the attempt
count a delivery inherits, and what an acknowledgement leaves intact. Add a
canary there only for behaviour an upgrade could change underneath the wrapper;
wrapper decisions belong in the unit and BDD suites. A failure in the canary
suite means the Apalis upgrade changed the contract, not that the wrapper
regressed. Shared fixtures live in `apalis_retry_canaries/fixtures`, so each
module reads as assertions about the contract.

`backend/tests/support/queue_retry_worker.rs` is the harness those canaries and
both retry BDD suites run. `run_queue_retry_worker` builds a worker over
`AttemptBoundStorage`, polls on a short interval, and stops after a quiet
period or at `DEFAULT_WORKER_DEADLINE`; `unique_worker_name` gives each
instance a distinct worker name so one instance's stale delivery cannot match
another's row. It is test support only: no production binary gains a worker
loop from this plan.

### Queue architecture and public API

Public production API:

- `ApalisRouteQueue<P>` – A type alias for the concrete Apalis-backed queue
  implementation. This is the supported public entry point for production code.
- `ApalisPostgresProvider` – The production `QueueProvider` implementation.
  Wraps `apalis_postgres::PostgresStorage<serde_json::Value>` and provisions
  the Apalis schema via `PostgresStorage::<(), (), ()>::setup`.
  `ApalisPostgresProvider::new(pool, queue_name, policy)` performs that
  provisioning and stores the policy's `max_attempts` as the attempt budget
  every job it enqueues carries. The constructor returns
  `JobDispatchError::Rejected` when the limit does not fit the signed `INTEGER`
  column Apalis stores it in, so an unrepresentable policy fails at
  construction rather than at the first enqueue.
- `decode_job<J>` – The worker-side decode boundary for JSON loaded from
  `apalis.jobs`. It is pure: it returns a validated versioned envelope or a
  bounded `JobDispatchError::Rejected` diagnostic; malformed and unsupported
  versions never reach a handler.

Implementation details within `outbound::queue`:

- `GenericApalisRouteQueue<P, Q>` – Re-exported beside the production alias
  because the BDD harness constructs the adapter with a test provider. It can
  parameterize the adapter over the queue provider type `Q`, so tests can
  substitute doubles, while production code should prefer `ApalisRouteQueue<P>`.
- `QueueProvider` – Declared `pub(crate)` inside the private
  `apalis_route_queue` module. Defines
  `async fn push_job(&self, payload: serde_json::Value) -> Result<(), JobDispatchError>`
  as the test seam; not part of the crate's supported public API.

### Background job payloads

Domain-owned job payloads live under `backend/src/domain/jobs`. They are the
only supported contract for values passed into `RouteQueue::enqueue`:

- The route boundary is typed in
  `backend/src/domain/ports/route_submission.rs`. `RouteSubmissionPayload`
  contains `RouteLocation` (`String` identifiers or `{lat, lng}` WGS84
  coordinate objects), `RouteCoordinates`, and optional `RoutePreferences`. The
  HTTP `RouteRequest` DTO converts to this payload before constructing the
  `RouteSubmissionRequest`; route job code does not recover fields from an
  untyped `serde_json::Value`.
- `RoutePreferences` contains optional `mode`, `themes`, `themeIds`,
  `interestThemeIds`, `avoid`, and `avoidStairs` values. Each preference list
  accepts at most 64 entries, and each string value, including `mode` and list
  entries, is limited to 64 UTF-8 bytes. The same deserialization limits apply
  to HTTP requests and persisted V1 payloads; `deny_unknown_fields` rejects
  unknown preference keys. The HTTP adapter's `RoutePreferencesSchema` mirrors
  the field and collection constraints for OpenAPI while keeping the domain
  type independent of Utoipa; deserialization remains authoritative for the
  byte-length bound.
- `GenerateRouteJob` is defined in
  `backend/src/domain/jobs/generate_route.rs`. Its typed
  `v1(GenerateRouteJobV1)` and
  `try_from_submission(&RouteSubmissionRequest, request_id, enqueued_at)`
  constructors copy typed route data and request metadata into
  `GenerateRouteJobV1` directly. They are infallible because they do not
  validate untyped JSON; malformed persisted envelopes are rejected during
  Serde decoding instead.
- `GenerateRouteJobV1` is a stable `#[serde(tag = "v")]` `"v1"` envelope with
  camel-case fields. Its current JSON shape is:

  ```json
  {
    "destination": {"lat": 51.5014, "lng": -0.1419},
    "enqueuedAt": "2026-06-14T12:00:00Z",
    "idempotencyKey": "33333333-3333-3333-3333-333333333333",
    "origin": {"lat": 51.5074, "lng": -0.1278},
    "preferences": {"mode": "walking"},
    "requestId": "11111111-1111-1111-1111-111111111111",
    "userId": "22222222-2222-2222-2222-222222222222",
    "v": "v1"
  }
  ```

  Locations may instead be identifier strings, and absent preferences are
  omitted. V1 uses `deny_unknown_fields`; additive changes require a new
  envelope variant and a reviewed snapshot, not an in-place V1 edit.
- Explicit `null` is rejected at both boundaries. The HTTP DTO rejects null
  `origin` or `destination` through the typed location deserializer and rejects
  `preferences: null` explicitly. Persisted V1 deserialization applies the same
  rule to missing or null required locations and to null preferences;
  `decode_job` turns malformed persisted payloads into
  `JobDispatchError::Rejected`.
- `EnrichmentJob` is defined in `backend/src/domain/jobs/enrichment.rs`. Build
  it through the fallible `EnrichmentJob::v1(EnrichmentJobParams)` constructor,
  which rejects `EmptyTags`, `TooManyTags`, and `TagTooLong`, then
  canonicalizes the tags. V1 permits at most 64 tags, with each tag no longer
  than 64 UTF-8 bytes. Deserializing a persisted V1 job applies the same
  validation, so workers never receive unchecked tag vectors from `apalis.jobs`.
- `EnrichmentJob::to_enrichment_request` converts the versioned job envelope to
  the vendor-neutral `EnrichmentRequest { job_id, bounding_box, tags }` port
  shape. `EnrichmentSource` owns that domain contract; each outbound provider
  adapter converts it into its vendor-specific query and maps provider errors
  back to `EnrichmentSourceError`.
- `BoundingBox` is the shared geographic value object in
  `backend/src/domain/bounding_box.rs`; it is the sole WGS84 bounding-box
  validator for jobs and offline ingestion. Its ordinary Serde shape is the
  offline API object (`minLng`, `minLat`, `maxLng`, `maxLat`), while durable
  enrichment payloads opt into `bounding_box::array_wire` to retain
  `[min_lng, min_lat, max_lng, max_lat]`. `GeofenceBounds` wraps this value
  object and adds only inclusive `contains` and `as_array` compatibility; it
  does not define a second validation policy. Split dateline-spanning inputs
  before building either domain value.

`GenerateRouteJob` construction accepts typed inputs directly and is infallible.
`EnrichmentJob` construction still returns its domain-specific tag validation
errors, and bounding-box construction returns `BoundingBoxError`. These are
distinct from `JobDispatchError`, which reports queue or worker-boundary
failures.

Both job families use a serde envelope with `#[serde(tag = "v")]`, currently
`"v1"`. V1 structs use `deny_unknown_fields`; do not remove that restriction.
Any additive schema change requires a new variant such as V2. A changed `insta`
snapshot for a V1 job is a signal to stop and cut a new variant, not to edit V1
in place.

Workers must pass persisted `serde_json::Value` payloads through
`outbound::queue::decode_job` before invoking a handler. The decoder applies
the envelope's Serde validation and reports malformed or unsupported versions as
`JobDispatchError::Rejected`. Missing or non-string versions, and otherwise
malformed payloads, use the fixed `malformed job payload` diagnostic. A
readable unsupported version gets an escaped diagnostic containing at most 64
UTF-8 bytes of the version; this diagnostic limit is unrelated to the V1
enrichment limits of 64 tags and 64 UTF-8 bytes per tag. The raw payload is
never logged. `decode_job` emits no warnings or metrics: roadmap item 5.2.2
defines no decode metric. The future 5.3.1 worker/consumer boundary owns safe
warning and rejection metrics. Retry and dead-letter policy are implemented by
roadmap item 5.2.3.

The payloads carry `idempotency_key` as part of the domain job contract. The
current `Cargo.lock` resolves `apalis-core` 1.0.0-rc.9 and `apalis-postgres`
1.0.0-rc.8, whose framework-native task identity is available. The adapter
nevertheless currently builds a task with the queue's attempt limit and calls
`storage.push_task(task)`; mapping the V1 field to `TaskBuilder::id(...)` is
deferred. Until that adapter mapping is deliberately introduced, the V1
`idempotency_key` is authoritative and remains the only documented source of
truth. Trace IDs are intentionally absent from V1; roadmap item 5.2.4 owns
trace propagation and must choose the trace carrier before adding any trace
field.

Domain job modules must not import Apalis, SQLx, Diesel, Actix, or outbound
adapter types. Adapter code serializes domain payloads at the boundary; domain
code defines the contract and validation rules.

### Offline bundle value objects

`ZoomRange` is the public offline-bundle value object for inclusive tile zoom
levels. Construct it with `ZoomRange::new(min_zoom, max_zoom)`, which returns
`Result<Self, OfflineValidationError>` and rejects `min_zoom > max_zoom`. Use
`min_zoom()` and `max_zoom()` to read the validated endpoints. Its Serde shape
uses camel case: `{ "minZoom": 12, "maxZoom": 16 }`.

`BoundingBox` remains the shared WGS84 owner. Offline code must reuse its
validation rather than define a parallel coordinate policy. At the offline
boundary, `OfflineValidationError::BoundingBox` wraps `BoundingBoxError`,
including through the `From<BoundingBoxError>` conversion, so the offline error
type preserves the underlying validation failure.

### Metrics conventions

Use ports in `domain::ports`, `NoOp` defaults, and Prometheus adapters in
`outbound::metrics`. Inject them at server composition; keep metric state out
of process globals and Prometheus out of domain/inbound code. Outbound adapter
tests may use Prometheus to assert isolated registries.

Keep metric label values closed at compile time. Use fieldless enums with
explicit label conversions rather than accepting arbitrary strings; this keeps
cardinality reviewable and prevents request data from becoming labels. For
small, bounded integer facts such as page size and returned-row counts, prefer
recording counters and deriving the value in query-layer semantics over adding
a histogram solely to recover the integer.

When a backend test combines `googletest` and `rstest`, use `#[gtest]` before
`#[rstest]`. The pinned `rstest` 0.26.1 and `googletest` 0.14.3 accept either
order and each registration ran once in a probe; `googletest::test` is not
exported in 0.14.3, so the attribute name is `gtest`.

Queue observability:

- `RouteQueueMetrics` – The domain-owned metrics port used by queue adapters
  to record enqueue, retry, and dead-letter outcomes without depending on
  Prometheus or process-global state.
- `RouteQueueOutcome` – The bounded outcome label type for queue metrics. It
  currently exposes only `success` and `failure`, keeping metric cardinality
  predictable.
- `RouteRetryOutcome` – The bounded durable retry label type. It distinguishes
  `scheduled` from `schedule_failure` without adding queue or job identifiers
  to metric labels.
- `RouteDeadLetterOutcome` – The bounded terminal-reason label type. It
  distinguishes `exhausted` from `fatal`.
- `NoOpRouteQueueMetrics` – The no-op implementation used by tests and
  metrics-disabled builds. Prefer it whenever a test is not asserting metrics
  behaviour.
- `PrometheusRouteQueueMetrics` – The Prometheus adapter in
  `outbound::metrics`. It accepts a `prometheus::Registry` at construction
  time, allowing tests to use isolated registries while production passes the
  default registry.
- Concurrency coverage – Queue tests spawn concurrent enqueue tasks through a
  shared `Arc<GenericApalisRouteQueue<_, _>>`, while metrics tests spawn
  concurrent `PrometheusRouteQueueMetrics` initialization attempts against an
  isolated registry. This keeps shared state and duplicate-registration
  behaviour covered without using process-global Prometheus state.
- `route_queue_enqueue_total{outcome=success|failure}` – A feature-gated
  Prometheus counter for enqueue throughput and outcome.
- `route_queue_enqueue_latency_seconds{outcome=success|failure}` – A
  feature-gated Prometheus histogram for end-to-end queue enqueue latency in
  seconds.
- `route_queue_retry_total{outcome=scheduled|schedule_failure}` – A
  feature-gated counter for durable retry scheduling results.
- `route_queue_dead_letter_total{reason=exhausted|fatal}` – A feature-gated
  counter for terminal retry outcomes.
- `route_queue_terminal_write_failure_total{reason=exhausted|fatal}` – A
  feature-gated counter for terminal writes the database refused or failed to
  apply, which change no stored state and so cannot be counted as dead letters.
- Retry policy belongs to one queue/job family. For a retryable failure the
  Apalis handler wrapper persists `run_at` before returning the failure to the
  PostgreSQL acknowledgement; it installs no in-process retry middleware.
  Terminal outcomes persist `wildside.retry.dead_reason` in the existing Apalis
  JSONB metadata instead of scheduling another attempt, and acknowledgements
  preserve that value and other metadata.
- Build every retry worker over `AttemptBoundStorage`, not
  `apalis_postgres::PostgresStorage` directly. `AttemptBoundLock` and
  `AttemptBoundLockService`, in
  `backend/src/outbound/queue/attempt_bound_lock.rs`, claim a row only while it
  still names the fetching worker, still holds the attempt count the fetch
  captured, and still carries the `wildside.retry.requeue_count` that fetch
  read. The claim then stamps a fresh `wildside.retry.claim_token` and carries
  it in the delivery context. The pinned acknowledgement matches a delivery on
  `id` and `lock_by` alone; `AttemptBoundAck` matches `id`, `lock_by`,
  `status = 'Running'`, the attempt count the row stored during the delivery,
  and that token. Together the fetch-bound claim and the token-bound
  acknowledgement keep a stale delivery from claiming or overwriting the row
  that replaced it, including the case where a requeue reset the attempt count
  and the same worker fetched the row again under the same name. Distinct
  worker names per instance remain a separate layer that keeps one instance's
  stale delivery from matching another instance's row.
- `tracing` – The adapter emits `debug` on enqueue success and `warn` on
  failure points (serialization, push, and setup failures), including latency
  and the adapter outcome.

Pagination observability:

- `PaginationPageMetrics` – The domain-owned port in
  `domain::ports::pagination_page_metrics` for recording delivered pages. Call
  `record`, never `increment`: `record` emits the structured event and then
  calls the required `increment` hook.
- `PaginationPageObservation` – The bounded page facts recorded by adapters:
  endpoint, traversal, outcome, limit source, effective limit, and returned
  rows. `PaginationPageObservation::new` saturates inconsistent rows and marks
  a short page terminal instead of panicking.
- `PaginationPageDelivery` – The value type grouping the limit, returned rows,
  and continuation signal passed to the observation constructor.
- `PaginatedEndpoint`, `PageTraversal`, `PageOutcome`, `LimitSource` – Fieldless
  label enums with `const fn as_label`. They keep the label set closed and
  cardinality reviewable.
- `NoOpPaginationPageMetrics` – The no-op implementation used in tests and
  metrics-disabled builds; it still calls the provided recording method, which
  emits the page-delivery debug event when the subscriber enables it.
- `PrometheusPaginationPageMetrics` – The feature-gated adapter in
  `outbound::metrics`. It takes a `prometheus::Registry`, registers and
  resolves every bounded label child at construction, and exposes
  `wildside_pagination_pages_total{endpoint,traversal,outcome,limit_source}` and
  `wildside_pagination_rows_returned_total{endpoint,traversal}`.

### Queue build requirements

The queue adapter requires:

#### Production dependencies

- `apalis-core` – Core Apalis job-queue primitives
- `apalis-postgres` – PostgreSQL storage backend for Apalis
- `sqlx` (features: `postgres`, `runtime-tokio-rustls`) – Async PostgreSQL
  pool used by `ApalisPostgresProvider`
- `serde` / `serde_json` – Payload serialization

The attempt-bound acknowledgement is generic over the delivery identifier type
the PostgreSQL backend assigns, which it names through the wrapped storage
rather than by depending on the pinned release's id crate.

The Apalis dependencies are pinned exactly to `apalis-core = "=1.0.0-rc.9"` and
`apalis-postgres = "=1.0.0-rc.8"` because their 1.0.0 final release changes the
queue integration contract. Re-run the V8 storage and acknowledgement canaries
before changing the pins. The upgrade is tracked in
[issue #550](https://github.com/leynos/wildside/issues/550).

#### Test infrastructure

- `pgtestkit` – Embedded PostgreSQL cluster for BDD tests
- `pretty_assertions` – Readable structural equality failures for job payloads
- No feature flags required; BDD tests are in the `tests/` integration
  harness and run unconditionally with `cargo test`

To run BDD tests locally, first prepare the worker as described in
[embedded PostgreSQL integration tests](#embedded-postgresql-integration-tests).
For example, select either target with the disposable test password:

```bash
# Run the Apalis BDD suite
PG_PASSWORD="${PG_PASSWORD:-wildside_embedded_test}" PG_EMBEDDED_WORKER="$PWD/target/pg_worker" \
  cargo test -p backend --test route_queue_apalis_bdd

# Exercise typed payload persistence and decode
PG_PASSWORD="${PG_PASSWORD:-wildside_embedded_test}" PG_EMBEDDED_WORKER="$PWD/target/pg_worker" \
  cargo test -p backend --test job_structs_postgres_bdd
```

On a host shared with other projects, set `PG_EMBED_ROOT` to a project-specific
path (see the direct-run example above) so the run does not share the per-user
default cluster tree with unrelated projects.

### Queue test infrastructure

**Unit tests** (run by default):

- Located in the `tests` module inside
  `backend/src/outbound/queue/apalis_route_queue.rs`
- Use `FakeQueueProvider` – an in-memory `QueueProvider` double that records
  all pushed payloads for assertion
- Use `FailingQueueProvider` – always returns
  `JobDispatchError::Unavailable`, for error-path testing
- Fast, deterministic, no external dependencies
- Run as part of the standard `cargo test` / `make test` gate

**BDD integration tests** (require embedded PostgreSQL):

- Feature file: `backend/tests/features/route_queue_apalis.feature`
- Step implementation: `backend/tests/route_queue_apalis_bdd.rs`
- Use `pgtestkit` to provision an embedded PostgreSQL cluster
- Apalis tables are created by `ApalisPostgresProvider::new()` in
  `backend/src/outbound/queue/apalis_route_queue.rs`, which calls
  `PostgresStorage::<(), (), ()>::setup(&pool)` after connecting a
  `sqlx::PgPool`
- Run as part of `cargo test --test route_queue_apalis_bdd` / `make test`

## Test timeouts: four tiers, outermost last

Four independent timers can end a test run, and the canonical statement of how
they must be ordered lives in the `generate-coverage` README in
[`leynos/shared-actions`][shared-actions-coverage]. All four are set here, and
until this was written the outermost one was set wrong.

| Tier                     | What it bounds                     | Where it is set                                                                                           | Current value                                         |
| ------------------------ | ---------------------------------- | --------------------------------------------------------------------------------------------------------- | ----------------------------------------------------- |
| Per-test `slow-timeout`  | one test                           | `.config/nextest.toml`                                                                                    | 60 s default; 300 s for the database-backed overrides |
| nextest `global-timeout` | the whole test run                 | `.config/nextest.toml`                                                                                    | 3,600 s (60 m)                                        |
| Cargo watchdog           | one `cargo` invocation, wall clock | `RUN_RUST_CARGO_WAIT_TIMEOUT`, read from the step, then the job, then the workflow; set at job level here | 5,400 s (90 m)                                        |
| Job `timeout-minutes`    | the whole job                      | job level in `ci.yml` and `coverage-main.yml`                                                             | 120 m (`build` too, since its cold run took 86m46s)   |

*Table: the timers that can end a run, innermost first.*

### The ceiling equalled the watchdog

Both coverage jobs were capped at 90 minutes, which is exactly the watchdog's
budget. The two clocks do not start together: the job timer starts when the job
starts, before the checkout, the toolchain setup and the database fixtures,
while the watchdog starts when `cargo` does. So a coverage step that spent its
budget was always cancelled by the job timer rather than reported by the
watchdog, and a cancellation discards the log that would have explained the
overrun.

The requirement is the watchdog plus the work outside its window, so the
ceilings are now 120 minutes.

### The three inner tiers were already sound

They do not move, and the contract records why each holds.

The 3,600 s whole-run budget sits above the 300 s largest per-test allowance,
so a database-backed test may spend its budget in full. The 5,400 s watchdog
sits above that budget plus nextest's termination procedure plus a cold build,
with 29 minutes to spare for the build. Hitting the global timeout starts that
procedure rather than stopping the run: on Unix nextest signals the process
group and waits `slow-timeout.grace-period`, five seconds here, before killing
it; on Windows termination is immediate and the grace period is ignored for
timeouts.

### What the ceilings are sized against

The watchdog plus the work outside its window, measured from the worst of
several runs rather than one:

| Lane                                  | Worst coverage step | Worst whole job | Outside the step | Run         |
| ------------------------------------- | ------------------- | --------------- | ---------------- | ----------- |
| `coverage-main.yml` `coverage-upload` | 928 s               | 1,450 s         | 522 s            | 33921794186 |
| `ci.yml` `coverage`                   | 406 s               | 447 s           | 59 s             | 33938872167 |

*Table: measured coverage-step and whole-job durations, read across ten
successful runs of each workflow.*

None of those runs was genuinely cold. One run is the coldest seen so far, not
a measurement of the cold case.

The widest gap is 522 s, so the contract allows 15 minutes. The requirement is
therefore 120 minutes: the 5,400 s watchdog, 900 s of measured work outside it,
and a 900 s margin. Both ceilings are 120 minutes, so each equals its
requirement exactly.

The margin is one of the three terms rather than slack above them. A ceiling
equal to the watchdog plus the work outside it cancels the job at the moment
the watchdog would have reported the overrun, and the report is the only thing
that makes an overrun actionable. On the trunk lane most of that gap is the
database fixtures and the artefact upload, which run outside the coverage step
and so outside the watchdog.

The contract also pins the condition each lane carries. A skipped step runs no
`cargo`, so its watchdog never arms and the tiers say nothing about it:
`if: false` on the step or on its job would leave a lane that looks bounded and
is not. The conditions are pinned rather than forbidden, because the one here
is legitimate: the pull-request lane skips Dependabot branches, whose bumps are
not changes worth measuring, and pushes, which the trunk lane covers. A lane
gaining, losing or changing a condition has to change this section with it, and
a lane appearing without an entry here fails the contract too.

### The contract

`tests/workflow_contracts/timeout_ordering_test.py` asserts all four tiers by
value over every job invoking the coverage action, in both the `.yml` and
`.yaml` extensions. It resolves the watchdog from the step, then the job, then
the workflow, as GitHub does, and it fails on a coverage-invoking job that
declares no ceiling at all. The readings it rests on live in
`timeout_budgets.py`, `nextest_budgets.py`, `nextest_durations.py`,
`coverage_lanes.py`, `lane_fields.py` and `repository_reading.py`, and are
exercised on their own in `timeout_reading_test.py`,
`lane_field_reading_test.py`, `repository_reading_test.py` and
`timeout_property_test.py`. `lane_fields.py` is where every field a workflow
declares is narrowed, so nothing above it reads a value the YAML loader has not
been judged on.

`repository_reading.py` is the only module that opens a file. Everything above
it takes text or parsed documents as an argument, so `coverage_jobs_of` is a
pure query over documents a caller supplies rather than a function that reads
`.github/workflows` whenever it is called without one. A file that cannot be
opened, or that is not YAML, fails there as a `RepositoryReadError` naming the
path, rather than several frames later inside a budget derivation whose
traceback names a key and not a file.

The rules three of those readings follow hold over more inputs than a table can
list, so `timeout_property_test.py` states each one once and checks it against
generated ones with Hypothesis: the required ceiling is the sum of its three
terms, the watchdog in force is the innermost level that sets one, and a
per-test budget is a warning period multiplied by a count of periods. Each rule
has a reading that agrees with every configuration in this repository and with
the rule nowhere else, which is what the generated cases are there to separate:
a ceiling taken as the largest budget agrees with every one-step job, a
watchdog taken from the first level present agrees with every lane that sets
exactly one, and a budget that ignores `terminate-after` agrees with every
multiplier of one.

Those readings are driven with controlled configurations rather than this
repository's files, because these files cannot exercise them. Every
`terminate-after` here is one, so a reading that ignored the multiplier
entirely would give the same answer; `period` and `grace-period` share an
inline table, so a substring match would take a grace period for a per-test
budget whenever it were the larger; and no job here runs the coverage action
twice, which is the case the ceiling arithmetic exists for. Each would pass
silently against the tree and fail the moment someone raised a multiplier or
added a second invocation.

`terminate-after` is optional, and a `slow-timeout` without it marks a test
slow and never stops it. The reading refuses that form rather than reporting
one period as the budget, because a number on a tier that does not exist makes
every comparison above it pass against nothing. Nothing here relies on the
looser reading: every profile and override in `.config/nextest.toml` sets
`terminate-after` explicitly.

The configuration is parsed with `tomllib` rather than matched as text. A text
match finds a key inside a comment, inside a `filter` string, or in a table
nextest never consults, and reports a budget the runner does not use. The
commented-out `global-timeout` is the case that matters most, because this
contract requires that tier to be present: a scraping reader would go on
reporting a budget somebody had switched off, and the four-tier contract would
pass with three. Parsing also keeps a profile's own table separate from its
overrides, so a budget can be attributed to the lane it governs.

The `build` job also carries a 90-minute ceiling. It invokes no coverage step,
so it is outside this contract.

[shared-actions-coverage]: https://github.com/leynos/shared-actions/blob/main/.github/actions/generate-coverage/README.md

## Cryptographic digest formatting

The backend hashes with `sha2` 0.11. That release finalizes to
`hybrid_array::Array<u8, _>`, which derefs to `[u8]` but implements neither
`core::fmt::LowerHex` nor `std::io::Write`. Two pre-0.11 idioms therefore no
longer compile, and both have a settled replacement in this repository:

- **Rendering a digest.** Encode it with `hex::encode` (already a direct
  dependency) rather than `format!("{:x}", …)`. The call sites that render a
  digest as hex follow this convention: `backend/src/bin/ingest_osm.rs`,
  `backend/src/domain/route_submission/mod.rs`, and
  `backend/src/inbound/http/session_config/fingerprint.rs`. Do not add a
  bespoke hex encoder; `hex::encode` already renders fixed-width lowercase
  digits, including leading zeroes. Not every hashing call site renders hex.
  `backend/src/domain/idempotency/payload.rs` and
  `backend/src/domain/ports/cache_key.rs` convert the finalized digest to
  `[u8; 32]` and keep the raw bytes, because `PayloadHash` stores the digest
  rather than its text form. On that path, `PayloadHash::to_hex` is the sole
  call to `hex::encode`; the conversion itself never renders text.
- **Feeding a hasher from a reader.** Read into a fixed-size buffer and call
  `Digest::update` per chunk rather than `io::copy(&mut reader, &mut hasher)`.
  `sha256_file` in `backend/src/bin/ingest_osm.rs` is the reference
  implementation, using an 8 KiB buffer over a `cap_std` directory capability.

Both breaks are pinned by compile-fail fixtures in `backend/tests/support/ui/`
(`sha2_digest_lowerhex.rs` and `sha2_hasher_io_write.rs`), driven by
`backend/tests/sha2_digest_formatting_compile_fail.rs`. If a future change
reintroduces either idiom — most plausibly by downgrading `sha2` to 0.10 — the
fixtures start compiling and that test fails. The sibling RustCrypto crates
move in lockstep with the same break: `sha1`, `sha3`, and `md-5` at 0.11, and
`hmac`, `hkdf`, and `pbkdf2` at 0.13.

## Spelling policy

Run the spelling gate with:

```bash
make spelling
```

The single pinned `typos-config-builder gate` command regenerates `typos.toml`
from the live shared dictionary and the repository-specific `typos.local.toml`
overlay, runs the pinned Typos binary over the whole tree including hidden
files, and enforces the shared phrase corrections Typos cannot express. Both
`make all` and `make markdownlint` depend on it.

`TYPOS_CONFIG_BUILDER_VERSION` in the `Makefile` pins the
`typos-config-builder` release the gate runs (currently `v0.1.3`). Raise it
together with the regenerated `typos.toml`, never on its own.

Because the dictionary is live, `typos.toml` must never be drift checked in
continuous integration. Never edit generated entries by hand; add narrow
repository-specific entries to `typos.local.toml` instead.

The builder refreshes the untracked `.typos-oxendict-base.toml` cache only when
the authority is newer than the local copy, and `.typos-oxendict-base.json`
records refresh metadata. A valid cache stays usable when the network is
unavailable.

Keep repository exceptions narrow: preserve external APIs, formal names, wire
values and immutable fixtures without adding ordinary bare-word exceptions.

Continuous integration installs Nixie 1.1.0 and Merman CLI 0.7.0 before
validating the repository's Mermaid diagrams with `make nixie`.
