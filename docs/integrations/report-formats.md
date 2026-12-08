# Project report adapters

The shared TRX, Vitest and Playwright readers in `crates/policy-report-adapters`
normalize raw test reports for [Native Contracts v1](native-contracts-v1.md).
The native parsing entry point also returns raw identity components and attempt
counts alongside the normalized tests.
The importer retains explicit skips for the verifier, which applies the
approved suite's count and identity rules. Producer-level errors keep the
report unsuccessful, and empty or skipped-only reports cannot satisfy test
requirements. Evaluation also checks the recorded process status.

| Format | Exercised producer / maintenance scope | Parser version |
| --- | --- | --- |
| `vitest_json` | Vitest 3.2.4 / 4.1.11 / 4.1.12 JSON reporter | `vitest-json-3.2.4/v1` |
| `playwright_json` | Playwright 1.55.0 / 1.55.1 JSON reporter; 1.63.0 exercised by the SvelteKit fixture | `playwright-json-1.55.0/v1` |
| `trx` | VSTest 17.14.1 baseline and .NET 10 / .NET 11 GA SDKs with the VSTest TRX logger, flat unit results | `vstest-trx-17.14.1/v1` |

A `parser_version` identifies the reporter baseline and normalized format. For
example, a Playwright 1.63.0 report uses `playwright-json-1.55.0/v1`. Format
compatibility alone cannot establish which executable produced the report.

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
Record the actual runner exit status alongside the report.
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
[SvelteKit fixture](svelte.md#checking-the-example) exercises Vitest and
Playwright through import and scope evaluation.
