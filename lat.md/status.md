# Current status

The current-state authority is [docs/status.md](../docs/status.md); this page only summarizes it and must not claim more.

A 2026-11-12 [decision record](../docs/decisions/2026-11-12-local-runner-attestation-adr.md)
adopted [[trust-boundaries#Local-runner attestation]] as a weaker trust class
under policy v4. The reference path issues an owner-approved attestation,
authenticates it in the controller and exercises opt-in readiness and CI-required
paths with simulated GitHub. Local-class readiness cannot ship. Live consumer
adoption and production promotion require separate evidence.

[Task 18](../docs/tasks/task-18/README.md) records the accepted scope decision.
New exact native combinations/presets stop. Parser extraction merged in PR 23;
[[native-contracts]] supplies v1 types and the importer merged in PR 25.
Plan PR 5 added kernel-owned core evidence assembly and a local advisory
scope command (0/2/64). Trust remains local-untrusted, review unmet; no pre-merge
decision is produced. Plan PRs 6–7 transferred the harness to the consuming
project, which adopted it. PR 8 completes stage 1
in implementation, removing product code here and retaining generic split-consumer
conformance. The consuming project's main branch at `3c62b9e` owns
`tools/policy-adoption`, pinned to `4df10fa`.
This does not assert that the PR has merged.
Profiles, bootstrap and required environment checks are preserved. Adapter
support and compatibility end conditions remain open.
See [[kernel#Scope boundary]]. No adoption or promotion is established by this decision.

[[native-contracts#SvelteKit consumer]] exercises both supported paths for a
synthetic Svelte project without a new preset, schema or release; it establishes
no adoption or promotion.

[[native-contracts#Local-runner attestations]] defines structural statement and
envelope checks and scope-template digests alongside the existing scope v1
contracts. The controller authenticates the statement and recomputes scope.

Native distribution adds a Unix importer command and a version-tag workflow for
the native commands on macOS arm64 and Linux x64, with SHA-256 and source-commit assets.
Explicit report selections populate empty test claims with shared parsers before
import; explicit suite mappings claim coverage. Each TRX has a separate observation
and approved suite, with no v1 wire-contract change or consumer Rust requirement.
Native Contracts supports VSTest TRX from .NET 10 and .NET 11 GA with xUnit
fixture coverage of parsing, import, and scope evaluation.
Tags `v0.1.0` through `v0.1.4` published binary releases. The v0.1.4 release adds
[[native-contracts#Process-check requirements]] for process-only and mixed local
scopes. The v0.1.5 source adds [[kernel#Declarative PR scope rules]].
v0.1.6 introduced the Unix [[ci-gate]] for scoped, advisory CI and signed local
evaluation. Its release workflow also packages the [[native-contracts#Local attester]].
The v0.1.7 source adds configurable evidence producer guards, case-insensitive
protection for producer and CI paths, shared native CI jobs, and contextual
bindings for native CI evidence.
Binary publication requires a version tag.
See [[native-contracts#Native command distribution]].

`policy-cli evaluate-ratchet --rule FILE --observation FILE` exposes the existing
standalone JSON comparison with 0/2/64 exits in the published v0.1.3 binary.
See [[native-contracts#Debt ratchet]].

Policy v3 binds approving-review quorum and allowed providers. Legacy policy
digests remain valid, but readiness and shipping require explicit v3 reapproval.
Consumer profiles are unchanged; reapproval and promotion are not established.
See [[kernel#Review consensus and waivers]].

Policy v4 and v5 optionally declare local-runner evidence settings, with the v3 review
block still required. V1–v3 bytes and digests stay unchanged. Evidence v1 accepts
the new wire value, which is not CI-grade. Core accepts it only for fresh sensors
and executions under v4 or v5 opt-in with no matching CI condition; such readiness cannot ship.
See [[kernel#Local-runner policy contract]].

V4 also offers an independent optional owner review rule: fresh owner authorization
plus an independent automated approval, explicit actor identities and CI-grade
trust. Default quorum and controller floor remain unchanged; live authentication,
adoption and promotion are separate. See [[kernel#Single-owner review policy]].

The schema-2 controller verifies registered security-key signatures, signed user
presence, GitHub bindings, approved templates and recomputed scope/freshness.
Only covered sensors/executions receive the weaker class; adequacy is rebuilt.
Schema-1 signing bytes are preserved. Synthetic fixtures do not establish real
hardware custody, live execution or promotion. See [[kernel#Controller authentication]].

Third-party npm bundle inventory requires registry-tarball/sha512-pinned parents
and records `bundled, not individually audited`, including absent optional
platform parents. The native oxide fixture satisfies local scope. The consuming
project's P8 adoption and re-verification completed at `4cf51da`.
See [[kernel#Npm workspace graph]].

Reviewed npm root overrides bind exact versions into the profile and verify
affected lock resolutions. Native Node 26.12.0/npm 11.20.0 audits detect vulnerable
and fixed override versions. The consuming project's P8 adopted `4df10fa` and
re-verified frontend preparation. See [[kernel#Npm workspace graph]].

The former P7 harness and its product-specific assertions now belong to the
consuming project, which completed P8 profiles/run procedure (`1fd96a7`,
merged as `4cf51da`) and P9 execution (`3556ce9`, merged as `6e688e9`) on
2026-10-17. FI-00 and recovery on `f926418` satisfied local scope; FI-01–FI-09
were rejected as intended. Evidence remains LocalUntrusted and the review gate
is unmet: no independent review or pre-merge decision, Trusted evidence,
authoritative decision, protected merge or production promotion is established.
Full revision and catalog-digest citations are in the current-status authority.

P2 adds explicit graph opt-in for bounded compiler-generated output, with XML,
command/environment and filesystem checks. The offline Mapperly fixture does not
establish consumer adoption, authoritative CI or trust. See [[kernel#Compiler-generated output]].
The current-status authority records local scope satisfied for the cached-package
native proof, including the empty-output rejection.

P3 makes empty adequacy an explained non-pass, rejects empty schema 3/4 consumer
policies and requires negative cases to map to executed tests. Frozen parsing
is preserved; local tests do not establish adoption or promotion. See [[kernel#Test adequacy]].

Native presets select bootstrap 1.1.1 with Vite 7.3.7 / Vitest 4.1.12;
1.1.0 bytes remain frozen. The React and fullstack frontend fixtures scope
minimatch 11.0.10 overrides and lock ws 8.23.1;
the historical Jest deepmerge failures preceded managed execution retirement. See [[kernel#Bootstrap installer]]
and the current-status authority; no promotion is established.

The split-consumer frontend separately selects Vite 6.4.5 / Vitest 4.1.12
and locks source-map-js 1.2.2. Its selected npm 10.9.3 audit reports zero
vulnerabilities; historical Jest audit failures are preserved in their record.
See the current-status authority and [[kernel#Split-consumer conformance]].

[[kernel#Alternate frontend conformance]] now uses Vitest; managed Jest runner/CI
guarantees have ended. Reader/enums, importer, profile-only corpus, frozen templates
and receipt recovery/uninstall remain compatible. Retry zero does not recover
Vitest retry history. The project-owned native job also executes a schema-two
Vitest profile migrated to four with record acceptance and no provisioning.
See the current-status authority.

P1 adds explicit npm members under one root graph and audit. Native
Node 26.12.0/npm 11.20.0 fixtures satisfy the local scope; evidence remains
LocalUntrusted and does not establish consumer adoption or promotion.
See [[kernel#Npm workspace graph]] and the current-status authority.

It identifies the implemented scope, dated verification evidence, and conditions
not demonstrated in production. [[overview]] explains the repository's role,
[[tasks]] maps evidence to Tasks 1–18, and [[trust-boundaries]] explains why
local evidence cannot by itself authorize a release.

[Task 17](../docs/tasks/task-17/README.md) adds project-owned frontend tool
versions (profile schema 4 / selection schema 3). Its hosted observations are
bound to a single feature head, not to a production promotion.

On 2026-09-30 a codebase review closed several fail-open paths, bootstrap files
began to follow the umask, sensor evaluation joined the strict mutation gate, and
four design decisions were applied: location-independent configuration bindings,
head-bound execution and adequacy evidence, GitHub cross-checked merge protection,
and segment-local `*` in path globs. [[kernel]] anchors these rules to code.
The dated records are the
[review remediation](../docs/archive/reviews/2026-09-30-codebase-review-remediation.md),
[remaining area review](../docs/archive/reviews/2026-09-30-remaining-area-review.md)
and [design decision changes](../docs/archive/reviews/2026-09-30-design-decisions.md).
They are local evidence; hosted CI results for the resulting main commits are
reported in the current-state authority. Live GitHub Check publication and
operational promotion remain unverified.
