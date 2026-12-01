use super::*;
use crate::gate::github::{Get, GitHub};
use github_adapter::GhCliApi;
use policy_contracts::CommitSha;
use std::{
    process::{Command, Stdio},
    time::Duration,
};

const SECOND_HEAD: &str = "ffffffffffffffffffffffffffffffffffffffff";
const TREE: &str = "1111111111111111111111111111111111111111";
const SECOND_TREE: &str = "2222222222222222222222222222222222222222";
const BLOB: &str = "3333333333333333333333333333333333333333";
const LOG: &[u8] = b"ran verify";

fn template() -> Value {
    json!({
        "id":"unit",
        "command":{"argv":["scan",{"$from":"pull_base_sha"},{"$from":"pull_head_sha"},
            "${SECONDS}",{"$one_of":["--quiet","--verbose"]}],"cwd":"."},
        "configuration":{"source_inventory":{"$from":"source_inventory"},"node":"24.0.0",
            "environment":{"BASE_SHA":{"$from":"pull_base_sha"},
                "EVENT_ACTION":{"$one_of":["opened","synchronize"]}}},
        "parser":null
    })
}

struct ContextualFixture {
    github: Fixture,
    tree: Value,
    command: Value,
    configuration: Value,
    manifest: Value,
    tree_reads: Cell<usize>,
    inventory_file: Option<Vec<u8>>,
}

impl ContextualFixture {
    fn new((base, head, tree, path, action): (&str, &str, &str, &str, &str)) -> Self {
        let inventory = raw_digest(format!("100644 blob {BLOB}\t{path}\0").as_bytes());
        let command = json!({"argv":["scan",base,head,"${SECONDS}","--verbose"],"cwd":"."});
        let configuration = json!({"source_inventory":inventory,"node":"24.0.0",
            "environment":{"BASE_SHA":base,"EVENT_ACTION":action}});
        let mut manifest = native_manifest("verify", VERIFY, 0, head);
        manifest["subject"]["source"]["source_inventory_digest"] = json!(inventory);
        manifest["observations"][0]["subject"] = manifest["subject"].clone();
        manifest["observations"][0]["command"] = command.clone();
        manifest["observations"][0]["configuration_digest"] =
            json!(canonical_digest(DigestRole::Configuration, &configuration).unwrap());

        let mut github = Fixture::new();
        github.pull["base"]["sha"] = json!(base);
        github.pull["head"]["sha"] = json!(head);
        github.ci().run["head_sha"] = json!(head);
        github.ci().run["pull_requests"][0] = github.pull.clone();
        github.ci().listing.clear();
        for job in &mut github.ci().jobs {
            job["head_sha"] = json!(head);
        }
        github.commits.insert(
            head.into(),
            json!({"sha":head,"tree":{"sha":tree},"parents":[]}),
        );
        Self {
            github,
            tree: json!({"sha":tree,"truncated":false,"tree":[
                {"path":path,"sha":BLOB,"mode":"100644","type":"blob"}
            ]}),
            command,
            configuration,
            manifest,
            tree_reads: Cell::new(0),
            inventory_file: None,
        }
    }

    fn first() -> Self {
        Self::new((BASE, HEAD, TREE, "alpha", "opened"))
    }

    fn use_shared_job(&mut self, contextual_ids: &[&str]) -> Value {
        self.github.pull["labels"] = json!([{"name":"run-ci"}]);
        let policy = self.github.policy.as_mut().unwrap();
        add_optional_native_check(policy);
        let mut lint_template = template();
        lint_template["id"] = json!("lint");
        if contextual_ids.contains(&"lint") {
            policy["checks"][2]["source"]["bindings"][0] = lint_template;
        }

        let contextual = self.manifest["observations"][0].clone();
        let mut manifest = shared_native_run(&[("unit", 0), ("lint", 0), ("format", 0)]);
        let observations = manifest["observations"].as_array_mut().unwrap();
        for observation in observations.iter_mut() {
            observation["subject"] = self.manifest["subject"].clone();
            if contextual_ids.contains(&observation["id"].as_str().unwrap()) {
                observation["command"] = contextual["command"].clone();
                observation["configuration_digest"] = contextual["configuration_digest"].clone();
            }
        }
        self.manifest["observations"] = manifest["observations"].take();
        if contextual_ids.contains(&"unit") {
            template()
        } else {
            native_policy()["bindings"][0].clone()
        }
    }

    fn evaluate(&mut self, binding: Value) -> Evidence<'static> {
        let tree = serde_json::to_vec(&self.tree).unwrap();
        self.evaluate_with_tree(json!([binding]), LOG, &|_| Ok(tree.clone()))
    }

    fn evaluate_with_tree(
        &mut self,
        bindings: Value,
        log: &[u8],
        get_tree: &Get<'_>,
    ) -> Evidence<'static> {
        let github = &mut self.github;
        github.ci().artifacts.clear();
        let mut files = vec![("artifacts/command.log", log)];
        if let Some(bytes) = &self.inventory_file {
            files.push(("artifacts/source-inventory", bytes.as_slice()));
        }
        github.native_job(
            "verify",
            native_archive_with_files(&self.manifest, &files),
            VERIFY,
        );
        github.policy.as_mut().unwrap()["checks"][0]["source"]["bindings"] = bindings;
        let head = github.pull["head"]["sha"].as_str().unwrap();
        let tree = github.commits[head]["tree"]["sha"].as_str().unwrap();
        let route = format!("/repos/owner/repo/git/trees/{tree}?recursive=1");
        let get = |path: &str| {
            if path == route {
                self.tree_reads.set(self.tree_reads.get() + 1);
                get_tree(path)
            } else {
                github.response(path)
            }
        };
        evaluate(&get, "owner/repo", 42, PATH, &NOW)
    }

    fn set_configuration(&mut self, configuration: Value) {
        self.manifest["observations"][0]["configuration_digest"] =
            json!(canonical_digest(DigestRole::Configuration, &configuration).unwrap());
    }

    fn set_checkout(&mut self, checkout: &str, tree: &str) {
        let head = self.github.pull["head"]["sha"].as_str().unwrap();
        self.github.commits.insert(
            checkout.into(),
            json!({
                "sha":checkout,"tree":{"sha":tree},"parents":[{"sha":BASE},{"sha":head}]
            }),
        );
        self.manifest["subject"]["source"]["head"] = json!(checkout);
        self.manifest["observations"][0]["subject"] = self.manifest["subject"].clone();
    }
}

pub(super) fn require_native_reason(report: Evidence<'_>, reason: &str) {
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    let report = serde_json::to_value(report).unwrap();
    let reasons = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["check"] == "verify")
        .unwrap()["native"]["evaluation"]["reasons"]
        .as_array()
        .unwrap_or_else(|| panic!("no native evaluation reasons in {report}"));
    assert!(
        reasons.iter().any(|entry| entry["code"] == reason),
        "{report}"
    );
}

#[test]
fn one_policy_accepts_two_runs_with_different_contexts() {
    let mut first = ContextualFixture::first();
    let mut second =
        ContextualFixture::new((NEW_BASE, SECOND_HEAD, SECOND_TREE, "beta", "synchronize"));
    second.set_checkout(MERGE, SECOND_TREE);
    for fixture in [&mut first, &mut second] {
        let result = fixture.evaluate(template());
        assert_eq!(result.verdict, Verdict::Ready, "{result:?}");
        assert_eq!(fixture.tree_reads.get(), 1);
    }

    let fixed = json!({"id":"unit","parser":null,
        "command_digest":canonical_digest(DigestRole::Command,&first.command).unwrap(),
        "configuration_digest":canonical_digest(DigestRole::Configuration,&first.configuration).unwrap()
    });
    require_native_reason(second.evaluate(fixed), "BINDING_MISMATCH");
    assert_eq!(
        second.tree_reads.get(),
        1,
        "fixed binding must skip the tree API"
    );
}

#[test]
fn shared_job_resolves_contextual_and_fixed_bindings_together() {
    for contextual in [
        [].as_slice(),
        ["unit"].as_slice(),
        ["lint"].as_slice(),
        ["unit", "lint"].as_slice(),
    ] {
        let mut fixture = ContextualFixture::first();
        let binding = fixture.use_shared_job(contextual);
        let report = fixture.evaluate(binding);
        assert_eq!(report.verdict, Verdict::Ready, "{contextual:?}: {report:?}");
        assert_eq!(report.checks.len(), 2);
        assert!(report
            .checks
            .iter()
            .all(|check| check.verdict == Verdict::Ready));
        assert_eq!(
            fixture.tree_reads.get(),
            usize::from(!contextual.is_empty())
        );
    }

    for (optional_observed, expected_checks, expected_reads) in [(false, 1, 0), (true, 2, 1)] {
        let mut fixture = ContextualFixture::first();
        let binding = fixture.use_shared_job(&["lint"]);
        fixture.github.pull["labels"] = json!([]);
        if !optional_observed {
            fixture.manifest["observations"]
                .as_array_mut()
                .unwrap()
                .truncate(1);
        }
        let report = fixture.evaluate(binding);
        assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
        assert_eq!(report.checks.len(), expected_checks);
        assert_eq!(fixture.tree_reads.get(), expected_reads);
    }

    let mut fixture = ContextualFixture::first();
    let binding = fixture.use_shared_job(&["lint"]);
    fixture.tree["truncated"] = json!(true);
    let report = fixture.evaluate(binding);
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(
        report.reason.contains("GitHub recursive tree is truncated"),
        "{report:?}"
    );
    assert_eq!(fixture.tree_reads.get(), 1);

    let mut fixture = ContextualFixture::first();
    let binding = fixture.use_shared_job(&["lint"]);
    fixture.manifest["observations"][2]["command"]["argv"] = json!(["different"]);
    require_native_reason(fixture.evaluate(binding), "BINDING_MISMATCH");
}

#[test]
fn shared_job_validates_resolved_binding_ids_and_member_ownership() {
    let mut fixture = ContextualFixture::first();
    let binding = fixture.use_shared_job(&["unit"]);
    fixture.github.policy.as_mut().unwrap()["checks"][2]["source"]["bindings"][0]["id"] =
        json!("unit");
    let report = fixture.evaluate(binding);
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(report.reason.contains("duplicate ID or path"), "{report:?}");

    let mut fixture = ContextualFixture::first();
    let binding = fixture.use_shared_job(&["unit"]);
    let other = &mut fixture.github.policy.as_mut().unwrap()["checks"][2]["source"]["bindings"][0];
    let fixed = std::mem::replace(other, binding);
    let report = fixture.evaluate(fixed);
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(
        report.reason.contains("missing observation binding"),
        "{report:?}"
    );
}

#[test]
fn observed_digests_must_match_policy_rendered_candidates() {
    for command in [
        json!({"argv":["scan",HEAD,HEAD,"${SECONDS}","--verbose"],"cwd":"."}),
        json!({"argv":["different"],"cwd":"."}),
    ] {
        let mut fixture = ContextualFixture::first();
        fixture.manifest["observations"][0]["command"] = command;
        require_native_reason(fixture.evaluate(template()), "BINDING_MISMATCH");
    }

    for (field, value) in [
        ("/environment/BASE_SHA", json!(HEAD)),
        ("/node", json!("25.0.0")),
        ("/environment/EVENT_ACTION", json!("labeled")),
        (
            "/environment",
            json!({"BASE_SHA":BASE,"EVENT_ACTION":"opened","EXTRA":"set"}),
        ),
    ] {
        let mut fixture = ContextualFixture::first();
        let mut configuration = fixture.configuration.clone();
        *configuration.pointer_mut(field).unwrap() = value;
        fixture.set_configuration(configuration);
        require_native_reason(fixture.evaluate(template()), "BINDING_MISMATCH");
    }

    let mut fixture = ContextualFixture::first();
    fixture.manifest["observations"][0]["configuration_digest"]["sha256"] = json!("a".repeat(64));
    require_native_reason(fixture.evaluate(template()), "BINDING_MISMATCH");
}

#[test]
fn contextual_checks_still_require_pr_association_and_valid_raw_evidence() {
    let mut fixture = ContextualFixture::first();
    fixture.github.ci().run["pull_requests"][0]["number"] = json!(43);
    fixture.github.ci().run["pull_requests"][0]["id"] = json!(56);
    let report = fixture.evaluate(template());
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(
        report.reason.contains("no non-skipped PR run"),
        "{report:?}"
    );

    let mut fixture = ContextualFixture::first();
    fixture.set_checkout(MERGE, SECOND_TREE);
    let report = fixture.evaluate(template());
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(
        report.reason.contains("checkout does not match"),
        "{report:?}"
    );

    let mut fixture = ContextualFixture::first();
    fixture.manifest["observations"] = json!([]);
    require_native_reason(fixture.evaluate(template()), "MISSING_OBSERVATION");

    let mut fixture = ContextualFixture::first();
    let tree = serde_json::to_vec(&fixture.tree).unwrap();
    let report = fixture.evaluate_with_tree(json!([template()]), b"changed raw bytes", &|_| {
        Ok(tree.clone())
    });
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(serde_json::to_string(&report)
        .unwrap()
        .contains("raw SHA-256 mismatch"));

    let mut fixture = ContextualFixture::first();
    fixture.manifest["observations"][0]["completion"]["code"] = json!(1);
    let report = fixture.evaluate(template());
    assert_eq!(report.verdict, Verdict::NotReady, "{report:?}");
    assert_eq!(report.verdict.exit_code(), 2);
}

#[test]
fn inventory_subject_must_match_even_when_the_archive_is_internally_consistent() {
    let mut fixture = ContextualFixture::first();
    let bytes = b"unrelated inventory";
    let inventory = raw_digest(bytes);
    fixture.inventory_file = Some(bytes.to_vec());
    fixture.manifest["artifacts"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "id":"inventory","path":"source-inventory","role":"source_inventory","digest":inventory
        }));
    fixture.manifest["subject"]["source"]["source_inventory_digest"] = json!(inventory);
    fixture.manifest["observations"][0]["subject"] = fixture.manifest["subject"].clone();
    let mut configuration = fixture.configuration.clone();
    configuration["source_inventory"] = json!(inventory);
    fixture.set_configuration(configuration);
    let report = fixture.evaluate(template());
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(
        report.reason.contains("does not match the PR head tree"),
        "{report:?}"
    );
}

#[test]
fn only_checks_using_inventory_read_a_tree() {
    let mut fixture = ContextualFixture::first();
    let mut binding = template();
    binding["configuration"]["source_inventory"] =
        fixture.configuration["source_inventory"].clone();
    let fixed = json!({"id":"unit","parser":null,
        "command_digest":canonical_digest(DigestRole::Command,&fixture.command).unwrap(),
        "configuration_digest":canonical_digest(DigestRole::Configuration,&fixture.configuration).unwrap()
    });
    for binding in [binding, fixed] {
        let report = fixture.evaluate(binding);
        assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
        assert_eq!(fixture.tree_reads.get(), 0);
    }
}

#[test]
fn incomplete_or_ambiguous_tree_responses_are_unknown() {
    let mut fixture = ContextualFixture::first();
    let mut duplicate = fixture.tree.clone();
    let entry = duplicate["tree"][0].clone();
    duplicate["tree"].as_array_mut().unwrap().push(entry);
    let mut truncated = fixture.tree.clone();
    truncated["truncated"] = json!(true);
    let mut different = fixture.tree.clone();
    different["sha"] = json!(SECOND_TREE);
    let mut undecodable = fixture.tree.clone();
    undecodable["tree"][0]["path"] = json!("alpha\u{fffd}");
    let mut wrong_mode = fixture.tree.clone();
    wrong_mode["tree"][0]["mode"] = json!("160000");
    let mut invalid_json = serde_json::to_vec(&fixture.tree).unwrap();
    let path_offset = invalid_json
        .windows(5)
        .position(|bytes| bytes == b"alpha")
        .unwrap();
    invalid_json[path_offset] = 0xff;
    for (bytes, reason) in [
        (serde_json::to_vec(&duplicate).unwrap(), "duplicate path"),
        (serde_json::to_vec(&truncated).unwrap(), "truncated"),
        (serde_json::to_vec(&different).unwrap(), "different tree"),
        (
            serde_json::to_vec(&undecodable).unwrap(),
            "unsupported path",
        ),
        (
            serde_json::to_vec(&wrong_mode).unwrap(),
            "unsupported mode or type",
        ),
        (invalid_json, "invalid GitHub response"),
    ] {
        let report = fixture.evaluate_with_tree(json!([template()]), LOG, &|_| Ok(bytes.clone()));
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert!(report.reason.contains(reason), "{reason}: {report:?}");
    }
}

#[test]
fn paths_that_may_be_rewritten_control_characters_are_unknown() {
    // gh 2.106.0 reported \u{1} as ^A, \u{1b} and \u{9b} as ^[, and the literal
    // name \u001b as \^[. A real caret name looks the same.
    for (path, verdict) in [
        ("ctl^Ax", Verdict::Unknown),
        ("ctl^[x", Verdict::Unknown),
        ("ctl\\^[x", Verdict::Unknown),
        ("^@", Verdict::Unknown),
        ("^^1", Verdict::Unknown),
        ("ctl^_", Verdict::Unknown),
        ("ctl^?x", Verdict::Ready),
        ("ctl^`x", Verdict::Ready),
        ("ctl^ax", Verdict::Ready),
        ("ctl^1x", Verdict::Ready),
        ("ctl^", Verdict::Ready),
    ] {
        for path in [path.to_owned(), format!("dir/{path}")] {
            let mut fixture = ContextualFixture::new((BASE, HEAD, TREE, &path, "opened"));
            let report = fixture.evaluate(template());
            assert_eq!(report.verdict, verdict, "{path:?}: {report:?}");
            if verdict == Verdict::Unknown {
                assert!(report.reason.contains("unsupported path"), "{report:?}");
            }
        }
    }
}

#[test]
fn a_tree_response_over_the_transport_limit_is_unknown() {
    let mut fixture = ContextualFixture::first();
    let report = fixture.evaluate(template());
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");

    let transport = GhCliApi::new("echo", Duration::from_secs(30), 4);
    let report =
        fixture.evaluate_with_tree(json!([template()]), LOG, &|path| Ok(transport.get(path)?));
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert_eq!(report.verdict.exit_code(), 3);
    assert!(
        report.reason.contains("output exceeded 4 bytes"),
        "{report:?}"
    );
}

#[test]
fn malformed_bindings_name_the_accepted_fields() {
    let mut fixture = ContextualFixture::first();
    let digest = canonical_digest(DigestRole::Command, &fixture.command).unwrap();
    let mut extra = template();
    extra["extra"] = json!(true);
    for binding in [
        json!({"id":"unit","command_digest":digest,"config_digest":digest,"parser":null}),
        extra,
    ] {
        let report = fixture.evaluate(binding);
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        for fields in [
            "fixed binding (id, command_digest, configuration_digest, parser)",
            "contextual binding (id, command, configuration, parser)",
        ] {
            assert!(report.reason.contains(fields), "{report:?}");
        }
    }
}

#[test]
fn contextual_binding_operators_are_validated_at_policy_load() {
    for (value, reason) in [
        (
            json!({"$from":"artifact"}),
            "invalid contextual binding source",
        ),
        (
            json!({"$pattern":"opened"}),
            "invalid contextual binding operator",
        ),
        (
            json!({"$from":"pull_head_sha","extra":true}),
            "must occupy a whole value",
        ),
        (json!({"$one_of":[]}), "1 to 16 candidates"),
        (
            json!({"$one_of":"opened"}),
            "invalid contextual binding operator",
        ),
    ] {
        let mut fixture = ContextualFixture::first();
        let mut binding = template();
        binding["configuration"]["environment"]["EVENT_ACTION"] = value;
        let report = fixture.evaluate(binding);
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert!(
            report.reason.contains("invalid gate policy at base tip"),
            "{report:?}"
        );
        assert!(report.reason.contains(reason), "{report:?}");
        assert!(report.workflows.is_empty());
    }

    let mut alternatives = (0..7).map(|i| format!("--choice-{i}")).collect::<Vec<_>>();
    alternatives.push("--verbose".into());
    let mut binding = template();
    binding["command"]["argv"][4]["$one_of"] = json!(alternatives);
    let mut fixture = ContextualFixture::first();
    assert_eq!(fixture.evaluate(binding.clone()).verdict, Verdict::Ready);

    alternatives.push("--extra".into());
    binding["command"]["argv"][4]["$one_of"] = json!(alternatives);
    let report = fixture.evaluate(binding);
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(report.reason.contains("1 to 16 candidates"), "{report:?}");
    assert!(report.workflows.is_empty());
}

#[test]
fn duplicate_binding_ids_in_a_selected_check_are_unknown() {
    let mut fixture = ContextualFixture::first();
    let mut different = template();
    different["configuration"]["node"] = json!("25.0.0");
    let fixed = native_policy()["bindings"][0].clone();
    for duplicate in [different, fixed] {
        for bindings in [
            json!([template(), duplicate.clone()]),
            json!([duplicate.clone(), template()]),
        ] {
            let tree = serde_json::to_vec(&fixture.tree).unwrap();
            let report = fixture.evaluate_with_tree(bindings, LOG, &|_| Ok(tree.clone()));
            assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
            let report = serde_json::to_value(report).unwrap();
            let check = report["checks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|check| check["check"] == "verify")
                .unwrap();
            let issues = &check["native"]["import"]["issues"];
            assert_eq!(issues[0]["code"], "contract", "{report}");
            assert_eq!(issues[0]["location"], "expected", "{report}");
            assert!(
                issues[0]["detail"]
                    .as_str()
                    .unwrap()
                    .contains("duplicate ID"),
                "{report}"
            );
        }
    }
    let report = fixture.evaluate(template());
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
}

fn git(path: &Path, args: &[&str], input: &[u8]) -> Vec<u8> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    output.stdout
}

/// Write a tree with every supported mode and return it with its GitHub response.
fn git_tree(path: &Path) -> (String, Value) {
    git(path, &["init", "-q", "--object-format=sha1"], b"");
    let blob = git(path, &["hash-object", "-w", "--stdin"], b"lib.sh");
    let blob = std::str::from_utf8(&blob).unwrap().trim();
    let subtree = git(
        path,
        &["mktree", "-z", "--missing"],
        format!("100644 blob {blob}\tinner\tname\0").as_bytes(),
    );
    let subtree = std::str::from_utf8(&subtree).unwrap().trim();
    let root = git(
        path,
        &["mktree", "-z", "--missing"],
        format!(
            "160000 commit {HEAD}\tvendor\0\
             120000 blob {blob}\tlink\0\
         040000 tree {subtree}\tlib\0\
             100755 blob {blob}\tlib.sh\0\
             100644 blob {blob}\tlib0\0\
             100644 blob {blob}\t日本語\0"
        )
        .as_bytes(),
    );
    let tree = std::str::from_utf8(&root).unwrap().trim();
    let response = json!({
        "sha":tree,"truncated":false,"tree":[
            {"path":"lib/inner\tname","mode":"100644","type":"blob","sha":blob},
            {"path":"日本語","mode":"100644","type":"blob","sha":blob},
            {"path":"lib0","mode":"100644","type":"blob","sha":blob},
            {"path":"link","mode":"120000","type":"blob","sha":blob},
            {"path":"vendor","mode":"160000","type":"commit","sha":HEAD},
            {"path":"lib","mode":"040000","type":"tree","sha":subtree},
            {"path":"lib.sh","mode":"100755","type":"blob","sha":blob}
        ]
    });
    (tree.into(), response)
}

#[test]
fn recursive_inventory_bytes_match_git_ls_tree() {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    let (tree, response) = git_tree(path);
    let tree = tree.as_str();
    let get = |route: &str| {
        assert_eq!(
            route,
            format!("/repos/owner/repo/git/trees/{tree}?recursive=1")
        );
        Ok(serde_json::to_vec(&response).unwrap())
    };
    let github = GitHub::new(&get, "owner/repo", 42).unwrap();
    let observed = github
        .tree_inventory(&CommitSha::parse(tree).unwrap())
        .unwrap();
    assert_eq!(observed, git(path, &["ls-tree", "-r", "-z", tree], b""));
}

#[test]
fn the_attester_inventory_of_a_commit_equals_the_gate_inventory() {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    let (tree, response) = git_tree(path);
    let commit = git(
        path,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit-tree",
            &tree,
            "-m",
            "fixture",
        ],
        b"",
    );
    let commit = CommitSha::parse(std::str::from_utf8(&commit).unwrap().trim()).unwrap();
    let get = |route: &str| {
        let body = if route == format!("/repos/owner/repo/git/commits/{commit}") {
            json!({"sha":commit,"tree":{"sha":tree},"parents":[]})
        } else {
            assert_eq!(
                route,
                format!("/repos/owner/repo/git/trees/{tree}?recursive=1")
            );
            response.clone()
        };
        Ok(serde_json::to_vec(&body).unwrap())
    };
    let github = GitHub::new(&get, "owner/repo", 42).unwrap();
    assert_eq!(
        github.source_inventory(&commit).unwrap(),
        &policy_local_attest::source_inventory(path, &commit).unwrap()
    );
}
