# Record project-owned checks

`policy-record` runs a reviewed list of commands in a clean Unix Git checkout
and writes a raw Native Contracts v1 run. It is a producer tool in its own
crate, on the command execution side of the
[2026-10-19 scope decision](../archive/specs/2026-10-19-scope-reduction-adr.md).
The existing importer prepares claims and verifies reports. The scope
evaluator decides whether the evidence satisfies your requirements.

## Prepare expectations and record

Build the three binaries from a reviewed policy-kernel checkout.

```sh
cargo build --locked -p policy-record -p policy-native-importer -p policy-cli
```

Put the binaries on your PATH or invoke them by absolute path. Choose a fresh
output parent outside the project checkout. Prepare the scope from the
project's committed check list and scope template before executing any command.
Review both files on a trusted branch. In CI, use check definitions and
expectations approved independently of the pull request being evaluated.
The recorder executes commands with your account's permissions and inherits
your PATH and environment. Supply the project's pinned tools and use a
disposable checkout for inputs that can execute project code.

```sh
policy-record prepare-scope --root "$project" \
  --checks record-checks.json --template expected-scope.template.json \
  --repository example/project --output "$evidence/expected.json"

policy-record record --root "$project" \
  --checks record-checks.json --template expected-scope.template.json \
  --expected "$evidence/expected.json" --run-id run-1 --scope-id project \
  --output "$evidence/recorded"
```

The check list contains `configuration_files` and ordered `observations`.
Every observation has an `id`, a `command` with `argv` and `cwd`, and an
optional `report` for one raw test report. Both paths are relative to the
checkout root. Use `.` as a command's working directory for the root. An
argument that names an output file is interpreted by the tool in its own
working directory. The report path is the corresponding path from the
checkout root. The recorder passes each argument literally, with no shell
expansion. Use observation IDs without `=` so they can be passed to the
importer's `--report` flags.

The template supplies `maximum_age_seconds`, observation rules (exit codes and
test bounds), approved parser bindings and requirements. Keep package
manifests, lockfiles, tool configuration, and files that define check scripts
in `configuration_files`. Preparation checks the clean checkout and binds the
scope to Git HEAD, the committed tree inventory, the exact check and template
bytes, and the declared configuration. It sets `evaluated_at` to the end of
the configured recording window. Prepare a fresh scope when the window
expires or the approved inputs change. Run `record` immediately after
`prepare-scope`, with a window longer than the checks take to run.

Use a fresh checkout with generated files ignored and no pre-existing reports.
Clear assume-unchanged and skip-worktree flags; the recorder rejects them.
The recorder rejects a concurrent invocation for the same checkout at once
(exit 64) instead of waiting for the running one. It continues after a
nonzero exit, missing executable or missing report so a failure cannot hide
later observations. Commands stream output to the caller. A successful
recorder exit (0) means it wrote `run.json` and any captured reports under
`artifacts/`. A report's artifact ID is its observation ID. Missing reports
are logged and omitted from the artifact list. Errors such as stale reports,
unexpected checkout changes, invalid input or checks that finish after the
recording window exit 64 without publishing `run.json`. Each run uses a new
output directory. The recorder publishes `run.json` after all checks and
copies finish.

## Import and judge

Pass the same independently chosen IDs, every available raw report, and only
the suite-to-requirement mappings approved for the project. A process-only
run needs neither `--report` nor `--map`.

```sh
policy-native-importer --run-directory "$evidence/recorded/artifacts" \
  --run "$evidence/recorded/run.json" --expected "$evidence/expected.json" \
  --run-id run-1 --scope-id project --output "$evidence/imported" \
  --report frontend-unit=frontend-unit --report frontend-e2e=frontend-e2e \
  --map frontend-unit-behavior=frontend-unit \
  --map frontend-browser-behavior=frontend-e2e

policy-cli evaluate-scope --expected "$evidence/expected.json" \
  --observations "$evidence/imported/observations.json"
```

The recorder leaves test claims and mappings empty. The importer recomputes
test claims from the selected raw bytes and applies the explicit mapping
selections. It exits 0 for a verified import, including an import that records
test failures. Omit an absent suite's report and mapping selections when you
want a persisted rejected import (exit 2). A selection for a nonexistent
artifact is an input error (exit 64). Only a verified import emits
`observations.json`. Evaluation returns 0 for a satisfied scope, 2 for
non-pass, and 64 for invalid input or an evaluation error. Local results retain
`local_untrusted` trust and an unmet review gate.

## Choose a starting point

- [SvelteKit frontend](../../examples/svelte-kit/README.md) covers frozen
  install, generated types, type checking, build, Vitest, browser Playwright
  and dependency audit.
- [.NET backend](../../examples/native-dotnet/README.md) covers locked restore,
  build, VSTest with TRX, and direct and transitive package audit.
- [SvelteKit + .NET](../../examples/native-fullstack/README.md) evaluates both
  projects in one scope, with an optional Next.js command set.
- [Next.js frontend](../../examples/next-js/README.md) pairs Next.js commands
  with the SvelteKit frontend scope template and provides report
  configuration to copy.
- [Package manager fixtures](../../examples/recorders/README.md) show
  npm, pnpm, Yarn Classic, Yarn Berry and Bun checks.

See the [native contract](native-contracts-v1.md) for project-owned exporters
and the [GitHub gate guide](ci-gate.md#native-job-artifacts) for CI adoption.
