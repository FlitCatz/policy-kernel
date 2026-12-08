# TJERP harness ownership

TJERP now owns its harness in `tools/policy-adoption` (TJERP main `3c62b9e`).
It pins policy-kernel `rev = 4df10fa` over public HTTPS; removal of the product
code from current policy-kernel does not change that revision or its artifacts.
The catalog, parent and split-scope assertions belong to TJERP.

Plan PR 8 removes the former policy-kernel module, examples and product tests.
The generic [split-consumer fixture](https://github.com/FlitCatz/policy-kernel/blob/fe73ff6584f64f72c92ee81ce8bd667c1c2e5946/examples/split-consumer/README.md)
retained synthetic report, audit and version conformance through stage 1. The
[retirement ADR](../archive/specs/2026-12-08-managed-verification-retirement-adr.md)
records its later removal from this workspace.

See [Task 18](../tasks/task-18/README.md), the
[current ownership status](../status.md#scope-reduction-decision), and the
[P8/P9 revision and execution records](../status.md#consuming-project-p8-adoption-and-p9-first-actual-dry-run).
TJERP's `docs/policy/local-adoption.md` owns its current execution procedure.
Historical evidence remains LocalUntrusted with the review gate unmet; this
ownership transfer establishes no new native run or promotion.
