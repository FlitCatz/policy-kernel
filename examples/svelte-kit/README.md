# SvelteKit consumer fixture

A synthetic SvelteKit application with a Vitest component test and a
Playwright page check. To record the standalone frontend, copy this directory
to a Git repository and commit the source, lockfile, and configuration.
Install Chromium using `npx --yes playwright@1.63.0 install chromium`.
Use [record-checks.json](record-checks.json) and
[expected-scope.template.json](expected-scope.template.json) with the
[recorder guide](../../docs/integrations/native-recorder.md).

`native-checks.json` records the fixture's Native Contracts v1 checks and
requirements for the acceptance test. The
[Svelte adoption guide](../../docs/integrations/svelte.md) shows how to import
the run and execute the acceptance test.
