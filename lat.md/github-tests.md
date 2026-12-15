# GitHub process fixtures

Adapter process tests share a fully compiled executable inode while keeping each fixture's mode and descendant marker private to its pathname.

## Executable publication

Hard links avoid opening executable files for writing during parallel test setup. A copy writer inherited by a concurrent fork can otherwise survive the parent's close until the child executes, causing Linux ETXTBSY.

[[crates/github-adapter/tests/github.rs#process_fixture]] waits for the compiler
through `OnceLock` before publishing links in the same temporary filesystem.
[[crates/github-adapter/tests/github.rs#process_fixtures_share_the_closed_executable_inode]]
checks the shared inode and independent modes. No executable is rewritten when
switching modes.

## Spawn errors and deadlines

A writable executable fails at spawn before timeout handling. A Linux counterfactual holds a copy writer open, checks both route and inherited-pipe modes, then closes it to restore execution.

[[crates/github-adapter/tests/github.rs#executable_writer_explains_route_and_timeout_spawn_errors]]
holds the writer open in an isolated test subprocess to widen the race condition
deterministically without leaking a writer into parallel tests; linked
fixtures retain their expected output and Timeout while that writer is open.
This reproduces the failure condition, not the historical scheduler interleaving.
[[crates/github-adapter/tests/github.rs#inherited_output_pipe_does_not_extend_gh_timeout]]
preserves its deadline and descendant-cleanup assertions and reports the actual
result if the expected Timeout is absent. Production error semantics are unchanged.

## Compiled CI fixture dependencies

The fake `gh` and attester fixtures use the exact dependency paths Cargo reports for a locked, offline build of the `policy-ci` library.

Selecting rlibs by modification time can mix `serde_json` and `policy_contracts`
linked to different `serde_core` builds. Even the newest `libpolicy_ci` can
belong to a different feature selection. In the
[pre-merge CLI suite](../crates/policy-ci/tests/ci.rs), `fixture_compiler`
uses Cargo's `compiler-artifact` messages for each `--extern` and the dependency
search directory, including when Cargo reuses a cached build.

`fixture_dependencies_come_from_the_active_cargo_build` builds a second variant
with `serde_json/raw_value` in a private target directory. It makes that
variant's libraries newer, including `libpolicy_ci`, and compares both fixtures'
`--extern` arguments with the original Cargo `filenames` by crate filename,
independently of the compiler helper's target-name lookup.
