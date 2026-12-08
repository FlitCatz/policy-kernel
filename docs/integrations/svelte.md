# Adopting policy-kernel in a Svelte project

A Svelte or SvelteKit project runs its own checks and uses Native Contracts v1
to evaluate recorded results against an approved scope. The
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

## Preparing the project

- Commit an npm lockfile v3 `package-lock.json` and pin exact versions.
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
results and evaluates them against a scope you approved beforehand. Read the
[native contract](native-contracts-v1.md) for the document formats.

1. Keep your check list in the repository: each observation ID with its command,
   accepted exit codes, test bounds and parser, and each requirement. The
   example's [`native-checks.json`](../../examples/svelte-kit/native-checks.json)
   is one layout. Its file format belongs to the example, not to policy-kernel;
   the rules, commands, parser bindings and requirements inside it are the
   contract's own records.
2. Use [process-check requirements](native-contracts-v1.md#process-check-requirements)
   for `sync`, `check`, `build` and `audit`, and suite requirements for the
   Vitest and Playwright observations. The parser bindings are
   `vitest_json` / `vitest-json-3.2.4/v1` and
   `playwright_json` / `playwright-json-1.55.0/v1`. Those version strings name
   the report reader, not the tool version you must install.
3. Before running the checks, build `ExpectedScopeV1` from the approved check
   list and the commit under test: source digests, command digests,
   configuration digests over the files you choose, run and scope IDs.
4. Run each check. Record its start and completion times and exit code as a
   `NativeRunV1` observation, and copy the raw reports (and any logs) into a new
   directory that holds only the declared artifacts. Leave `test_observations`
   and `mappings` empty so the importer derives them.
5. Import and evaluate:

```sh
policy-native-importer --run-directory native-artifacts --output imported-run \
  --expected approved-scope.json --run native-run.json \
  --run-id independently-expected-run --scope-id independently-expected-scope \
  --report unit=unit.json --report e2e=e2e.json \
  --map greeting-component=unit --map greeting-page=e2e
policy-cli evaluate-scope --expected approved-scope.json \
  --observations imported-run/observations.json
```

`unit.json` and `e2e.json` are the artifact IDs declared in `native-run.json`.
The importer exits 0 for a verified import, even when tests failed;
`evaluate-scope` decides, with 0 satisfied, 2 not satisfied and 64 invalid input.

policy-kernel ships no recorder: steps 3 and 4 are your project's code. The
[acceptance test](../../acceptance/tests/native_svelte.rs) shows them in Rust.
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
