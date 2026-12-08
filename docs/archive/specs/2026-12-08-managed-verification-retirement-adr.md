# ADR: Retire managed verification and Jest report compatibility

Date: 2026-12-08. Decision: accepted. Baseline: `fe73ff6584f64f72c92ee81ce8bd667c1c2e5946`.

## Context

The [2026-10-19 scope decision](2026-10-19-scope-reduction-adr.md) froze
the managed runner's profile and installer releases during the transition to
Native Contracts v1. Two independent reviews and a usage check found that
the owner is the sole user. Known consuming projects use the advisory gate or
Native Contracts v1 with TRX, Vitest and Playwright; none use the managed runner,
bootstrap installer, bundled profiles, or the Jest report reader.

## Decision

Lift that freeze for `project-verification` (ProjectProfile 1–4 and Selection 1–3),
`policy-bootstrap` (template releases 1.0.0–1.3.0), the root profiles, the managed
acceptance jobs and fixtures, and `jest_json` / `jest-json/v1`. Existing git
history preserves the former source, assets and execution records. Recovery or
uninstall of a past managed installation requires its historical installer.

Continue supporting deterministic kernel evaluation, the advisory gate, Native
Contracts v1, and its TRX, Vitest and Playwright readers. Consumer projects own
check execution. The SvelteKit fixture continues to exercise native import and
scope evaluation. The [current status](../../status.md) records the maintained
surface and links to past observations.
