# Native Next.js frontend commands

Copy [record-checks.json](record-checks.json) and the SvelteKit
[frontend scope template](../svelte-kit/expected-scope.template.json) to a
Next.js project root. Both frontends use the same observation IDs, reports
and requirements. Keep a committed npm lockfile and pin the Next.js, TypeScript,
Vitest and Playwright packages in `package.json`. The same commands can be used
with the .NET starter in the [fullstack check list](../native-fullstack/next-checks.json).

The [recorder](../../docs/integrations/native-recorder.md) runs the frozen npm
install, `next typegen`, `tsc --noEmit`, `next build`, Vitest, Playwright and
the npm audit. The [Next.js CLI documentation](https://nextjs.org/docs/app/api-reference/cli/next)
describes route type generation and production builds.

- Put the Next.js configuration in `next.config.ts` or change the declared
  filename. Include `.next/types/**/*.ts` and `next-env.d.ts` in
  `tsconfig.json`. Commit any TypeScript defaults your pinned Next.js version
  adds during the first build, such as `allowJs`, before recording a clean
  checkout. Ignore generated `.next/`, `next-env.d.ts`,
  `*.tsbuildinfo`, `node_modules/`, `test-results/` and `.policy-reports/`
  in Git. Use the project configuration for Vitest.
- Configure Vitest to discover your unit tests. The check list gives
  Vitest `--retry=0 --reporter=json --outputFile=.policy-reports/unit.json`.
- In `playwright.config.ts`, set `retries: 0` and
  `reporter: [['json', { outputFile: '.policy-reports/e2e.json' }]]`. Use a
  matching `webServer.url` and `use.baseURL`, for example
  `http://127.0.0.1:4190`. Set `reuseExistingServer: false` and run your
  built app with
  `node node_modules/next/dist/bin/next start --hostname 127.0.0.1 --port 4190`.
  Install the Chromium version required by your Playwright lockfile before
  recording. [Next.js Playwright guide](https://nextjs.org/docs/app/guides/testing/playwright).

Use the frontend report and mapping flags in the recorder guide. Keep the
report paths synchronized with the check list when changing reporter options.
