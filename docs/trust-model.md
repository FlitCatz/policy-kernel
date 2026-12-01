# Trust model

The kernel decides from explicit typed observations. It cannot authenticate the
origin of caller-created JSON. A valid digest proves content consistency, not the
identity, execution, or permission of the producer.

## Boundaries

Current pre-merge publication uses `success` only for `READY_TO_MERGE` and
`failure` for both `BLOCKED` and `INCONCLUSIVE`. Titles, step outputs and exit
codes preserve the decision distinction. A required dedicated check therefore
blocks both non-ready results. Keep the invoking Actions job required as defence
in depth. Upgrade the runner binary and republish outstanding legacy neutral
checks before relying on this mapping.

Schema-1 check bindings and publication receipts retain their shape. Trusted-check
parsing authenticates the receipt and digest, not a decision status supplied by
the check title; it rejects legacy `neutral` conclusions and accepts `failure`
observations for either non-ready decision. No neutral-to-failure reinterpretation
is performed. Post-merge still requires an authoritative ready decision and an
actual `success` observation for `SHIPPED`.

| Component | Responsibility | Authority |
| --- | --- | --- |
| policy-contracts | Strict versioned wire parsing and schemas | No observation authentication |
| policy-core | Deterministic binding, provenance, review, sensor and merge decisions | Trust depends on authenticated inputs |
| policy-cli | Force advisory pre-merge evaluation; evaluate local scope and debt ratchet JSON; inspect supplied data; evaluate CI or signed local evidence for the [advisory gate](integrations/ci-gate.md) | Cannot issue a required check or authorize shipping |
| evidence-collector | Bounded explicit-argv execution and immutable artifact digests | Local execution alone remains untrusted |
| github-adapter / policy-ci | Authenticate current GitHub workflow and API observations; publish a bound check | Required Task 10 integration boundary |
| Consuming workflow and human owner | Preserve contributor identities, execute independent reviews, protect merge policy | Promotion requires separate owner authorization |

Every code-modifying execution belongs in modification evidence. Reviewers must be
independent of every contributor by both provider and execution identity. Calling
multiple agents from the same model provider is not provider independence. Model
prose naming a provider, a signature by itself, and a structurally valid CI-shaped
JSON object do not establish trusted provenance. The schema-2 controller
authenticates the opt-in [local-runner class](#local-runner-attestation)
using the signed statement, the approved scope and independent GitHub observations.

Policy schemas v3 through v5 require a digest-bound `required_reviews` object:
`minimum_reviewers` is a positive integer (1–4294967295),
`require_provider_independence` must be `true`, and `allowed_providers` is an
explicit list (empty permits any provider). The existing independence invariant
cannot be disabled: review providers must be distinct and independent of every
contributor, and execution IDs must be unique. Every supplied review must use an
allowed provider. Only distinct executions with `approved` status count toward
the quorum; waived findings do not turn a blocked report into an approval.
Below quorum is inconclusive with `PK-REVIEW-QUORUM`; an excluded provider produces
`PK-REVIEW-PROVIDER-NOT-ALLOWED`. Other provenance and blocking checks still apply.

V1/v2 policy documents retain their serialization and policy digests, but cannot
authorize readiness or shipping: `PK-POLICY-V3-MIGRATION-REQUIRED` requires owner
reapproval as v3. No implicit quorum is inserted under an old digest. Migration
adds `required_reviews`, changes `schema_version` to 3, and recomputes the policy
digest; evidence, current-run bindings, and approvals must bind the new digest.
V1/v2 reject the field, including null. V3 through v5 reject its absence, null,
zero quorum, or disabled independence. Direct Rust construction is checked too.
This policy version is separate from project-profile schema versions; existing
consumer project profiles are not automatically rewritten or reapproved.

The reference controller retains its floor of two approving providers. Its
`minimum_reviewers` configuration must equal
`max(2, policy.required_reviews.minimum_reviewers)`; the field is a consistency
assertion, not an independent policy knob. Policy-core enforces the declared
quorum by default for every caller, including local advisory evaluation and other adapters.

Policy v4 or v5 can independently opt into
[`owner_with_independent_agent_review`](integrations/owner-review-policy-v4.md).
For an authenticated owner-authored PR, a separate owner approval or authorizing
comment plus one independent approving automated review replaces the numerical
quorum. All providers remain independent of every modifier. Explicit actor fields
must also prove the reviewer is neither the PR author nor any modifier; names and
model prose do not prove independence. Other authors retain the declared quorum.
Missing or inconsistent identity evidence fails closed.

Owner and agent records must bind the current head and be fresh under both age
limits. Owner records also bind the repository. Owner authorization, agent reviews
and modifier identities require CI-grade observations even in advisory mode under
this option. Local-runner opt-in cannot satisfy these requirements. The observer
must authenticate actor identities and the explicit authorization in a comment;
core only validates supplied evidence. Absent new fields preserve existing policy
and evidence bytes/digests. The reference controller's floor is unchanged.

All identities bind the exact repository, PR number, PR head, policy and evidence
content, workflow run and explicit evaluation time. Unknown versions/fields,
missing evidence, stale timestamps, malformed digests, process failure, timeout,
truncation and authentication errors cannot become success. Clock readings and
GitHub access stay outside the core.

Sensor `required_when` conditions apply when any changed path matches. A
`not_applicable_when` exemption is valid only when its risks match and every
changed path matches one of its `path_globs`; an empty known change cannot be
exempted by a path condition. A mixed documentation and source change therefore
cannot use a documentation-only exemption. Sensor and knowledge path globs accept
a conservative subset of the [GitHub Actions filter syntax](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#filter-pattern-cheat-sheet).
Patterns match the whole normalized repository-relative path, case-sensitively.
Literal characters are ASCII letters, digits, `.`, `_`, and `-`, with `/` separating
nonempty segments (segments `.` and `..` are invalid). `*` matches zero or more
characters within a segment; `**` is accepted only as an entire segment and crosses
directories. Thus `src/*.rs` excludes `src/nested/lib.rs`, while `src/**/*.rs`
includes both `src/lib.rs` and `src/nested/lib.rs`. `**/README.md` also matches the
root `README.md`. Changed paths retain the existing normalization of backslashes,
repeated separators and `.` segments; parent traversal is rejected.

All other pattern characters and forms are rejected, including `?`, `+`, brackets,
braces, backslash escaping, negation (`!`), whitespace, non-ASCII literals, and
embedded/repeated globstars such as `**.js`, `a**b`, or `***`. Pattern lists are
unordered positive alternatives; GitHub's ordered exclusion/re-inclusion syntax
is unsupported. Invalid patterns yield `PK-SENSOR-PROFILE-INVALID` or
`PK-KNOWLEDGE-POLICY-INVALID`, even when their conditions would not apply.
An empty `path_globs` list still means any path; an empty pattern is invalid.

In particular, GitHub's `src/*.jsx?` means `.js` or `.jsx`, whereas globset's `?`
means one arbitrary character. This pattern now fails closed: use the two entries
`src/*.js` and `src/*.jsx`. Replace `**.js` with `**/*.js`. This subset keeps the
existing matcher small without silently accepting incompatible syntax. Existing
shipped profiles and fixtures use supported patterns and need no migration.

[Policy v5](integrations/policy-scope-v5.md) applies the same subset to
digest-bound PR scope rules. Complete changed paths select all matching rule
requirements, plus the path fallback when the change is empty or any changed
path matches no path rule. Label rules declare ASCII names and match them
case-insensitively against the complete PR label list. Both lists carry the
trust of their caller. A signed context binds the supplied values. The planned `gate` command
will read both lists directly from GitHub. Scope errors withhold readiness.

A blocked review whose Medium, High
and Critical findings are all validly waived does not conflict with an approving
review; any unwaived, expired or low-only blocked report still does. A gate that
withholds readiness without a reason fails closed with `PK-PRE-GATE-UNEXPLAINED`.
Authoritative execution and test adequacy evidence must name the manifest head.

## Local-runner attestation

The [policy v4 contract and current status](status.md#policy-v4-local-runner-contract)
describe the kernel's evaluation rules and reference implementation. The
[2026-11-12 decision record](decisions/2026-11-12-local-runner-attestation-adr.md)
accepts a design for letting a single-owner repository use signed local-runner
evidence for ordinary pull-request readiness. Native scope output remains
`local_untrusted`; a caller-supplied class is not authentication.

The design adds a trust class, `local_runner_attested`, that is distinct
from and weaker than `ci_observed` and `trusted_runner_attested`:

- A registered local runner signs a statement binding repository, head, tree, base,
  the filled scope and the run and result digests. The advisory PR gate checks
  contextual bindings against GitHub observations and checks approval using
  the template with named sources. A native check can declare separate local
  bindings so each evidence path is checked against its own policy values.
  If the base policy has local contextual bindings or explicit local binding
  overrides, the attester in gate mode applies the same template check to the
  local Git state before it starts the runner. In every mode the attester runs
  one explicit command in a clean worktree, checks the Git state and observation
  times, and verifies the raw evidence against the scope. When the scope is
  satisfied, it shows the owner a result summary and the SHA-256 of the exact
  signing bytes and waits for an explicit confirmation. The signing key is
  required to need the owner's touch or biometric confirmation for each signature:
  the controller verifies the SSH signature with `ssh-keygen -Y verify` against an
  owner-controlled `allowed_signers` file, accepts only hardware-backed
  security-key types, and then parses the SSHSIG signature blob to require the
  user-presence flag (`0x01`), which `ssh-keygen -Y verify` does not enforce.
  Registry entries carrying `no-touch-required` are rejected independently of
  the key-type check. Registered key validity is checked against controller time.
- The authenticated collection boundary verifies the signature against
  owner-installed keys, checks the bindings against GitHub observations,
  recomputes the scope verdict itself and promotes only the covered sensor and
  execution evidence to the new class. Core evaluation performs no cryptography.
- The authoritative verdict is computed in the lightweight GitHub job that already
  runs for each pull request. A local command can never issue it.
- A decision that relies on the class carries the informational reason
  `PK-PROV-LOCAL-ATTESTED`; such a decision cannot reach `SHIPPED` or promotion.

The core now enforces these default-closed rules in authoritative pre-merge
evaluation; advisory behavior is unchanged:

| Local-class evidence or policy condition | Result / reason |
| --- | --- |
| Sensor or execution, v4 block absent | Inconclusive / `PK-PROV-LOCAL-NOT-ACCEPTED` |
| Sensor or execution, CI condition matches or is invalid | Inconclusive / `PK-PROV-CI-REQUIRED` |
| Sensor or execution outside the local age window, including future times | Inconclusive / `PK-PROV-STALE` |
| Modification, review, agent-ready or knowledge | Inconclusive / `PK-PROV-LOCAL-CLASS-INVALID` |
| Valid, fresh sensor or execution with opt-in and no CI condition | Accepted / informational `PK-PROV-LOCAL-ATTESTED` |

CI conditions share sensor-profile validation: IDs must be nonblank and unique,
and every glob must be valid even if another dimension does not match. Conditions
are ORed; within a condition, risk and any-path restrictions are ANDed, with empty
dimensions matching everything. Missing context or invalid changed paths cannot
enable local acceptance. An empty condition list requires no CI cases.

The inclusive local age limit is measured from execution start against the
explicit evaluator clock, preserving sub-second precision. Local sensors require
a matching execution command digest; every matching start and the sensor's
observation must be fresh. Missing execution-start evidence fails closed with
`PK-PROV-BINDING-MISSING`. Local execution completions must also be fresh and
cannot be in the future. These local sensors and executions use the opt-in window;
other evidence and observations retain the global freshness limit. A longer local
window does not relax CI evidence freshness or advisory evaluation.
The context-free `validate_provenance` API retains its CI-grade-only behavior.
The local marker is informational in pre-merge, enters the decision digest, and
prevents shipping even with a successful bound required check.

The authenticated path enforces the following boundaries:

- Without a local-evidence block in the approved policy, the class is rejected.
- `local_untrusted` never counts in authoritative evaluation.
- Reviews, modifications, agent-ready observations and required knowledge are
  never accepted at the local class.
- Changes matching the policy's CI-required conditions need CI-grade evidence.
  Beyond security and dependency updates, static-analysis policy transitions,
  changes resolved only by hosted review records, and the scheduled main-branch
  check, this includes changes to the checking system itself (runner, check
  tooling, workflows, toolchain pins).
- Unregistered runners, unapproved scope templates, mismatched repository, head,
  tree or base, stale or future timestamps and an unsatisfied re-evaluation are
  rejected.
- Signatures from key types other than `sk-ssh-ed25519@openssh.com` and
  `sk-ecdsa-sha2-nistp256@openssh.com`, or whose security-key flags lack the
  user-presence bit, are rejected.

Residual risks accepted by the decision include environment divergence between
the local and hosted platforms, ignored build output, selective submission of
passing runs and a PR manipulating its own tests. A valid signature can
authenticate a fabricated record whose values and results satisfy the policy.
The scheduled hosted check of the main branch is the compensating control.
The owner chose explicit approval
of the displayed summary and statement hash on 2026-11-13. This binds the approval
to the bytes prepared by the trusted attester. The hardware touch itself proves
presence, and software running under the owner's account can still impersonate
the prompt or start a separate signing request. See the decision record for the
threat model and [current status](status.md#local-runner-attester) for validation
limits.

## Pre-merge and post-merge

Local evaluation always sets advisory mode before computing the decision digest.
This remains true under local-runner attestation: only the hosted
authoritative path can use the new class to authorize readiness. The
[advisory gate](integrations/ci-gate.md#signed-local-runs) verifies and reports
the class without that authority.
`inspect` validates typed decisions and bundle integrity, but cannot recompute or
authenticate a decision without its original evaluation input and trusted source.

`ReadyToMerge` is not `Shipped`. Shipping requires an authoritative ready decision,
the trusted required check that published its exact decision/policy binding, and
a protected merge of the same PR head. Check completion must precede the merge.
The receipt's protection claim must match GitHub's current branch observation.
The merge commit is distinct from the PR head, so squash is allowed. Direct,
unprotected and unsupported merge-queue observations cannot authorize shipping.
Under the local-runner core rules, a ready decision that relies on
`local_runner_attested` evidence also cannot authorize shipping.
Raw API authentication and check provenance must be established by Task 10;
core-only unit tests do not prove that boundary operates against live GitHub.

## Verification evidence

The obligation matrix and frozen legacy expectation fixtures preserve specified
behavior; they do not execute the historical application or prove shadow parity
against a deployed service. Property tests vary real inputs and exercise real
validators. Mutation testing covers the five authorization modules specified in
Task 11 plus sensor evaluation (`sensors.rs`), added on 2026-09-30. A completed nonempty run must contain zero missed mutations and zero
timeouts; unviable mutants remain separately counted, never counted as killed.
Tool failure, missing files, incomplete outcomes and skipped coverage cannot pass.

Knowledge claims and indexes supply context. Policy schemas v2 through v5 can
declare `required_knowledge` entries with `kind` (`lat_claim` or `code_graph_index`),
an exact `source` identity, and `required_when` conditions. An empty condition list
means always required. Otherwise any condition applies when both its `risks` and
`path_globs` match the current change; an empty dimension matches everything.
Globs use sensor path normalization and segment semantics, including rejection of
parent traversal.
Duplicate kind/source declarations and malformed conditions fail closed.

Each applicable requirement needs exactly one matching observation. Missing
knowledge, wrong kind, wrong source, head mismatch, source-set mismatch, insufficient
trust, duplicate observations, and invalid tool-version metadata have separate
`PK-KNOWLEDGE-*` reasons. Required knowledge must be `ci_observed` or
`trusted_runner_attested`, including in advisory evaluation. An adopted CodeGraph
requirement therefore needs CI regeneration or a trusted attestation binding its
exact tool version, index configuration digest, content digest, source-set digest,
and head. A local `.codegraph/` directory or LAT navigation document does not
satisfy that obligation. The controller must authenticate those observations;
caller-created trust labels remain insufficient. Knowledge cannot replace tests
or independent reviews.

The declaration and policy schema version enter the policy digest, and all
knowledge metadata enters the evidence and decision digests. Evidence bound to a
previous policy is rejected after adopting or changing a requirement. The new
reader preserves v1 policy serialization and digests, and accepts v2 policies
with no declaration without requiring knowledge. Legacy policies still require
the v3 review-policy migration above before readiness. A v1 policy cannot carry
`required_knowledge`, even an empty array or null; v2 rejects null. Old readers
reject v2 and unknown declarations. Evidence and decision wire versions remain
v1 because their existing fields already carry the required bindings. Existing
checks on supplied optional knowledge remain in force.
Project profiles and bootstrap are separate Tasks 12–14. Do not interpret the current SensorProfile
schema as proof that report normalization or a consuming project actually ran.

See [promotion and rollback](promotion.md) for the required evidence and explicit
separation between fixture drills and live operations.
