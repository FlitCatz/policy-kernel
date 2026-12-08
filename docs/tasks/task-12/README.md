# Task 12 — Project profiles and report normalization

The [managed verification retirement ADR](../../archive/specs/2026-12-08-managed-verification-retirement-adr.md)
records the later removal of the managed profiles, installer and Jest reader.
The evidence below describes the revisions tested at the time.

## Purpose

Validate project profiles, prepare bound inputs, execute bounded checks, and normalize reports.

## Current status

Implemented; historical records retain their original verification state.

## Evidence and limits

Later acceptance work added local evidence. Refer to the current status and Task 14 record rather than reinterpreting the Task 12 execution record.

## Related implementation and references

[Task 15](../task-15/README.md) adds schema 2 tool/path/graph selection, user profiles
and the Jest adapter. See [tool selection](https://github.com/FlitCatz/policy-kernel/blob/fe73ff6584f64f72c92ee81ce8bd667c1c2e5946/docs/integrations/tool-selection.md).

- [2026-09-09-task-12-project-profiles.md](../../archive/plans/2026-09-09-task-12-project-profiles.md)
- [2026-09-09-task-12-project-profiles.md](../../archive/reviews/2026-09-09-task-12-project-profiles.md)
- [project-verification.md](https://github.com/FlitCatz/policy-kernel/blob/fe73ff6584f64f72c92ee81ce8bd667c1c2e5946/docs/integrations/project-verification.md)
