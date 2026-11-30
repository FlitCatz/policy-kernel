use super::*;
use crate::gate::github::{Get, GitHub};
use github_adapter::GhCliApi;
use policy_contracts::CommitSha;
use std::{
    process::{Command, Stdio},
    time::Duration,
};

const SECOND_HEAD: &str = "ffffffffffffffffffffffffffffffffffffffff";
// `git mktree` IDs of trees with BLOB as their only entry, named alpha and beta.
const TREE: &str = "151870a1adf82ecbec5103091f5a296b3449ef3d";
const SECOND_TREE: &str = "4fc22a5fae21b0929c6d3484beed2329de0aa829";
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

    fn evaluate(&mut self, binding: Value) -> Evidence<'static> {
        let tree = serde_json::to_vec(&self.tree).unwrap();
        self.evaluate_with_tree(binding, LOG, &|_| Ok(tree.clone()))
    }

    fn evaluate_with_tree(
        &mut self,
        binding: Value,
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
        github.policy.as_mut().unwrap()["checks"][0]["source"]["bindings"] = json!([binding]);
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

fn require_native_reason(report: Evidence<'_>, reason: &str) {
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
    let report =
        fixture.evaluate_with_tree(template(), b"changed raw bytes", &|_| Ok(tree.clone()));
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
    let mut orphan = fixture.tree.clone();
    orphan["tree"]
        .as_array_mut()
        .unwrap()
        .push(json!({"path":"dir/extra","sha":BLOB,"mode":"100644","type":"blob"}));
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
        (
            serde_json::to_vec(&orphan).unwrap(),
            "omits a parent directory",
        ),
        (invalid_json, "invalid GitHub response"),
    ] {
        let report = fixture.evaluate_with_tree(template(), LOG, &|_| Ok(bytes.clone()));
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert!(report.reason.contains(reason), "{reason}: {report:?}");
    }
}

#[test]
fn a_path_rewritten_by_the_transport_is_unknown() {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
    git(path, &["init", "-q", "--object-format=sha1"], b"");
    let mktree = |entry: String| {
        let id = git(path, &["mktree", "-z", "--missing"], entry.as_bytes());
        String::from_utf8(id).unwrap().trim().to_owned()
    };
    // The first name is in the Git tree and the second is in the response and
    // the evidence. gh 2.106.0 reported \u{1} as ^A, \u{1b} and \u{9b} as ^[,
    // and the literal name \u001b as \^[. A real caret name looks the same.
    for (name, received, verdict) in [
        ("ctl\u{1}x", "ctl^Ax", Verdict::Unknown),
        ("ctl\u{1b}x", "ctl^[x", Verdict::Unknown),
        ("ctl\u{9b}x", "ctl^[x", Verdict::Unknown),
        ("ctl\\u001bx", "ctl\\^[x", Verdict::Unknown),
        ("ctl^Ax", "ctl^Ax", Verdict::Unknown),
        ("ctl^[x", "ctl^[x", Verdict::Unknown),
        ("ctl\\^[x", "ctl\\^[x", Verdict::Unknown),
        ("^@", "^@", Verdict::Unknown),
        ("^^1", "^^1", Verdict::Unknown),
        ("ctl^_", "ctl^_", Verdict::Unknown),
        ("ctl^?x", "ctl^?x", Verdict::Ready),
        ("ctl^`x", "ctl^`x", Verdict::Ready),
        ("ctl^ax", "ctl^ax", Verdict::Ready),
        ("ctl^1x", "ctl^1x", Verdict::Ready),
        ("ctl^", "ctl^", Verdict::Ready),
    ] {
        let tree = mktree(format!("100644 blob {BLOB}\t{name}\0"));
        let mut fixture = ContextualFixture::new((BASE, HEAD, &tree, received, "opened"));
        let report = fixture.evaluate(template());
        assert_eq!(report.verdict, verdict, "{name:?}: {report:?}");
        if verdict == Verdict::Unknown {
            assert!(report.reason.contains("unsupported path"), "{report:?}");
        }

        let root = mktree(format!("040000 tree {tree}\tdir\0"));
        let received = format!("dir/{received}");
        let mut fixture = ContextualFixture::new((BASE, HEAD, &root, &received, "opened"));
        fixture.tree["tree"]
            .as_array_mut()
            .unwrap()
            .push(json!({"path":"dir","sha":tree,"mode":"040000","type":"tree"}));
        let report = fixture.evaluate(template());
        assert_eq!(report.verdict, verdict, "dir/{name:?}: {report:?}");
    }
}

#[test]
fn tree_entries_that_do_not_match_their_tree_id_are_unknown() {
    // ROOT is the `git mktree` ID of a tree with TREE as its only entry, named
    // dir. TREE contains alpha. The evidence agrees with the altered response.
    const ROOT: &str = "97b338fcb70a2892475ac6e9dd9d33d6cc8307c5";
    for (path, verdict) in [
        ("dir/alpha", Verdict::Ready),
        ("dir/other", Verdict::Unknown),
    ] {
        let mut fixture = ContextualFixture::new((BASE, HEAD, ROOT, path, "opened"));
        fixture.tree["tree"]
            .as_array_mut()
            .unwrap()
            .push(json!({"path":"dir","sha":TREE,"mode":"040000","type":"tree"}));
        let report = fixture.evaluate(template());
        assert_eq!(report.verdict, verdict, "{path}: {report:?}");
    }

    let mut fixture = ContextualFixture::new((BASE, HEAD, TREE, "other", "opened"));
    let report = fixture.evaluate(template());
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(
        report.reason.contains("do not match their Git tree ID"),
        "{report:?}"
    );
}

#[test]
fn a_tree_response_over_the_transport_limit_is_unknown() {
    let mut fixture = ContextualFixture::first();
    let report = fixture.evaluate(template());
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");

    let transport = GhCliApi::new("echo", Duration::from_secs(30), 4);
    let report = fixture.evaluate_with_tree(template(), LOG, &|path| Ok(transport.get(path)?));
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
fn duplicate_contextual_binding_ids_are_invalid_before_ci_selection() {
    let mut different = template();
    different["configuration"]["node"] = json!("25.0.0");
    let fixed = native_policy()["bindings"][0].clone();
    for duplicate in [different, fixed] {
        let mut fixture = Fixture::new();
        fixture.native_job("verify", native_zip("verify", VERIFY, LOG, 0), VERIFY);
        fixture.policy.as_mut().unwrap()["checks"][0]["source"]["bindings"] =
            json!([template(), duplicate]);
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert!(
            report.reason.contains("duplicate native binding ID unit"),
            "{report:?}"
        );
        assert!(report.workflows.is_empty(), "{report:?}");
    }
}

#[test]
fn a_check_listed_for_local_attestation_requires_fixed_bindings() {
    let mut fixture = LocalFixture::new();
    fixture.github.policy.as_mut().unwrap()["checks"][0]["source"]["bindings"] =
        json!([template()]);
    fixture.require_unknown("invalid local gate policy: check verify uses contextual bindings");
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

#[test]
fn recursive_inventory_bytes_match_git_ls_tree() {
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path();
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
