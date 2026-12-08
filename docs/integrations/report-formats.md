# Project report adapters

The shared readers live in `crates/policy-report-adapters`; the compatibility
runner preserves `project_verification::reports` through a re-export.

Schema-4 frontend profiles select `vitest-json/v1`, `jest-json/v1`, or
`playwright-json/v1` independently of the producer version and bind npm graph
audits to `npm-ci-audit/v1`. These names map to the parser versions below. The
same required counters, execution times, identities, errors, retries and process
statuses are checked. Additional irrelevant metadata is accepted; a semantic
change that still emits success-shaped JSON is outside parser-only detection.
Maintained producer upgrades need the [native acceptance](acceptance.md) cases
before adoption. Jest parsing remains compatibility-only; managed Jest producer
upgrades and native CI guarantees have ended.

These adapters normalize advisory local reports. Parsing does not authenticate a
runner, establish complete discovery, or replace its recorded exit status. A
successful report also requires successful command execution and profile count
requirements in the collector. Empty or skipped-only reports never succeed.
The native importer carries explicit skips to its verifier, which applies
the approved suite's count and identity rules. Producer-level failures still
mark the report unsuccessful. See [native contracts](native-contracts-v1.md).

| Format | Exercised producer / maintenance scope | Parser version |
| --- | --- | --- |
| `vitest_json` | Vitest 3.2.4 / 4.1.11 / 4.1.12 JSON reporter | `vitest-json-3.2.4/v1` |
| `playwright_json` | Playwright 1.55.0 / 1.55.1 JSON reporter; 1.63.0 exercised through schema 4 | `playwright-json-1.55.0/v1` |
| `trx` | VSTest 17.14.1 baseline and .NET 10 / .NET 11 GA SDKs with the VSTest TRX logger, flat unit results | `vstest-trx-17.14.1/v1` |
| `jest_json` | Historical Jest 30.2.0 JSON; compatibility-only reader | `jest-json/v1` |

Producer versions identify exercised combinations, not claims that untrusted input proves
which executable produced it. Schema 2 separates adapter intervals from actual
observations; see the [selection contract](tool-selection.md). Frozen preset 1.1.0
retains Vitest 4.1.11; preset 1.1.1 and the alternate fixture use 4.1.12. Earlier fixtures in
`crates/policy-report-adapters/tests/fixtures/project-reports/` are hand-authored minimal examples. `jest.json`
was captured from the former native Jest fixture, with path and timestamp normalized for
deterministic parsing tests; raw native runs retain the original reports.
Parser identifiers retain their original names because the normalized field
contract is unchanged. A `parser_version` names the reporter format baseline the
parser was written against, not the producer that emitted a report; for example,
a schema-4 Playwright 1.63.0 report is still recorded as `playwright-json-1.55.0/v1`.
The [Task 17 local execution](../archive/reviews/2026-09-29-project-owned-tool-versions-local.md)
records the schema-4 producer versions that were exercised. Actual producer versions remain separately bound by the
installed profile and checked version probes. Task 14 retains native execution
reports for the 1.0.1 producers; see the acceptance execution record.
Unrelated reporter metadata is ignored. Required summary counters, run timestamps,
outcomes, and identity fields must be present and well typed. Summary counters must
agree with individual tests; duplicate normalized identities are rejected. Input
is limited to 16 MiB. Failure and skip details present in supported result fields
are retained. No attachment, XML entity, or report-provided path is opened.

IDs are the caller namespace plus a SHA-256 digest of length-prefixed identity
components. Vitest uses reported file name and full test name; Playwright uses
spec ID and project ID; TRX uses test ID and test name. Reordering does not change
an individual ID. Vitest absolute paths can change IDs across checkout locations.
TRX duplicate test ID/name pairs and Playwright repeated spec/project pairs are
unsupported, including repeats whose results cannot be distinguished reliably.

## Vitest

The [pinned reporter source](https://raw.githubusercontent.com/vitest-dev/vitest/v3.2.4/packages/vitest/src/node/reporters/json.ts)
defines the JSON summary and flattened assertions. Pending, disabled, skipped,
and todo assertions normalize to skipped; todo has its own source counter.
Failed suites, pending suites, false success, and suite messages prevent success.
Suite counts include nested suites and cannot be equated with the file array.

This reporter does not expose retry history and its `onFinished` ignores the
unhandled-error argument. The adapter cannot reconstruct either. Projects needing
first-attempt success must disable retries in their Vitest configuration.
The managed fixture sets `retry: 0`; this does not establish Jest-equivalent
success-after-retry rejection or certify arbitrary user-owned retry settings. The
collector must retain nonzero runner exit status even if the JSON says success.
Explicit skip reasons are not a dedicated field here; source statuses and any
available failure messages are preserved.

## Playwright

The [pinned reporter source](https://raw.githubusercontent.com/microsoft/playwright/v1.55.0/packages/playwright/src/reporters/json.ts)
provides nested suites and per-project attempts. Stats are reconciled against
source expected/unexpected/flaky/skipped categories before normalization. An
expected failure, flaky test, retry, interruption, timeout, missing attempt, or
attempt error cannot normalize to passed. Only one passed attempt with retry zero
and expectedStatus passed qualifies. Global errors prevent report success.
Annotations and attempt errors retain available explanations. Skipped tests
normalize to skipped only when their attempts are also skipped (or absent).

## TRX

Native Contracts supports VSTest TRX output from .NET 10 and .NET 11 GA.
[Captured xUnit fixtures](../../crates/policy-report-adapters/tests/fixtures/project-reports/dotnet-ga/README.md)
exercise passing, failing, and skipped results with `dotnet test --logger trx`
on SDKs 10.0.100 and 11.0.100. The native importer reads both SDKs' reports
with the existing `vstest-trx-17.14.1/v1` parser binding.

Microsoft.Testing.Platform's `--report-trx` output, and VSTest TRX output
from NUnit and MSTest, are outside this compatibility verification.

The [pinned summary implementation](https://raw.githubusercontent.com/microsoft/vstest/v17.14.1/src/Microsoft.TestPlatform.Extensions.TrxLogger/ObjectModel/TestRunSummary.cs)
and [logger implementation](https://raw.githubusercontent.com/microsoft/vstest/v17.14.1/src/Microsoft.TestPlatform.Extensions.TrxLogger/TrxLogger.cs)
define counters and run completion. The logger sets executed to passed plus
failed; its remaining counters, including notExecuted, are zero. Skips are
therefore derived from individual NotExecuted results, not that counter.

Only UTF-8 TestRun documents in the TeamTest/2010 namespace with flat
UnitTestResult entries are supported. Passed, Failed, and NotExecuted individual
outcomes are supported; other outcomes and InnerResults are rejected. A clean run
requires a Completed or Passed summary and each RunInfo must be Passed or a
Warning whose trimmed Text is exactly one xUnit skip notice. The notice must use
the xUnit format `[xUnit.net hh:mm:ss.ff]     <testName> [SKIP]` and name an exact
`testName` on a NotExecuted result in the same report; each skipped test gets
its own RunInfo. All other RunInfo outcomes
and warning diagnostics make the run unclean. Skips stay in the parsed data for
native scope evaluation, which applies the approved suite's allowed identities
and count limit.
DTD parsing is disabled and XML nodes are capped at 500,000. Ordered tests and
nested data-driven result structures require a future explicit adapter version.

## Verification status

Rust regression cases cover normal reports, count mismatches, missing fields,
duplicate identities, skips, failures, empty reports, Playwright retry/expected
failure/global errors, TRX skip warnings, and TRX namespace/DTD rejection. The
current native harness and its alternate Vitest test exercise maintained producers; Jest reader/corpus
regressions preserve compatibility without running Jest. See [acceptance](acceptance.md).
These local observations do not authenticate hosted CI or authorize promotion.

## Jest

The [Jest 30 CLI contract](https://jestjs.io/docs/30.0/cli) provides `--json`
and `--outputFile`. The adapter validates counters and each assertion, suite
failures, runtime errors, interruptions, snapshots and open handles. Every executed
test must report exactly one invocation; retry history, expected failures, skips,
todo, snapshot updates/unmatched/unchecked snapshots, empty discovery and absent
or malformed reports fail. Identities use the namespace, reported file and full
test name; duplicates are rejected. Historical report/corpus and importer tests
retain this reader's contract. The managed native Jest fixture and final
project-owned Jest phase have been removed; alternate Vitest now carries Node
syntax checking, React SSR, report/skip/head and nested audit regressions. The
Vitest retry-history limitation above remains an explicit coverage gap.
