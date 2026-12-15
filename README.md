# policy-kernel

Deterministic Rust components for evaluating evidence against a release policy.
The kernel is independent of agent harnesses and model providers: it evaluates
typed input, produces typed decisions, and puts authentication and release
authority at explicit integration boundaries.

[한국어 문서](README_KO.md)

## What this repository provides

- Versioned policy, evidence, identity, and decision contracts with JSON Schemas.
- Deterministic pre-merge and post-merge policy evaluation in `policy-core`.
- A local advisory CLI and an authoritative GitHub Actions `policy-ci` boundary.
- Bounded evidence collection and shared TRX, Vitest and Playwright report readers.
- Native Contracts v1 for importing project-owned runs and evaluating approved scope.

`ReadyToMerge` is a decision over supplied evidence; it does not grant shipping
permission. A release still needs authenticated CI observations, an exact-head
required check, protected-branch merge evidence, and owner approval. Read the
[trust model](docs/trust-model.md) before using results for release work.

## Status and scope

The [Task 18 scope decision](docs/tasks/task-18/README.md) defines the kernel's
responsibility for deterministic evidence, scope and release decisions. The
[retirement ADR](docs/archive/specs/2026-12-08-managed-verification-retirement-adr.md) lifts the compatibility freeze for the managed runner,
bootstrap profiles and installer, and Jest report reader. Consumers run their
own checks and can submit the results through [Native Contracts v1](docs/integrations/native-contracts-v1.md).

The standalone [debt ratchet v1](docs/integrations/debt-ratchet-v1.md) compares
approved and proposed allowances with observed counts. It rejects increases and
context replacement; language analysis stays with the producer. It does not
grant execution trust or satisfy a scope or merge gate.

See the [consumer harness ownership record](docs/integrations/tjerp-adoption.md)
for the earlier transfer of product-specific checks. The
[SvelteKit fixture](examples/svelte-kit/README.md) exercises the maintained
native import and scope path.

The
[current status](docs/status.md) and [Task index](docs/tasks/README.md) identify the supporting evidence and
remaining implementation, integration, and operational conditions.
[Task 15](docs/tasks/task-15/README.md) records earlier implementation,
verification and remaining operational conditions.
Local implementation and verification through 15.10 are complete. Published
candidate `751fa76` passed hosted Release verification, the Rust 1.85/1.95
Ubuntu/macOS matrix and four native consumer jobs; see the
[hosted record](docs/archive/reviews/2026-09-16-task-15-hosted-verification.md).
Hosted mutation passed the former policy on that candidate (448 caught, 13
unviable, zero missed or timed out). Those results fail the strengthened policy:
every selected mutant must build and be caught. The
[mutation follow-up](docs/archive/reviews/2026-09-21-task-15-strict-mutation.md)
records the exact generation/replacement contract and subsequent local execution.
The new local rerun caught 449 native and 12 replacement mutants, with zero
unviable/missed/timeouts and five successful baselines. The twelve replaced
generator forms receive no caught credit. The measurements used a dirty candidate,
subsequently committed as `1d48a92` and integrated into remote main in `c79571e`.
No new hosted verification result is recorded here.
15.11 still requires operational evidence and owner approvals.
This does not claim a production promotion:
the live shadow window, protected-merge evidence, and independent-provider
reviews in the [promotion protocol](docs/promotion.md) remain separate
requirements.

A 2026-09-30 [codebase review remediation](docs/archive/reviews/2026-09-30-codebase-review-remediation.md)
tightens kernel semantics: a sensor not-applicable exemption must cover every
changed path, a fully waived blocked review no longer conflicts with an approval,
and a gate without a reason cannot leave readiness intact. Signed controller bytes
now come from explicit canonical JSON. That record contains local verification
only; no hosted result or promotion is claimed for it. A follow-up
[remaining area review](docs/archive/reviews/2026-09-30-remaining-area-review.md)
extends the strict mutation
gate to sensor evaluation, also with local verification only. The
[design decision changes](docs/archive/reviews/2026-09-30-design-decisions.md)
make configuration bindings location-independent, require head-bound execution
and adequacy evidence for authoritative evaluation, cross-check merge protection
against GitHub, and keep `*` in path globs within one segment (use `**` to cross
directories).

Sensor and knowledge path filters accept a [GitHub-compatible subset](docs/trust-model.md):
ASCII alphanumeric literals plus `.`, `_`, `-`, `/`, segment-local `*`, and
whole-segment `**`. Other syntax fails closed. Use separate `src/*.js` and
`src/*.jsx` entries instead of `src/*.jsx?`; negation and ordered exclusions are
unsupported.

The project is Rust-first. Repository execution logic, CLIs, verification tools,
report conversion and tests are Rust. Svelte and TypeScript are used in the
approved consumer fixture and declarative tool configuration under `examples/`.

## Requirements

- For source builds, Rust **1.85.0** is the declared native workspace minimum. The checked-in
  [rust-toolchain.toml](rust-toolchain.toml) keeps **1.95.0** with `rustfmt` and
  `clippy` as the reproducible development and release-verification default.
  See [Rust and dependency compatibility](docs/integrations/rust-compatibility.md).
- The exercised `policy-cli` and `evidence-collector` paths run without Rust or
  an agent framework installed. A compatible
  OS/system runtime and caller-selected external tools are still required.
  Repository verification commands such as `xtask check-residue` require Cargo
  and its selected Rust tooling.
- Git for the CI adapter and consumer-acceptance harness.
- OpenSSL for the authenticated controller and its cryptographic tests; see the
  [controller reference](action/controller.md) for owner-controlled trust anchors.

## Get started

Clone the repository, then build and test the locked workspace:

```console
cargo fetch --locked
cargo build --locked --workspace
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
```

The manifests use reviewed compatible dependency ranges and the checked-in
`Cargo.lock` records the exact tested resolution. Use `--locked` for reproducible
builds and checks; a newly resolvable compatible version is not automatically a
tested version.

Strict Clippy denies functions over 5 arguments or 2 bool parameters, using the
workspace lint configuration and `clippy.toml`. Run
`cargo run --locked -p xtask -- check-residue` to enforce the explicit allow-list
of internal crate dependency directions, reject path dependencies outside
workspace members, and run the existing runtime checks. Dependency violations
are reported together in sorted order. See
[structural verification gates](docs/integrations/structure-gates.md) for the
measured baseline, allowed edges and failure behavior.

The path-membership check also covers resolved local packages introduced by
Cargo patches or configuration. `cargo fetch --locked` caches dependencies for
all platforms before tests and the residue check read the full graph offline.

### Try local advisory evaluation

`policy-cli evaluate-pre` and `inspect` read a JSON file or `-` for standard
input. Pre-merge evaluation always runs in advisory mode.

```console
cargo run --locked -p policy-cli -- evaluate-pre tests/fixtures/pre-merge/ready.json
cargo run --locked -p policy-cli -- inspect tests/fixtures/evidence/valid.json
cat decision.json | cargo run --locked -p policy-cli -- inspect -
```

`evaluate-pre` exits 0 for `ReadyToMerge`, 2 for `Blocked`, 3 for
`Inconclusive`, and 64 for invalid input. `inspect` validates and displays a
typed decision or evidence bundle; it does not recompute or authenticate a
supplied decision.

`evaluate-scope --expected FILE --observations FILE` evaluates native local scope.
From v0.1.4, it accepts [process-check requirements](docs/integrations/native-contracts-v1.md#process-check-requirements)
on their own or alongside suite-backed requirements.
`evaluate-ratchet --rule FILE --observation FILE` compares approved/head debt
baselines with observed counts through the existing ratchet verifier:

```console
cargo run --locked -p policy-cli -- evaluate-ratchet --rule rule.json --observation observation.json
```

Both commands exit 0 for pass, 2 for non-pass, and 64 for invalid input.
`evaluate-ratchet` prints one deterministic `RatchetResultV1` JSON object,
including violation reasons on malformed or structurally invalid JSON inputs.
Missing files or invalid command arguments produce stderr diagnostics and no
JSON result. Either input may use `-` for stdin, but both cannot use it together.
See the [ratchet input and result contract](docs/integrations/debt-ratchet-v1.md#cli).

### Evaluate pull request evidence

```console
policy-cli gate --repo owner/repo --pr 42 --policy .policy-kernel/gate.json --output gate-42.json
```

On Unix, the advisory gate uses the caller's authenticated `gh`. It reads policy at the
tip of the PR's base branch and uses v5 path and label rules to select checks.
Set `require_base_tip` to `true` in that policy to report `not ready` for a PR
head that does not contain the current base branch tip. It is off by default, and
v0.1.7 and earlier reject the field. See
[Require the base branch tip](docs/integrations/ci-gate.md#require-the-base-branch-tip).
Native checks can share one CI job and artifact. The gate verifies the selected
checks and any group member whose observations appear in the artifact.
Native CI checks can bind commands and configuration to the PR base SHA,
head SHA, or a source inventory recomputed from the GitHub tree.
When the base policy opts in, the gate can verify a signed local run using
`--local-attestation`. Every nonblank, noncomment line in the base signers
registry must parse. An invalid entry yields `unknown` with its line number.
The signed scope must cover each locally routed check's
native rules and bindings under the same approved requirements file. Approval
covers the named sources in contextual bindings, and the gate checks the signed
values against the current PR. A locally listed native check can set
`source.local_bindings` for its signed local scope while CI uses `source.bindings`.
Use the same verifier version to sign and
evaluate the run. Sign again after upgrading. The gate prints `ready` (0),
`not ready` (2), or `unknown` (3) and writes a detailed JSON report. The verdict
identifies evidence classes and the report records advisory reviews.
Use the [evidence branch and dispatch workflow](docs/integrations/local-runner-signing.md#deliver-the-signed-run-through-an-evidence-branch)
to deliver the signed run and read the advisory verdict in GitHub Actions.
Use `protected_producer_paths` in the base gate policy to make changes to
matching evidence producer paths yield `unknown` for the whole gate, unless the
head already lacks a required base tip. Matching
ignores case.
Include indirect inputs such as configuration, lock files, and loaded scripts.
[Gate policy and artifact contract](docs/integrations/ci-gate.md)

## Workspace map

| Package | Purpose |
| --- | --- |
| `policy-contracts` | Strict, versioned wire types and schema source types. |
| `policy-native-contracts` | Native and debt ratchet v1 wire types, structural validation, schemas and conformance corpus; no importer. |
| `policy-native-verifier` | Typed local scope assembly, core evaluation and standalone debt ratchet; no adapter dependency or authorization. |
| `policy-core` | Deterministic policy, provenance, review, sensor, and merge evaluation. |
| `policy-cli` | Advisory pull request gate, local scope and pre-merge evaluation, debt ratchet comparison and typed-object inspection. |
| `policy-ci` | Authoritative GitHub Actions evaluation and dedicated check publication. |
| `evidence-collector` | Bounded explicit-argv execution with artifact digests. |
| `github-adapter` | GitHub observation and process adapter used by the gate and CI integration. |
| `policy-native-importer` | Unix adapter library and command: raw artifact/subject verification, shared-parser recomputation and failure retention; no scope decision. |
| `policy-record` | Unix producer command for approved checks and raw Native Contracts v1 runs. |
| `policy-sshsig` | Registered hardware key and SSH signature rule shared by the controller and the gate. |
| `policy-report-adapters` | Shared TRX, Vitest and Playwright readers. |
| `policy-acceptance` | Fixture and provenance helpers for SvelteKit native acceptance. |
| `xtask` | Schema generation and repository/release verification commands. |

## Schemas and repository checks

Generate the five checked-in contract schemas in [`schemas/`](schemas/):

```console
cargo run --locked -p xtask -- schema
```

The command resolves its workspace output directory itself, so it can be launched
outside the repository with Cargo's `--manifest-path`. Verify generated schemas,
the documentation surface, source-language residue, workspace dependency
directions and path membership, and a supplied mutation result with:

```console
cargo fetch --locked
cargo run --locked -p xtask -- check-residue
cargo run --locked -p xtask -- check-public-api target/doc schemas
cargo run --locked --offline -p xtask -- run-mutation-suite target/promotion-mutation
cargo run --locked --offline -p xtask -- check-mutation-suite target/promotion-mutation
cargo test --locked -p xtask
```

The suite covers all six core authorization modules, controller, sshsig, gate-local
coverage comparison and workflow-source. It rejects unviable, missed, timed-out
or incomplete results and
checks the unfiltered inventory against every native and typed replacement
execution. Use a new output directory each time. The per-inventory
`check-mutation-results OUTCOMES [--scope core|controller|sshsig|gate-local|workflow-source]` command
defaults to core; it cannot establish full-suite completion on its own. See the
[mutation contract and commands](docs/promotion.md#mutation-generation-and-execution-contract).

`xtask rollback-drill` compares caller-supplied normalized snapshots only. It
does not query or change GitHub. Its arguments and the live rollback procedure
are documented in [promotion and rollback](docs/promotion.md).

## Local code graph

This repository uses [CodeGraph](https://github.com/colbymchenry/codegraph) as a
local development aid for Rust source structure and impact analysis. It is not a
CI input, policy evidence, or release-approval mechanism. The generated
`.codegraph/` SQLite index is intentionally ignored by Git.

Install the CLI once, connect it to Codex, then create or refresh this
repository's index:

```console
npm install -g @colbymchenry/codegraph
codegraph install --target=codex --location=global --yes
codegraph init
codegraph status
```

Restart Codex after the MCP installation. With the index available, use the
`codegraph_explore` MCP tool for structural questions, or use CLI commands such
as `codegraph explore "How does pre-merge evaluation flow?"` and
`codegraph impact PolicySnapshot`.

The index auto-syncs only while the CodeGraph MCP daemon runs, and
`codegraph status` can report "up to date" for a stale index. Run
`codegraph sync` after editing sources, or install an optional local hook:

```console
printf '#!/bin/sh\ncommand -v codegraph >/dev/null && codegraph sync -q || true\n' > .git/hooks/post-commit
chmod +x .git/hooks/post-commit
```

## Knowledge graph

[`lat.md/`](lat.md/lat.md) is a [lat.md](https://github.com/vercel-labs/lat.md)
graph that links the documentation and anchors authorization rules to Rust
symbols in [`lat.md/kernel.md`](lat.md/kernel.md). Like CodeGraph, it is a
navigation aid, not policy evidence or a status authority. Install the CLI and
validate links and code references after every change:

```console
npm install -g --ignore-scripts lat.md@0.12.2
lat check
```

The Release verification workflow runs the same pinned `lat check` in its
`lat.md knowledge graph` job, so a renamed or removed anchored symbol fails CI.
Maintenance rules are in [AGENTS.md](AGENTS.md).

## CI integration

The current publisher maps `READY_TO_MERGE` to `success` and both `BLOCKED` and
`INCONCLUSIVE` to `failure`, retaining distinct titles and outputs. Upgrade the
owner-installed binary and republish outstanding legacy neutral checks before
relying on the dedicated required check alone; see [migration details](action/README.md#results).

The checked-in composite [GitHub Action](action/README.md) invokes an
already-built, owner-installed `policy-ci` binary through the absolute
`executable-path` input (default `/opt/policy-kernel/bin/policy-ci`). It verifies exact GitHub
workflow and head identity in a runner-controlled environment, then publishes
the `policy-kernel/pre-merge` check. Do not run it from a contributor-controlled
checkout or treat local `policy-cli` output as a required check.

`policy-ci` has `pre-merge` and `post-merge` commands and accepts only
authoritative mode. Its runner-controlled observations and CLI arguments are
documented with the action. The [authenticated controller reference](action/controller.md)
verifies independent observer and producer signatures before issuing a receipt;
its local cryptographic tests do not establish deployed provider services.
Policy schema 2 can require explicit knowledge evidence. Policies with no such
requirement continue to allow an empty knowledge collection.

Readiness requires policy schema 3 through 5 and a digest-bound `required_reviews`
block. Set a positive `minimum_reviewers`, `require_provider_independence: true`,
and `allowed_providers` (empty permits any provider). Core counts distinct approving
review executions; waivers do not count as approvals. V1/v2 documents retain
their bytes and digests but fail closed with `PK-POLICY-V3-MIGRATION-REQUIRED`
until explicitly reapproved as v3 with a new digest and bound evidence. The
controller's `minimum_reviewers` must equal `max(2, policy minimum_reviewers)`.
This does not migrate consumer project profiles or establish production approval.
See the [review requirements and migration](docs/trust-model.md).

[Policy v5 scope rules](docs/integrations/policy-scope-v5.md) select required
sensors from caller-supplied changed paths and a default for unmatched changes.
Label rules declare ASCII names such as `run-ci` and match them case-insensitively.
The caller is responsible for the completeness of both lists. V5
ignores caller-supplied risk. V1–v4 still require `risk` in any supplied context.

The additive [policy v4 contract](docs/status.md#policy-v4-local-runner-contract)
requires the same review block and optionally declares `local_runner_evidence`.
V1–v3 reject this field and preserve their bytes and digests. Evidence schema 1
now represents `local_runner_attested`, explicitly outside the CI-grade allowlist.
Core accepts this class only for sensor and execution evidence when v4 or v5 opts in,
no `ci_required_when` condition matches, and the local freshness window holds.
Execution start is measured against the evaluator clock; sensor observations and
their command-bound execution starts must be fresh. A longer local window does
not extend the global limit for CI evidence. Invalid conditions fail closed.
Reviews, modifications, agent-ready and knowledge never accept this class.
The informational, digest-bound `PK-PROV-LOCAL-ATTESTED` preserves readiness but
prevents `SHIPPED`. Advisory and `local_untrusted` behavior is unchanged.
The [schema-2 controller](action/controller.md#local-runner-verification)
authenticates registered hardware-key signatures, checks signed GitHub bindings
and approved templates, and recomputes scope before issuing this class. Schema 1
and signing bytes without local attestations are unchanged. The Unix
[`policy-local-attest` adapter](action/controller.md#issuing-a-local-attestation)
signs a satisfied result only after the owner confirms the summary and SHA-256
of the statement signing bytes. End-to-end fixtures exercise the full reference
path with simulated GitHub. See [key registration and gate signing](docs/integrations/local-runner-signing.md)
for the release binary's OpenSSH mode. Live consumer operation and promotion require
separate [deployment evidence](docs/promotion.md).

Policy v4 also supports an independent optional
[`owner_with_independent_agent_review`](docs/integrations/owner-review-policy-v4.md)
rule for a single-owner repository. A fresh owner approval or authorizing comment
plus an independent automated approval of the same head can satisfy core review
evaluation. Explicit actor identities and CI-grade evidence are required; local
runner evidence cannot supply reviews. Without the option the quorum is unchanged.
The reference controller's review floor and deployed integration are unchanged.

## Further reading

- [Architecture specification](docs/archive/specs/2026-09-04-policy-kernel-extraction-design.md)
- [Trust model](docs/trust-model.md)
- [Promotion and rollback protocol](docs/promotion.md)
- [Project verification and bootstrap design](docs/archive/specs/2026-09-07-project-verification-bootstrap-design.md)
- [Current status](docs/status.md)
- [Task index](docs/tasks/README.md)
- [Repository CI workflows](.github/workflows/)

## Native local scope

Use the [recorder guide](docs/integrations/native-recorder.md) to prepare an
approved scope and run project-owned checks with npm, pnpm, Yarn Classic,
Yarn Berry, Bun or .NET. It links frontend, .NET backend, and fullstack starters,
including Next.js command variants.

Import a quiescent artifact-only run directory with independently approved scope
and run/scope IDs, then evaluate the exported observations:

```sh
policy-native-importer --run-directory native-artifacts --output imported-run \
  --expected approved-scope.json --run native-run.json \
  --run-id independently-expected-run --scope-id independently-expected-scope
policy-cli evaluate-scope \
  --expected approved-scope.json --observations imported-run/observations.json
```

The importer preserves up to 64 MiB per artifact and 256 MiB per run. Test
reports parsed to verify or prepare claims have a 16 MiB per-report limit.
The raw report start may precede the recorded start by up to 1 ms to allow for
truncation and must be at or before the recorded completion time.
The importer preserves skipped tests for scope evaluation and rejects empty or retried
reports. Set a suite's `allowed_skipped_tests` to the exact `raw_identity` strings
it may skip. `maximum_skipped` always caps the count. Any skipped test not in
the list fails, so omitting the list or using `[]` disallows all skips.
An xUnit TRX run warning preserves a clean run only when its text is exactly
one skip notice naming a `testName` recorded as `NotExecuted` in the same report. Other
run warnings keep the suite non-pass.

Native Contracts supports [VSTest TRX reports from .NET 10 and .NET 11 GA](docs/integrations/report-formats.md#trx).
Regression fixtures cover xUnit passes, failures, and explicit skips from both SDKs.

Exit codes are **0** satisfied, **2** valid non-pass, **64** invalid or incomplete
input. Either file may be `-` for stdin, but not both. Output is `LocalScopeResultV1`;
trust remains `local_untrusted` and review `unmet`. This JSON-only command checks
typed consistency, not raw artifact authenticity, and never produces a pre-merge
or ReadyToMerge decision. Existing `evaluate-pre` exit codes remain 0/2/3/64.
See the [native contract reference](docs/integrations/native-contracts-v1.md).

The standalone importer command delegates to the same Unix library as the CI
gate. It exits **0** for a verified import,
**2** for a persisted rejection with `import.json` issues, and **64** for invalid
arguments/documents or filesystem errors. Only verified imports export
`observations.json`; exit 0 does not itself mean scope satisfaction. Input JSON
files stay outside the artifact directory; output must be fresh and disjoint,
with an existing symlink-free parent. See the [command contract](docs/integrations/native-contracts-v1.md#native-import-command).

For an envelope with empty `test_observations` and `mappings`, add repeated
`--report OBSERVATION=ARTIFACT` options to generate typed claims with the same
TRX, Vitest or Playwright parser used by the importer. Artifacts and their byte
digests must already be declared. Add `--map REQUIREMENT=SUITE` to explicitly
claim coverage by all executed tests in that suite; repeat it to combine suites.
Mappings are not inferred. Generated claims are persisted in `imported-run/run.json`
and then verified normally; no consumer Rust or parser implementation is needed.

One raw report belongs to one observation. Multi-project `dotnet test` runs
produce one observation per TRX, with separate observation/execution IDs and
independently approved suites/parser bindings per project in `ExpectedScopeV1`:

```sh
policy-native-importer --run-directory native-artifacts --output imported-run \
  --expected approved-scope.json --run native-run.json \
  --run-id independently-expected-run --scope-id independently-expected-scope \
  --report backend-domain=domain-trx --report backend-api=api-trx \
  --map AC-1=backend-domain --map AC-1=backend-api
```

Duplicate report/observation selections, unsafe paths, bad hashes or malformed
reports exit 64 before output creation. Failed tests and parser-level failures
remain non-pass at scope evaluation. See [claim preparation](docs/integrations/native-contracts-v1.md#claim-preparation-from-raw-reports).

The additive `LocalAttestationV1` statement and `SignedLocalAttestationV1`
envelope define local-runner wire data and structural checks. Scope-template
digests exclude the source subject and evaluation clock. These contracts do not
sign, verify signatures or authorize readiness; existing scope documents and
schemas remain unchanged.

### Install pinned native binaries

The [release workflow](.github/workflows/release-binaries.yml) builds the commands
with Rust 1.95.0 and `--locked` for macOS arm64 and Linux x64.
The v0.1.6 asset set includes `policy-local-attest` alongside `policy-cli` and
`policy-native-importer` per target, with `SHA256SUMS` and `SOURCE_COMMIT`.
Linux builds use Ubuntu 22.04/glibc 2.35; macOS builds use macOS 15.
Windows x64 users can run the Linux x64 binaries under WSL2.

Use the example below in a fresh directory to install the published `v0.1.4`
release, which includes process-check requirements.

```sh
set -eu
tag=v0.1.4
target=aarch64-apple-darwin # Linux x64: x86_64-unknown-linux-gnu
base="https://github.com/FlitCatz/policy-kernel/releases/download/$tag"
for file in "policy-cli-$target" "policy-native-importer-$target" SOURCE_COMMIT SHA256SUMS; do
  curl --fail --location --output "$file" "$base/$file"
done
shasum -a 256 --check --strict --ignore-missing SHA256SUMS
# Linux alternative: sha256sum --check --strict --ignore-missing SHA256SUMS
install_dir="$HOME/.local/bin"
mkdir -p "$install_dir"
install -m 755 "policy-cli-$target" "$install_dir/policy-cli"
install -m 755 "policy-native-importer-$target" "$install_dir/policy-native-importer"
```

Check `SOURCE_COMMIT` against the reviewed tag commit and pin that tag plus the
SHA-256 of both executables for each target in consumer configuration. For recurring CI installs,
verify against those committed checksum entries. Avoid `latest` and per-run
source builds. A downloaded checksum verifies bytes, not publisher authenticity.
See the [release contract](docs/integrations/native-contracts-v1.md#pinned-binary-releases).
