# Current status

## Scope reduction decision

On 2026-10-19, [Task 18](tasks/task-18/README.md) records the
[accepted ADR](archive/specs/2026-10-19-scope-reduction-adr.md): the kernel product
is deterministic evidence/scope/release decisions; new exact native tool
combinations and bootstrap presets stop. The parser extraction merged in
[PR 23](https://github.com/FlitCatz/policy-kernel/pull/23). The additive
[native contract](integrations/native-contracts-v1.md) supplies v1 types, structural
validation, crate-owned schemas and conformance vectors (PR 24). The importer merged in
[PR 25](https://github.com/FlitCatz/policy-kernel/pull/25), adding the Unix `policy-native-importer` adapter library for raw artifact/subject
verification, shared-parser recomputation and retained failure records. It exposes
no scope decision itself. Plan PR 5 added `policy-native-verifier`, which
assembles existing core evidence and evaluates independently approved scope, plus
`policy-cli evaluate-scope --expected FILE --observations FILE` (exit 0/2/64).
Successful imports export typed observations, including parser-level failure flags.
This path is local advisory only: trust is `local_untrusted`, review is `unmet`,
and no pre-merge decision or `ReadyToMerge` is produced. JSON-only evaluation
checks consistency; it does not authenticate raw artifacts.

Additive [local-runner attestation contracts](integrations/native-contracts-v1.md#local-runner-attestation-contracts)
define statements, signature envelopes and stable scope-template digests with
schemas and synthetic conformance vectors. This is a structural contract only;
signature verification, authenticated local-runner acceptance and promotion are
not established by it. Existing native v1 scope documents remain unchanged.

Plan PRs 6–7 transferred the harness to the consuming project, which adopted it.
Plan PR 8 completes stage 1 in implementation. The consuming project's main
branch at `3c62b9e` owns
`tools/policy-adoption`, pinned to policy-kernel `rev = 4df10fa` over public HTTPS.
The pinned dependency and its approved binary hashes are preserved. The former
product module, examples and catalog tests are
removed here. This records the stage 1 implementation boundary.

## Managed verification retirement

The [retirement ADR](archive/specs/2026-12-08-managed-verification-retirement-adr.md)
lifts the 2026-10-19 compatibility freeze for `project-verification`,
`policy-bootstrap`, their profiles and templates, and the Jest report reader.
The consumer usage review found no use of those paths. The maintained native
path imports project-owned runs and evaluates them against approved scope.
The TRX, Vitest and Playwright adapters and the advisory PR gate remain available.
Earlier managed execution and compatibility results are recorded in the
[pre-retirement status at `fe73ff6`](https://github.com/FlitCatz/policy-kernel/blob/fe73ff6584f64f72c92ee81ce8bd667c1c2e5946/docs/status.md).
The retirement does not establish a new authoritative decision or production promotion.

## Svelte consumer coverage

The synthetic [SvelteKit example](../examples/svelte-kit/README.md) runs its own
checks and exercises Native Contracts v1. The
[Svelte guide](integrations/svelte.md) describes the tested versions and the
success, failure and recovery cases.

## Standalone native recorder

The source-built [policy-record command](integrations/native-recorder.md) runs
consumer-approved commands and emits a raw Native Contracts v1 envelope for
the existing importer. Scope preparation is a separate step. The recorder
lives on the producer side of the [scope decision](archive/specs/2026-10-19-scope-reduction-adr.md).
Synthetic starters cover SvelteKit, .NET and a combined scope, with Next.js
variants and fixtures for five JavaScript package manager configurations.

## Native binary distribution

The CLI also implements `evaluate-ratchet --rule FILE --observation FILE` using
the existing [debt ratchet JSON verifier](integrations/debt-ratchet-v1.md#cli).
The published v0.1.3 binary includes this command. It prints `RatchetResultV1`
with exit 0 for pass, 2 for comparison failures and 64 for invalid input.

The Unix `policy-native-importer` command delegates to the existing adapter
library and exports `ImportedObservationsV1` only on verified imports. Its exits
are 0 (verified), 2 (persisted rejection) and 64 (invalid input/output error).
The standalone binary and the advisory CI gate share the same importer library.
Repeated `--report OBSERVATION=ARTIFACT` selections fill empty producer test claims
with the same report parser/projection before import; `--map REQUIREMENT=SUITE`
explicitly claims coverage by executed tests without inferring it. One TRX maps
to one observation and independently approved project suite, preserving all v1
wire contracts. [Claim preparation](integrations/native-contracts-v1.md#claim-preparation-from-raw-reports)
removes the need for consumer Rust or duplicated report parsers.
Native Contracts supports [VSTest TRX from .NET 10 and .NET 11 GA](integrations/report-formats.md#trx).
Captured xUnit fixtures cover shared parsing, native import, and scope evaluation.

The [version-tag workflow](../.github/workflows/release-binaries.yml) builds the
native commands with Rust 1.95.0 and `--locked` for `aarch64-apple-darwin` and
`x86_64-unknown-linux-gnu`, packaging per-target executables, `SHA256SUMS` and
`SOURCE_COMMIT`. [Consumer instructions](integrations/native-contracts-v1.md#pinned-binary-releases)
describe version and checksum pins. The
[`v0.1.0` tag run](https://github.com/FlitCatz/policy-kernel/actions/runs/43784765825)
published the first [binary release](https://github.com/FlitCatz/policy-kernel/releases/tag/v0.1.0)
from `e7d24be0c9d28a597addd237f5c1e79d1605c15a`. The
[`v0.1.1` tag run](https://github.com/FlitCatz/policy-kernel/actions/runs/44267290833)
published the [next binary release](https://github.com/FlitCatz/policy-kernel/releases/tag/v0.1.1)
from `30bd89ad79e82c39030193b2fe09973b9fa0a00e`. The
[`v0.1.2` tag run](https://github.com/FlitCatz/policy-kernel/actions/runs/44446908609)
published the [binary release](https://github.com/FlitCatz/policy-kernel/releases/tag/v0.1.2)
from `d9aa477e7563bba4ec787354a8a43ad779643f41`. The
[`v0.1.3` tag run](https://github.com/FlitCatz/policy-kernel/actions/runs/44464294671)
published the [binary release](https://github.com/FlitCatz/policy-kernel/releases/tag/v0.1.3)
from `614a65c81dbb85c107b19b19c48fda93a85d4733`.

The [`v0.1.4` tag run](https://github.com/FlitCatz/policy-kernel/actions/runs/45607074153)
published the [binary release](https://github.com/FlitCatz/policy-kernel/releases/tag/v0.1.4)
from `246c92186c880c63f1b6bd3b030a02dd14205e88`. This release adds
[process-check requirements](integrations/native-contracts-v1.md#process-check-requirements)
for native local scopes. A scope can require only process checks or combine them
with suite-backed requirements. Each required check needs a bound observation
with an accepted exit code. Results stay local advisory.

## Policy v5 PR scope rules

The v0.1.5 source supports [declarative PR scope rules](integrations/policy-scope-v5.md).
Policy v5 selects sensors from changed paths, a fallback, and additive PR
labels. Versions 1–4 retain their existing contract. Binary publication
requires a version tag. This change supplies kernel evaluation and the existing
advisory entry point.

## Advisory pull request gate

v0.1.6 introduced the Unix [`policy-cli gate`](integrations/ci-gate.md)
command. It reads the policy at the tip of a PR's base branch and applies v5 scope rules to
the current file and label observations.
The gate can evaluate latest-attempt native and light CI evidence, plus
`local_runner_attested` for configured native checks when base policy opts in
and the change is eligible. The signed scope must cover each check's
requirements, rules and bindings with the same approved file digest and only
declared exemptions on those items.
The one-line advisory verdict and evidence report identify the evidence classes.

The [v0.1.7 source](integrations/native-contracts-v1.md#v017-release-notes)
adds configurable evidence producer guards, case-insensitive protection for
producer and CI paths, shared native CI jobs, and contextual bindings for
native CI evidence. Binary publication requires a version tag.

The current source also accepts an opt-in
[`require_base_tip`](integrations/ci-gate.md#require-the-base-branch-tip) gate
policy field, which reports `not ready` for a PR head that lacks the base branch
tip. The v0.1.7 source does not include it.

## Policy v4 local-runner contract

The [policy schema](../schemas/policy.schema.json) accepts versions 1–5. V4
requires `required_reviews` as v3 does and optionally declares
`local_runner_evidence`; absence keeps local-runner acceptance closed. V5 accepts
the same optional block. V1–v3 reject that field, including explicit `null`, and
retain their serialization and digests. A present block requires nonempty, unique,
nonblank `allowed_runner_ids` without NUL, nonempty
`approved_scope_template_digests`, positive `maximum_age_seconds`, and
`ci_required_when` (a list of sensor conditions, empty allowed). Explicit `null`
is invalid in v4 and v5 too.

The [evidence schema](../schemas/evidence-bundle.schema.json) adds
`local_runner_attested` while retaining evidence schema version 1 and existing
document digests. This class is explicitly not CI-grade. Core acceptance rules
now allow it for sensors and executions only under a valid v4 or v5 opt-in block, a
change exempt from CI, and the local freshness window. The evaluator clock measures
age from execution start; local sensors also require fresh observations and
command-bound execution starts. The local window can exceed the global window
without extending CI evidence freshness. Future local completions are rejected.
CI conditions reuse sensor validation (nonblank,
unique IDs and valid globs); malformed conditions reject local evidence.
Modification, review, agent-ready and knowledge evidence at this class is always
rejected in authoritative mode. `local_untrusted` and advisory behavior are unchanged.

The informational `PK-PROV-LOCAL-ATTESTED` enters the decision digest without
lowering readiness; any decision carrying it cannot authorize `SHIPPED`.
Missing opt-in, CI-required changes and invalid evidence kinds have dedicated
`PK-PROV-LOCAL-NOT-ACCEPTED`, `PK-PROV-CI-REQUIRED` and
`PK-PROV-LOCAL-CLASS-INVALID` reasons; expired or future evidence uses `PK-PROV-STALE`.
The context-free provenance API remains CI-grade only. Controller authentication
and attestation issuance are described below.
The sibling K5 contracts are structural only. These core tests cannot establish real key
custody, honest runner execution, an authoritative CI decision, a protected merge
or production promotion.

## Policy v4 single-owner review contract

The core also implements the optional v4
[single-owner review rule](integrations/owner-review-policy-v4.md): an authenticated
owner-authored PR can use a separate fresh owner authorization and an independent
automated approval of the same head. Without this field the existing quorum is
unchanged. New actor metadata and CI-grade evidence are required; local-runner
evidence cannot authorize reviews. Controller authentication/adoption of these
observations is separate, and its existing provider floor remains unchanged.
This contract does not establish an authoritative live decision or promotion.

## Local-runner controller authentication

The [controller reference](../action/controller.md#local-runner-verification)
implements K6 with configuration schema 2, owner-installed runner key files and an
absolute SSH verifier executable. Only the two OpenSSH security-key algorithms
are accepted. `no-touch-required` options and signatures lacking the signed
user-presence flag receive separate rejections. Schema 1, absent/empty local
observations and their signing bytes retain existing behavior.

The observer authenticates local inputs and a separately observed GitHub head
tree. The controller verifies runner registration and policy permission,
repository/head/tree/base/source/run bindings, approved scope-template identity,
all input/result digests, satisfied scope recomputation and freshness at its own
clock. Only covered sensors/executions use `local_runner_attested`; their
adequacy is reconstructed from verified scopes. Other evidence retains the
existing producer/observer authentication and class. The
[structure gates](integrations/structure-gates.md) list its internal dependencies.
No report parser or contributor command execution enters the controller.

Local cryptographic fixtures generate temporary software keys and synthetic
FIDO-format SSHSIG signatures, including valid signatures lacking user presence.

## Local-runner attester

The Unix [attester adapter](../action/controller.md#issuing-a-local-attestation)
runs one explicit argv in a clean Git worktree, checks head/tree stability and
observation times, imports raw reports and evaluates the approved scope. A
satisfied scope prompts the owner with the result summary and the SHA-256 of the
exact statement signing bytes. Only confirmation on the terminal invokes the
external signer. The envelope and exact scope/observations from the import can
then be submitted to the controller through the authenticated observer.

The v0.1.6 release workflow also packages the attester. Its
[gate mode](integrations/local-runner-signing.md) uses OpenSSH and checks the
hardware handle's touch setting before signing. It binds the PR number and
base policy file digest as well as the native run statement. The gate reads
the key registry from the base commit and verifies signature, presence,
freshness and scope before accepting the attestation.

End-to-end fixtures use that adapter, the controller CLI and `policy-ci` with
simulated GitHub. An ordinary change reaches `READY_TO_MERGE` with
`PK-PROV-LOCAL-ATTESTED`. Representative policy paths for dependencies, static
analysis, hosted review and the scheduled-check workflow yield
`PK-PROV-CI-REQUIRED`. Fixture validation covers no live key custody, real
consumer execution, authoritative hosted decision, protected merge or production
promotion. Consumer integration and verification with an actual hardware key
remain outstanding.

## Timestamp library migration

On 2026-11-18 the workspace replaced `chrono` with `jiff` 1.0.1 because RustSec
marks every `chrono` release unmaintained (RUSTSEC-2026-0543), which failed the
dependency policy check for every change. Serialized timestamps, generated
schemas, freshness boundaries and signed bytes are unchanged for timestamps in
years 0000-9999. Leap-second (`:60`) input and offsets that move the UTC year
outside 0000-9999 are now rejected instead of serialized in a form that could not
be read back; see the [timestamp library note](provenance.md#timestamp-library).
The mutation contract was rebound to the edited sources. This records local
checks only; no hosted result, authoritative decision or production promotion is
claimed. The npm `picomatch` advisory in the native fixture audits is separate and
remains open.

## Policy v3 review quorum

The [review contract](trust-model.md) binds approving-review quorum and allowed
providers into policy schema v3. V1/v2 documents retain their digests but cannot
authorize readiness or shipping until explicit v3 reapproval, reported as
`PK-POLICY-V3-MIGRATION-REQUIRED`. Waivers do not supply approvals; the reference
controller mirrors the policy quorum with a floor of two. The v3 review change
left its then-current consumer profiles intact. The implementation did not
establish consumer reapproval, an authoritative decision, a protected merge, or
production promotion.

## P7 consuming project split-profile harness

The former P7 harness checked approved catalog completeness, report identities
and split source/head bindings. It now belongs to the consuming project's
`tools/policy-adoption`. [Task 18](tasks/task-18/README.md) records the ownership change.
Its product-specific assertions are no longer maintained in this workspace.
The following P8/P9 records retain their original execution scope and revisions.

## Consuming project P8 adoption and P9 first actual dry-run

P8 and P9 are complete in the consuming project's local-only repository (no
remote). On 2026-10-17, P8 branch commit `1fd96a79983a92be1a52871a6800c0ce687345f0`
was merged into its main branch with `--no-ff` as
`4cf51da42c6cda4f4544bb996e3da0e3e780dab4`. It delivered split profiles and
the run procedure, adopting policy-kernel
`4df10fa44f3bce79c0613bf8e918cd2d75222d68`; both profiles passed validation
and preparation, including frontend override and bundled-inventory checks.

On the same date, P9 branch commit
`3556ce981c04a6117bd9c762dca1821d0778be81` was merged with `--no-ff` as
`6e688e9d17a3a7e880c23aecc4d8b612634288b3`. FI-00 and fresh recovery on
execution head `f926418605d47d4036b064abfd116143fa329691` returned
**local scope satisfied**; FI-01–FI-09 were rejected as intended. The approved
SHA-256 of `config/policy/requirements.json` was
`4f3102ff93edc471084581903a5e2ffa8830b2cd2ebc05347f4df837d71ac74d`.
The later documentation and merge revisions are not new native execution heads.

The consuming project's records at those revisions are
`.planning/phases/10-policy-kernel-local-adoption/10-05-SUMMARY.md` for P8,
`10-06-SUMMARY.md` and `10-06-VERIFICATION.md` in that directory for P9,
and `docs/policy/local-adoption.md` for the procedure and completed-run pointer.
The local Git history of the consuming project records both the branch and merge
revisions.

Evidence remains **LocalUntrusted**, and the **review gate is unmet**: no
independent review was supplied and no pre-merge decision was produced.
Completion covers the selected ten criteria and the specified local fault matrix;
bundled dependencies remain `bundled, not individually audited`. It establishes
no Trusted evidence, authoritative decision, protected merge or production
promotion. Earlier dated records retain their contemporaneous scope and status.

## Local-runner attestation decision

On 2026-11-12 the [decision record](decisions/2026-11-12-local-runner-attestation-adr.md)
accepted a design for signed local-runner evidence for ordinary pull-request
readiness, with a new weaker trust class `local_runner_attested`. That decision
changed documentation only. Sibling structural contracts, the class's wire value,
the policy v4 contract and core opt-in acceptance are now implemented as described
above, including controller authentication and signed statement issuance. The
unsigned local collection path still produces `local_untrusted`, which cannot
authorize readiness. The [trust model](trust-model.md#local-runner-attestation) lists the
default-closed rules. The record supersedes the archived scope-reduction ADR's
local-evidence guardrail only for the authenticated attestation path.

## P3 explicit adequacy requirements

The core explains empty adequacy with `PK-ADEQ-POLICY-EMPTY` and requires
negative cases to map to executed tests. The
[adequacy contract](integrations/adequacy.md) describes these rules and the
legacy core evidence regression.

## 2026-09-30 codebase review remediation

The [remediation record](archive/reviews/2026-09-30-codebase-review-remediation.md)
covers a local change set on top of `91ee415`. It closes a not-applicable
exemption that matched any changed path, a review conflict that an extra approval
could trigger, and a pre-merge gate that ignored reasonless non-ready results.
Controller signatures now use explicit canonical JSON, and `policy-ci` JSON
inputs use the controller's bounded reader. The mutation contract was reconciled
with the edited sources. It records local checks only. Hosted results, a new
full mutation run and production promotion are not claimed. The Task 17 hosted
observations above remain bound to `f75796a`.

Hosted Release verification and Task 4 sensors later succeeded for the merge
commit `0510f41`. The subsequent [remaining area review](archive/reviews/2026-09-30-remaining-area-review.md)
makes bootstrap-installed files follow the umask and adds `sensors.rs` to the
strict mutation gate (557 of 557 local mutants caught). It likewise records local
checks only. Hosted Release verification and Task 4 sensors then succeeded for
`c8b74b9`. The later [design decision changes](archive/reviews/2026-09-30-design-decisions.md)
bind sensor configuration independently of checkout location, bind execution and
adequacy evidence to the head, cross-check merge protection with GitHub's branch
observation, and make `*` in path globs segment-local. They also record local
checks only.

## Implemented scope

The workspace provides typed policy and evidence contracts, deterministic core
evaluation, Native Contracts v1 import and verification, advisory and GitHub
Actions evaluation, bounded collection, and release verification. The
[Task index](tasks/README.md) lists historical scopes and supporting records.

## Task 15 local implementation and external conditions

[Task 15](tasks/task-15/README.md) records the earlier verification work and
the authenticated controller reference. The following results describe the
candidates and environments tested at that time.

Local native React, .NET, fullstack and alternate React/Jest runs passed on macOS
ARM64. Rust 1.85.0 and 1.95.0 each passed 340 workspace tests; three ignored tests
are counted separately (two native network cases were executed explicitly, one
live GitHub smoke remains ignored). Native empty/missing report and nested npm
omission regressions passed. Final mutation checks covered 461 mutants: 448 caught,
13 unviable, zero missed or timed out. Local 15.10 checks and the 15.12 record are complete;
see the [follow-up execution record](archive/reviews/2026-09-15-task-15-follow-up-verification.md).
These local observations were collected before committing the follow-up.
Published candidate `751fa760bb0fb85e8c7b739f1ef8f9dc782a1da0` subsequently passed
the hosted Rust 1.85/1.95 Ubuntu/macOS matrix and the Release verification job,
each with 340 passed / 3 ignored tests. Four hosted native jobs also passed:
React, .NET, fullstack and alternate Node/npm/Jest. The
[hosted execution record](archive/reviews/2026-09-16-task-15-hosted-verification.md)
binds those observations to the candidate, run, workflow, App and artifact hashes.
Hosted mutation run `35050598715` passed the former policy on the same candidate: 461 mutants,
448 caught, 13 unviable, zero missed or timed out. Its downloaded artifact matched
the GitHub SHA-256, and local Rust validation passed separately for the core,
controller and workflow-source inventories. Those observations do not satisfy the
new requirement that every selected mutation must build and be caught: the new
validator rejects the old core/controller results for nonzero unviable counts.

The [strict mutation follow-up](archive/reviews/2026-09-21-task-15-strict-mutation.md)
records the later dirty candidate based on `470dcf6`, all thirteen compiler
diagnoses, the retained product-source parentheses, and twelve exact typed
generator replacements. The Rust runner reconciles full generation, native
selection and replacement execution, and CI invokes the same path. The complete
local `full-02` rerun caught 449 native selections and all 12 replacements: 461
executed mutants, zero unviable/missed/timeouts, five successful baselines, and
zero missing or unmapped entries. The twelve ill-typed generator exclusions are
recorded separately and receive no caught credit. Rust 1.85 and 1.95 workspace
tests each passed 349 / 3 ignored. The incomplete `full-01` record is not accepted.
The tested changes were subsequently committed as `1d48a92`, merged into main
as `c79571e`, and pushed on 2026-09-21 with owner authorization. A remote ref
query confirmed main at `c79571e0ff4d05a3e1deca4f827d54a07e70467b` immediately
after that push. The merged workspace passed 349 tests / 3 ignored. The mutation
execution record retains its original dirty-candidate binding; no new hosted
result or mutation rerun of the merge commit is claimed.
These checks do not establish a production release or a new hosted CI result.

The controller verifies owner-configured observer/producer signatures and creates
version 2 workflow-bound receipts. Its local cryptographic/CI transport tests use
fixture keys and simulated GitHub. Actual attester services, complete production
ledger ingestion, isolated deployment, publishing App credentials and independently
observed required knowledge remain the consuming owner's responsibility. Collector
output remains LocalUntrusted; local CodeGraph/LAT files do not authenticate it.

GitHub's PR #6 record, queried on 2026-09-21, reports `MERGED` at
`2026-09-16T05:45:57Z`, with merge commit `e2d9f9e`; the earlier open-Draft
observation remains in its dated record. This code integration is not evidence of
a protected merge or production promotion. On 2026-09-16 the connected GitHub App could observe the
candidate's successful runs, but classic protection read returned HTTP 403
`Resource not accessible by integration`. The separate repository/parent rulesets
read returned HTTP 403 requiring GitHub Pro or public visibility. After user CLI
authentication was restored, both classic protection and repository/parent rulesets
returned the GitHub Pro/public-visibility requirement. A protection baseline remains
unavailable. No billing, visibility, protection or promotion settings were changed.

## Mutation follow-up after candidate 751fa76

Commit `470dcf6` parenthesizes the input-length cast in `controller::read_file`.
A local targeted cargo-mutants 27.1.0 run passed the policy-ci baseline and
compiled and caught the `>` to `<` mutation that previously failed to compile.
Its artifacts are in the feature worktree's
`target/task15-read-file-parentheses/mutants.out/` directory.

The later full rerun and strict gate are now recorded in the
[strict mutation follow-up](archive/reviews/2026-09-21-task-15-strict-mutation.md):
449 native selections and 12 typed replacements were caught, with no unviable,
missed or timed-out result. The earlier hosted evidence remains bound only to
`751fa76`; neither the targeted check nor the later local suite establishes
production readiness.

## Verified evidence

- The [strict mutation follow-up](archive/reviews/2026-09-21-task-15-strict-mutation.md)
  distinguishes the former permissive result from the strengthened policy and
  records exact generation/replacement accounting and later local observations.
- The [Task 15 hosted record](archive/reviews/2026-09-16-task-15-hosted-verification.md)
  records exact-candidate Release and native runs, artifact integrity, PR merge/head
  distinctions, recovered CLI authentication and remaining operational conditions.
- The [Task 15 follow-up record](archive/reviews/2026-09-15-task-15-follow-up-verification.md)
  records the new selection/audit/knowledge/controller behavior, native results,
  source and executable bindings, and current external constraints.
- The [Task 15 foundation verification record](archive/reviews/2026-09-12-task-15-foundation-verification.md)
  records the first implementation batch, framework-reference classification,
  two-compiler local checks, and the boundaries of that evidence.

- The [final codebase verification record](archive/reviews/2026-09-10-final-codebase-verification.md)
  records local automated checks and CI observations for its reviewed candidate,
  while also recording defects and unfinished work.
- The [Task 14 execution record](archive/reviews/2026-09-09-task-14-consuming-acceptance.md)
  records local native acceptance evidence for React/TypeScript, .NET, and
  full-stack fixtures.
- The [Task 14 remediation record](archive/reviews/2026-09-10-task14-remediation.md)
  records follow-up changes and validation context.

These records are evidence for their stated revisions and environments. They do
not authenticate a later candidate automatically.

## Not demonstrated in production

The repository does not claim a completed production promotion. The following
remain governed by the release protocol: an owner-approved candidate, authenticated
exact-head required-check observations, protected-merge evidence, the required
shadow window, independent-provider reviews, and a live rollback observation.

## Canonical references

- [Task index](tasks/README.md)
- [Task 15 consolidated follow-up](tasks/task-15/README.md)
- [Trust model](trust-model.md)
- [Local-runner attestation decision](decisions/2026-11-12-local-runner-attestation-adr.md)
- [Promotion and rollback protocol](promotion.md)
- [Native Contracts v1](integrations/native-contracts-v1.md)
- [Report formats](integrations/report-formats.md)
- [Svelte adoption](integrations/svelte.md)
