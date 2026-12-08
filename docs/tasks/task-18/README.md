# Task 18 — Kernel scope reduction

The [accepted scope ADR](../../archive/specs/2026-10-19-scope-reduction-adr.md)
records the product boundary, target ownership, frozen compatibility paths and
ordered stage-1 PRs 1–8. PR 1 recorded the decision. The parser extraction merged
in [PR 23](https://github.com/FlitCatz/policy-kernel/pull/23). The additive
[native contract](../../integrations/native-contracts-v1.md) now provides v1 types,
structural validation, three crate-owned schemas and a conformance corpus.
The importer merged in [PR 25](https://github.com/FlitCatz/policy-kernel/pull/25), adding `policy-native-importer`: a Unix adapter library checking
raw paths/limits/hashes, independent subject/run/scope/time expectations and
recomputed report observations. Fresh output directories retain failure records
and bounded raw copies, with an atomic persistence marker. Plan PR 5 added
kernel-owned `policy-native-verifier` core evidence assembly and advisory
`policy-cli evaluate-scope` (0 satisfied, 2 non-pass, 64 incomplete/invalid).
The kernel depends on contracts/core only; the adapter exports typed observations.
Required sets, mappings, exclusions and command/config/parser bindings remain
independent of observations. Trust stays local-untrusted, review unmet, with no
ReadyToMerge path. Native conformance covers passing and failing reports through
import, verification and command evaluation.

Plan PRs 6–7 transferred and adopted the TJERP-owned harness. Plan PR 8 completes
stage 1 in implementation by removing the former product module, examples and
catalog tests. TJERP main `3c62b9e` owns `tools/policy-adoption`, pinned over public
HTTPS to PK `4df10fa`; that dependency and its approved binary hashes are unchanged.
The [ownership pointer](../../integrations/tjerp-adoption.md) links the records.
The generic [split-consumer fixture](https://github.com/FlitCatz/policy-kernel/blob/fe73ff6584f64f72c92ee81ce8bd667c1c2e5946/examples/split-consumer/README.md)
retained report, audit and tool-version regressions after stage 1.
The historical ADR retains its original planning context.

The [retirement ADR](../../archive/specs/2026-12-08-managed-verification-retirement-adr.md) lifts the compatibility
freeze for the unused managed paths and Jest reader. The project-owned native
execution path remains available through Native Contracts v1.

Follow [Current status](../../status.md) for implementation and evidence claims.
The ADR's stage-1 sequence and common completion rules govern later work; this
landing does not establish native adoption, an authoritative decision or promotion.
