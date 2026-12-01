use super::*;

// SHA-256 of the canonical scope-template envelope of `template` and each
// scope's requirements, 3600-second maximum age and local_advisory mode,
// computed outside this crate. The gate's tests pin the first one too.
const GATE_FIXTURE_TEMPLATE: &str =
    "e468cba5135e75418819eef4052a1f649af6d386f4fc8d2e9f0d708a77e33483";
const RUN_TEMPLATE: &str = "0ad3149a895504466f780689441e324be97f60f7d7a07b34f66c0b47d47a5083";

fn gate_fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../policy-cli/tests/fixtures/gate-local-signed.json"
    ))
    .unwrap()
}

fn template(parser: &Value) -> Value {
    json!({
        "id":"unit",
        "command":{"argv":["native-test","--base",{"$from":"pull_base_sha"},
            "--head",{"$from":"pull_head_sha"}],"cwd":"."},
        "configuration":{"source_inventory":{"$from":"source_inventory"},"node":"24.0.0",
            "environment":{"$one_of":[{"CI":"true","EVENT_ACTION":"opened"},{"LOCAL":"true"}]}},
        "parser":parser
    })
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn write(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

/// Commit `files` and return the commit.
fn commit_files(repo: &Path, files: &[(&str, &[u8])]) -> String {
    for (name, bytes) in files {
        fs::write(repo.join(name), bytes).unwrap();
        git(repo, &["add", name]).unwrap();
    }
    commit(repo);
    revision(repo, "HEAD").unwrap().to_string()
}

/// The inventory a project prepares with its own Git command.
fn inventory(repo: &Path, commit: &str) -> Value {
    json!(raw_digest(
        &git(repo, &["ls-tree", "-r", "-z", commit]).unwrap()
    ))
}

struct Contextual {
    fixture: Fixture,
    expected: Value,
    older: String,
    base: String,
    head: String,
}

impl Contextual {
    /// A repository whose base commit holds a policy with one contextual binding.
    fn new(expected: &Value, approved: &str, seed: &str) -> Self {
        Self::with_policy(expected, approved, seed, |_| {})
    }

    fn with_policy(
        expected: &Value,
        approved: &str,
        seed: &str,
        customize: impl FnOnce(&mut Value),
    ) -> Self {
        let fixture = Fixture::new("pass");
        let repo = fixture.args().repo;
        let older = commit_files(&repo, &[("source", seed.as_bytes())]);
        let mut policy = gate_fixture()["policy"].clone();
        let parser = &expected["bindings"]["observations"][0]["parser"];
        policy["checks"][0]["source"]["bindings"] = json!([template(parser)]);
        policy["policy"]["local_runner_evidence"]["approved_scope_template_digests"] =
            json!([approved]);
        customize(&mut policy);
        let policy = serde_json::to_vec(&policy).unwrap();
        let base = commit_files(&repo, &[("gate.json", &policy)]);
        let head = commit_files(&repo, &[("source", format!("{seed} changed").as_bytes())]);
        let context = Self {
            expected: expected.clone(),
            fixture,
            older,
            base,
            head,
        };
        context.fill(&context.base, &context.head, &context.head);
        context
    }

    fn for_run(approved: &str) -> Self {
        let expected = read(&Fixture::new("pass").args().expected);
        Self::new(&expected, approved, "source")
    }

    fn inventory(&self, commit: &str) -> Value {
        inventory(&self.fixture.args().repo, commit)
    }

    /// Prepare the scope and the matching run from the base and trees it names.
    fn fill(&self, base: &str, configured_tree: &str, subject_tree: &str) {
        let args = self.fixture.args();
        let command = json!({"argv":["native-test","--base",base,"--head",self.head],"cwd":"."});
        let typed: CommandV1 = serde_json::from_value(command.clone()).unwrap();
        let configuration = canonical_digest(
            DigestRole::Configuration,
            &json!({"source_inventory":self.inventory(configured_tree),"node":"24.0.0",
                "environment":{"LOCAL":"true"}}),
        )
        .unwrap();
        let mut expected = self.expected.clone();
        expected["subject"]["head"] = json!(self.head);
        expected["subject"]["source_inventory_digest"] = self.inventory(subject_tree);
        let binding = &mut expected["bindings"]["observations"][0];
        binding["command_digest"] = json!(canonical_digest(DigestRole::Command, &typed).unwrap());
        binding["configuration_digest"] = json!(configuration);
        write(&args.expected, &expected);

        let path = self.fixture.root.join("run-template.json");
        let mut run = read(&path);
        run["subject"]["source"] = expected["subject"].clone();
        run["observations"][0]["subject"] = run["subject"].clone();
        run["observations"][0]["command"] = command;
        run["observations"][0]["configuration_digest"] = json!(configuration);
        write(&path, &run);
    }

    fn args(&self) -> Args {
        let mut args = gate_args(&self.fixture, "touch");
        args.base.clone_from(&self.base);
        args
    }

    fn refuse(&self, args: Args, message: &str) {
        assert_eq!(self.refusal(args), message);
    }

    /// The refusal of `args`, which must leave no trace of the runner.
    fn refusal(&self, args: Args) -> String {
        let error = attest(args, |_| panic!("a refused scope must never prompt")).unwrap_err();
        for path in ["ran-once", "run.json", "raw", "out"] {
            assert!(!self.fixture.root.join(path).exists(), "{path}");
        }
        error.to_string()
    }
}

#[test]
fn unapproved_template_runs_nothing_and_names_the_digest_the_gate_computes() {
    let gate = gate_fixture();
    let mut heads = Vec::new();
    for seed in ["first", "second"] {
        let context = Contextual::new(&gate["expected"], &"0".repeat(64), seed);
        context.refuse(
            context.args(),
            &format!(
                "local scope template is not approved by the base policy: {GATE_FIXTURE_TEMPLATE}"
            ),
        );
        heads.push(context.head);
    }
    assert_ne!(heads[0], heads[1]);
}

#[test]
fn approving_the_filled_scope_digest_does_not_approve_the_template() {
    let filled = Contextual::for_run(RUN_TEMPLATE);
    let scope: ExpectedScopeV1 =
        serde_json::from_value(read(&filled.fixture.args().expected)).unwrap();
    let digest = scope.template_digest().unwrap().sha256;
    assert_ne!(digest.as_str(), RUN_TEMPLATE);
    let context = Contextual::for_run(digest.as_str());
    context.refuse(
        context.args(),
        &format!("local scope template is not approved by the base policy: {RUN_TEMPLATE}"),
    );
}

#[test]
fn expected_scope_from_another_base_or_tree_is_refused_before_the_runner() {
    let context = Contextual::for_run(RUN_TEMPLATE);
    let binding =
        "expected scope binding unit does not match the base policy at this base and head";
    let inventory = "expected scope source inventory digest does not match the Git tree at HEAD";
    let (older, base, head) = (&context.older, &context.base, &context.head);
    for (named_base, configured_tree, subject_tree, message) in [
        (older, head, head, binding),
        // An empty comparison range.
        (head, head, head, binding),
        (base, base, head, binding),
        (base, head, base, inventory),
        (base, base, base, inventory),
    ] {
        context.fill(named_base, configured_tree, subject_tree);
        context.refuse(context.args(), message);
    }

    // The same scope is filled for the policy base, but the owner names another one.
    context.fill(base, head, head);
    let mut args = context.args();
    args.base.clone_from(head);
    context.refuse(args, binding);
}

#[test]
fn local_override_refuses_a_ci_binding_before_the_runner() {
    let expected = read(&Fixture::new("pass").args().expected);
    let context = Contextual::with_policy(&expected, RUN_TEMPLATE, "source", |policy| {
        let source = &mut policy["checks"][0]["source"];
        let mut local = source["bindings"][0].clone();
        local["configuration"]["environment"] = json!({"LOCAL":"dedicated"});
        source["local_bindings"] = json!([local]);
    });
    context.refuse(
        context.args(),
        "expected scope binding unit does not match the base policy at this base and head",
    );
}

#[test]
fn signing_screen_shows_the_approved_template_digest() {
    let context = Contextual::for_run(RUN_TEMPLATE);
    let args = context.args();
    let scope: ExpectedScopeV1 = serde_json::from_value(read(&args.expected)).unwrap();
    let filled = scope.template_digest().unwrap().sha256;
    let outcome = attest(args, |screen| {
        let mut lines = screen.lines();
        assert!(lines
            .clone()
            .any(|line| line == format!("Approved template SHA-256 {RUN_TEMPLATE}")));
        // The signed statement still carries the filled digest.
        assert!(lines.any(|line| line == format!("Scope template SHA-256 {filled}")));
        false
    })
    .unwrap_or_else(|error| panic!("{error}\n{}", context.fixture.import_log()));
    assert_eq!(outcome, Outcome::Unconfirmed);
    assert!(context.fixture.root.join("ran-once").exists());
    assert!(!context
        .fixture
        .root
        .join("out/gate-attestation.json")
        .exists());
}

/// Replace the policy in a commit that serves as both base and head.
fn policy_refusal(change: impl FnOnce(Value) -> Vec<u8>) -> String {
    let context = Contextual::for_run(RUN_TEMPLATE);
    let mut args = context.args();
    let policy = change(read(&args.repo.join("gate.json")));
    args.base = commit_files(&args.repo, &[("gate.json", &policy)]);
    let mut expected = read(&args.expected);
    expected["subject"]["head"] = json!(args.base);
    write(&args.expected, &expected);
    context.refusal(args)
}

fn refuse_changed_policy(change: impl FnOnce(&mut Value), message: &str) {
    let refusal = policy_refusal(|mut policy| {
        change(&mut policy);
        serde_json::to_vec(&policy).unwrap()
    });
    assert_eq!(refusal, message);
}

#[test]
fn unparseable_gate_policy_is_refused_before_the_runner() {
    let broken = policy_refusal(|_| b"{\"policy\":".to_vec());
    let unknown_kind = policy_refusal(|mut policy| {
        policy["checks"][0]["source"]["kind"] = json!("other");
        serde_json::to_vec(&policy).unwrap()
    });
    for (refusal, reason) in [(broken, "EOF"), (unknown_kind, "unknown variant `other`")] {
        assert!(
            refusal.starts_with("invalid gate policy at base: ") && refusal.contains(reason),
            "{refusal}"
        );
    }
}

#[test]
fn ambiguous_or_unusable_contextual_policy_is_refused_before_the_runner() {
    refuse_changed_policy(
        |policy| policy["checks"][1]["source"]["bindings"] = json!([template(&Value::Null)]),
        "invalid local gate policy: ambiguous contextual binding unit",
    );
    refuse_changed_policy(
        |policy| {
            let policy = policy["policy"].as_object_mut().unwrap();
            policy.remove("local_runner_evidence");
        },
        "local gate requires policy v5 local runner opt-in at the base commit",
    );
}

#[test]
fn template_refusals_never_send_control_characters_to_the_terminal() {
    const RAW: &str = "\u{1b}[2J\u{9b}\nSigned\u{7}é";
    const ESCAPED: &str = r"\u{1b}[2J\u{9b}\nSigned\u{7}é";
    let mut raw_template = template(&Value::Null);
    raw_template["id"] = json!(RAW);

    let invalid = policy_refusal(|mut policy| {
        policy["checks"][0]["source"]["kind"] = json!(RAW);
        serde_json::to_vec(&policy).unwrap()
    });
    assert!(
        invalid.starts_with(&format!(
            "invalid gate policy at base: unknown variant `{ESCAPED}`"
        )),
        "{invalid:?}"
    );
    assert!(!invalid.chars().any(char::is_control), "{invalid:?}");

    refuse_changed_policy(
        |policy| {
            for check in 0..2 {
                policy["checks"][check]["source"]["bindings"] = json!([raw_template]);
            }
        },
        &format!("invalid local gate policy: ambiguous contextual binding {ESCAPED}"),
    );

    let mut context = Contextual::for_run(RUN_TEMPLATE);
    let repo = context.fixture.args().repo;
    let mut policy = read(&repo.join("gate.json"));
    policy["checks"][0]["source"]["bindings"] = json!([raw_template]);
    let policy = serde_json::to_vec(&policy).unwrap();
    context.base = commit_files(&repo, &[("gate.json", &policy)]);
    context.head.clone_from(&context.base);
    context.expected["bindings"]["observations"][0]["id"] = json!(RAW);
    context.expected["requirements"]["observations"][0]["id"] = json!(RAW);
    for rule in context.expected["requirements"]["requirements"]
        .as_array_mut()
        .unwrap()
    {
        rule["suites"] = json!([RAW]);
    }
    context.fill(&context.older, &context.head, &context.head);
    context.refuse(
        context.args(),
        &format!(
            "expected scope binding {ESCAPED} does not match the base policy at this base and head"
        ),
    );
}

/// Every line but the statement digest, which covers the run's own clock.
fn stable_screen(screen: &str) -> &str {
    let (stable, digest) = screen
        .rsplit_once("\nStatement SHA-256 (signing bytes) ")
        .unwrap();
    assert_eq!(digest.len(), 64);
    assert!(digest.bytes().all(|byte| byte.is_ascii_hexdigit()));
    stable
}

#[test]
fn policy_without_local_contextual_bindings_keeps_its_screen() {
    let fixed = gate_fixture()["policy"].clone();
    let mut ci_only = fixed.clone();
    ci_only["checks"][1]["source"]["bindings"] = json!([template(&Value::Null)]);
    ci_only["local_attestation"]["checks"] = json!(["verify"]);
    let mut no_local = ci_only.clone();
    no_local
        .as_object_mut()
        .unwrap()
        .remove("local_attestation");
    for policy in [fixed, ci_only, no_local] {
        let fixture = Fixture::new("pass");
        let mut args = gate_args(&fixture, "touch");
        let policy = serde_json::to_vec(&policy).unwrap();
        let head = commit_files(&args.repo, &[("gate.json", &policy)]);
        args.base.clone_from(&head);
        let mut expected = read(&args.expected);
        expected["subject"]["head"] = json!(head);
        write(&args.expected, &expected);
        let path = fixture.root.join("run-template.json");
        let mut run = read(&path);
        run["subject"]["source"] = expected["subject"].clone();
        run["observations"][0]["subject"] = run["subject"].clone();
        write(&path, &run);
        let scope: ExpectedScopeV1 = serde_json::from_value(expected).unwrap();
        let tree = revision(&args.repo, "HEAD^{tree}").unwrap();
        let outcome = attest(args, |screen| {
            assert_eq!(
                stable_screen(screen),
                format!(
                    "Local scope Satisfied for \"example/project\"\n\
                     PR 42, base policy SHA-256 {}\n\
                     Head {head} (tree {tree}), base {head}\n\
                     Runner \"fixture\", run \"run-1\", scope \"scope-1\"\n\
                     Scope template SHA-256 {}",
                    raw_digest(&policy).sha256,
                    scope.template_digest().unwrap().sha256,
                )
            );
            false
        })
        .unwrap_or_else(|error| panic!("{error}\n{}", fixture.import_log()));
        assert_eq!(outcome, Outcome::Unconfirmed);
    }
}

#[test]
fn controller_mode_keeps_its_screen_and_signed_bytes() {
    let fixture = Fixture::new("pass");
    let mut args = fixture.args();
    // The signer records the exact bytes it was asked to sign.
    let signed = fixture.root.join("signed-bytes");
    args.signer = Some("/usr/bin/tee".into());
    args.signer_arg = vec![signed.clone().into_os_string()];
    let head = revision(&args.repo, "HEAD").unwrap();
    let tree = revision(&args.repo, "HEAD^{tree}").unwrap();
    let scope: ExpectedScopeV1 = serde_json::from_value(read(&args.expected)).unwrap();
    let template = scope.template_digest().unwrap();
    let mut screen = String::new();
    let error = attest(args, |preview| {
        screen = preview.into();
        true
    })
    .unwrap_err();
    assert!(error.to_string().contains("armored SSHSIG"), "{error}");
    assert_eq!(
        stable_screen(&screen),
        format!(
            "Local scope Satisfied for \"example/project\"\n\
             Head {head} (tree {tree}), base {head}\n\
             Runner \"fixture\", run \"run-1\", scope \"scope-1\"\n\
             Scope template SHA-256 {}",
            template.sha256
        )
    );
    let bytes = fs::read(signed).unwrap();
    assert!(screen.ends_with(raw_digest(&bytes).sha256.as_str()));
    let statement: LocalAttestationV1 = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(statement.scope_template_digest, template);
    assert_eq!(canonical_json(&statement).unwrap(), bytes);
}
