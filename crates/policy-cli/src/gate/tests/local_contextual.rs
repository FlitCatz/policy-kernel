use super::*;
use policy_contracts::CommitSha;
use policy_local_attest::{LocalTemplatePolicy, Snapshot, TemplateError};
use policy_native_contracts::{
    canonical_local_digest, CommandV1, ExpectedScopeV1, LocalDigestRole, RawByteDigest, ScopeStatus,
};
use policy_native_verifier::{evaluate_scope, ImportedObservationsV1};

use super::fixture_refresh::Recorded;

const CONTEXTUAL_SIGNATURES: Recorded = Recorded::new(
    "gate-local-contextual-signatures.json",
    include_str!("../../../tests/fixtures/gate-local-contextual-signatures.json"),
);

// Canonical scope-template digest of the document below and the existing
// fixture's requirements, 3600-second maximum age, and local_advisory mode.
const APPROVED: &str = "e468cba5135e75418819eef4052a1f649af6d386f4fc8d2e9f0d708a77e33483";
// The same canonical envelope with the local-only environment in place of $one_of.
const LOCAL_APPROVED: &str = "6ffc47516c8e36038e435260c4d7ffd38c1c194715a0f0cd4991c46351386a7d";
// Digest of the same scope with its bindings filled in, which approves nothing.
const FILLED: &str = "1ff83dda087d95bfc65e5a114ecc9f0adee06b2e0975ade3080447b1a44c2d32";
const BLOB: &str = "3333333333333333333333333333333333333333";
const FIRST: Context = Context {
    base: BASE,
    head: HEAD,
    tree: "2222222222222222222222222222222222222222",
    path: "alpha",
};
const SECOND: Context = Context {
    base: NEW_BASE,
    head: "ffffffffffffffffffffffffffffffffffffffff",
    tree: "4444444444444444444444444444444444444444",
    path: "beta",
};
const STARTED: &str = "2026-11-26T00:08:00Z";
const COMPLETED: &str = "2026-11-26T00:08:05Z";

#[derive(Clone, Copy)]
struct Context {
    base: &'static str,
    head: &'static str,
    tree: &'static str,
    path: &'static str,
}

fn template() -> Value {
    json!({
        "id":"unit",
        "command":{"argv":["native-test","--base",{"$from":"pull_base_sha"},
            "--head",{"$from":"pull_head_sha"}],"cwd":"."},
        "configuration":{"source_inventory":{"$from":"source_inventory"},"node":"24.0.0",
            "environment":{"$one_of":[{"CI":"true","EVENT_ACTION":"opened"},{"LOCAL":"true"}]}},
        "parser":{"id":"example-json","version":"1"}
    })
}

fn inventory(path: &str) -> Value {
    json!(raw_digest(
        format!("100644 blob {BLOB}\t{path}\0").as_bytes()
    ))
}

struct Run {
    context: Context,
    command: Value,
    configuration: Value,
    subject_inventory: Value,
    template: Value,
    approved: &'static str,
    minimum_passed: u64,
    started: &'static str,
    completed: &'static str,
}

impl Run {
    fn new(context: Context) -> Self {
        Self {
            context,
            command: json!({"argv":["native-test","--base",context.base,"--head",context.head],"cwd":"."}),
            configuration: json!({"source_inventory":inventory(context.path),"node":"24.0.0",
                "environment":{"LOCAL":"true"}}),
            subject_inventory: inventory(context.path),
            template: template(),
            approved: APPROVED,
            minimum_passed: 1,
            started: STARTED,
            completed: COMPLETED,
        }
    }

    fn signed(self, case: &str) -> LocalFixture {
        self.signed_with(case, |_, _, _| {})
    }

    fn signed_with(
        self,
        case: &str,
        customize: impl FnOnce(&mut Value, &mut Value, &mut Value),
    ) -> LocalFixture {
        self.signed_with_fixture(case, customize, CONTEXTUAL_SIGNATURES)
    }

    fn signed_with_fixture(
        self,
        case: &str,
        customize: impl FnOnce(&mut Value, &mut Value, &mut Value),
        signatures: Recorded,
    ) -> LocalFixture {
        let context = self.context;
        let mut fixture = LocalFixture::new();
        fixture.github.pull["base"]["sha"] = json!(context.base);
        fixture.github.pull["head"]["sha"] = json!(context.head);
        fixture.github.base_tip["object"]["sha"] = json!(context.base);
        fixture.github.commits.insert(
            context.head.into(),
            json!({"sha":context.head,"tree":{"sha":context.tree},"parents":[]}),
        );

        let policy = fixture.github.policy.as_mut().unwrap();
        policy["checks"][0]["source"]["bindings"] = json!([self.template]);
        policy["policy"]["local_runner_evidence"]["approved_scope_template_digests"] =
            json!([self.approved]);
        let mut expected = fixture.material["expected"].clone();
        expected["subject"]["head"] = json!(context.head);
        expected["subject"]["source_inventory_digest"] = self.subject_inventory;
        expected["bindings"]["evaluated_at"] = json!(self.completed);
        expected["requirements"]["observations"][0]["tests"]["minimum_passed"] =
            json!(self.minimum_passed);
        let command: CommandV1 = serde_json::from_value(self.command.clone()).unwrap();
        let binding = &mut expected["bindings"]["observations"][0];
        binding["command_digest"] = json!(canonical_digest(DigestRole::Command, &command).unwrap());
        let configuration =
            canonical_digest(DigestRole::Configuration, &self.configuration).unwrap();
        binding["configuration_digest"] = json!(configuration);
        let mut observations = fixture.material["observations"].clone();
        observations["run"]["subject"]["source"] = expected["subject"].clone();
        let subject = observations["run"]["subject"].clone();
        let observation = &mut observations["run"]["observations"][0];
        observation["subject"] = subject;
        observation["command"] = self.command;
        observation["configuration_digest"] = json!(configuration);
        observation["started_at"] = json!(self.started);
        observation["completed_at"] = json!(self.completed);
        observation["observed_at"] = json!(self.completed);
        customize(policy, &mut expected, &mut observations);
        let policy_sha = raw_digest(&serde_json::to_vec(policy).unwrap()).sha256;
        let scope: ExpectedScopeV1 = serde_json::from_value(expected.clone()).unwrap();
        observations["expected_scope_digest"] = json!(scope.digest().unwrap());
        let imported: ImportedObservationsV1 =
            serde_json::from_value(observations.clone()).unwrap();
        let result = evaluate_scope(&scope, &imported).unwrap().result;
        assert_eq!(result.status, ScopeStatus::Satisfied, "{case}: {result:?}");

        let mut statement = fixture.material["attestation"]["statement"].clone();
        statement["policy_sha256"] = json!(policy_sha);
        let run = &mut statement["run"];
        run["base"] = json!(context.base);
        run["head_tree"] = json!(context.tree);
        run["subject"] = expected["subject"].clone();
        run["expected_scope_digest"] = json!(scope.digest().unwrap());
        run["scope_template_digest"] = json!(scope.template_digest().unwrap());
        run["native_run_digest"] = json!(imported.run.digest().unwrap());
        run["observations_digest"] =
            json!(
                canonical_local_digest(LocalDigestRole::ImportedObservations, &imported).unwrap()
            );
        run["result_digest"] = json!(result.digest().unwrap());
        run["started_at"] = json!(self.started);
        run["completed_at"] = json!(self.completed);
        run["attested_at"] = json!(self.completed);
        // Recorded software FIDO fixture signatures exercise verification without a device.
        let (signature, signers) = signatures.signature_for(case, &statement);
        fixture.github.signers = Some(signers);
        fixture.write("expected.json", &expected);
        fixture.write("observations.json", &observations);
        fixture.write(
            "gate-attestation.json",
            &json!({
                "statement":statement,
                "signature":{"format":"sshsig","runner_id":"runner-test","value":signature}
            }),
        );
        fixture
    }
}

fn tree_response(context: Context) -> Value {
    json!({"sha":context.tree,"truncated":false,"tree":[
        {"path":context.path,"sha":BLOB,"mode":"100644","type":"blob"}
    ]})
}

fn evaluate_tree(fixture: &LocalFixture, tree: &Value) -> (Evidence<'static>, usize, usize) {
    let tree_reads = Cell::new(0);
    let commit_reads = Cell::new(0);
    let report = evaluate_with(
        &|route| {
            if route.starts_with("/repos/owner/repo/git/trees/") {
                assert_eq!(
                    route,
                    format!(
                        "/repos/owner/repo/git/trees/{}?recursive=1",
                        tree["sha"].as_str().unwrap()
                    )
                );
                tree_reads.set(tree_reads.get() + 1);
                Ok(serde_json::to_vec(tree).unwrap())
            } else {
                if route.starts_with("/repos/owner/repo/git/commits/") {
                    commit_reads.set(commit_reads.get() + 1);
                }
                fixture.github.response(route)
            }
        },
        "owner/repo",
        42,
        PATH,
        (&NOW, Some(fixture.directory.path())),
    );
    (report, tree_reads.get(), commit_reads.get())
}

#[test]
fn one_approved_template_accepts_two_signed_pr_contexts() {
    let mut filled = Vec::new();
    for (case, context) in [("first", FIRST), ("second", SECOND)] {
        let fixture = Run::new(context).signed(case);
        let (report, trees, commits) = evaluate_tree(&fixture, &tree_response(context));
        assert_eq!(report.verdict, Verdict::Ready, "{case}: {report:?}");
        assert_eq!((trees, commits), (1, 1), "{case}");
        filled.push(report.local_attestation.unwrap().run.scope_template_digest);
    }
    assert_ne!(filled[0], filled[1]);
}

const SPLIT_BINDINGS_SIGNATURES: Recorded = Recorded::new(
    "gate-local-bindings-signatures.json",
    include_str!("../../../tests/fixtures/gate-local-bindings-signatures.json"),
);

#[test]
fn signed_local_run_cannot_use_the_ci_alternative_when_bindings_are_split() {
    let [legacy_ci, split_ci, split_local] = [
        ("legacy-ci", true, false),
        ("split-ci", true, true),
        ("split-local", false, true),
    ]
    .map(|(case, uses_ci, split)| {
        let mut run = Run::new(FIRST);
        if uses_ci {
            run.configuration["environment"] = json!({"CI":"true","EVENT_ACTION":"opened"});
        }
        run.signed_with_fixture(
            case,
            |policy, _, _| {
                if split {
                    let mut local = template();
                    local["configuration"]["environment"] = json!({"LOCAL":"true"});
                    policy["checks"][0]["source"]["local_bindings"] = json!([local]);
                    // Keep the legacy approval to show that it cannot approve the wrong path.
                    policy["policy"]["local_runner_evidence"]["approved_scope_template_digests"] =
                        json!([APPROVED, LOCAL_APPROVED]);
                }
            },
            SPLIT_BINDINGS_SIGNATURES,
        )
    });

    let (legacy, _, _) = evaluate_tree(&legacy_ci, &tree_response(FIRST));
    assert_eq!(legacy.verdict, Verdict::Ready, "{legacy:?}");
    assert_unknown_context(&split_ci, FIRST, BINDING_MISMATCH);
    let inventory_at_head = || Ok(serde_json::from_value(inventory(FIRST.path))?);
    assert!(matches!(
        attester_approval(&split_ci, FIRST, inventory_at_head),
        Err(TemplateError::Binding(id)) if id.as_str() == "unit"
    ));
    let (local, _, _) = evaluate_tree(&split_local, &tree_response(FIRST));
    assert_eq!(local.verdict, Verdict::Ready, "{local:?}");
    assert_eq!(
        attester_approval(&split_local, FIRST, inventory_at_head)
            .unwrap()
            .as_str(),
        LOCAL_APPROVED
    );
    assert_eq!(
        local.evidence_classes,
        [policy_contracts::TrustClass::LocalRunnerAttested]
    );
}

#[test]
fn fixed_local_bindings_skip_inventory_needed_by_the_ci_template() {
    let mut run = Run::new(FIRST);
    run.approved = FILLED;
    let mut fixture = run.signed_with_fixture(
        "split-fixed-local",
        |policy, expected, _| {
            policy["checks"][0]["source"]["local_bindings"] =
                expected["bindings"]["observations"].clone();
        },
        SPLIT_BINDINGS_SIGNATURES,
    );
    let (report, trees, _) = evaluate_tree(&fixture, &tree_response(FIRST));
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
    assert_eq!(trees, 0);
    assert_eq!(
        attester_approval(&fixture, FIRST, || panic!("fixed scope reads no inventory"))
            .unwrap()
            .as_str(),
        FILLED
    );

    let path = fixture.directory.path().join("expected.json");
    let mut expected: ExpectedScopeV1 = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mut binding = expected.bindings.observations.as_slice()[0].clone();
    binding.configuration_digest = canonical_digest(DigestRole::Configuration, &"ci-only").unwrap();
    expected.bindings.observations =
        policy_native_contracts::RequiredSet::new(vec![binding]).unwrap();
    fs::write(path, serde_json::to_vec(&expected).unwrap()).unwrap();
    fixture.github.policy.as_mut().unwrap()["policy"]["local_runner_evidence"]
        ["approved_scope_template_digests"] = json!([expected.template_digest().unwrap().sha256]);
    assert!(matches!(
        attester_approval(&fixture, FIRST, || panic!("fixed scope reads no inventory")),
        Err(TemplateError::Binding(id)) if id.as_str() == "unit"
    ));
}

fn signed_fixed_ci_claim(
    case: &str,
    signatures: Recorded,
    configure: impl FnOnce(&mut Value),
) -> LocalFixture {
    let mut run = Run::new(FIRST);
    run.configuration = json!({"environment":{"CI":"true"}});
    run.signed_with_fixture(
        case,
        |policy, expected, _| {
            let filled: ExpectedScopeV1 = serde_json::from_value(expected.clone()).unwrap();
            let source = &mut policy["checks"][0]["source"];
            source["bindings"] = expected["bindings"]["observations"].clone();
            let mut local = source["bindings"].clone();
            local[0]["configuration_digest"] = json!(canonical_digest(
                DigestRole::Configuration,
                &json!({"environment":{"LOCAL":"true"}})
            )
            .unwrap());
            source["local_bindings"] = local;
            // Preserve approval of the filled CI binding so the fixture tests selection.
            policy["policy"]["local_runner_evidence"]["approved_scope_template_digests"] =
                json!([filled.template_digest().unwrap().sha256]);
            configure(policy);
        },
        signatures,
    )
}

#[test]
fn gate_rejects_a_signed_ci_fixed_binding_before_local_coverage() {
    let fixture = signed_fixed_ci_claim(
        "ci-fixed",
        Recorded::new(
            "gate-local-fixed-mismatch-signatures.json",
            include_str!("../../../tests/fixtures/gate-local-fixed-mismatch-signatures.json"),
        ),
        |_| {},
    );
    let (report, trees, _) = evaluate_tree(&fixture, &tree_response(FIRST));
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert_eq!(
        report.reason,
        format!("verify: signed local binding unit {BINDING_MISMATCH}")
    );
    assert!(report.evidence_classes.is_empty());
    assert!(report.local_attestation.is_none());
    assert_eq!(trees, 0);
}

#[test]
fn required_local_check_uses_its_own_fixed_override_after_template_approval() {
    let fixture = signed_fixed_ci_claim(
        "shared-fixed-id",
        Recorded::new(
            "gate-local-fixed-coverage-signatures.json",
            include_str!("../../../tests/fixtures/gate-local-fixed-coverage-signatures.json"),
        ),
        |policy| {
            // The second listed check shares the fixed ID and still uses the CI value.
            let mut second = policy["checks"][0]["source"].clone();
            second.as_object_mut().unwrap().remove("local_bindings");
            policy["checks"][1]["source"] = second;
        },
    );
    let (report, _, _) = evaluate_tree(&fixture, &tree_response(FIRST));
    assert_eq!(json!(report.required_checks), json!(["verify"]));
    assert!(report.local_attestation.is_some(), "{report:?}");
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert_eq!(
        report.reason,
        "verify: signed local scope does not cover binding unit"
    );
    assert!(report.evidence_classes.is_empty());
}

#[test]
fn signed_local_context_uses_the_base_tip_when_the_pr_api_base_is_stale() {
    let mut current = Run::new(SECOND).signed("second");
    current.github.pull["base"]["sha"] = json!(FIRST.base);
    let (report, _, _) = evaluate_tree(&current, &tree_response(SECOND));
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");

    let mut stale = Run::new(SECOND);
    stale.command["argv"][2] = json!(FIRST.base);
    let mut stale = stale.signed("old-run-new-base");
    assert_unknown_context(&stale, SECOND, BINDING_MISMATCH);
    stale.github.pull["base"]["sha"] = json!(FIRST.base);
    assert_unknown_context(&stale, SECOND, BINDING_MISMATCH);
}

#[test]
fn moving_the_base_or_head_invalidates_a_signed_local_context() {
    let reason = "does not match the current repository, PR, head, tree, base or policy";
    let mut moved_base = Run::new(FIRST).signed("first");
    moved_base.github.base_tip["object"]["sha"] = json!(SECOND.base);
    assert_unknown_context(&moved_base, FIRST, reason);

    let mut moved_head = Run::new(FIRST).signed("first");
    moved_head.github.pull["head"]["sha"] = json!(SECOND.head);
    assert_unknown_context(&moved_head, FIRST, reason);
}

const BINDING_MISMATCH: &str = "does not match the base policy in this PR context";

#[test]
fn a_signed_local_run_cannot_choose_its_context() {
    let mut empty_range = Run::new(FIRST);
    empty_range.command["argv"][2] = json!(FIRST.head);
    assert_unknown_context(&empty_range.signed("empty-range"), FIRST, BINDING_MISMATCH);

    let inventory_mismatch =
        "local subject source inventory digest does not match the PR head tree";
    for (case, config_path, subject_path, reason) in [
        (
            "inventory-record",
            SECOND.path,
            FIRST.path,
            BINDING_MISMATCH,
        ),
        (
            "inventory-subject",
            FIRST.path,
            SECOND.path,
            inventory_mismatch,
        ),
        (
            "inventory-both",
            SECOND.path,
            SECOND.path,
            inventory_mismatch,
        ),
    ] {
        let mut run = Run::new(FIRST);
        run.configuration["source_inventory"] = inventory(config_path);
        run.subject_inventory = inventory(subject_path);
        assert_unknown_context(&run.signed(case), FIRST, reason);
    }
}

#[test]
fn signed_local_runs_must_match_an_entire_approved_binding_candidate() {
    for (case, field, value) in [
        ("other-tool", "node", json!("24.0.1")),
        (
            "extra-env",
            "environment",
            json!({"LOCAL":"true","EXTRA":"1"}),
        ),
        ("other-env", "environment", json!({"LOCAL":"false"})),
    ] {
        let mut run = Run::new(FIRST);
        run.configuration[field] = value;
        assert_unknown_context(&run.signed(case), FIRST, BINDING_MISMATCH);
    }

    let mut run = Run::new(FIRST);
    run.configuration["environment"] = json!({"CI":"true","EVENT_ACTION":"opened"});
    let (report, _, _) = evaluate_tree(&run.signed("ci-choice"), &tree_response(FIRST));
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
}

#[test]
fn a_signed_parser_must_match_the_template_parser() {
    let parser = json!({"id":"example-json","version":"2"});
    let fixture = Run::new(FIRST).signed_with("other-parser", |_, expected, observations| {
        expected["bindings"]["observations"][0]["parser"] = parser.clone();
        observations["run"]["test_observations"][0]["parser"] = parser;
    });
    assert_unknown_context(&fixture, FIRST, BINDING_MISMATCH);
}

#[test]
fn unapproved_local_template_reports_the_computed_named_digest() {
    let mut filled_only = Run::new(FIRST);
    filled_only.approved = FILLED;
    assert_unknown_context(
        &filled_only.signed("filled-approval"),
        FIRST,
        &format!("local scope template is not approved by the base policy: {APPROVED}"),
    );

    let mut changed = Run::new(FIRST);
    changed.template["configuration"]["node"] = json!("24.0.1");
    changed.configuration["node"] = json!("24.0.1");
    assert_unknown_context(
        &changed.signed("changed-template"),
        FIRST,
        "local scope template is not approved by the base policy: 11e2029f5cb793cf575d3ada8eef1ac23302755fdfd35a862fc985107880d0a8",
    );

    let mut changed = Run::new(FIRST);
    changed.minimum_passed = 2;
    let changed = changed.signed_with("changed-floor", |policy, _, observations| {
        policy["checks"][0]["source"]["requirements"]["observations"][0]["tests"]
            ["minimum_passed"] = json!(2);
        let suite = &mut observations["run"]["test_observations"][0];
        suite["counts"]["discovered"] = json!(2);
        suite["counts"]["executed"] = json!(2);
        suite["counts"]["passed"] = json!(2);
        let mut extra = suite["tests"][0].clone();
        extra["id"] = json!("test-2");
        extra["raw_identity"] = json!("tests/test-2");
        suite["tests"].as_array_mut().unwrap().push(extra);
    });
    assert_unknown_context(
        &changed,
        FIRST,
        "local scope template is not approved by the base policy: d857dc02f9685a368e67db3519598cbc9b4e3a95e5dab9908fed1b009ecc5280",
    );
}

// Each digest is the SHA-256 of the canonical scope-template envelope, computed
// outside this crate from the changed document. The requirements case is above.
#[test]
fn each_approved_field_changes_the_local_approval_digest() {
    let age = Run::new(FIRST).signed_with("changed-age", |_, expected, _| {
        expected["bindings"]["maximum_age_seconds"] = json!(3601);
    });
    let mut choice = Run::new(FIRST);
    // The run uses the other choice, so only the policy document changes.
    choice.template["configuration"]["environment"]["$one_of"][0]["EVENT_ACTION"] = json!("closed");
    let choice = choice.signed("changed-choice");
    let [absent, null] = [
        ("parser-absent", json!({})),
        ("parser-null", json!({"parser":null})),
    ]
    .map(|(case, parser)| {
        let mut fixture = Run::new(FIRST).signed_with(case, |policy, expected, observations| {
            add_integration(policy, expected, observations);
            let mut document = json!({"id":"integration",
                "command":{"argv":["integration-check"],"cwd":"."},
                "configuration":{"profile":"test"}});
            document
                .as_object_mut()
                .unwrap()
                .extend(parser.as_object().unwrap().clone());
            policy["checks"][1]["source"]["bindings"] = json!([document]);
        });
        require_integration(&mut fixture);
        fixture
    });
    for (fixture, digest) in [
        (
            age,
            "a6329c1282571a6cf6bfc7ef1d0677f83e41c136a81b573804cc74ea45b47fd9",
        ),
        (
            choice,
            "7a5b46c3bba2cafacce1ee28ae6374a80d4c8a9d13cfa94ede46c143ba0e5b7b",
        ),
        (
            absent,
            "d25031b692b4461443b9738a71053bfcd58fb2ee31b5300c1f630c24b0d919ce",
        ),
        (
            null,
            "5a23bc15461dbcc3679368181d5b52453bbca970665bcb5dc7a5142f5d38377c",
        ),
    ] {
        assert_unknown_context(
            &fixture,
            FIRST,
            &format!("local scope template is not approved by the base policy: {digest}"),
        );
    }
}

/// Add the second check's process observation to the signed scope and return its binding.
fn add_integration(policy: &Value, expected: &mut Value, observations: &mut Value) -> Value {
    let command = json!({"argv":["integration-check"],"cwd":"."});
    let typed: CommandV1 = serde_json::from_value(command.clone()).unwrap();
    let configuration =
        canonical_digest(DigestRole::Configuration, &json!({"profile":"test"})).unwrap();
    let binding = json!({"id":"integration","parser":null,
        "command_digest":canonical_digest(DigestRole::Command, &typed).unwrap(),
        "configuration_digest":configuration});
    let requirements = &policy["checks"][1]["source"]["requirements"];
    for field in ["observations", "requirements"] {
        expected["requirements"][field]
            .as_array_mut()
            .unwrap()
            .push(requirements[field][0].clone());
    }
    expected["bindings"]["observations"]
        .as_array_mut()
        .unwrap()
        .push(binding.clone());
    let mut observed = observations["run"]["observations"][0].clone();
    observed["id"] = json!("integration");
    observed["execution_id"] = json!("exec-2");
    observed["command"] = command;
    observed["configuration_digest"] = json!(configuration);
    observations["run"]["observations"]
        .as_array_mut()
        .unwrap()
        .push(observed);
    binding
}

fn require_integration(fixture: &mut LocalFixture) {
    fixture.github.files = json!([
        {"filename":"src/lib.rs","status":"modified"},
        {"filename":"tests/integration/suite.rs","status":"modified"}
    ]);
    fixture.github.pull["changed_files"] = json!(2);
}

#[test]
fn a_local_template_hashes_fixed_and_contextual_bindings_in_one_scope() {
    let mut run = Run::new(FIRST);
    run.approved = "2161853bc275a0aa7d374a4a8149ada25b7f1e94db9746ee46d78155d4ee1277";
    let mut fixture = run.signed_with("mixed", |policy, expected, observations| {
        let fixed = add_integration(policy, expected, observations);
        policy["checks"][1]["source"]["bindings"] = json!([fixed]);
    });
    require_integration(&mut fixture);
    let (report, trees, commits) = evaluate_tree(&fixture, &tree_response(FIRST));
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
    assert_eq!(report.checks.len(), 2);
    assert_eq!((trees, commits), (1, 1));
}

#[test]
fn the_attester_computes_the_same_approval_as_the_gate() {
    let mut mixed = Run::new(FIRST);
    mixed.approved = "2161853bc275a0aa7d374a4a8149ada25b7f1e94db9746ee46d78155d4ee1277";
    let mut mixed = mixed.signed_with("mixed", |policy, expected, observations| {
        let fixed = add_integration(policy, expected, observations);
        policy["checks"][1]["source"]["bindings"] = json!([fixed]);
    });
    require_integration(&mut mixed);
    let mut unapproved = Run::new(FIRST);
    unapproved.approved = FILLED;
    let mut other_base = Run::new(FIRST);
    other_base.command["argv"][2] = json!(FIRST.head);
    let mut other_inventory = Run::new(FIRST);
    other_inventory.subject_inventory = inventory(SECOND.path);
    for (fixture, context) in [
        (Run::new(FIRST).signed("first"), FIRST),
        (Run::new(SECOND).signed("second"), SECOND),
        (mixed, FIRST),
        (unapproved.signed("filled-approval"), FIRST),
        (other_base.signed("empty-range"), FIRST),
        (other_inventory.signed("inventory-subject"), FIRST),
    ] {
        let approval = attester_approval(&fixture, context, || {
            Ok(serde_json::from_value(inventory(context.path))?)
        });
        let (report, _, _) = evaluate_tree(&fixture, &tree_response(context));
        match approval {
            // The gate accepts only the digest this policy approves.
            Ok(digest) => {
                assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
                let policy = fixture.github.policy.as_ref().unwrap();
                assert_eq!(
                    policy["policy"]["local_runner_evidence"]["approved_scope_template_digests"],
                    json!([digest])
                );
            }
            Err(error) => {
                assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
                assert_eq!(report.reason, format!("verify: {error}"));
            }
        }
    }
}

fn attester_approval(
    fixture: &LocalFixture,
    context: Context,
    inventory: impl FnOnce() -> Result<RawByteDigest>,
) -> std::result::Result<policy_contracts::Sha256Digest, TemplateError> {
    let policy = serde_json::to_vec(fixture.github.policy.as_ref().unwrap()).unwrap();
    let expected =
        serde_json::from_slice(&fs::read(fixture.directory.path().join("expected.json")).unwrap())
            .unwrap();
    LocalTemplatePolicy::read(&policy)
        .unwrap()
        .expect("policy with a local template check")
        .approve(
            &expected,
            &Snapshot {
                base: &CommitSha::parse(context.base).unwrap(),
                head: &CommitSha::parse(context.head).unwrap(),
            },
            inventory,
        )
}

#[test]
fn signed_local_context_preserves_freshness_and_document_integrity_checks() {
    let mut stale = Run::new(FIRST);
    stale.started = "2026-11-25T23:00:00Z";
    stale.completed = "2026-11-25T23:00:05Z";
    assert_unknown_context(&stale.signed("expired"), FIRST, "stale or future dated");

    let fixture = Run::new(FIRST).signed("first");
    let mut expected: Value =
        serde_json::from_slice(&fs::read(fixture.directory.path().join("expected.json")).unwrap())
            .unwrap();
    expected["bindings"]["evaluated_at"] = json!("2026-11-26T00:08:06Z");
    fixture.write("expected.json", &expected);
    assert_unknown_context(
        &fixture,
        FIRST,
        "does not match the submitted native run and scope",
    );
}

#[test]
fn an_unsigned_document_change_never_reads_the_tree_or_offers_an_approval_digest() {
    // The second run's own template is unapproved, so its digest could be reported too.
    let mut unapproved = Run::new(FIRST);
    unapproved.approved = FILLED;
    for (fixture, document, pointer, value) in [
        (
            Run::new(FIRST).signed("first"),
            "expected.json",
            "/bindings/maximum_age_seconds",
            json!(3601),
        ),
        (
            unapproved.signed("filled-approval"),
            "observations.json",
            "/adapter_version",
            json!("fixture/2"),
        ),
    ] {
        let path = fixture.directory.path().join(document);
        let mut changed: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        *changed.pointer_mut(pointer).unwrap() = value;
        fixture.write(document, &changed);

        let (report, trees, commits) = evaluate_tree(&fixture, &tree_response(FIRST));
        assert_eq!(report.verdict, Verdict::Unknown, "{document}: {report:?}");
        assert_eq!(
            report.reason,
            "verify: local attestation does not match the submitted native run and scope"
        );
        assert_eq!((trees, commits), (0, 1), "{document}");
    }
}

#[test]
fn local_context_requires_a_complete_tree_only_for_inventory_sources() {
    let mut tree = tree_response(FIRST);
    tree["truncated"] = json!(true);
    let (report, trees, commits) = evaluate_tree(&Run::new(FIRST).signed("first"), &tree);
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(
        report.reason.contains("GitHub recursive tree is truncated"),
        "{report:?}"
    );
    assert_eq!((trees, commits), (1, 1));

    let mut without_inventory = Run::new(FIRST);
    without_inventory.approved = "8a3d16232191eebf1cda381a3600330427d482aa87cd129e8bc8b0e8afc17069";
    without_inventory.template["configuration"]
        .as_object_mut()
        .unwrap()
        .remove("source_inventory");
    without_inventory
        .configuration
        .as_object_mut()
        .unwrap()
        .remove("source_inventory");
    for fixture in [
        LocalFixture::new(),
        without_inventory.signed("no-inventory"),
    ] {
        let (report, trees, commits) = evaluate_tree(&fixture, &tree);
        assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
        assert_eq!((trees, commits), (0, 1));
    }
}

#[test]
fn a_contextual_id_is_unique_across_all_configured_local_checks() {
    let mut fixture = LocalFixture::new();
    let fixed = fixture.material["expected"]["bindings"]["observations"][0].clone();
    for duplicate in [template(), fixed] {
        let policy = fixture.github.policy.as_mut().unwrap();
        policy["checks"][0]["source"]["bindings"] = json!([template()]);
        policy["checks"][1]["source"]["bindings"] = json!([duplicate]);
        let (report, trees, commits) = evaluate_tree(&fixture, &tree_response(FIRST));
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert_eq!(
            report.reason,
            "invalid local gate policy: ambiguous contextual binding unit"
        );
        assert_eq!((trees, commits), (0, 0));
    }
}

fn assert_unknown_context(fixture: &LocalFixture, context: Context, reason: &str) {
    let (report, _, _) = evaluate_tree(fixture, &tree_response(context));
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(report.reason.contains(reason), "{report:?}");
    assert!(report.evidence_classes.is_empty());
}
