# Package manager recorder fixtures

Each fixture has a committed lockfile, one dependency, a test, and a
`record-checks.json`. Run the fixtures from the policy-kernel repository root
using the manager version in its `package.json`. For Yarn Berry, expose the
pinned Yarn version as `yarn` on PATH. The fixtures share a process-only
[expected scope template](expected-scope.template.json).

| Fixture | Frozen install | Audit | Test |
| --- | --- | --- | --- |
| [npm](npm/record-checks.json) | `npm ci --ignore-scripts --no-audit --no-fund --include=dev` | `npm audit --audit-level=low --include=dev --include=optional --include=peer` | `npm test` |
| [pnpm](pnpm/record-checks.json) | `pnpm install --frozen-lockfile --ignore-scripts` | `pnpm audit --audit-level low` | `pnpm test` |
| [Yarn Classic](yarn-classic/record-checks.json) | `yarn install --frozen-lockfile --ignore-scripts` | `yarn audit` | `yarn test` |
| [Yarn Berry](yarn-berry/record-checks.json) | `yarn install --immutable --mode skip-build` | `yarn npm audit --all --recursive --severity low` | `yarn test` |
| [Bun](bun/record-checks.json) | `bun install --frozen-lockfile --ignore-scripts` | `bun audit --audit-level=low` | `bun test` |

Follow the [recorder guide](../../docs/integrations/native-recorder.md) with
`--checks examples/recorders/<manager>/record-checks.json` and
`--template examples/recorders/expected-scope.template.json`. Drop all
`--report` and `--map` flags when importing these fixtures. The three
process observations must all exit 0. Package audit results depend on the
package graph and the advisories available from the configured registry.

See the [npm](https://docs.npmjs.com/cli/v11/commands/npm-ci/),
[pnpm](https://pnpm.io/cli/audit),
[Yarn Classic](https://classic.yarnpkg.com/lang/en/docs/cli/audit/),
[Yarn Berry](https://yarnpkg.com/cli/npm/audit) and
[Bun](https://bun.com/docs/pm/cli/audit) documentation. For .NET, use the
[backend starter](../native-dotnet/README.md).
