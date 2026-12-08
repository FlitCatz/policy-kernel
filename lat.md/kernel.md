# Evaluation kernel

Maps each authorization rule to the Rust symbol that enforces it. Rules are specified in the [trust model](../docs/trust-model.md); this page only anchors them to code.

`lat check` fails if a referenced symbol is renamed or removed, so update the matching section in the same change.

## Scope boundary

The kernel owns deterministic evidence, scope and release decisions. Consumer projects run their checks, and the importer and verifier check the resulting evidence against approved scope.

[Task 18](../docs/tasks/task-18/README.md) links the accepted ADR and stage-1
sequence. The [retirement ADR](../docs/archive/specs/2026-12-08-managed-verification-retirement-adr.md)
records the end of managed execution and Jest compatibility. [[native-contracts]]
anchors the contracts, importer and verifier. [[status]] summarizes current status.

Local scope [[crates/policy-native-verifier/src/lib.rs#evaluate_scope]] enforces
approved bindings and delegates sensor/adequacy decisions to core. Assembly
[[crates/policy-native-verifier/src/lib.rs#assemble]] uses local recorder identity,
local-untrusted executions/sensors and no reviews. It never calls pre-merge evaluation.
The local-runner attestation wire class does not change this
assembly. See [[trust-boundaries#Local-runner attestation]].

## Pre-merge gates

Pre-merge evaluation combines independent gates; a blocked or inconclusive gate always wins over readiness, and a reasonless non-ready gate records `PK-PRE-GATE-UNEXPLAINED`.

Entry point [[crates/policy-core/src/pre_merge.rs#evaluate_pre_merge]]; gate composition [[crates/policy-core/src/pre_merge.rs#Gates#extend]]; freshness [[crates/policy-core/src/pre_merge.rs#check_freshness]].

## Sensor evaluation

Required sensors use any-path matches; exemptions must cover every changed path. Sensor and knowledge globs accept ASCII literals, segment-local `*`, and whole-segment `**`; unsupported syntax fails closed.

Resolution [[crates/policy-core/src/sensors.rs#resolve_required_sensors]] and [[crates/policy-core/src/sensors.rs#condition_matches]]; exemptions [[crates/policy-core/src/sensors.rs#condition_covers]]; glob semantics [[crates/policy-core/src/sensors.rs#path_glob]]; evidence rules [[crates/policy-core/src/sensors.rs#evaluate_sensor_evidence_for_change]].

The [trust model](../docs/trust-model.md) specifies the exact GitHub-compatible subset
and migration from `src/*.jsx?` to explicit alternatives. Conformance:
[[crates/policy-core/tests/sensor_adversarial.rs#github_filter_subset_conformance]].
Rejection and exemptions:
[[crates/policy-core/tests/sensor_adversarial.rs#unsupported_github_filters_fail_closed_in_both_sensor_conditions]]
and [[crates/policy-core/tests/sensor_adversarial.rs#explicit_js_and_jsx_patterns_require_evidence_and_cover_only_matching_changes]].
False-ready regression:
[[crates/policy-core/tests/pre_merge.rs#optional_frontend_sensor_cannot_be_silently_skipped_by_github_question_mark]].
Required knowledge:
[[crates/policy-core/tests/knowledge.rs#github_optional_extension_is_invalid_and_explicit_alternatives_are_enforced]].

## Declarative PR scope rules

Policy v5 computes required sensor IDs from changed paths, a fallback for any path no path rule matches, and additive PR labels. Missing or invalid observations withhold readiness.

[[crates/policy-contracts/src/policy.rs#ScopeRules]] is digest-bound under
[[crates/policy-contracts/src/policy.rs#PolicySnapshot#validate_version]].
[[crates/policy-core/src/scope.rs#resolve_required_scope]] and
[[crates/policy-core/src/scope.rs#evaluate_scoped_sensors]] share selection,
profile validation and the existing glob matcher. Legacy policies still use
caller risk and retain their bytes and verdicts. Both paths and labels carry
the caller's trust. The controller authenticates the submitted context, and
the `gate` command reads both lists directly from GitHub. Label
rules require nonblank ASCII names without NUL and match them case-insensitively
while preserving the supplied and declared spelling.
A path-only exemption in the bound profile must cover every changed path.
It allows evidence to mark a sensor required by a label rule as
`not_applicable` when the evidence names the exemption and records a nonblank reason.
The [[crates/policy-contracts/src/decision.rs#PreMergeEvaluationInput]] decoder
and schema require `risk` in a supplied v1–v4 context. See the
[wire and evaluation contract](../docs/integrations/policy-scope-v5.md).

Conformance includes
[[xtask/tests/scope_schema.rs#policy_schema_and_decoder_gate_scope_rules_to_v5]],
[[xtask/tests/scope_schema.rs#pre_merge_input_schema_and_decoder_agree_on_versioned_risk]],
[[crates/policy-cli/tests/cli_regressions.rs#evaluate_pre_rejects_missing_or_null_risk_for_legacy_contexts]],
[[crates/policy-cli/tests/cli_regressions.rs#evaluate_pre_accepts_v5_scope_without_risk]],
[[crates/policy-core/tests/scope_rules.rs#mixed_case_label_requires_the_declared_checks]],
[[crates/policy-core/tests/scope_rules.rs#required_scope_unions_path_and_label_rules_without_losing_the_baseline]],
[[crates/policy-core/tests/scope_rules.rs#missing_or_unreadable_scope_observations_withhold_readiness]],
[[crates/policy-core/tests/scope_rules.rs#caller_risk_cannot_narrow_inherited_requirements]],
[[crates/policy-core/tests/scope_rules.rs#labels_leave_legacy_verdicts_unchanged]],
[[crates/policy-core/tests/owner_reviews.rs#v5_pre_merge_applies_owner_and_independent_agent_review]]
and [[crates/policy-core/tests/scope_rules.rs#legacy_scope_documents_and_decisions_keep_their_bytes]].
The [pre-merge CLI suite](../crates/policy-ci/tests/ci.rs) and
[controller suite](../crates/policy-ci/tests/support/controller.rs) check that
authoritative v3 inputs without risk cannot publish a decision or issue a receipt.

## Test adequacy

Empty policies cannot pass. Negative cases need required changed-behavior IDs and mappings to executed tests; duplicate or blank IDs cannot establish coverage.

Core [[crates/policy-core/src/sensors.rs#evaluate_adequacy]] and [[crates/policy-core/src/sensors.rs#validate_mappings]].
The [adequacy contract](../docs/integrations/adequacy.md) records preserved legacy parsing and changed readiness. Direct-call regressions are in [[crates/policy-core/tests/sensors.rs#empty_policy_is_explained_non_pass_even_with_positive_counts]] and [[crates/policy-core/tests/sensors.rs#missing_or_malformed_adequacy_ids_never_pass_direct_core_calls]].

## Report adapters

The shared report-adapter crate parses TRX, Vitest and Playwright reports. The verified result remains local evidence pending authentication at the appropriate boundary.

Entry [[crates/policy-report-adapters/src/reports.rs#parse_report]] rejects skips;
bounds and the native skip-preserving mode [[crates/policy-report-adapters/src/reports.rs#parse_report_with_skips]];
native details [[crates/policy-report-adapters/src/reports.rs#parse_native_report]]
provide raw identity components and attempts in the same traversal as normalization;
versions [[crates/policy-report-adapters/src/reports.rs#ReportFormat#parser_version]];
identities [[crates/policy-report-adapters/src/reports.rs#id]];
duplicate and outcome checks [[crates/policy-report-adapters/src/reports.rs#finish]].
The only workspace dependency is `policy-contracts`, for the existing timestamp type.
TRX attribute lookups require unqualified names, so namespaced extensions cannot
substitute for required fields or shadow their values. See
[[crates/policy-report-adapters/tests/corpus.rs#trx_attributes_must_be_unqualified]].
[[crates/policy-report-adapters/src/reports.rs#trx_skip_warning]] keeps a run
clean only for xUnit warnings whose trimmed Text is exactly one skip notice
naming a NotExecuted result. Coverage is in
[[crates/policy-report-adapters/tests/reports.rs#trx_accepts_xunit_warnings_for_recorded_skips]]
and [[crates/policy-report-adapters/tests/reports.rs#trx_keeps_other_run_diagnostics_unclean]].
[[crates/policy-report-adapters/tests/reports.rs#trx_reads_xunit_reports_from_dotnet_10_and_11_ga]]
checks real VSTest logger captures from both GA SDKs against the existing parser.
Fixed pre-extraction bytes are checked by
[[crates/policy-report-adapters/tests/corpus.rs#corpus_serialization_matches_pre_extraction_bytes]].
See [report formats](../docs/integrations/report-formats.md) for the parser contract.

## Review consensus and waivers

V3 binds an approving-review quorum and provider allowlist. Independent providers remain mandatory; waivers never supply approvals. Legacy policies require explicit v3 reapproval before readiness or shipping.

Consensus [[crates/policy-core/src/reviews.rs#evaluate_reviews]]; waiver validity [[crates/policy-core/src/reviews.rs#waiver_state]]; waived blocked reports [[crates/policy-core/src/reviews.rs#blocked_report_is_waived]].

Version boundary [[crates/policy-contracts/src/policy.rs#PolicySnapshot#validate_version]];
rules [[crates/policy-contracts/src/policy.rs#RequiredReviewPolicy]].
V1/v2 serialization and digests stay unchanged; `PK-POLICY-V3-MIGRATION-REQUIRED`
blocks legacy authorization. V3 requires positive quorum and independence enabled;
an empty allowlist permits any provider. Unwaived High/Critical findings still
block, and a fully waived blocked report no longer conflicts with an approval.
Regression [[crates/policy-core/tests/pre_merge.rs#one_review_cannot_reach_ready_after_transport_hashes_are_recomputed]];
boundaries and providers [[crates/policy-core/tests/reviews.rs#approving_quorum_boundaries_and_provider_constraints]];
legacy digests [[crates/policy-core/tests/pre_merge.rs#legacy_policy_digest_preimage_is_unchanged]];
legacy receipts [[crates/policy-core/tests/post_merge.rs#legacy_policy_cannot_ship_through_a_preexisting_receipt]].

## Provenance and head binding

Evidence children must match their manifest digests and head; authoritative evaluation also requires trusted evidence and head-bound execution and adequacy records.

Bundle integrity [[crates/policy-core/src/provenance.rs#validate_bundle]]; trust, freshness and head presence [[crates/policy-core/src/provenance.rs#validate_provenance]]; required knowledge [[crates/policy-core/src/provenance.rs#validate_required_knowledge]].

[[crates/policy-core/src/provenance.rs#is_ci_grade]] explicitly allows
CI observations and trusted-runner attestations. Its exhaustive match requires a
decision for every future trust class. Provenance, required knowledge, reviews,
modifications and agent-ready observations retain this CI-grade requirement.
Pre-merge sensor and execution acceptance additionally uses
[[crates/policy-core/src/provenance.rs#validate_pre_merge_provenance]] and
[[crates/policy-core/src/provenance.rs#validate_local_runner]].

Required knowledge delegates glob validation to
[[crates/policy-core/src/sensors.rs#path_glob]], which rejects blank and
NUL-containing patterns as well as unsupported glob syntax.
Policy v5 ignores caller-supplied risk when a knowledge requirement matches
the changed paths. Missing evidence for that requirement withholds readiness
[[crates/policy-core/tests/knowledge.rs#v5_caller_risk_cannot_waive_path_matched_knowledge]].

## Single-owner review policy

V4 can opt into fresh owner authorization plus an independent automated approval of the same head. Explicit actor identities and CI-grade trust are mandatory; absent opt-in preserves the default quorum.

Declaration [[crates/policy-contracts/src/policy.rs#OwnerWithIndependentAgentReviewPolicy]];
identity [[crates/policy-contracts/src/evidence.rs#ReviewIdentity]];
authorization [[crates/policy-contracts/src/evidence.rs#OwnerApprovalEvidence]].
Rule [[crates/policy-core/src/reviews.rs#owner_review_quorum]] preserves provider,
execution, finding and conflict gates. [[crates/policy-core/src/reviews.rs#validate_agent_review]]
checks explicit actor independence; [[crates/policy-core/src/reviews.rs#validate_owner_approval]]
checks owner identity, repository/head binding and CI-grade provenance.
[[crates/policy-core/src/reviews.rs#owner_review_is_fresh]] uses the stricter age limit.

Tests [[crates/policy-core/tests/owner_reviews.rs#owner_rule_fails_closed_for_each_evidence_boundary]],
[[crates/policy-core/tests/owner_reviews.rs#freshness_uses_the_stricter_window_with_exact_fractional_boundaries]],
[[crates/policy-core/tests/owner_reviews.rs#full_pre_merge_uses_the_owner_rule_and_binds_all_new_evidence]]
and [[crates/policy-contracts/tests/owner_reviews.rs#owner_review_option_is_v4_only_nonnull_and_omitted_when_absent]]
cover failures, exact time boundaries, digest binding and legacy compatibility.
The [wire contract](../docs/integrations/owner-review-policy-v4.md) records reason
codes and the unchanged controller floor; collection authentication is separate.

## Local-runner policy contract

Policy v4 and v5 optionally enable fresh local-class sensors and executions for changes exempt from CI. Other evidence stays CI-grade; local readiness carries a digest-bound marker that prevents shipping.

Version validation [[crates/policy-contracts/src/policy.rs#PolicySnapshot#validate_version]]
keeps each optional v4 extension independent; legacy serialization and digests
stay unchanged. Structural validation
[[crates/policy-contracts/src/policy.rs#LocalRunnerEvidencePolicy#validate]] requires
nonempty unique nonblank runner IDs without NUL, nonempty scope-template digests
and a positive age. The required conditions list reuses
[[crates/policy-contracts/src/policy.rs#SensorCondition]] and may be empty.
[[crates/policy-contracts/src/evidence.rs#TrustClass]] adds the wire value without
changing evidence version 1; the existing CI-grade predicate explicitly rejects it.

Schema and Rust parity tests
[[xtask/tests/local_runner_contract.rs#local_runner_block_is_optional_from_v4_and_legacy_versions_reject_its_presence]],
[[xtask/tests/local_runner_contract.rs#local_runner_policy_shapes_match_rust_and_json_schema]],
[[xtask/tests/local_runner_contract.rs#direct_construction_obeys_local_runner_and_review_boundaries]]
and [[xtask/tests/local_runner_contract.rs#local_runner_trust_round_trips_in_v1_evidence]]
cover version, shape and wire boundaries. Context-free CI-grade rejection is pinned by
[[crates/policy-core/tests/provenance.rs#local_runner_attestation_is_not_ci_grade]].

Core shares [[crates/policy-core/src/sensors.rs#validate_conditions]] and
[[crates/policy-core/src/sensors.rs#condition_matches]] with sensor profiles:
invalid or matching CI conditions reject local evidence. Local execution starts,
sensor observations and command-bound execution starts use the inclusive local age
window on the evaluator clock; local completions cannot be in the future. Other
evidence retains global freshness, and head/digest binding still applies.
Both freshness call sites share
[[crates/policy-core/src/provenance.rs#uses_local_freshness]] for mode and class selection.
[[crates/policy-core/tests/local_runner.rs#exhaustive_trust_kind_mode_and_policy_matrix]]
exercises all 192 trust/kind/mode/block/CI combinations.
[[crates/policy-core/tests/local_runner.rs#local_execution_age_uses_start_and_exact_subsecond_boundaries]],
[[crates/policy-core/tests/local_runner.rs#local_sensor_window_is_measured_from_execution_start_even_with_ci_execution]]
and [[crates/policy-core/tests/local_runner.rs#invalid_ci_conditions_are_rejected_even_when_other_conditions_do_not_match]];
[[crates/policy-core/tests/local_runner.rs#v5_accepts_local_runner_evidence_without_trusting_caller_risk]]
keeps v5 risk-restricted CI conditions fail closed
pin freshness and fail-closed conditions.
[[crates/policy-core/tests/local_runner.rs#local_freshness_can_outlive_global_freshness_without_relaxing_ci_or_advisory]]
keeps local and global age limits independent without relaxing CI or advisory checks;
[[crates/policy-core/tests/local_runner.rs#local_execution_completion_cannot_be_in_the_future]]
rejects future completions under the local window.
[[crates/policy-core/tests/local_runner.rs#mixed_ci_and_local_evidence_preserves_the_local_marker_and_digest_binding]]
checks informational reason hashing without lowering readiness;
[[crates/policy-core/tests/local_runner.rs#local_ready_decision_can_never_ship_even_with_a_successful_bound_check]]
pins the shipping guard. Authentication remains outside core.

## Canonical digests

All policy, evidence and decision digests hash canonical JSON with sorted keys and integral numbers; signed controller bytes use the same encoding.

Encoding [[crates/policy-core/src/canonical.rs#canonical_json]] and [[crates/policy-core/src/canonical.rs#canonical_sha256]]; evidence identity [[crates/policy-core/src/pre_merge_digest.rs#pre_merge_evidence_digest]]; policy identity [[crates/policy-core/src/pre_merge_digest.rs#pre_merge_policy_digest]].

## UTC timestamps

Every wire timestamp is a `UtcTimestamp`: RFC 3339 in, UTC-normalized canonical bytes out. Jiff does the calendar arithmetic privately; no other crate uses a time library.

Grammar [[crates/policy-contracts/src/identity.rs#parse_rfc3339]]; the canonical form ends in `Z` with 0, 3, 6 or 9 fractional digits.
Elapsed time [[crates/policy-contracts/src/identity.rs#UtcTimestamp#duration_since]] is absent for a negative age, so freshness checks fail closed.
Whole-second form for published checks [[crates/policy-contracts/src/identity.rs#UtcTimestamp#truncated_to_seconds]].
Leap seconds and UTC years outside 0000-9999 are rejected because they have no canonical form.
[[crates/policy-contracts/tests/utc_timestamp.rs#accepted_inputs_serialize_to_the_pinned_canonical_bytes]]
pins the bytes the previous chrono implementation produced, and
[[crates/policy-contracts/tests/utc_timestamp.rs#malformed_and_unrepresentable_inputs_are_rejected]]
the rejections. Native start age shares
[[crates/policy-native-verifier/src/lib.rs#started_within_age]] between the verifier and importer.
See the [timestamp library note](../docs/provenance.md#timestamp-library).

## Post-merge shipping

Shipping needs an authoritative ready decision, its published check, and a protected merge of the same head; the receipt's protection claim is cross-checked with GitHub.

Evaluation [[crates/policy-core/src/post_merge.rs#evaluate_post_merge]]; receipt parsing [[crates/github-adapter/src/parse.rs#parse_merge]]; protection cross-check [[crates/github-adapter/src/parse.rs#validate_merge_protection]].

## Published pre-merge conclusions

Ready publishes success; blocked and inconclusive publish failure with distinct titles and outputs. Legacy neutral checks require republication; shipping still requires actual success.

Publication [[crates/github-adapter/src/parse.rs#publish_pre_merge_check]];
receipt authentication [[crates/github-adapter/src/parse.rs#parse_trusted_check]];
legacy rejection [[crates/github-adapter/src/parse.rs#parse_conclusion]].
Recorded transport verifies titles, outputs and exit codes in
`ready_blocked_and_inconclusive_publish_bound_checks_before_exit` in
[the CI integration tests](../crates/policy-ci/tests/ci.rs).
Parser coverage [[crates/github-adapter/tests/github.rs#trusted_check_accepts_failure_but_rejects_legacy_neutral]];
shipping coverage [[crates/policy-core/tests/post_merge.rs#unsuccessful_or_invalid_check_observations_are_inconclusive]].
The schema is unchanged; upgrade the installed binary and republish outstanding
neutral checks as described in the [Action contract](../action/README.md#results).

## Controller authentication

The controller authenticates observer/producer records and approved local scopes. Only verified local sensors/executions receive the weaker local-runner class; other records retain trusted-runner provenance.

Authentication [[crates/policy-ci/src/controller.rs#produce]]; producer payload [[crates/policy-ci/src/controller.rs#producer_payload]]; signed bytes [[crates/policy-ci/src/controller.rs#canonical]]; input bounds [[crates/policy-ci/src/controller.rs#read_json]].

The v3 policy governs quorum. Controller configuration must mirror the policy
minimum with a floor of two approving providers; mismatches fail before issuance.

Schema-2 [[crates/policy-ci/src/controller.rs#local_registry]] reads the owner's key
files and [[crates/policy-ci/src/controller.rs#verify_local]] supplies the controller
namespace and statement to [[kernel#Hardware signature rule]].
[[crates/policy-ci/src/controller.rs#local_evidence]]
checks GitHub bindings, approval digests, scope recomputation and controller-time
freshness. [[crates/policy-ci/src/controller.rs#install_local]] replaces covered
records and rebuilds adequacy; no review semantics change.

### Local-runner controller tests

Synthetic software-generated FIDO signatures exercise the cryptographic path without a device. Rejections cover runner/key policy, presence, replay, template/digest changes, unsatisfied scope, freshness and coverage; legacy bytes remain stable.

The [local controller suite](../crates/policy-ci/tests/support/local_controller.rs)
covers reconstruction, signatures/presence, runner policy, key options, replay,
scope/digests, freshness and disjoint coverage. Independent cases pin each
versioned configuration field, nonzero run intervals and local placeholders
outside the CI freshness window. Parser tests pin registry comment/blank-line
handling. The
[existing controller suite](../crates/policy-ci/tests/support/controller.rs)
also pins v1 signing bytes and byte-identical output without local evidence.
The [[crates/policy-ci/tests/support/attester_e2e.rs#issued_attestations_reach_ci_and_respect_required_paths]]
fixture uses real commands for [[native-contracts#Local attester]], controller
and CI, with mocked GitHub. It checks ordinary readiness plus policy-defined
CI-required paths using the issued attestation.

## Hardware signature rule

One crate owns the registered-key and SSHSIG trust rule used by the controller and the advisory gate. Callers keep their namespace, statement and registry source.

[[crates/policy-sshsig/src/lib.rs#RegisteredKey#parse]] accepts one exact principal
with a direct, complete hardware key and refuses no-touch and certificate-authority
options, matching them only in the option fields. [[crates/policy-sshsig/src/lib.rs#require_distinct]] refuses shared keys and
repeated runners. [[crates/policy-sshsig/src/lib.rs#require_user_presence]] binds the
key and namespace and requires the signed presence flag before
[[crates/policy-sshsig/src/lib.rs#RegisteredKey#verify]] runs OpenSSH in a clean UTC
environment. [[crates/policy-sshsig/src/lib.rs#bounded_crypto]] replaces the
environment with the caller's explicit variables, applies the ten-second bound
for both OpenSSH and OpenSSL, and stops the Unix process group on timeout.

Software fixtures verify the
[[crates/policy-sshsig/tests/verify.rs#registered_hardware_signature_verifies_and_changed_payload_does_not|signature]],
[[crates/policy-sshsig/tests/verify.rs#verifier_receives_the_openssh_8_9_time_format_in_a_clean_utc_environment|OpenSSH time format]],
[[crates/policy-sshsig/tests/verify.rs#key_validity_windows_are_read_in_utc|validity window]],
[[crates/policy-sshsig/tests/verify.rs#bounded_crypto_uses_only_explicitly_allowed_environment|environment]]
and [[crates/policy-sshsig/tests/verify.rs#verifier_that_never_finishes_is_stopped_after_ten_seconds|process-group timeout]].

## Mutation gate

Authorization modules, including sensor evaluation, must have every selected mutant built and caught; typed replacements stand in for uncompilable generator forms.

Scope and result validation [[xtask/src/verification.rs#mutation_scope]]; the contract is [verification/mutation-contract.json](../verification/mutation-contract.json).
Gate-local generation targets [[crates/policy-cli/src/gate/local.rs#uncovered]]
and the suite checks every generated coverage comparison mutant.
The trust iterator's generated `Default` forms cannot construct `TrustClass`;
explicit CI-grade replacements test bypassing supplied trust assertions instead.
Ordinary viable iterator mutations stay in the generated selection.
Registered-key, local-key, registry and reconstructed-evidence return types also have no `Default`;
their exact replacements reject valid local input. Controller source hashes and
shifted repair spans bind these checks to the current implementation.
