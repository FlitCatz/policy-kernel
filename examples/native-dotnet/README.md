# Native .NET backend starter

This .NET 11 GA API uses a separate xUnit test project. Copy this directory
into a new or existing Git repository, and adapt the
[checks](record-checks.json) and [scope template](expected-scope.template.json)
to your repository root. Commit the SDK selection, project files, NuGet
configuration, and lockfiles before running the
[recorder](../../docs/integrations/native-recorder.md).

From the project root, the example records these commands in this order.

```sh
dotnet restore tests/Api.Tests/Api.Tests.csproj --locked-mode --force
dotnet build tests/Api.Tests/Api.Tests.csproj --no-restore
dotnet test tests/Api.Tests/Api.Tests.csproj --no-build --no-restore \
  --results-directory .policy-reports --logger 'trx;LogFileName=api.trx'
dotnet package list --project tests/Api.Tests/Api.Tests.csproj \
  --no-restore --vulnerable --include-transitive
```

The [NuGet properties](Directory.Build.props) make known vulnerabilities
and audit failures fail the locked restore. The package listing provides
diagnostics. Its successful exit alone does not establish a clean audit.
Keep one uniquely named TRX per test project and target framework. Add a
separate recorder observation and an approved suite requirement for each
suite you need to cover. [NuGet audit documentation](https://learn.microsoft.com/en-us/nuget/concepts/auditing-packages).
[Package-list documentation](https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-package-list).

Use the recorder guide's preparation and recording commands. On the importer,
replace the frontend report and mapping flags with
`--report backend-test=backend-test --map backend-greeting=backend-test`.
The existing TRX parser binding is `trx` / `vstest-trx-17.14.1/v1`.
