# Task 16 — TJERP-shaped consumer compatibility

The [managed verification retirement ADR](../../archive/specs/2026-12-08-managed-verification-retirement-adr.md)
records the later removal of the managed profiles, installer and Jest reader.
The evidence below describes the revisions tested at the time.

Profile schema 3/selection schema 2 adds exact .NET 11 RC1 and Playwright 1.63
producer contracts, explicit suite-to-graph composition, bounded inherited .NET
frameworks and custom-only bootstrap 1.2.0. Older contracts and frozen assets keep
their meaning. Direct evidence remains LocalUntrusted.

- [Contract and usage](https://github.com/FlitCatz/policy-kernel/blob/fe73ff6584f64f72c92ee81ce8bd667c1c2e5946/docs/integrations/consumer-schema3.md)
- [Approved design](../../superpowers/specs/2026-09-28-tjerp-consumer-compatibility-design.md)
- [Implementation plan and ledger](../../superpowers/plans/2026-09-28-tjerp-consumer-compatibility.md)
- [Local verification record](../../archive/reviews/2026-09-29-tjerp-consumer-compatibility.md)

The synthetic fixture is now maintained as
[split-consumer conformance](https://github.com/FlitCatz/policy-kernel/blob/fe73ff6584f64f72c92ee81ce8bd667c1c2e5946/examples/split-consumer/README.md).
TJERP's subsequent adoption and consumer-owned harness are recorded in the
[ownership pointer](../../integrations/tjerp-adoption.md) and
[current status](../../status.md). Hosted evidence and production promotion
are not established by this task's local runs.
