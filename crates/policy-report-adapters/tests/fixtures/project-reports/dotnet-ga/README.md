# .NET GA TRX fixture provenance

VSTest's TRX logger generated these files on macOS arm64.

| SDK | Target framework | Mixed run | Clean run |
| --- | --- | --- | --- |
| 10.0.100 | `net10.0` | `dotnet-10-mixed.trx` | `dotnet-10-clean.trx` |
| 11.0.100 | `net11.0` | `dotnet-11-mixed.trx` | `dotnet-11-clean.trx` |

The project was named `TrxFixture` and referenced `Microsoft.NET.Test.Sdk`
18.11.0, `xunit` 2.9.3, and `xunit.runner.visualstudio` 3.1.5.
`TrxFixture.OutcomeTests` declared three xUnit facts. `Passes` asserted that
`1 + 1` equals 2. `Fails` asserted that it equals 3. `Skips` declared
`[Fact(Skip = "Intentional fixture skip")]`.

Pin the SDK in `global.json`, use the corresponding target framework above,
and run the following commands in VSTest mode:

```sh
dotnet test --logger 'trx;LogFileName=mixed.trx'
dotnet test --filter 'FullyQualifiedName!~Fails' --logger 'trx;LogFileName=clean.trx'
```

The mixed run exited 1 with one pass, one failure, and one skip. The clean run
exited 0 with one pass and one skip. The checked-in files replace the machine
name and absolute paths with fixture values. The logger's result fields,
identities, timestamps, counters, and diagnostics are preserved.
