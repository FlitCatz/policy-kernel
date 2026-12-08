# Adopting policy-kernel in a Svelte project

A Svelte or SvelteKit project runs its own checks, optionally with
`policy-record`, and uses Native Contracts v1 to evaluate recorded results
against an approved scope. The
[SvelteKit example](../../examples/svelte-kit/README.md) exercises this flow
with local-untrusted evidence and unmet review.

## What the example exercises

Node 26 with SvelteKit 3.5.1, Svelte 5.60.2, `@sveltejs/vite-plugin-svelte` 7.3.3,
`@sveltejs/adapter-static` 4.0.1, Vite 8.4.1, TypeScript 6.0.3, `svelte-check`
4.7.9, Vitest 4.1.12 and Playwright 1.63.0. `npm audit` reported no
vulnerabilities for this lockfile on 2026-12-08; advisories change, so audit your
own lockfile. These versions are observations, not requirements. Other
combinations, including SvelteKit 2, Vitest 5, component tests in a DOM and npm
workspaces, were outside this run.

## Reproducing the npm example

The example uses npm, a lockfile v3 and exact package versions. These choices
reproduce the example's toolchain and dependency checks.

- Run `svelte-kit sync` as its own check before `svelte-check`. Installing with
  `npm ci --ignore-scripts` skips the `prepare` script that would otherwise
  generate SvelteKit's types.
- Ignore `.svelte-kit/`, `build/`, `.policy-reports/`, `test-results/` and
  `node_modules/`, so generated files stay out of the source inventory.
- Invoke tools through `node node_modules/...`, as the example does, rather than
  through `npm run` scripts whose contents the command binding would not show.
- Disable retries: `--retry=0` for Vitest and `retries: 0` for Playwright. A
  retried report does not pass.
- Write Vitest JSON with `--reporter=json --outputFile=...` and Playwright JSON
  with the `json` reporter. `svelte-check`, `svelte-kit sync`, `vite build` and
  `npm audit` have no supported report and count as process checks.

SvelteKit 3 reads its configuration from `vite.config.ts` and replaces the
`$lib` alias with a `#lib` entry under `imports` in `package.json`.

## Native Contracts v1

Your project runs every check; policy-kernel imports the raw reports and process
results and evaluates them against a scope you approved beforehand. Choose the
package manager, lockfile and version pins for your project. The contract binds
the approved commands, configuration digests, and parser versions for reports.
Read the [native contract](native-contracts-v1.md) for the document formats.

Copy the [recorder check list](../../examples/svelte-kit/record-checks.json)
and [expected-scope template](../../examples/svelte-kit/expected-scope.template.json)
to your project root. Commit them together with your pinned tool configuration
and lockfile. The [recorder guide](native-recorder.md) shows how to prepare the
scope before running the checks, record the run, import the raw Vitest and
Playwright reports, and evaluate the scope. The example's frontend IDs and
mapping flags match that guide.

The approved template uses process-check requirements for frozen installation,
sync, type checking, build and audit, and suite requirements for Vitest and
Playwright. Its parser version strings identify the report readers. A
[fullstack starter](../../examples/native-fullstack/README.md) adds .NET
checks to the same scope.

To evaluate pull requests, put the same requirements and bindings in the base
branch policy of the [advisory gate](ci-gate.md#native-job-artifacts) and upload
the run from your CI job.

## Checking the example

The opt-in native check runs the baseline, a type error, a failing component
and page assertion, and a corrected checkout. It needs Node 26.10.0, npm,
Chromium for Playwright 1.63.0 and access to the npm advisory service.

```console
POLICY_SVELTE_OUTPUT=/private/tmp/svelte-01 cargo test --locked -p policy-acceptance --test native_svelte -- --ignored --nocapture
```

The output directory must not exist; its parent must. It retains the approved scopes,
recorded runs, raw reports and imported records for each phase.
