# Task 14 — Consuming-project acceptance

The [managed verification retirement ADR](../../archive/specs/2026-12-08-managed-verification-retirement-adr.md)
records the later removal of the managed profiles, installer and Jest reader.
The evidence below describes the revisions tested at the time.

## Purpose

Stage and run native React/TypeScript, .NET, and full-stack consumer acceptance.

## Current status

Locally and on hosted CI verified for Task 15 candidate `751fa76`; authoritative
production evidence not demonstrated.

## Evidence and limits

The execution record documents local native acceptance and its limits. The final codebase verification records findings and remaining integration work.
[Task 15](../task-15/README.md) adds schema 2 selection, all selected graph audits,
React/Jest native acceptance and the authenticated controller reference while
preserving remediation regressions. Its current record includes the conditional
.NET test-only audit reproduction and keeps local/hosted/operational evidence separate.
The [Task 15 hosted record](../../archive/reviews/2026-09-16-task-15-hosted-verification.md)
adds successful React, .NET, fullstack and alternate React/Jest execution with
original report digests and exact harness/consumer head bindings.

## Related implementation and references

- [2026-09-09-task-14-consuming-acceptance.md](../../archive/superpowers/plans/2026-09-09-task-14-consuming-acceptance.md)
- [2026-09-09-task-14-consuming-acceptance.md](../../archive/reviews/2026-09-09-task-14-consuming-acceptance.md)
- [2026-09-10-task14-remediation.md](../../archive/reviews/2026-09-10-task14-remediation.md)
- [2026-09-10-final-codebase-verification.md](../../archive/reviews/2026-09-10-final-codebase-verification.md)
- [acceptance.md](https://github.com/FlitCatz/policy-kernel/blob/fe73ff6584f64f72c92ee81ce8bd667c1c2e5946/docs/integrations/acceptance.md)
