# Advisory PR gate

The gate reads policy at the tip of an open PR's base branch and evaluates scoped CI or signed local-runner evidence for the observed head. It writes an advisory verdict and detailed evidence.

The [CI gate guide](../docs/integrations/ci-gate.md) documents the command,
policy, upload contract, and exit codes.
[[crates/policy-cli/src/gate/mod.rs#run]] runs the advisory command on Unix.
[[crates/policy-core/src/scope.rs#resolve_required_scope]] applies the v5
rules from [[kernel#Declarative PR scope rules]] to changed files and labels.

## GitHub observations

The gate uses read-only GitHub REST requests. Its evidence binds a workflow path, PR head and run to the latest eligible attempt.

These rules apply to a head that passes [[ci-gate#Required base tip]] when the policy sets it.

Run selection [[crates/policy-cli/src/gate/github.rs#GitHub]]
ignores skipped workflows and confirms PR association. A required CI workflow
without a PR association, as on fork PRs, yields unknown. A head branch with
multiple open PRs also yields unknown. Multiple PR links on any
candidate run, workflow or action changes, and closed PRs also yield unknown.
The final read must agree on PR state, head, reported base, independently
resolved base tip, labels, and file count. Review reads are advisory.

## Required base tip

A base gate policy can set `require_base_tip`. A PR head that lacks the resolved base tip is then not ready, whatever its checks show. The field is off by default.

The gate reads GitHub's
[[crates/policy-cli/src/gate/github.rs#Comparison]] of the tip with the head and refuses one whose base or counts disagree,
which yields unknown. The decision comes before the changed-file guards, CI and
signed local evidence, so it also covers PRs those would leave unknown. It reads
no run, so another open PR on the head branch does not change it. The
[gate guide](../docs/integrations/ci-gate.md#require-the-base-branch-tip)
describes rollout: v0.1.7 rejects the field, and a published status does not
follow later base pushes.

[[crates/policy-cli/src/gate/tests.rs#a_head_without_the_required_base_tip_is_not_ready_before_ci_is_read]],
[[crates/policy-cli/src/gate/tests.rs#another_open_pr_on_the_head_branch_keeps_a_stale_head_not_ready]],
[[crates/policy-cli/src/gate/tests.rs#a_head_containing_the_required_base_tip_keeps_the_check_verdict]],
[[crates/policy-cli/src/gate/tests.rs#a_stale_head_passes_when_the_policy_leaves_the_base_tip_requirement_off]]
and [[crates/policy-cli/src/gate/tests.rs#an_unconfirmed_base_comparison_is_unknown]]
cover the switch.

## Protected producer paths

The base gate policy protects producers and their indirect inputs with repository-relative globs. A matching change, including either side of a rename, yields unknown before CI or local evidence unless [[ci-gate#Required base tip]] already failed.

[[crates/policy-cli/src/gate/mod.rs#GatePolicy#change_guard_reason]] applies the
producer rule and the workflow and action guard without regard to case. Both use
Unicode full case folding into ASCII, including folds to several letters. Both
also cover a changed path that names a protected directory, which a symbolic
link could replace at checkout. For producers these are the literal segments
before the first wildcard segment. A wildcard-first pattern has none.
The producer rule reuses the ASCII glob syntax in
[[crates/policy-core/src/scope.rs#first_matching_path]]. The v5 scope rules keep
their case-sensitive matching. A supplied list must be nonempty and every pattern
must be valid. The gate does not discover indirect inputs such as configuration,
lock files, and scripts the producer loads, so the policy author lists them.
This repository's gate policy lists known inputs to the `verify` job. A match
makes the whole gate `unknown`, including when the `lat.md knowledge graph`
check is required. Cargo dependency-update PRs from Dependabot match protected
manifests or the lockfile. See the
[repository example](../docs/integrations/ci-gate.md#base-policy-and-check-sources).

[[crates/policy-cli/src/gate/tests.rs#protected_producer_paths_ignore_case]] and
[[crates/policy-cli/src/gate/tests.rs#workflow_and_action_change_guards_ignore_case]]
cover mixed-case paths and Unicode full folds into ASCII.
[[crates/policy-cli/src/gate/tests.rs#directory_case_variants_withhold_readiness_for_every_change_side]]
covers protected directories, and
[[crates/policy-cli/src/gate/tests.rs#case_insensitive_change_guards_preserve_path_boundaries]]
covers near misses and wildcard-first patterns.
[[crates/policy-cli/src/gate/tests.rs#a_pr_cannot_replace_the_base_producer_path_list]]
checks that changing the list in the PR leaves the base policy in effect.
[[crates/policy-cli/src/gate/tests.rs#own_gate_policy_withholds_readiness_for_producer_inputs]]
checks the repository's policy with the `run-ci` label and each kind of protected input.

## Light and native checks

Light evidence records successful named jobs. Native checks additionally require raw verification and scope evaluation of the job's uploaded NativeRunV1 bundle.

[[crates/policy-cli/src/gate/native.rs#NativePolicy#evaluate]] binds the upload to
the run attempt and the job's time window. It reuses [[native-contracts#Adapter importer]] and
[[native-contracts#Local scope verifier]]. The gate keeps each job's sensor
identities separate from those of other jobs. A conflicting duplicate or
missing artifact yields unknown. Only successful jobs proceed to artifact
intake. Light and native checks share one conclusion mapping: failed or
timed-out jobs yield not ready, and other unsuccessful conclusions yield unknown.

### Native checks that share a job

Native checks with the same workflow, job, artifact key, and approved file digest share one CI evaluation. A selected check requires its full scope. An observed member adds its full scope.

[[crates/policy-cli/src/gate/mod.rs#GatePolicy#validate]] checks job and artifact
identity. [[crates/policy-cli/src/gate/native/group.rs#NativePolicy#validate_group]]
requires distinct observation and requirement IDs across members
and refuses each member's out-of-scope report and mapping selections at policy load.
[[crates/policy-cli/src/gate/native/group.rs#NativePolicy#active_scope]] combines rules
and bindings for selected CI checks and members with any observed rule. The
verifier requires every active observation and refuses undeclared ones.
Approved exclusions are checked as metadata and never waive active rules.
After reading CI evidence, the gate resolves contextual bindings once across the
active scope and validates the combined and individual scopes under the native
contract. This evaluation stage also refuses requirement references outside an
active member. Inactive members' requirement references are not checked.
Claim preparation omits selections for missing observations while retaining
their rules for verification. Selected CI checks and activated unselected
members share the CI verdict. Locally routed checks keep their signed-run
reports. The
[gate guide](../docs/integrations/ci-gate.md#native-checks-that-share-a-job)
describes the policy and report fields.

### Contextual bindings

CI and signed local evidence can match commands and configuration rendered from the base SHA, head SHA, and recomputed head tree inventory. Fixed bindings use the existing native v1 digests.

[[crates/policy-local-attest/src/template.rs#Binding]] accepts fixed digests or
whole-value JSON operators. The gate derives at most 16 candidate pairs per
binding and compares the observed digests with those candidates.
The [[crates/policy-cli/src/gate/github.rs#GitTree]] reader refuses
incomplete or ambiguous tree responses and emits `git ls-tree -r -z` bytes.
It refuses caret notation in paths because `gh` rewrites control characters to it,
and the replacement character because it may stand for undecodable path bytes.
[[crates/policy-cli/src/gate/native.rs#NativePolicy#expected]] checks the subject
inventory digest when a CI binding uses that source.
[[ci-gate#Signed local evidence]] does so for signed local scopes. Other
evaluations need no recursive tree observation.

## Fixture coverage

Recorded API response fixtures exercise the base policy read, latest attempt, head or base changes, reviews, artifact provenance, and all three verdicts.

[[crates/policy-cli/src/gate/tests.rs#base_policy_scopes_light_jobs_and_reviews_remain_advisory]]
checks additive label scope, a newer skipped run, and light evidence.
[[crates/policy-cli/src/gate/tests.rs#unsuccessful_light_job_is_unknown_not_failed]]
keeps cancelled, skipped, and neutral light jobs unknown.
[[crates/policy-cli/src/gate/tests.rs#a_move_during_reading_overrides_an_otherwise_ready_verdict]]
and [[crates/policy-cli/src/gate/tests.rs#a_base_tip_move_invalidates_an_unchanged_pr_snapshot]]
check obsolescence.
[[crates/policy-cli/src/gate/tests.rs#policy_uses_the_base_branch_tip_even_when_pr_base_sha_is_stale]]
checks policy selection when the PR reports a stale base SHA.
[[crates/policy-cli/src/gate/tests.rs#rejects_multiple_pr_links_even_on_a_skipped_candidate]]
and [[crates/policy-cli/src/gate/tests.rs#rejects_an_open_sibling_even_when_the_run_has_one_link]]
check ambiguous associations.
[[crates/policy-cli/src/gate/tests.rs#only_open_pull_requests_are_evaluated_and_closure_invalidates_evidence]]
checks PR state. [[crates/policy-cli/src/gate/tests.rs#reads_the_second_page_of_pr_files_before_accepting_evidence]]
and [[crates/policy-cli/src/gate/tests.rs#rejects_a_total_count_change_between_job_pages]]
check pagination and completeness.
[[crates/policy-cli/src/gate/tests.rs#merge_preserves_same_named_sensors_across_jobs_and_runs]]
and [[crates/policy-cli/src/gate/tests.rs#missing_expired_and_conflicting_artifacts_fail_closed]]
check per-job attribution and unavailable native evidence.
[[crates/policy-cli/src/gate/tests.rs#failed_native_job_without_artifact_is_not_ready]]
separates failed jobs from cancelled ones without an artifact.
[[crates/policy-cli/src/gate/tests.rs#unsuccessful_native_job_with_valid_artifact_is_unknown]]
keeps cancelled, skipped, and neutral jobs unknown even with valid uploads.
[[crates/policy-cli/src/gate/tests.rs#own_gate_policy_scopes_jobs_present_in_pull_request_workflows]]
keeps policy-kernel's own `.policy-kernel/gate.json` valid against its CI jobs.
[[crates/policy-cli/src/gate/tests.rs#selected_native_checks_share_one_job_evaluation]]
checks one artifact download and the common verdict.
[[crates/policy-cli/src/gate/tests.rs#shared_native_job_checks_selected_and_observed_members_in_full]]
checks required, absent, partial, failing and undeclared observations, and
omits inactive members from the check report.
[[crates/policy-cli/src/gate/tests.rs#shared_native_job_rejects_mismatched_members_before_reading_ci]]
checks policy rejection before evidence intake.
[[crates/policy-cli/src/gate/tests.rs#shared_native_job_prepares_claims_for_an_observed_suite]]
checks raw report preparation for participating suites and missing observations.
[[crates/policy-cli/src/gate/tests.rs#shared_native_job_withholds_readiness_for_mistyped_suite_selections]]
checks that undeclared report and mapping selections yield unknown at policy
load, alone or beside a valid selection.
[[crates/policy-cli/src/gate/tests.rs#shared_native_job_rejects_cross_member_selections_at_policy_load]]
checks that report and mapping selections stay inside each member before CI is read.
[[crates/policy-cli/src/gate/tests.rs#shared_native_job_rejects_cross_member_requirements_when_a_member_participates]]
checks that requirement references stay inside selected or activated members
after CI is read, and that an inactive member does not affect the verdict.
[[crates/policy-cli/src/gate/tests.rs#activating_an_optional_member_never_exempts_a_selected_member]]
keeps a selected observation required when an activated member declares an overlapping exclusion.
[[crates/policy-cli/src/gate/tests.rs#a_local_member_of_a_shared_job_still_requires_its_signed_run]]
checks that artifact coverage cannot replace required local evidence.
[[crates/policy-cli/src/gate/tests/contextual.rs#one_policy_accepts_two_runs_with_different_contexts]]
checks contextual readiness and fixed-binding compatibility.
[[crates/policy-cli/src/gate/tests/contextual.rs#recursive_inventory_bytes_match_git_ls_tree]]
compares the tree reconstruction with Git's raw output.
[[crates/policy-cli/src/gate/tests/contextual.rs#paths_that_may_be_rewritten_control_characters_are_unknown]]
keeps caret-notation paths unknown and other caret names usable.
[[crates/policy-cli/src/gate/tests/contextual.rs#duplicate_binding_ids_in_a_selected_check_are_unknown]]
keeps a check with repeated binding IDs from passing.
[[crates/policy-cli/src/gate/tests/contextual.rs#a_tree_response_over_the_transport_limit_is_unknown]]
keeps a tree read refused by the transport's size limit unknown.
[[crates/policy-cli/src/gate/tests/contextual.rs#shared_job_resolves_contextual_and_fixed_bindings_together]]
checks mixed binding resolution, tree read counts, and source inventory errors.
[[crates/policy-cli/src/gate/tests/contextual.rs#shared_job_validates_resolved_binding_ids_and_member_ownership]]
checks that the native scope rejects duplicate and cross-member bindings.

## Signed local evidence

One attestation can satisfy the base policy's named native checks. The base must approve the runner and scope template and supply the exact-principal public key registry.

[[crates/policy-cli/src/gate/local.rs#LocalPolicy#evaluate]] verifies the
signature under [[kernel#Hardware signature rule]] and matches the statement to the observed PR number, head, tree,
base and exact policy bytes. It checks the signed scope and run digests and
re-evaluates scope at the attested clock, subject to freshness measured by the
gate. [[crates/policy-local-attest/src/gate.rs#GateAttestation#verify]] parses
all nonblank, noncomment registry lines before selecting a runner and reports
the file line of an invalid entry. The signed result binds the verifier version.
Sign again when upgrading the attester and gate to a new version.
[[crates/policy-core/src/scope.rs#requires_ci_for_local_evidence]] applies
owner-defined CI conditions conservatively in the absence of trusted risk.
CI-only labels, policy or registry edits force CI.
[[crates/policy-cli/src/gate/local.rs#uncovered]] keeps a listed check unknown
unless the signed scope matches the approved file digest, includes the check's
native requirements, observation rules and bindings, and applies only declared
exemptions to those requirements or observations. [[crates/policy-local-attest/src/template.rs#ScopeTemplates]]
matches each signed contextual binding against the base policy rendered with
the current base tip, PR head and, when used, verified subject inventory. The
approval digest uses the named-source policy document for each contextual
binding and the existing representation for each fixed binding. A fixed binding
whose ID has a local override must first equal a fixed binding selected for that
ID in the listed checks. The attester can accept a candidate from another
listed check when a fixed ID is shared, and the gate still checks each required
check's coverage. The digest uses the
projection in [[native-contracts#Local-runner attestations]]. The signed
digest still covers the filled scope. [[crates/policy-cli/src/gate/local.rs#LocalPolicy#evaluate]]
matches the submitted documents to the signed run before that digest is computed or any
tree is read. A contextual ID is declared once across
all locally listed checks, even when a second template would be identical, and
cannot also name a fixed binding. [[native-contracts#Local attester#Template check before the run]]
uses the same calculation.

For a listed native check, `source.local_bindings` replaces `source.bindings`
as a whole for local coverage and template approval. The local list covers
the same observation rules. Omitting it uses the existing bindings for both
paths. CI evaluation always uses `source.bindings`.

The advisory verdict names the classes used. The
[gate guide](../docs/integrations/ci-gate.md#signed-local-runs) describes how the
gate reads the three files produced by [[native-contracts#Local attester]].

### Evidence branch handoff

An owner-restricted orphan branch delivers signed bundles to a manual verdict workflow on the default branch. The dispatch logs the verdict and uploads the JSON report.

The [signing guide](../docs/integrations/local-runner-signing.md#deliver-the-signed-run-through-an-evidence-branch)
and [reference workflow](../docs/integrations/policy-kernel-local-verdict.yml)
use `pr-<number>/<head>-<base>/` on `policy-kernel-evidence` in the base
repository. The workflow extracts that bundle into a temporary directory.
The gate independently verifies the signed evidence against current GitHub
observations. Missing or invalid evidence yields unknown for checks routed to
local runs. The workflow does not publish a PR status, check run, or comment.

### Local gate fixtures

Recorded signatures and GitHub responses exercise the same gate path as the CLI, including scope satisfaction, trust selection, revocation by registry removal and replay rejection.

A verifier version change invalidates every recorded signature, because the signed result digest embeds the version. [[crates/policy-cli/src/gate/tests/fixture_refresh.rs#refresh_signed_local_fixtures]] re-signs the two signed-local documents with a fresh ephemeral key, and setting `POLICY_REFRESH_FIXTURE_SIGNATURES` makes each recorded-signature case re-sign its statement. A fixture file is rewritten only after every case it records has been signed with one key, so a partial run leaves it unchanged. Private keys are never written to the repository.

[[crates/policy-cli/src/gate/tests.rs#accepted_hardware_signature_uses_base_signers_and_reports_local_evidence]]
asserts local readiness.
[[crates/policy-cli/src/gate/tests.rs#signed_local_result_from_a_different_verifier_version_is_refused]]
checks that a valid signature over a result from another verifier version yields unknown.
[[crates/policy-cli/src/gate/tests.rs#signed_run_leaves_a_required_local_check_it_did_not_cover_unknown]]
keeps a second required local check unknown when the signed run omits its
requirement.
[[crates/policy-cli/src/gate/tests.rs#invalid_signer_entries_and_signatures_from_other_namespaces_fail_closed]]
refuses shared keys and ambiguous registry entries.
[[crates/policy-cli/src/gate/tests.rs#gate_identifies_the_invalid_base_registry_line_even_for_another_runner]]
checks the file line reported for another runner's invalid entry. Missing base keys, invalid signatures
and absent presence are covered by
[[crates/policy-cli/src/gate/tests.rs#unavailable_or_unsigned_local_evidence_never_passes]].
[[crates/policy-cli/src/gate/tests.rs#expired_or_obsolete_attestations_never_pass]]
and [[crates/policy-cli/src/gate/tests.rs#missing_opt_in_and_policy_digest_changes_fail_closed]]
check freshness, changed head and policy.
[[crates/policy-cli/src/gate/tests.rs#check_system_paths_and_ci_only_labels_use_ci_instead]]
checks routing precedence.
[[crates/policy-cli/src/gate/tests.rs#unknown_risk_routes_matching_conditions_to_ci]]
checks risk-only and path-and-risk conditions.
[[crates/policy-cli/src/gate/tests.rs#workflow_or_action_edits_withhold_readiness_for_local_only_checks]]
checks that the workflow and action edit rule also covers local-only routing.
[[crates/policy-cli/src/gate/tests.rs#signed_local_coverage_requires_the_check_bindings]],
[[crates/policy-cli/src/gate/tests.rs#signed_local_coverage_requires_the_check_approved_file]]
and [[crates/policy-cli/src/gate/tests.rs#signed_local_coverage_refuses_an_exemption_on_a_required_item]]
exercise independently signed mismatches.
[[crates/policy-cli/src/gate/tests.rs#signed_evidence_cannot_move_to_another_pr_base_or_tree]]
and [[crates/policy-cli/src/gate/tests.rs#native_documents_must_match_the_signed_digests]]
cover the PR snapshot and document bindings.
[[crates/policy-cli/src/gate/tests/local_contextual.rs#one_approved_template_accepts_two_signed_pr_contexts]]
checks approval across different signed base, head and tree values.
[[crates/policy-cli/src/gate/tests/local_contextual.rs#signed_local_run_cannot_use_the_ci_alternative_when_bindings_are_split]]
checks that local scope approval uses the local list, including when a CI
alternative would pass with the legacy shared list.
[[crates/policy-cli/src/gate/tests/local_contextual.rs#fixed_local_bindings_skip_inventory_needed_by_the_ci_template]]
checks that a fixed local override does not require the CI template's tree read.
[[crates/policy-cli/src/gate/tests/local_contextual.rs#gate_rejects_a_signed_ci_fixed_binding_before_local_coverage]]
checks that the gate rejects a signed CI fixed binding during local template approval.
[[crates/policy-cli/src/gate/tests/local_contextual.rs#required_local_check_uses_its_own_fixed_override_after_template_approval]]
checks that template approval with another listed check's binding cannot satisfy a required override.
[[crates/policy-cli/src/gate/tests.rs#ci_artifacts_use_the_ci_binding_even_with_a_local_override]]
and [[crates/policy-cli/src/gate/tests.rs#shared_native_job_uses_the_ci_bindings_of_a_local_member]]
check that CI rejects claims that only match local bindings.
[[crates/policy-cli/src/gate/tests.rs#local_bindings_require_a_listed_native_check]],
[[crates/policy-cli/src/gate/tests.rs#local_bindings_must_cover_the_native_observation_rules]]
and [[crates/policy-cli/src/gate/tests.rs#local_override_on_an_out_of_scope_nonlocal_check_is_a_policy_error]]
check that the gate and attester reject invalid local overrides.
[[crates/policy-cli/src/gate/tests.rs#light_checks_still_accept_legacy_sources_without_a_local_override]]
checks compatibility for light source policies.
[[crates/policy-cli/src/gate/tests/local_contextual.rs#signed_local_context_uses_the_base_tip_when_the_pr_api_base_is_stale]]
checks that a stale PR API base cannot substitute for the tip.
[[crates/policy-cli/src/gate/tests/local_contextual.rs#local_context_requires_a_complete_tree_only_for_inventory_sources]]
checks the recursive tree read and fixed-only compatibility.
[[crates/policy-cli/src/gate/tests/local_contextual.rs#an_unsigned_document_change_never_reads_the_tree_or_offers_an_approval_digest]]
checks that documents outside the signature yield no digest or tree read.
[[crates/policy-cli/src/gate/tests/local_contextual.rs#each_approved_field_changes_the_local_approval_digest]]
and [[crates/policy-cli/src/gate/tests/local_contextual.rs#a_signed_parser_must_match_the_template_parser]]
cover approval sensitivity and the signed parser.
[[crates/policy-cli/src/gate/tests/local_contextual.rs#the_attester_computes_the_same_approval_as_the_gate]]
checks that the library's approval and refusals for the policy bytes equal the
gate's for the same documents. The attester words its refusals for an unsigned scope.
[[crates/policy-cli/src/gate/tests/contextual.rs#the_attester_inventory_of_a_commit_equals_the_gate_inventory]]
compares the attester's inventory of a Git commit with the gate's tree reader.
