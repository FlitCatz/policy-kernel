# Advisory pull request gate

Run the distributed `policy-cli` on Unix with authenticated `gh`. Grant the
caller read access to the repository's contents, pull requests, and Actions.
The gate uses GitHub REST GET requests with those credentials.

```console
policy-cli gate --repo owner/repo --pr 42 --policy .policy-kernel/gate.json --output gate-42.json
```

The policy path is repository-relative. For an open PR, the gate resolves the
current tip of its target branch and reads the policy at that commit. The default
output is `gate-evidence.json`. Choose a new path on each run. The report includes
the policy bytes' SHA-256, the PR's reported base SHA within each PR observation,
the independently resolved initial and final base tips, the resolved checks,
workflow and job identities, native import and scope diagnostics where applicable,
and advisory review states. Review state and review read errors never affect the
verdict. The gate publishes no check, status, or comment.

| CLI line | Exit | Meaning |
| --- | ---: | --- |
| `ready: …` | 0 | Every required check has passing evidence. The line names the evidence classes used. |
| `not ready: …` | 2 | The evidence is complete and a required check did not pass, or the head lacks a [required base tip](#require-the-base-branch-tip). |
| `unknown: …` | 3 | The policy, scope, or evidence could not be established, or an observation became obsolete. |
| CLI diagnostic | 64 | Invalid command arguments or failure to write the report. |

When a required check's evidence is unknown, the report returns `unknown` and keeps
any separately observed failures. It re-reads the selected workflows and the PR.
Changes to the selected run or attempt, PR state, head or base, independently
resolved base tip, labels, or reported file count invalidate the evidence.
Closed and merged PRs yield `unknown`.

## Base policy and check sources

Use a JSON document with a `policy` object and a `checks` array. The
[policy-kernel gate policy](../../.policy-kernel/gate.json), which this
repository uses for its own pull requests, uses light evidence. The
`policy` object follows the [policy v5 contract](policy-scope-v5.md). The gate
resolves its path and label scope rules and derives a sensor profile from the
check IDs. Omit the optional `sensor_profile_digest`
in a standalone gate policy. The gate uses `max_evidence_age_seconds` and
reports review observations for reference.

Each check has a unique `id`, an exact workflow file path under
`.github/workflows/`, an exact `job` display name, and a `source`. IDs use ASCII
letters, digits, hyphens and underscores. For matrix jobs, use the full display
name. Path and label rules can require different checks. A rename contributes
both paths. A job can be bound to one light check or to one or more native checks.

- `{"kind":"light"}` requires a completed successful job on the selected
  workflow attempt. The evidence record marks it as `light`.
- `{"kind":"native", …}` requires the named job and verified NativeRunV1
  evidence. Use this for jobs that upload native artifacts. Evidence never
  falls back to light mode when an artifact is missing or rejected. Only a
  successful job proceeds to artifact intake.

Both forms map a required job's conclusion the same way. A job that concluded
`failure` or `timed_out` yields `not ready`. A cancelled, skipped, neutral, or
other unsuccessful job yields `unknown`.

The run and changed-file rules below apply to a head that passes the
[required base tip](#require-the-base-branch-tip), when the policy sets it.

The gate selects the newest non-skipped `pull_request` run for each required
workflow at the observed head. GitHub must link the run to this PR. GitHub does
not link runs for a PR opened from a fork, so such a PR yields `unknown`. A head
branch with more than one open PR in the repository also yields `unknown`, as
does a candidate run that links multiple PRs. A queued or in-progress newer run
withholds readiness. GitHub may carry forward jobs on a partial rerun, so the
gate checks that required jobs actually started during the latest attempt. Use a
full rerun when evidence for carried-forward jobs is required. An unrelated job
failure does not override the scoped checks.

On such a head, changes under `.github/workflows/` or `.github/actions/` yield `unknown`,
including a rename into or out of either directory. A changed path that names
`.github`, `.github/workflows`, or `.github/actions` itself, such as a symbolic
link, also yields `unknown`. These comparisons ignore case by the same rule as
producer paths below. The base-branch policy controls which checks are required.
The workflow-change rule withholds readiness when the PR edits any CI workflow
or action, whether or not a required check uses it, because the evidence from
that PR cannot be trusted.

Set the optional top-level `protected_producer_paths` array in the gate policy
to protect evidence producers, for example
`"protected_producer_paths": ["tools/evidence/recorder.rs", "scripts/collect-*.sh"]`.
Patterns use the same [glob subset](../trust-model.md#boundaries) as v5 path rules.
The gate matches producer paths without regard to case, using Unicode full case
folding against ASCII patterns. Non-ASCII characters that fold to one or more
ASCII letters match those letters. For example, `ﬁ` (U+FB01) matches `fi` and `ſ`
(U+017F) matches `s`. The v5 path rules remain case-sensitive.
A changed path that names a parent directory of a pattern also matches, because
a symbolic link there can replace the directory at checkout. The parent
directories are the literal segments before the first segment with a wildcard.
For `tools/evidence/recorder.rs` and `tools/evidence/**`, they are `tools` and
`tools/evidence`. A pattern whose first segment has a wildcard, such as
`**/recorder.rs`, does not protect its parent directories.
Include indirect inputs that can change how a producer works, such as build or
tool configuration, dependency lock files, and scripts that the producer loads.
Omit the field to leave producer paths unconfigured. An empty array or invalid
pattern yields `unknown` with a policy error.

This repository's [gate policy](../../.policy-kernel/gate.json) lists known
inputs to the `verify` job, including the verifier source, workspace and member
manifests, the lockfile, toolchain selection, the ignore files that the schema
check reads, and Cargo, Clippy, rustfmt, dependency policy, and audit
configuration. On a head that passes any required base tip, a match makes the
whole gate `unknown`, even when `run-ci` also
requires the `lat.md knowledge graph` check. Cargo dependency-update
PRs from Dependabot get `unknown` because they change a protected manifest or
lockfile.

The gate uses the list at the tip of the PR's base branch. An addition,
modification, deletion, or rename with either path matching the list or naming
one of its literal parent directories yields `unknown` with the matching path in
the reason, unless the head already lacks a required base tip. The same changed-file check applies before reading CI jobs or signed
local runs.

## Require the base branch tip

Set the optional top-level `require_base_tip` to `true` in the gate policy to
withhold readiness from a PR that is behind its base branch:

```json
"require_base_tip": true
```

The gate compares the base tip it resolved with the PR head through GitHub's
commit comparison. A head that does not contain the tip yields `not ready`, and
the line names the tip and the number of base commits the head lacks. The gate
decides this before it reads the changed files, CI or signed local runs, so the
report lists no checks. It applies even to a PR that would otherwise be
`unknown`, such as one that edits a workflow or whose head branch has another
open PR. A head that contains the tip is
evaluated as usual. A comparison that cannot be read or does not match the tip
yields `unknown`.

The field is `false` when omitted. v0.1.7 and earlier reject it, so every PR
they evaluate under such a policy is `unknown`: update the binary that runs the
gate before you add the field. As with other policy changes, the value at the
base branch tip applies, not the one in the PR.

The verdict describes the base tip at the time of the run, and a status you
publish from it stays on the head commit when the base branch moves. To keep
statuses current, run the gate again for open PRs after each base branch push.

## Signed local runs

To use a registered local runner, the base policy must opt in with
`policy.local_runner_evidence` and the gate document must declare
`local_attestation`. Name the required native checks that the approved combined
local scope covers. Other required checks keep their CI source. A single
signed run can cover all selected checks from that list. A listed check is
ready only when the signed expected scope contains each of its declared native
requirements, observation rules, and command, configuration and parser bindings.
A check's [local override](#local-binding-overrides), when declared, supplies those
bindings.
A check listed in `local_attestation.checks` can use fixed
`ObservationBindingV1` entries and [contextual bindings](#contextual-bindings).
The contextual binding ID rule below applies to the gate policy as a whole. A
violation makes the policy invalid, including when CI would be required for
that PR. The approved requirements-file digest must match. A signed exemption whose
`scope` names one of the check's requirement or observation IDs must also
appear in the check's declared exemptions. An uncovered check yields
`unknown` with a reason identifying the mismatch.

```json
{
  "allowed_signers": ".policy-kernel/allowed_signers",
  "checks": ["verify"],
  "ci_required_labels": ["run-ci", "security", "dependency-update", "hosted-review"]
}
```

Pass the attester's output directory to the gate.

```console
policy-cli gate --repo owner/repo --pr 42 --policy .policy-kernel/gate.json \
  --local-attestation /work/attested --output gate-42.json
```

The directory supplies `gate-attestation.json`, `expected.json`, and
`observations.json`. The gate reads the public key registry at the same base
branch tip as the policy. It checks the signature and user-presence flag,
enforces the approved runner and template, compares the exact PR number, head,
tree, base and policy-file hash, and recomputes the scope result. A missing,
stale, unregistered, mismatched or unverifiable local run withholds readiness
for checks routed to local evidence. See the
[registry rules](local-runner-signing.md#create-and-register-the-key).
For hosted evaluation, the [evidence branch and dispatch workflow](local-runner-signing.md#deliver-the-signed-run-through-an-evidence-branch)
deliver those files and retain the advisory verdict in the dispatch job's log
and JSON artifact.

The base policy approves the combined scope template under
`policy.local_runner_evidence.approved_scope_template_digests`. The approval
digest hashes `{requirements, observations, maximum_age_seconds, mode}` under
the existing `scope_template` role. The gate takes the observations from the
signed scope's binding list in order. For a contextual binding, it first
checks that the signed binding equals a candidate rendered from the base
policy, then hashes that policy binding document with its source names and
choices. Omitting `parser` and setting it to `null` render the same binding but
give different approval digests. Fixed bindings are hashed as recorded, so a fixed-only scope keeps
its existing digest. The signature still covers the scope with its filled-in
bindings. The gate computes the approval digest only after the submitted
documents match the signed run. If the template lacks approval, the refusal
includes the computed digest. In gate mode, the
[attester](local-runner-signing.md#sign-the-current-pr-run) applies the same
template rules before it starts the runner when a locally listed check has a
contextual binding or declares `source.local_bindings`. It refuses an unapproved
template with the same digest and shows the approved digest for signing.

Declare each contextual binding ID once across all checks listed in
`local_attestation.checks`, including checks outside the current PR's scope.
This rule applies to the binding lists selected for local evidence.
A second declaration of the ID is a gate policy error even if its template is
identical. A contextual ID also cannot be a fixed binding ID in those checks.

Local `pull_base_sha` uses the current base branch tip, which must equal the signed
base. When a signed scope uses `source_inventory`, its
`subject.source_inventory_digest` must match the inventory recomputed from
the GitHub PR head tree. The gate uses the same recursive tree validation as
for CI. Scopes without that source need no recursive tree read.

The gate uses CI for every required check when a configured CI-only label or
`ci_required_when` condition matches, or when the PR changes the gate policy or
key registry itself. Labels match case-insensitively. Risk-specific conditions
are treated as potentially applicable because the gate has no independent risk
observation. A risk-only condition forces CI, and a path-and-risk condition
forces CI when its path matches. The workflow/action edit rule applies even
when every required check would use local evidence. Configure the
repository's checking tools, runner and toolchain pins as CI-only paths, and
route security and dependency updates, static-analysis policy transitions,
hosted-review exceptions and scheduled main checks to hosted CI.
Route Dependabot PRs to hosted CI as well. Add dependency lockfile paths to
`ci_required_when` so the rule also works when labels change or are absent.
Dependabot's [default label](https://docs.github.com/en/code-security/tutorials/secure-your-dependencies/customizing-dependabot-prs#labeling-pull-requests-with-custom-labels)
is `dependencies`. Include it if you also route those PRs by label.

The one-line verdict and the JSON report identify `local_runner_attested` and
`ci_observed` when a verdict uses each class. The report includes the verified
statement and the class for each check. See [key registration and signing](local-runner-signing.md).

## Native job artifacts

A native `source` provides the approved `requirements` (`RequirementsV1`)
and `bindings`. Each binding is a fixed `ObservationBindingV1` or a
[contextual binding](#contextual-bindings) rendered by the gate. Every selected
native check requires its declared native scope. The artifact, importer and
verifier use the [native v1 contract](native-contracts-v1.md).

- Upload `native-run-<key>` from the job. The optional `artifact_key` in the
  base policy defaults to the check ID. An artifact key can identify only one
  job within a workflow.
- The ZIP contains `run.json` at the root and raw files under `artifacts/`.
  `NativeRunV1.artifacts[].path` is relative to `artifacts/`.
- Use `<GITHUB_RUN_ID>-<key>` for `subject.run_id` and `<key>` for
  `subject.scope_id`. GitHub's run and artifact metadata must agree with the PR.
  The gate binds the artifact to the run attempt and the selected job's time
  window. GitHub's artifact metadata has no uploader job identity. Earlier
  attempts' artifacts are excluded using the attempt start time. An
  expired upload or multiple candidates for the same job withholds readiness.
- Record the actual checkout SHA. The gate accepts the PR head SHA or a
  two-parent checkout with that head as the second parent and the same Git tree.
  GitHub supplies the checkout identity. Set digests in the producer's subject
  describe its inputs. When a source inventory artifact is supplied, its
  verified raw digest must agree with the subject.
- An envelope that already contains test claims goes directly to the importer.
  For an empty envelope, optional `reports` entries name `observation_id` and
  `artifact_id`. Optional `mappings` entries name `requirement_id` and
  `suite_id`. Both arrays use the existing native claim preparation and
  importer with the parser and requirements supplied by the base policy.

The archive download is capped at 64 MiB and checked against the size and
SHA-256 returned by GitHub. Extraction accepts stored or deflated regular
files and caps each entry at 64 MiB and the archive's expanded files at 256
MiB. The importer checks raw hashes and recomputes report claims. The verifier
applies the base policy's command, configuration, result and test bindings.
Evidence from multiple jobs is evaluated together under distinct check IDs.
An observation named `unit` in two different jobs remains two observations.
Duplicate observed job, artifact, or observation identities within their
namespace withhold readiness.

### Local binding overrides

A native check listed in `local_attestation.checks` may declare
`source.local_bindings` for signed local evidence. Use the same fixed or
contextual binding format as `source.bindings` and supply exactly one binding
per observation in `source.requirements.observations`. The local list replaces
the entire binding list for signed local scope coverage and template approval.
When the field is omitted, signed local evidence uses `source.bindings`.
For a fixed override, the signed binding with that ID must equal a fixed binding
selected for that ID in the listed checks, even when the template is approved.
If listed checks share the ID, the attester's preflight may accept a candidate
from another listed check. The gate still returns `unknown` when the
signed scope lacks the fixed binding of a required local check.
Declaring `local_bindings` on any other check is a gate policy error.

CI continues to use `source.bindings`, including when a CI-only condition
routes a local check to hosted CI. Put path-specific commands or configurations
in the list for that path. A CI artifact that only matches a local binding or
a signed local run that only matches a CI binding yields `unknown`.

### Native checks that share a job

Checks that name the same workflow and job must all be native and use the
same effective artifact key and `requirements.approved_file_digest`. Use
distinct observation and requirement IDs across the whole group.
Report selections must name observations declared by the same check. Mapping
selections must name a requirement of the same check and a suite listed by that
requirement. The gate refuses other selections when it loads the policy.

Each member keeps its own binding expectations. After reading the shared CI
evidence, the gate resolves the participating members' contextual bindings
together, then validates the resolved native scopes. A participating member's
requirements must refer only to its own observations. Otherwise, the verdict is
`unknown`. Requirement references of a member that does not participate are not
checked for that PR.

When the scope selects a check for CI, the gate reads its shared job and
verifies its artifact once. The checks selected for CI require all their
declared observations. An unselected member joins in full when the artifact
contains any of its declared observations. A missing observation for any
participating member yields `unknown` with `MISSING_OBSERVATION` after successful
import. An observation outside the group withholds readiness. The verifier
checks the artifact's exclusions against the approved list and still evaluates
every participating observation and requirement.

The report lists the original scope in `required_checks`. Checks selected for
CI and unselected members activated by observations share the same CI verdict
and native diagnostics. An unselected member with no observed rule is omitted.
A check routed to a signed local run still requires coverage from its signed
scope and keeps its local report. Its observations in a shared CI artifact also
activate its rules for that CI evaluation.

### Contextual bindings

Use a contextual binding in the base gate document when a native observation's
command or configuration varies with the PR. For example, a binding for a
process observation could be written as follows.

```json
{
  "id": "range-scan",
  "command": {
    "argv": ["scan", {"$from": "pull_base_sha"}, {"$from": "pull_head_sha"}],
    "cwd": "."
  },
  "configuration": {
    "source_inventory": {"$from": "source_inventory"},
    "environment": {"EVENT_ACTION": {"$one_of": ["opened", "synchronize"]}}
  },
  "parser": null
}
```

The gate computes the existing native command and configuration digests from
the rendered values. `parser` has the same shape as in a fixed binding.
Each operator occupies a whole JSON value in `command` or `configuration`
and is the only key of its object. Strings such as `${SECONDS}` remain literal.

| `$from` source | Rendered value |
| --- | --- |
| `pull_base_sha` | The PR API's `base.sha` string for CI. For signed local evidence, the base branch tip, which must equal the signed base. The tip selects the gate policy in both cases. |
| `pull_head_sha` | The PR API's `head.sha` string, including when the actual checkout is an accepted synthetic merge. |
| `source_inventory` | The raw digest object, with `kind: "raw_byte_sha256"` and the `sha256` of the PR head tree serialized as `git ls-tree -r -z`. |

`$one_of` lists approved alternatives. An entry may render to at most 16
command and configuration pairs across all its choices. The observed digests
must match one of those pairs. For an event action, this shows that the
recorded value is permitted by that policy. Unknown sources, unknown `$` keys,
empty lists and oversized candidate sets are gate policy errors.

When a check or a participating member of its shared job uses
`source_inventory`, the gate also requires
`subject.source.source_inventory_digest` in the manifest to equal the digest
it computes from the recursive GitHub head tree response. A truncated,
mismatched, malformed, ambiguous, or over-8-MiB response yields `unknown`.
A path that contains the replacement character (U+FFFD) also yields `unknown`,
because it may stand for path bytes that are not valid UTF-8. So does a path that
contains `^` followed by a byte from `@` to `_` (0x40 to 0x5f), such as `a^Ax`:
`gh` prints control characters in that caret notation, so the gate cannot tell
whether the tree contains that text or a control character. A job whose
participating checks use only fixed bindings and contextual bindings on PR SHAs
can be evaluated without the recursive tree API.

The gate produces an advisory verdict. Reviews and branch protection remain
independent controls, and shipping requires CI-grade evidence. See the
[trust model](../trust-model.md) for authoritative evidence and protection.
