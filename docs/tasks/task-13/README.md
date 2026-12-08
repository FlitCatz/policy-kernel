# Task 13 — Transactional bootstrap installer

The [managed verification retirement ADR](../../archive/specs/2026-12-08-managed-verification-retirement-adr.md)
records the later removal of the managed profiles, installer and Jest reader.
The evidence below describes the revisions tested at the time.

## Purpose

Install, recover, and uninstall pinned verification configuration.

## Current status

Implemented; historical records retain their original verification state.

## Evidence and limits

Task 14 exercises the installer through consumer staging. Production rollout remains separate.

## Related implementation and references

[Task 15](../task-15/README.md) adds release 1.1.0 and schema 2 receipts for user
profiles, with frozen old inventories and ownership/recovery checks preserved.

- [2026-09-09-task-13-bootstrap.md](../../archive/superpowers/plans/2026-09-09-task-13-bootstrap.md)
- [2026-09-09-task-13-bootstrap.md](../../archive/reviews/2026-09-09-task-13-bootstrap.md)
- [bootstrap.md](https://github.com/FlitCatz/policy-kernel/blob/fe73ff6584f64f72c92ee81ce8bd667c1c2e5946/docs/integrations/bootstrap.md)
