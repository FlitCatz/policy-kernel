# Native SvelteKit + .NET starter

One approved scope covers the [SvelteKit project](../svelte-kit/README.md) and
the [.NET API](../native-dotnet/README.md). Both suites of checks must pass for
a satisfied scope.

From a clean policy-kernel checkout, build the binaries as described in the
[recorder guide](../../docs/integrations/native-recorder.md). Install the
SvelteKit fixture's browser with `npx --yes playwright@1.63.0 install chromium`
and make the .NET 11 GA SDK available. Have `project` point at the checkout and
`evidence` point at an existing scratch directory outside it.

```sh
policy-record prepare-scope --root "$project" \
  --checks examples/native-fullstack/record-checks.json \
  --template examples/native-fullstack/expected-scope.template.json \
  --repository example/fullstack --output "$evidence/expected.json"

policy-record record --root "$project" \
  --checks examples/native-fullstack/record-checks.json \
  --template examples/native-fullstack/expected-scope.template.json \
  --expected "$evidence/expected.json" --run-id mixed-1 --scope-id fullstack \
  --output "$evidence/recorded"

policy-native-importer --run-directory "$evidence/recorded/artifacts" \
  --run "$evidence/recorded/run.json" --expected "$evidence/expected.json" \
  --run-id mixed-1 --scope-id fullstack --output "$evidence/imported" \
  --report frontend-unit=frontend-unit --report frontend-e2e=frontend-e2e \
  --report backend-test=backend-test \
  --map frontend-unit-behavior=frontend-unit \
  --map frontend-browser-behavior=frontend-e2e \
  --map backend-greeting=backend-test

policy-cli evaluate-scope --expected "$evidence/expected.json" \
  --observations "$evidence/imported/observations.json"
```

A failing backend test with a parseable TRX can be imported and yields a
non-pass result. A missing backend TRX causes import to fail even when the
frontend reports are present. To try the missing artifact case after a good
run, copy the artifact directory, remove the backend file named in the
envelope, and import the copy to a new output directory. Omit the backend
`--report` and `--map` flags to persist the rejected import.

## Adopt in a new repository

1. Copy [record-checks.json](record-checks.json) and
   [expected-scope.template.json](expected-scope.template.json). Set each
   command's `cwd`, each report path and the configuration paths to your
   frontend and backend directories. Change the .NET test project argument,
   TRX filename and frontend test configuration to match your project.
2. Keep the required frontend sync, type checking, build, unit, browser and
   audit checks together with the required backend restore, build, TRX and
   package audit checks. Review the test bounds and the explicit mappings
   against the behavior the scope must cover.
3. Commit the inputs on a reviewed branch. Use the commands above with the
   new paths and repository identity. Re-prepare the scope for each checked
   commit. Run in a fresh checkout to avoid reports from a previous run.

For Next.js, start with [next-checks.json](next-checks.json), replace the
`examples/next-js` prefix with the frontend directory, and use the same
scope template. The [Next.js starter](../next-js/README.md) describes the
package, config and report requirements for those commands.
