# Register a key and sign a local run

Use a FIDO authenticator that supports OpenSSH security keys and requires
physical presence for each signature. Use `ed25519-sk` (wire type
`sk-ssh-ed25519@openssh.com`) on a FIDO2 key that supports Ed25519, or
`ecdsa-sk` (wire type `sk-ecdsa-sha2-nistp256@openssh.com`) on a compatible
FIDO/U2F key. Install a FIDO-capable build of OpenSSH on the signing Mac or
Linux machine. The attester uses `/usr/bin/ssh-keygen` by default. Supply
`--ssh-keygen /absolute/path/to/ssh-keygen` if your FIDO-capable copy is elsewhere.

## Create and register the key

Connect the authenticator and generate a dedicated key handle. At key creation,
touch the authenticator when prompted. The handle uses an empty file passphrase
so the attester can inspect its touch requirement before signing. The signing
key itself stays on the authenticator.

```console
ssh-keygen -t ed25519-sk -f ~/.ssh/policy-kernel-runner -N '' -C policy-kernel-runner
```

Keep the handle `~/.ssh/policy-kernel-runner` on the owner's machine, outside the
checkout. Add the public key from the `.pub` file to the repository's
`.policy-kernel/allowed_signers`, on a single line with the exact runner ID
first.

```text
owner-runner namespaces="policy-kernel/gate-local-attestation/v1" sk-ssh-ed25519@openssh.com <public-key-base64>
```

Use the normal review and hosted CI process to approve the registry and gate
policy at the base branch. Independently compare the public key fingerprint
against `ssh-keygen -lf ~/.ssh/policy-kernel-runner.pub` on the owner's
machine. Put the same ID in `policy.local_runner_evidence.allowed_runner_ids`.
Supply the approved combined scope template hash in
`approved_scope_template_digests`. For contextual bindings, approve the
policy document with the named sources and allowed choices. If a locally
listed check uses a contextual binding or declares `source.local_bindings`,
the attester checks the local bindings and computes this hash before starting
the runner. It reports the hash if approval is missing. The gate
recomputes the same hash from the signed documents. It does
not depend on the base or head, so the reported hash is also how you obtain the
first approval. Compare it against the reviewed
[template projection](ci-gate.md#signed-local-runs) before adding it to the
policy. Configure the runner, check tooling, CI
policy and toolchain pins in `ci_required_when`, and configure the labels that
require hosted CI in `local_attestation.ci_required_labels`. See the
[gate configuration](ci-gate.md#signed-local-runs).

Every nonblank, noncomment line must parse as a gate runner entry before the
gate looks up the signed runner. An invalid entry makes every local evaluation
`unknown` and the reason identifies its file line, counting blank lines and
comments. A repeated runner ID or one key under two runner IDs also makes
local evaluation `unknown`. OpenSSH enforces the remaining options on the
selected entry. Write `valid-after` and `valid-before` without a
`Z` suffix. The gate verifies with `/usr/bin/ssh-keygen` under the
[shared key and signature rules](../../action/controller.md#wire-and-signing-contract).

To rotate the key, generate a new handle and replace the old public key in
the base-branch registry in a reviewed change. Use one entry per runner ID.
To revoke a lost key, remove its entry and runner ID from the base policy.
Once the base advances, old attestations require a new run and signature against
the new base. The gate rejects the removed key on subsequent evaluations.

## Sign the current PR run

Install the [pinned release binaries](native-contracts-v1.md#pinned-binary-releases).
Pin `policy-local-attest` and `policy-cli` to the same release. The signed result
includes the verifier version, so the gate requires the same version that produced
the result. Run and sign again after upgrading.

Fetch the target branch, check out the exact PR head in a clean worktree, and
prepare an independent `ExpectedScopeV1` for the approved checks with at least
one test suite. Use each check's `source.local_bindings` when declared and
`source.bindings` otherwise. Use that same local binding list for the scope's
approval digest. See [local binding overrides](ci-gate.md#local-binding-overrides).
Fill contextual bindings with the fetched base branch tip
used for `--base`, the exact PR head, and, if used, the source inventory of
that head. Use the inventory digest in the signed scope's subject as well.
The runner writes a fresh `NativeRunV1` manifest and raw reports. Keep the expected scope,
runner artifacts, and attestation directory outside the checkout.

```console
policy-local-attest \
  --repo /work/checkout --base origin/main --pr 42 --gate-policy .policy-kernel/gate.json \
  --expected /work/input/expected.json --run /work/run/run.json \
  --artifacts /work/run/reports --output /work/attested \
  --run-id run-42 --scope-id full-check --runner-id owner-runner \
  --signing-key ~/.ssh/policy-kernel-runner \
  -- /owner/bin/local-check /work/run/run.json /work/run/reports
```

If a check listed in the base policy's `local_attestation.checks` has a
contextual binding or declares `source.local_bindings`, the attester checks the
expected scope before it starts the runner. It reads the policy from `--base`,
fills the bindings with the `--base` commit, `HEAD` and, if used, the SHA-256 of
`git ls-tree -r -z HEAD`, and applies the gate's template rules. It exits with
an error without starting the runner when the expected scope's head, bindings, or
approval differs from the local checkout and base policy. An unapproved
template's error ends with the computed digest. A base policy the
attester cannot parse is also refused before the run. The gate still decides
the verdict. It alone checks the PR and base tip on GitHub, the registry, and
whether the scope covers each required check.
When listed checks share a fixed observation ID, see the
[preflight limit](ci-gate.md#local-binding-overrides).

The attester verifies the run and displays the repository, PR, head and tree,
base, policy and scope-template hashes, runner and scope, and the SHA-256 of
the statement it will sign. When a locally listed check uses a contextual
binding or declares `source.local_bindings`, the preview also shows
`Approved template SHA-256`. Compare that digest to
`approved_scope_template_digests`. The `Scope template SHA-256` line shows the
filled-in scope digest that the statement records. When the local checks use
neither contextual bindings nor `local_bindings`, the gate checks approval.
For initial approval in that case, compare the
displayed scope template digest to the reviewed expected scope and decline signing.
When signing, compare the preview to the intended PR and result, type `yes` in
the terminal, then touch the key when OpenSSH prompts. One confirmation and one
signature cover the combined run for that PR snapshot. If the head, base or
policy moves, run the checks and confirm again for the new snapshot.
Signing has no attester-imposed timeout so OpenSSH can wait for the key touch.
If signing stalls, press Ctrl+C in the terminal before retrying.

The wire format uses a [canonical run statement](native-contracts-v1.md#local-runner-attestation-contracts)
inside the gate statement along with the PR number and SHA-256 of the exact
policy file bytes at the base. The [OpenSSH security-key protocol](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL.u2f)
defines key flags and signature presence. Confirmation shows what will be signed.
Code running under the owner's account can still imitate that prompt, so use the
released attester and a reviewed runner.

## Deliver the signed run through an evidence branch

The reference transport uses `policy-kernel-evidence` in the PR's base
repository. Keep it as an orphan branch containing only evidence. Each snapshot
has its own directory, `pr-<number>/<head>-<base>/`, using full commit SHAs. Here
`base` is the signed tip of the PR target branch. Keep these files off the PR
branch because committing them there changes the signed head and tree.

### Set up the branch and verdict workflow

1. Create an active [branch ruleset](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets)
   targeting exactly `policy-kernel-evidence`. Enable **Restrict creations**,
   **Restrict updates**, and **Restrict deletions**. Grant the owner bypass for
   direct pushes, using a role or team limited to the owner. Other writers
   should have no bypass. Private repositories need GitHub Pro, Team, or
   Enterprise Cloud for branch rulesets.
2. In a dedicated clone of the base repository, create and push the orphan
   branch. Use the clone for evidence commits.

   ```sh
   git switch --orphan policy-kernel-evidence
   git commit --allow-empty -m 'Initialize policy evidence branch'
   git push --set-upstream origin policy-kernel-evidence
   ```

3. Review and install the [reference workflow](policy-kernel-local-verdict.yml)
   as `.github/workflows/policy-kernel-local-verdict.yml` on the default branch
   of the base repository. Review the release tag and checksum when changing
   the binary pin, and sign with the same release on the local runner. The
   workflow uses the default gate policy path, `.policy-kernel/gate.json`.
   The `v0.1.7` pin supports fixed bindings for local runs. For contextual
   bindings in a local run or `source.local_bindings`, use a release that
   supports those features in both commands.

Keep `.github/workflows` off the evidence branch. GitHub reads `push` workflow
definitions from the pushed ref. Check `on: push` branch filters at setup and
whenever workflows change. An unfiltered `push` workflow placed on the evidence
branch can run on evidence pushes. In a public repository, assume committed
evidence and its history are public, including test IDs and source paths.
Configure the [gate's CI-only rules](ci-gate.md#signed-local-runs) to route
Dependabot PRs to hosted CI using dependency lockfile paths. This also covers
updates where Dependabot's default `dependencies` label is absent.

### Publish a bundle and run the verdict

After pushing the PR head and signing that snapshot, run these commands in the
evidence clone. Set `bundle` to the attester's output directory. The branch
and verdict workflow must already be set up in `owner/repo`. Replace `main`
with that repository's default branch if it differs.

```sh
set -eu
bundle=/work/attested
pr=$(jq -er '.statement.pr' "$bundle/gate-attestation.json")
head=$(jq -er '.statement.run.subject.head' "$bundle/gate-attestation.json")
base=$(jq -er '.statement.run.base' "$bundle/gate-attestation.json")
git switch policy-kernel-evidence
git pull --ff-only origin policy-kernel-evidence
destination="pr-$pr/$head-$base"
mkdir -p "$destination"
for file in gate-attestation.json expected.json observations.json; do
  cp "$bundle/$file" "$destination/$file"
  git add -- "$destination/$file"
done
git commit -m "Record local evidence for PR $pr"
git push origin policy-kernel-evidence
gh workflow run policy-kernel-local-verdict.yml --repo owner/repo --ref main -f pr="$pr"
```

You can also dispatch **Advisory local-run verdict** from the Actions tab.
Select the default branch and enter the PR number. Dispatch again after
publishing fresh evidence for a changed head, base, policy, or expired run.
If the same bundle is already on the branch, dispatch it directly.

The workflow reads the PR head and resolves its target branch tip through
GitHub. It fetches the evidence branch and extracts the three files for that
snapshot into a temporary directory as data. The released `policy-cli gate
--local-attestation DIR` independently reads GitHub and verifies the signature,
the approved key and scope, and the current PR, head, tree, base and policy.
The branch and its ruleset control delivery. The signed contents and independent
observations determine the verdict. If a complete bundle cannot be read or
verified, the gate returns `unknown` for checks that require local evidence.

Read `ready`, `not ready`, or `unknown` in the job log and download
`gate-evidence-<run-id>-<attempt>` for the `gate-evidence.json` report. The job
can succeed for any of those three verdicts. The workflow runs on the default
branch, with no PR commit status, check run, or comment published by the gate
or by the workflow. Keep the dispatch job advisory and out of required PR checks.
