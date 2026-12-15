use super::{
    evaluate, evaluate_with, raw_digest, resolve_required_scope, scope_profile, Evidence,
    GatePolicy, Result, Verdict,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use policy_contracts::UtcTimestamp;
use policy_local_attest::LocalTemplatePolicy;
use policy_native_contracts::{canonical_digest, DigestRole};
use serde_json::{json, Value};
use std::{cell::Cell, collections::BTreeMap, fs, io::Write, path::Path};
use yaml_rust2::{Yaml, YamlLoader};

mod contextual;
mod fixture_refresh;
mod local_contextual;

const BASE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const NEW_BASE: &str = "dddddddddddddddddddddddddddddddddddddddd";
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MERGE: &str = "cccccccccccccccccccccccccccccccccccccccc";
const PATH: &str = ".policy-kernel/gate.json";
const SIGNERS_PATH: &str = ".policy-kernel/allowed_signers";
static NOW: std::sync::LazyLock<UtcTimestamp> =
    std::sync::LazyLock::new(|| UtcTimestamp::parse("2026-11-26T00:16:00Z").unwrap());
const LIGHT: &str = "light";

fn policy() -> Value {
    json!({
        "policy": {
            "schema_version": 5,
            "policy_digest": "e".repeat(64),
            "required_check_name": "advisory/ci",
            "max_evidence_age_seconds": 3600,
            "authorized_actors": [],
            "required_sensor_ids": [],
            "required_reviews": {"minimum_reviewers": 1, "require_provider_independence": true, "allowed_providers": []},
            "scope_rules": {
                "default_required_sensor_ids": ["verify"],
                "rules": [
                    {"when": "paths", "path_globs": ["docs/**"], "required_sensor_ids": ["docs"]},
                    {"when": "label", "label": "run-ci", "required_sensor_ids": ["extra"]}
                ]
            }
        },
        "checks": [
            {"id": "verify", "workflow": ".github/workflows/ci.yml", "job": "verify", "source": {"kind": LIGHT}},
            {"id": "docs", "workflow": ".github/workflows/ci.yml", "job": "docs", "source": {"kind": LIGHT}},
            {"id": "extra", "workflow": ".github/workflows/ci.yml", "job": "extra", "source": {"kind": LIGHT}}
        ]
    })
}

// GitHub response shapes and attempt timestamps recorded from the public API,
// reduced to the consumed fields with generic repository and test identities.
struct Fixture {
    pull: Value,
    base_tip: Value,
    final_base_tip: Option<Value>,
    base_reads: Cell<u32>,
    compare: Option<Value>,
    files: Value,
    reviews: Option<Value>,
    policy: Option<Value>,
    signers: Option<String>,
    workflows: BTreeMap<String, Workflow>,
    archives: BTreeMap<u64, Vec<u8>>,
    commits: BTreeMap<String, Value>,
    final_pull: Option<Value>,
    pull_reads: Cell<u32>,
    run_reads: Cell<u32>,
}

struct Workflow {
    run: Value,
    listing: Vec<Value>,
    jobs: Vec<Value>,
    artifacts: Vec<Value>,
    final_run: Option<Value>,
}

fn recorded() -> Value {
    serde_json::from_str(include_str!("../../tests/fixtures/gate-github.json")).unwrap()
}

impl Fixture {
    fn new() -> Self {
        let data = recorded();
        let mut skipped = data["run"].clone();
        skipped["id"] = json!(1002);
        skipped["run_number"] = json!(16);
        skipped["conclusion"] = json!("skipped");
        let mut older = data["run"].clone();
        older["id"] = json!(1000);
        older["run_number"] = json!(14);
        older["run_attempt"] = json!(1);
        let mut extra = data["job"].clone();
        extra["id"] = json!(2002);
        extra["name"] = json!("extra");
        Self {
            pull: data["pull"].clone(),
            base_tip: data["base_tip"].clone(),
            final_base_tip: None,
            base_reads: Cell::new(0),
            compare: None,
            files: data["files"].clone(),
            reviews: Some(data["reviews"].clone()),
            policy: Some(policy()),
            signers: None,
            workflows: BTreeMap::from([(
                "ci.yml".into(),
                Workflow {
                    run: data["run"].clone(),
                    listing: vec![skipped, older],
                    jobs: vec![data["job"].clone(), extra],
                    artifacts: vec![],
                    final_run: None,
                },
            )]),
            archives: BTreeMap::new(),
            commits: BTreeMap::new(),
            final_pull: None,
            pull_reads: Cell::new(0),
            run_reads: Cell::new(0),
        }
    }

    fn ci(&mut self) -> &mut Workflow {
        self.workflows.get_mut("ci.yml").unwrap()
    }

    fn response(&self, route: &str) -> Result<Vec<u8>> {
        let route = route
            .strip_prefix("/repos/owner/repo")
            .expect("repository route");
        let number = self.pull["number"].as_u64().unwrap();
        let value = match route {
            path if path == format!("/pulls/{number}") => {
                let read = self.pull_reads.replace(self.pull_reads.get() + 1);
                if read == 0 {
                    &self.pull
                } else {
                    self.final_pull.as_ref().unwrap_or(&self.pull)
                }
                .clone()
            }
            path if path == format!("/pulls/{number}/files?per_page=100&page=1") => {
                self.files.clone()
            }
            "/pulls?state=open&head=owner%3Afeature&per_page=2" => json!([self.pull]),
            path if path
                == format!(
                    "/compare/{}...{}?per_page=1&page=2",
                    self.base_tip["object"]["sha"].as_str().unwrap(),
                    self.pull["head"]["sha"].as_str().unwrap()
                ) =>
            {
                self.compare.clone().ok_or("comparison unavailable")?
            }
            "/git/ref/heads/main" => {
                let read = self.base_reads.replace(self.base_reads.get() + 1);
                if read == 0 {
                    &self.base_tip
                } else {
                    self.final_base_tip.as_ref().unwrap_or(&self.base_tip)
                }
                .clone()
            }
            path if path == format!("/pulls/{number}/reviews?per_page=100&page=1") => {
                self.reviews.clone().ok_or("reviews inaccessible")?
            }
            path if path
                == format!(
                    "/contents/{PATH}?ref={}",
                    self.base_tip["object"]["sha"].as_str().unwrap()
                ) =>
            {
                let policy = self.policy.as_ref().ok_or("not found")?;
                json!({"type":"file","encoding":"base64","path":PATH,
                    "content":STANDARD.encode(serde_json::to_vec(policy).unwrap())})
            }
            path if path
                == format!(
                    "/contents/{SIGNERS_PATH}?ref={}",
                    self.base_tip["object"]["sha"].as_str().unwrap()
                ) =>
            {
                let signers = self.signers.as_ref().ok_or("no allowed signers at base")?;
                json!({"type":"file","encoding":"base64","path":SIGNERS_PATH,
                    "content":STANDARD.encode(signers.as_bytes())})
            }
            path if path.starts_with("/actions/workflows/") => {
                let (file, query) = path
                    .strip_prefix("/actions/workflows/")
                    .unwrap()
                    .split_once("/runs?")
                    .unwrap();
                assert_eq!(
                    query,
                    format!(
                        "event=pull_request&head_sha={}&per_page=100&page=1",
                        self.pull["head"]["sha"].as_str().unwrap()
                    )
                );
                let workflow = &self.workflows[file];
                let mut runs = workflow.listing.clone();
                let run = if self.run_reads.get() == 0 {
                    &workflow.run
                } else {
                    workflow.final_run.as_ref().unwrap_or(&workflow.run)
                };
                runs.push(run.clone());
                self.run_reads.set(self.run_reads.get() + 1);
                json!({"total_count":runs.len(),"workflow_runs":runs})
            }
            path if path.starts_with("/git/commits/") => {
                let sha = path.strip_prefix("/git/commits/").unwrap();
                self.commits.get(sha).cloned().ok_or("commit unavailable")?
            }
            path if path.ends_with("/zip") => {
                let id: u64 = path
                    .strip_prefix("/actions/artifacts/")
                    .unwrap()
                    .strip_suffix("/zip")
                    .unwrap()
                    .parse()
                    .unwrap();
                return self
                    .archives
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| "zip unavailable".into());
            }
            path if path.starts_with("/actions/runs/") => {
                let suffix = path.strip_prefix("/actions/runs/").unwrap();
                let id: u64 = suffix.split('/').next().unwrap().parse().unwrap();
                let workflow = self
                    .workflows
                    .values()
                    .find(|workflow| workflow.run["id"] == id)
                    .expect("only the latest non-skipped run is read");
                let attempt = workflow.run["run_attempt"].as_u64().unwrap();
                if suffix == id.to_string() || suffix == format!("{id}/attempts/{attempt}") {
                    workflow.run.clone()
                } else if suffix == format!("{id}/attempts/{attempt}/jobs?per_page=100&page=1") {
                    json!({"total_count":workflow.jobs.len(),"jobs":workflow.jobs})
                } else if suffix == format!("{id}/artifacts?per_page=100&page=1") {
                    json!({"total_count":workflow.artifacts.len(),"artifacts":workflow.artifacts})
                } else {
                    panic!("unexpected attempt route {route}");
                }
            }
            _ => panic!("unexpected GET or non-base policy read: {route}"),
        };
        Ok(serde_json::to_vec(&value)?)
    }

    fn evaluate(&self) -> Evidence<'static> {
        evaluate(&|route| self.response(route), "owner/repo", 42, PATH, &NOW)
    }

    fn native_job(&mut self, id: &str, bytes: Vec<u8>, job: NativeJob) {
        let check = self.policy.as_mut().unwrap()["checks"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|check| check["id"] == id)
            .unwrap();
        check["source"] = native_policy();
        check["workflow"] = json!(format!(".github/workflows/{}", job.workflow));
        let mut artifact = recorded()["artifact"].clone();
        artifact["id"] = json!(job.artifact);
        artifact["workflow_run"]["id"] = json!(job.run);
        artifact["workflow_run"]["head_sha"] = self.pull["head"]["sha"].clone();
        artifact["name"] = json!(format!("native-run-{id}"));
        artifact["digest"] = json!(format!("sha256:{}", raw_digest(&bytes).sha256));
        artifact["size_in_bytes"] = json!(bytes.len());
        self.workflows
            .get_mut(job.workflow)
            .unwrap()
            .artifacts
            .push(artifact);
        self.archives.insert(job.artifact, bytes);
    }
}

struct LocalFixture {
    github: Fixture,
    material: Value,
    directory: tempfile::TempDir,
}

fn local_variants() -> Value {
    serde_json::from_str(include_str!(
        "../../tests/fixtures/gate-local-variants.json"
    ))
    .unwrap()
}

impl LocalFixture {
    fn new() -> Self {
        let material: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/gate-local-signed.json"))
                .unwrap();
        let mut github = Fixture::new();
        github.policy = Some(material["policy"].clone());
        github.signers = Some(material["signers"].as_str().unwrap().into());
        github.pull["labels"] = json!([]);
        github
            .commits
            .insert(HEAD.into(), material["head_commit"].clone());
        let fixture = Self {
            github,
            material,
            directory: tempfile::tempdir().unwrap(),
        };
        fixture.write("gate-attestation.json", &fixture.material["attestation"]);
        fixture.write("expected.json", &fixture.material["expected"]);
        fixture.write("observations.json", &fixture.material["observations"]);
        fixture
    }

    fn write(&self, name: &str, document: &Value) {
        fs::write(
            self.directory.path().join(name),
            serde_json::to_vec(document).unwrap(),
        )
        .unwrap();
    }

    fn evaluate_at<'a>(&self, now: &'a UtcTimestamp) -> Evidence<'a> {
        evaluate_with(
            &|route| self.github.response(route),
            "owner/repo",
            self.github.pull["number"].as_u64().unwrap(),
            PATH,
            (now, Some(self.directory.path())),
        )
    }

    fn use_signed_policy(&mut self, variant: &str) {
        let variants = local_variants();
        let case = &variants["policies"][variant];
        let policy = self.github.policy.as_mut().unwrap();
        *policy
            .pointer_mut(case["policy_pointer"].as_str().unwrap())
            .unwrap() = case["replacement"].clone();
        let mut envelope = self.material["attestation"].clone();
        envelope["statement"]["policy_sha256"] = case["policy_sha256"].clone();
        envelope["signature"]["value"] = case["signature"].clone();
        self.write("gate-attestation.json", &envelope);
    }

    fn require_unknown(&self, reason: &str) {
        let report = self.evaluate_at(&NOW);
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert!(report.reason.contains(reason), "{report:?}");
        assert!(report.evidence_classes.is_empty());
    }
}

#[test]
fn accepted_hardware_signature_uses_base_signers_and_reports_local_evidence() {
    let fixture = LocalFixture::new();
    let report = fixture.evaluate_at(&NOW);
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
    assert!(report
        .line(&report.reason)
        .starts_with("ready: [local_runner_attested]"));
    let json = serde_json::to_value(report).unwrap();
    assert_eq!(json["evidence_classes"], json!(["local_runner_attested"]));
    assert_eq!(json["checks"][0]["evidence_class"], "local_runner_attested");
    assert_eq!(json["local_attestation"]["run"]["subject"]["head"], HEAD);
    assert_eq!(fixture.github.run_reads.get(), 0);
}

#[test]
fn signed_local_result_from_a_different_verifier_version_is_refused() {
    let mut fixture = LocalFixture::new();
    let variants = local_variants();
    let previous = &variants["previous_verifier"];
    fixture.github.signers = Some(previous["signers"].as_str().unwrap().into());
    let mut envelope = fixture.material["attestation"].clone();
    envelope["statement"]["run"]["result_digest"] = previous["result_digest"].clone();
    envelope["signature"]["value"] = previous["signature"].clone();
    fixture.write("gate-attestation.json", &envelope);
    fixture.require_unknown("local attestation does not match a satisfied native scope");
}

#[test]
fn signed_run_leaves_a_required_local_check_it_did_not_cover_unknown() {
    let mut fixture = LocalFixture::new();
    fixture.github.files = json!([
        {"filename":"src/lib.rs","status":"modified"},
        {"filename":"tests/integration/suite.rs","status":"modified"}
    ]);
    fixture.github.pull["changed_files"] = json!(2);
    let report = fixture.evaluate_at(&NOW);
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert_eq!(
        report.reason,
        "integration: signed local scope does not cover requirement integration"
    );
    assert!(report.evidence_classes.is_empty());
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["required_checks"], json!(["integration", "verify"]));
    assert_eq!(json["checks"][0]["check"], "integration");
    assert_eq!(json["checks"][0]["verdict"], "unknown");
    assert_eq!(json["checks"][0]["evidence_class"], Value::Null);
    assert_eq!(json["checks"][1]["check"], "verify");
    assert_eq!(json["checks"][1]["verdict"], "ready");
    assert_eq!(json["checks"][1]["evidence_class"], "local_runner_attested");
    assert_eq!(fixture.github.run_reads.get(), 0);
}

#[test]
fn signed_local_coverage_requires_the_check_bindings() {
    for variant in ["command_binding", "configuration_binding", "parser_binding"] {
        let mut fixture = LocalFixture::new();
        fixture.use_signed_policy(variant);
        fixture.require_unknown("does not cover binding unit");
    }
}

#[test]
fn signed_local_coverage_requires_the_check_approved_file() {
    let mut fixture = LocalFixture::new();
    fixture.use_signed_policy("approved_file");
    fixture.require_unknown("approved requirements file differs");
}

#[test]
fn signed_local_coverage_refuses_an_exemption_on_a_required_item() {
    let mut fixture = LocalFixture::new();
    fixture.use_signed_policy("exemption");
    fixture.require_unknown("unapproved exemption N-1-fixture");
}

#[test]
fn signed_local_coverage_rejects_a_missing_observation_rule() {
    let mut fixture = LocalFixture::new();
    fixture.use_signed_policy("observation_rule");
    fixture.require_unknown("does not cover observation unit");
}

#[test]
fn local_and_ci_evidence_are_reported_together() {
    let mut fixture = LocalFixture::new();
    fixture.github.files = json!([
        {"filename":"src/lib.rs","status":"modified"},
        {"filename":"docs/intro.md","status":"modified"}
    ]);
    fixture.github.pull["changed_files"] = json!(2);
    let mut docs = fixture.github.ci().jobs[0].clone();
    docs["id"] = json!(2003);
    docs["name"] = json!("docs");
    fixture.github.ci().jobs.push(docs);
    let report = fixture.evaluate_at(&NOW);
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
    assert!(report
        .line(&report.reason)
        .starts_with("ready: [ci_observed, local_runner_attested]"));
}

#[test]
fn a_local_member_of_a_shared_job_still_requires_its_signed_run() {
    let local = LocalFixture::new();
    for (observations, ci_verdict, activates_local_member) in [
        (vec![("lint", 0), ("format", 0)], "ready", false),
        (vec![("lint", 0), ("format", 0), ("unit", 0)], "ready", true),
        (
            vec![("lint", 0), ("format", 0), ("unit", 1)],
            "not_ready",
            true,
        ),
    ] {
        let mut fixture = shared_native_job(true, &observations);
        let policy = fixture.policy.as_mut().unwrap();
        policy["policy"]["local_runner_evidence"] =
            local.material["policy"]["policy"]["local_runner_evidence"].clone();
        policy["local_attestation"] = local.material["policy"]["local_attestation"].clone();
        policy["local_attestation"]["checks"] = json!(["verify"]);
        policy["local_attestation"]["ci_required_labels"] = json!([]);

        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        let report = serde_json::to_value(report).unwrap();
        let checks = report["checks"].as_array().unwrap();
        assert_eq!(checks.len(), 2);
        assert_eq!(checks[0]["check"], "verify");
        assert_eq!(checks[0]["kind"], "local_runner_attested");
        assert_eq!(checks[0]["verdict"], "unknown");
        assert_eq!(
            checks[0]["reason"],
            "supply the signed local run with --local-attestation"
        );
        assert!(checks[0]["native"].is_null());
        assert_eq!(checks[1]["check"], "extra");
        assert_eq!(checks[1]["verdict"], ci_verdict);
        assert_eq!(checks[1]["evidence_class"], "ci_observed");
        let requirements = checks[1]["native"]["evaluation"]["requirements"]
            .as_array()
            .unwrap();
        assert_eq!(
            requirements.iter().any(|entry| entry["id"] == "process"),
            activates_local_member
        );
    }
}

#[test]
fn unavailable_or_unsigned_local_evidence_never_passes() {
    let mut no_registry = LocalFixture::new();
    no_registry.github.signers = None;
    no_registry.require_unknown("could not read allowed signers at base");

    let mut unregistered = LocalFixture::new();
    unregistered.github.signers = Some(
        unregistered.material["signers"]
            .as_str()
            .unwrap()
            .replace("runner-test", "other-owner"),
    );
    unregistered.require_unknown("no allowed-signers entry at the base commit");

    let missing = LocalFixture::new();
    assert_eq!(missing.github.evaluate().verdict, Verdict::Unknown);

    let unsigned = LocalFixture::new();
    unsigned.write("gate-attestation.json", &unsigned.material["no_presence"]);
    unsigned.require_unknown("requires user presence");

    let tampered = LocalFixture::new();
    let mut envelope = tampered.material["attestation"].clone();
    envelope["statement"]["run"]["runner"]["os"] = json!("changed");
    tampered.write("gate-attestation.json", &envelope);
    tampered.require_unknown("signature authentication failed");
}

#[test]
fn expired_or_obsolete_attestations_never_pass() {
    let expired = LocalFixture::new();
    let now = UtcTimestamp::parse("2026-11-26T02:00:00Z").unwrap();
    let report = expired.evaluate_at(&now);
    assert_eq!(report.verdict, Verdict::Unknown);
    assert!(
        report.reason.contains("stale or future dated"),
        "{report:?}"
    );

    let mut moved = LocalFixture::new();
    moved.github.pull["head"]["sha"] = json!(NEW_BASE);
    moved.require_unknown("does not match the current repository, PR, head, tree, base or policy");

    let mut moved_during_evaluation = LocalFixture::new();
    let mut final_pull = moved_during_evaluation.github.pull.clone();
    final_pull["head"]["sha"] = json!(NEW_BASE);
    moved_during_evaluation.github.final_pull = Some(final_pull);
    moved_during_evaluation.require_unknown("obsolete evidence");
}

#[test]
fn missing_opt_in_and_policy_digest_changes_fail_closed() {
    let mut absent = LocalFixture::new();
    absent.github.policy.as_mut().unwrap()["policy"]
        .as_object_mut()
        .unwrap()
        .remove("local_runner_evidence");
    absent.require_unknown("requires policy v5 local runner opt-in");

    let mut changed = LocalFixture::new();
    changed.github.policy.as_mut().unwrap()["policy"]["max_evidence_age_seconds"] = json!(1800);
    changed
        .require_unknown("does not match the current repository, PR, head, tree, base or policy");
}

#[test]
fn signed_evidence_cannot_move_to_another_pr_base_or_tree() {
    let reason = "does not match the current repository, PR, head, tree, base or policy";
    let mut different_pr = LocalFixture::new();
    different_pr.github.pull["number"] = json!(43);
    different_pr.require_unknown(reason);

    let mut different_base = LocalFixture::new();
    different_base.github.base_tip["object"]["sha"] = json!(NEW_BASE);
    different_base.require_unknown(reason);

    let mut moved_base = LocalFixture::new();
    let mut final_base = moved_base.github.base_tip.clone();
    final_base["object"]["sha"] = json!(NEW_BASE);
    moved_base.github.final_base_tip = Some(final_base);
    moved_base.require_unknown("obsolete evidence");

    let mut different_tree = LocalFixture::new();
    different_tree.github.commits.get_mut(HEAD).unwrap()["tree"]["sha"] = json!(MERGE);
    different_tree.require_unknown(reason);
}

#[test]
fn a_valid_signature_requires_the_base_policy_runner_and_template() {
    for (variant, reason) in [
        ("runner", "runner is not allowed by the base policy"),
        (
            "template",
            "scope template is not approved by the base policy",
        ),
    ] {
        let mut fixture = LocalFixture::new();
        fixture.use_signed_policy(variant);
        fixture.require_unknown(reason);
    }
}

#[test]
fn native_documents_must_match_the_signed_digests() {
    let reason = "does not match the submitted native run and scope";
    let fixture = LocalFixture::new();
    let mut expected = fixture.material["expected"].clone();
    expected["bindings"]["evaluated_at"] = json!("2026-11-26T00:08:06Z");
    fixture.write("expected.json", &expected);
    fixture.require_unknown(reason);

    let fixture = LocalFixture::new();
    let mut observations = fixture.material["observations"].clone();
    observations["adapter_version"] = json!("different-adapter");
    fixture.write("observations.json", &observations);
    fixture.require_unknown(reason);
}

#[test]
fn a_signed_run_must_contain_its_observations_in_the_signed_interval() {
    let fixture = LocalFixture::new();
    let variants = local_variants();
    let mut envelope = fixture.material["attestation"].clone();
    envelope["statement"]["run"]["started_at"] = variants["interval_start"].clone();
    envelope["signature"]["value"] = variants["interval_signature"].clone();
    fixture.write("gate-attestation.json", &envelope);
    fixture.require_unknown("observations fall outside the signed run interval");
}

#[test]
fn invalid_signer_entries_and_signatures_from_other_namespaces_fail_closed() {
    for (option, reason) in [
        ("no-touch-required", "no-touch-required option is forbidden"),
        ("cert-authority", "exact principal and direct key"),
    ] {
        let mut fixture = LocalFixture::new();
        fixture.github.signers = Some(
            fixture
                .github
                .signers
                .as_ref()
                .unwrap()
                .replace("namespaces=", &format!("{option},namespaces=")),
        );
        fixture.require_unknown(reason);
    }

    let mut duplicate = LocalFixture::new();
    duplicate.github.signers = Some(duplicate.github.signers.as_ref().unwrap().repeat(2));
    duplicate.require_unknown("distinct and unambiguous");

    let mut shared_key = LocalFixture::new();
    let registered = shared_key.material["signers"].as_str().unwrap();
    shared_key.github.signers = Some(format!(
        "# owner keys\n\n{registered}{}",
        registered.replace("runner-test", "runner-other")
    ));
    shared_key.require_unknown("distinct and unambiguous");

    let mut ambiguous_entry = LocalFixture::new();
    let registered = ambiguous_entry.material["signers"].as_str().unwrap();
    ambiguous_entry.github.signers = Some(format!(
        "{registered}{}",
        registered.replace("runner-test", "runner-*")
    ));
    ambiguous_entry.require_unknown("exact principal and direct key");

    let fixture = LocalFixture::new();
    let mut envelope = fixture.material["attestation"].clone();
    envelope["signature"]["value"] = local_variants()["other_namespace_signature"].clone();
    fixture.write("gate-attestation.json", &envelope);
    fixture.require_unknown("local signature domain mismatch");
}

#[test]
fn gate_identifies_the_invalid_base_registry_line_even_for_another_runner() {
    let mut fixture = LocalFixture::new();
    let registered = fixture.material["signers"].as_str().unwrap().trim_end();
    fixture.github.signers = Some(format!(
        "# owner keys\n\n{registered}\nrunner-other ssh-ed25519 invalid\n"
    ));
    fixture.require_unknown("allowed signers line 4: local runner key type is not hardware backed");
}

#[test]
fn unknown_risk_routes_matching_conditions_to_ci() {
    for (variant, path) in [
        ("risk_only", "src/lib.rs"),
        ("path_and_risk", "src/critical/lib.rs"),
    ] {
        let mut fixture = LocalFixture::new();
        fixture.use_signed_policy(variant);
        fixture.github.files = json!([{"filename":path,"status":"modified"}]);
        let report = fixture.evaluate_at(&NOW);
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert!(report.reason.contains("missing artifact"), "{report:?}");
        assert!(report.local_attestation.is_none());
        assert!(!report.workflows.is_empty());
    }

    let mut fixture = LocalFixture::new();
    fixture.use_signed_policy("path_and_risk");
    let report = fixture.evaluate_at(&NOW);
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
    assert_eq!(
        report.evidence_classes,
        [policy_contracts::TrustClass::LocalRunnerAttested]
    );
}

#[test]
fn workflow_or_action_edits_withhold_readiness_for_local_only_checks() {
    for path in [
        ".github/workflows/ci.yml",
        ".github/actions/setup/action.yml",
    ] {
        let mut fixture = LocalFixture::new();
        fixture.github.files = json!([{"filename":path,"status":"modified"}]);
        let report = fixture.evaluate_at(&NOW);
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert!(
            report.reason.contains("modifies a CI workflow or action"),
            "{report:?}"
        );
        assert!(report.reason.contains(path), "{report:?}");
        assert!(report.local_attestation.is_none());
        assert!(report.workflows.is_empty());
    }
}

#[test]
fn check_system_paths_and_ci_only_labels_use_ci_instead() {
    for (file, labels) in [
        ("tools/checks/runner.rs", json!([])),
        (SIGNERS_PATH, json!([])),
        (PATH, json!([])),
        ("src/lib.rs", json!([{"name":"RUN-CI"}])),
    ] {
        let mut fixture = LocalFixture::new();
        fixture.github.files = json!([{"filename":file,"status":"modified"}]);
        fixture.github.pull["labels"] = labels.clone();
        let report = fixture.evaluate_at(&NOW);
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert!(report.reason.contains("missing artifact"), "{report:?}");
        assert!(report.local_attestation.is_none());

        let mut fixture = LocalFixture::new();
        fixture.github.files = json!([{"filename":file,"status":"modified"}]);
        fixture.github.pull["labels"] = labels;
        fixture.github.native_job(
            "verify",
            native_zip("verify", VERIFY, b"ran verify", 0),
            VERIFY,
        );
        let report = fixture.evaluate_at(&NOW);
        assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
        assert_eq!(
            report.evidence_classes,
            vec![policy_contracts::TrustClass::CiObserved]
        );
        assert!(report.local_attestation.is_none());
    }
}

#[test]
fn base_policy_scopes_light_jobs_and_reviews_remain_advisory() {
    let fixture = Fixture::new();
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
    assert_eq!(report.verdict.exit_code(), 0);
    assert_eq!(fixture.run_reads.get(), 2);
    let value = serde_json::to_value(report).unwrap();
    assert_eq!(value["required_checks"], json!(["extra", "verify"]));
    assert_eq!(
        value["policy_sha256"],
        raw_digest(&serde_json::to_vec(&policy()).unwrap())
            .sha256
            .as_str()
    );
    assert_eq!(
        value["workflows"][".github/workflows/ci.yml"]["run_attempt"],
        2
    );
    assert_eq!(value["workflows"][".github/workflows/ci.yml"]["id"], 1001);
    assert_eq!(value["checks"][0]["kind"], "light");
    assert!(value["checks"][0]["native"].is_null());
    assert_eq!(value["advisory_reviews"][0]["state"], "CHANGES_REQUESTED");
}

#[test]
fn failed_light_job_returns_not_ready_even_if_reviews_are_unavailable() {
    let mut fixture = Fixture::new();
    fixture.reviews = None;
    fixture.ci().jobs[0]["conclusion"] = json!("failure");
    fixture.ci().run["conclusion"] = json!("failure");
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::NotReady, "{report:?}");
    assert_eq!(report.verdict.exit_code(), 2);
    assert!(report.reason.contains("failure"));
    assert!(report.advisory_review_error.is_some());
}

#[test]
fn unsuccessful_light_job_is_unknown_not_failed() {
    for conclusion in ["cancelled", "skipped", "neutral"] {
        let mut fixture = Fixture::new();
        fixture.ci().jobs[0]["conclusion"] = json!(conclusion);
        fixture.ci().run["conclusion"] = json!("failure");
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{conclusion}: {report:?}");
        assert_eq!(report.verdict.exit_code(), 3);
        assert!(
            report
                .reason
                .contains(&format!("required job concluded {conclusion}")),
            "{report:?}"
        );
    }
}

#[test]
fn a_move_during_reading_overrides_an_otherwise_ready_verdict() {
    for branch in ["head", "base"] {
        let mut fixture = Fixture::new();
        let mut changed = fixture.pull.clone();
        changed[branch]["sha"] = json!("c".repeat(40));
        fixture.final_pull = Some(changed);
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert_eq!(report.verdict.exit_code(), 3);
        assert!(report.reason.contains("obsolete evidence"));
    }
}

#[test]
fn missing_policy_or_unreadable_scope_never_returns_ready() {
    let mut fixture = Fixture::new();
    fixture.policy = None;
    assert!(fixture
        .evaluate()
        .reason
        .contains("policy unavailable at base tip"));
    let mut fixture = Fixture::new();
    fixture.pull["labels"] = Value::Null;
    assert_eq!(fixture.evaluate().verdict, Verdict::Unknown);
    let mut fixture = Fixture::new();
    fixture.files = json!([]);
    assert!(fixture
        .evaluate()
        .reason
        .contains("incomplete GitHub collection"));
}

#[test]
fn a_job_carried_forward_in_rerun_is_not_latest_attempt_evidence() {
    let mut fixture = Fixture::new();
    fixture.ci().jobs[0]["started_at"] = json!("2026-11-25T14:54:42Z");
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(report.reason.contains("older attempt"));
}

#[test]
fn a_new_unfinished_run_prevents_fallback_to_a_prior_success() {
    let mut fixture = Fixture::new();
    let mut queued = fixture.ci().run.clone();
    queued["run_attempt"] = json!(1);
    queued["status"] = json!("queued");
    queued["conclusion"] = Value::Null;
    fixture.ci().run = queued;
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(report.reason.contains("no completed conclusion"));
}

#[test]
fn a_new_attempt_during_evaluation_invalidates_completed_evidence() {
    let mut fixture = Fixture::new();
    let mut rerun = fixture.ci().run.clone();
    rerun["run_attempt"] = json!(3);
    rerun["status"] = json!("queued");
    rerun["conclusion"] = Value::Null;
    fixture.ci().final_run = Some(rerun);
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(report.reason.contains("latest run or attempt changed"));
}

#[test]
fn renames_require_checks_for_the_old_and_new_paths() {
    let mut fixture = Fixture::new();
    fixture.files =
        json!([{"filename":"src/lib.rs","status":"renamed","previous_filename":"docs/lib.md"}]);
    let mut docs = fixture.ci().jobs[0].clone();
    docs["id"] = json!(2003);
    docs["name"] = json!("docs");
    fixture.ci().jobs.push(docs);
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
    assert_eq!(
        serde_json::to_value(report).unwrap()["required_checks"],
        json!(["docs", "extra", "verify"])
    );
}

fn native_policy() -> Value {
    let argv = json!({"argv":["verify"],"cwd":"."});
    json!({
        "kind":"native",
        "requirements":{
            "approved_file_digest": raw_digest(b"verify"),
            "observations":[{"id":"unit","accepted_exit_codes":[0],"tests":null}],
            "requirements":[{"id":"process","process_checks":["unit"]}],
            "exemptions":[]
        },
        "bindings":[{"id":"unit","command_digest":canonical_digest(DigestRole::Command,&argv).unwrap(),
            "configuration_digest":canonical_digest(DigestRole::Configuration,&"v1").unwrap(),"parser":null}]
    })
}

#[test]
fn ci_artifacts_use_the_ci_binding_even_with_a_local_override() {
    let local = LocalFixture::new();
    let mut ci = Fixture::new();
    let report = |ci: &mut Fixture, configuration: &str| {
        let mut run = native_manifest("verify", VERIFY, 0, HEAD);
        let configuration_digest =
            canonical_digest(DigestRole::Configuration, &configuration).unwrap();
        run["observations"][0]["configuration_digest"] = json!(configuration_digest);
        ci.ci().artifacts.clear();
        ci.native_job("verify", native_archive(&run, b"ran verify"), VERIFY);
        let policy = ci.policy.as_mut().unwrap();
        policy["local_attestation"] = local.material["policy"]["local_attestation"].clone();
        policy["local_attestation"]["checks"] = json!(["verify"]);
        policy["local_attestation"]["ci_required_labels"] = json!(["ci-only"]);
        policy["policy"]["local_runner_evidence"] =
            local.material["policy"]["policy"]["local_runner_evidence"].clone();
        let source = &mut policy["checks"][0]["source"];
        let mut local_bindings = source["bindings"].clone();
        local_bindings[0]["configuration_digest"] =
            json!(canonical_digest(DigestRole::Configuration, &"local").unwrap());
        source["local_bindings"] = local_bindings;
        ci.pull["labels"] = json!([{"name":"ci-only"}]);
        ci.ci().run["pull_requests"][0] = ci.pull.clone();
        ci.evaluate()
    };

    let valid = report(&mut ci, "v1");
    assert_eq!(valid.verdict, Verdict::Ready, "{valid:?}");
    assert_eq!(
        valid.evidence_classes,
        [policy_contracts::TrustClass::CiObserved]
    );

    contextual::require_native_reason(report(&mut ci, "local"), "BINDING_MISMATCH");
}

#[test]
fn local_bindings_require_a_listed_native_check() {
    let mut native = native_policy();
    native["local_bindings"] = native["bindings"].clone();

    let mut no_local_policy = Fixture::new();
    no_local_policy.policy.as_mut().unwrap()["checks"][0]["source"] = native.clone();
    require_local_policy_error(
        &no_local_policy,
        "local_bindings requires a local check: verify",
    );

    let mut light = Fixture::new();
    light.policy.as_mut().unwrap()["checks"][0]["source"]["local_bindings"] =
        native["local_bindings"].clone();
    require_local_policy_error(&light, "local_bindings requires a native check");
}

#[test]
fn local_bindings_must_cover_the_native_observation_rules() {
    for (replacement, reason) in [
        (Value::Null, "invalid type: null, expected a sequence"),
        (json!([]), "required set is empty or duplicated"),
        (
            json!([{
                "id":"different-observation",
                "command":{"argv":["native-test"],"cwd":"."},
                "configuration":{},
            }]),
            "local_bindings contains a duplicate or undeclared observation ID: different-observation",
        ),
    ] {
        let mut fixture = LocalFixture::new();
        fixture.github.policy.as_mut().unwrap()["checks"][0]["source"]["local_bindings"] =
            replacement;
        require_local_policy_error(&fixture.github, reason);
    }

    let mut fixture = LocalFixture::new();
    let source = &mut fixture.github.policy.as_mut().unwrap()["checks"][0]["source"];
    source["local_bindings"] = source["bindings"].clone();
    let mut other_binding = source["bindings"][0].clone();
    other_binding["id"] = json!("other");
    other_binding["parser"] = Value::Null;
    source["bindings"]
        .as_array_mut()
        .unwrap()
        .push(other_binding);
    source["requirements"]["observations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"other","accepted_exit_codes":[0],"tests":null}));
    source["requirements"]["requirements"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"other-process","process_checks":["other"]}));
    require_local_policy_error(
        &fixture.github,
        "local_bindings is missing required observation other",
    );
}

fn require_local_policy_error(fixture: &Fixture, reason: &str) {
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(report.reason.contains(reason), "{report:?}");
    assert!(report.evidence_classes.is_empty());
    assert!(report.required_checks.is_empty());

    let policy = serde_json::to_vec(fixture.policy.as_ref().unwrap()).unwrap();
    let error = LocalTemplatePolicy::read(&policy)
        .err()
        .expect("attester must refuse the same policy");
    assert!(error.to_string().contains(reason), "{error}");
}

#[test]
fn light_checks_still_accept_legacy_sources_without_a_local_override() {
    #[derive(serde::Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
    enum PreviousLightSource {
        Light,
    }

    for source in [
        json!({"kind":"light"}),
        json!({"kind":"light", "bindings":[], "description":{"local_bindings":null}}),
        json!(["light"]),
    ] {
        assert!(
            serde_json::from_value::<PreviousLightSource>(source.clone()).is_ok(),
            "{source}"
        );
        let mut fixture = Fixture::new();
        fixture.policy.as_mut().unwrap()["checks"][0]["source"] = source;
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
        let policy = serde_json::to_vec(fixture.policy.as_ref().unwrap()).unwrap();
        assert!(LocalTemplatePolicy::read(&policy).unwrap().is_none());
    }
}

#[test]
fn local_override_on_an_out_of_scope_nonlocal_check_is_a_policy_error() {
    let mut fixture = LocalFixture::new();
    let original = fixture.evaluate_at(&NOW);
    assert_eq!(original.verdict, Verdict::Ready, "{original:?}");
    assert_eq!(
        serde_json::to_value(original).unwrap()["required_checks"],
        json!(["verify"])
    );
    let mut source = native_policy();
    source["local_bindings"] = source["bindings"].clone();
    fixture.github.policy.as_mut().unwrap()["checks"][2]["source"] = source;
    require_local_policy_error(
        &fixture.github,
        "local_bindings requires a local check: docs",
    );
}

#[derive(Clone, Copy)]
struct NativeJob {
    workflow: &'static str,
    run: u64,
    artifact: u64,
}

const VERIFY: NativeJob = NativeJob {
    workflow: "ci.yml",
    run: 1001,
    artifact: 3001,
};
const EXTRA: NativeJob = NativeJob {
    workflow: "extra.yml",
    run: 2001,
    artifact: 3002,
};

fn native_zip(id: &str, job: NativeJob, log: &[u8], code: i32) -> Vec<u8> {
    native_zip_at(id, job, log, code, HEAD)
}

fn native_zip_at(id: &str, job: NativeJob, log: &[u8], code: i32, head: &str) -> Vec<u8> {
    native_archive(&native_manifest(id, job, code, head), log)
}

fn native_manifest(id: &str, job: NativeJob, code: i32, head: &str) -> Value {
    let policy = native_policy();
    let checkout = ("owner/repo", head);
    let subject = json!({
        "source": {
            "repository":"owner/repo","head":head,
            "source_set_digest":canonical_digest(DigestRole::SourceSet,&checkout).unwrap(),
            "source_inventory_digest":raw_digest(format!(r#"["owner/repo","{head}"]"#).as_bytes()),
            "scope_definition_digest":canonical_digest(DigestRole::ScopeDefinition,
                &(id, &policy["requirements"], &policy["bindings"])).unwrap()
        },
        "run_id":format!("{}-{id}",job.run),
        "scope_id":id
    });
    json!({
        "schema_version":1,
        "subject":subject,
        "observations":[{
            "id":"unit","execution_id":"unit-execution","subject":subject,
            "command":{"argv":["verify"],"cwd":"."},
            "configuration_digest":policy["bindings"][0]["configuration_digest"],
            "started_at":"2026-11-26T00:08:00Z",
            "completed_at":"2026-11-26T00:08:01Z",
            "observed_at":"2026-11-26T00:08:02Z",
            "completion":{"kind":"exited","code":code}
        }],
        "artifacts":[{"id":"log","path":"command.log","role":"command_log","digest":raw_digest(b"ran verify")}],
        "test_observations":[],"mappings":[],"exclusions":[]
    })
}

fn native_archive(run: &Value, log: &[u8]) -> Vec<u8> {
    native_archive_with_files(run, &[("artifacts/command.log", log)])
}

fn native_archive_with_files(run: &Value, files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut archive = rawzip::ZipArchiveWriter::new(Vec::new());
    let manifest = serde_json::to_vec(run).unwrap();
    for (name, bytes) in
        std::iter::once(("run.json", manifest.as_slice())).chain(files.iter().copied())
    {
        let (mut entry, config) = archive
            .new_file(name)
            .compression_method(rawzip::CompressionMethod::DEFLATE)
            .start()
            .unwrap();
        let encoder =
            flate2::write::DeflateEncoder::new(&mut entry, flate2::Compression::default());
        let mut writer = config.wrap(encoder);
        writer.write_all(bytes).unwrap();
        let (encoder, descriptor) = writer.finish().unwrap();
        encoder.finish().unwrap();
        entry.finish(descriptor).unwrap();
    }
    archive.finish().unwrap()
}

fn shared_native_run(observations: &[(&str, i32)]) -> Value {
    let mut run = native_manifest("verify", VERIFY, 0, HEAD);
    let observation = run["observations"][0].clone();
    run["observations"] = json!(observations
        .iter()
        .map(|&(id, code)| {
            let mut observation = observation.clone();
            observation["id"] = json!(id);
            observation["execution_id"] = json!(format!("{id}-execution"));
            observation["completion"]["code"] = json!(code);
            observation
        })
        .collect::<Vec<_>>());
    run
}

fn shared_native_job(optional_selected: bool, observations: &[(&str, i32)]) -> Fixture {
    let mut fixture = Fixture::new();
    if !optional_selected {
        fixture.pull["labels"] = json!([]);
    }
    let run = shared_native_run(observations);
    let archive = native_archive(&run, b"ran verify");
    fixture.native_job("verify", archive, VERIFY);
    add_optional_native_check(fixture.policy.as_mut().unwrap());
    fixture
}

fn add_optional_native_check(policy: &mut Value) {
    let optional = &mut policy["checks"][2];
    let mut source = native_policy();
    source["artifact_key"] = json!("verify");
    source["requirements"]["requirements"] =
        json!([{"id":"optional-process","process_checks":["lint","format"]}]);
    for field in ["observations", "bindings"] {
        let entries = if field == "observations" {
            &mut source["requirements"][field]
        } else {
            &mut source[field]
        };
        let mut lint = entries[0].clone();
        lint["id"] = json!("lint");
        let mut format = lint.clone();
        format["id"] = json!("format");
        *entries = json!([lint, format]);
    }
    optional["job"] = json!("verify");
    optional["source"] = source;
}

#[test]
fn shared_native_job_uses_the_ci_bindings_of_a_local_member() {
    let local = LocalFixture::new();
    let observations = [("unit", 0), ("lint", 0), ("format", 0)];
    let mut fixture = shared_native_job(true, &observations);
    let policy = fixture.policy.as_mut().unwrap();
    policy["local_attestation"] = local.material["policy"]["local_attestation"].clone();
    policy["local_attestation"]["checks"] = json!(["extra"]);
    policy["policy"]["local_runner_evidence"] =
        local.material["policy"]["policy"]["local_runner_evidence"].clone();
    let source = &mut policy["checks"][2]["source"];
    let mut local_bindings = source["bindings"].clone();
    let local_configuration = canonical_digest(DigestRole::Configuration, &"local only").unwrap();
    local_bindings[0]["configuration_digest"] = json!(local_configuration);
    source["local_bindings"] = local_bindings;

    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
    let evidence = serde_json::to_value(report).unwrap();
    assert_eq!(evidence["required_checks"], json!(["extra", "verify"]));
    assert_eq!(evidence["evidence_classes"], json!(["ci_observed"]));

    let mut run = shared_native_run(&observations);
    run["observations"][1]["configuration_digest"] = json!(local_configuration);
    fixture.ci().artifacts.clear();
    fixture.native_job("verify", native_archive(&run, b"ran verify"), VERIFY);
    contextual::require_native_reason(fixture.evaluate(), "BINDING_MISMATCH");

    fixture.policy.as_mut().unwrap()["local_attestation"]["checks"] = json!(["verify"]);
    require_local_policy_error(&fixture, "local_bindings requires a local check: extra");
}

#[test]
fn selected_native_checks_share_one_job_evaluation() {
    let fixture = shared_native_job(true, &[("unit", 0), ("lint", 0), ("format", 0)]);
    let downloads = Cell::new(0);
    let get = |route: &str| {
        if route.ends_with("/zip") {
            downloads.set(downloads.get() + 1);
        }
        fixture.response(route)
    };
    let report = evaluate(&get, "owner/repo", 42, PATH, &NOW);
    assert_eq!(report.verdict, Verdict::Ready, "{}", report.reason);
    assert_eq!(downloads.get(), 1);
    let report = serde_json::to_value(report).unwrap();
    assert_eq!(report["required_checks"], json!(["extra", "verify"]));
    assert_eq!(report["checks"][0]["check"], "extra");
    assert_eq!(report["checks"][1]["check"], "verify");
    assert_eq!(report["checks"][0]["native"], report["checks"][1]["native"]);
    for check in report["checks"].as_array().unwrap() {
        assert_eq!(check["verdict"], "ready");
        assert_eq!(check["native"]["evaluation"]["status"], "satisfied");
        assert_eq!(
            check["native"]["observations"],
            json!(["unit", "lint", "format"])
        );
    }
}

#[test]
fn shared_native_job_checks_selected_and_observed_members_in_full() {
    let all = [("unit", 0), ("lint", 0), ("format", 0)];
    let required_only = [("unit", 0)];
    let partial_optional = [("unit", 0), ("lint", 0)];
    let other_partial_optional = [("unit", 0), ("format", 0)];
    let missing_required = [("lint", 0), ("format", 0)];
    let failing_optional = [("unit", 0), ("lint", 1), ("format", 0)];
    let unknown_observation = [("unit", 0), ("unapproved", 0)];
    for (selected, observations, verdict, diagnostic, optional_active) in [
        (false, all.as_slice(), Verdict::Ready, None, true),
        (false, required_only.as_slice(), Verdict::Ready, None, false),
        (
            true,
            required_only.as_slice(),
            Verdict::Unknown,
            Some(("MISSING_OBSERVATION", "lint")),
            true,
        ),
        (
            false,
            partial_optional.as_slice(),
            Verdict::Unknown,
            Some(("MISSING_OBSERVATION", "format")),
            true,
        ),
        (
            false,
            other_partial_optional.as_slice(),
            Verdict::Unknown,
            Some(("MISSING_OBSERVATION", "lint")),
            true,
        ),
        (
            false,
            missing_required.as_slice(),
            Verdict::Unknown,
            Some(("MISSING_OBSERVATION", "unit")),
            true,
        ),
        (
            false,
            failing_optional.as_slice(),
            Verdict::NotReady,
            Some(("SCOPE_UNSATISFIED", "lint")),
            true,
        ),
        (
            false,
            unknown_observation.as_slice(),
            Verdict::Unknown,
            Some(("BINDING_MISMATCH", "unapproved")),
            false,
        ),
    ] {
        let fixture = shared_native_job(selected, observations);
        let report = fixture.evaluate();
        assert_eq!(
            report.verdict, verdict,
            "{selected} {observations:?}: {report:?}"
        );
        let report = serde_json::to_value(report).unwrap();
        let checks = report["checks"].as_array().unwrap();
        assert_eq!(checks.len(), if optional_active { 2 } else { 1 });
        assert_eq!(
            checks[0]["check"],
            if selected { "extra" } else { "verify" }
        );
        assert_eq!(checks[0]["verdict"], report["verdict"]);
        if optional_active {
            assert_eq!(
                checks[1]["check"],
                if selected { "verify" } else { "extra" }
            );
            assert_eq!(checks[0]["verdict"], checks[1]["verdict"]);
            assert_eq!(checks[0]["native"], checks[1]["native"]);
        }
        let evaluation = &checks[0]["native"]["evaluation"];
        if let Some((code, id)) = diagnostic {
            assert!(
                evaluation["reasons"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|reason| {
                        reason["code"] == code && reason["location"]["suite_id"] == id
                    }),
                "expected {code} for {id}: {evaluation}"
            );
        } else {
            assert_eq!(evaluation["status"], "satisfied");
            let requirements = evaluation["requirements"].as_array().unwrap();
            let ids = requirements
                .iter()
                .map(|entry| entry["id"].as_str().unwrap())
                .collect::<Vec<_>>();
            if observations == required_only {
                assert_eq!(ids, ["process"]);
            } else {
                assert_eq!(ids, ["process", "optional-process"]);
            }
        }
    }

    let mut standalone = shared_native_job(false, &all);
    standalone.policy.as_mut().unwrap()["checks"][2]["source"] = json!({"kind": LIGHT});
    standalone.policy.as_mut().unwrap()["checks"][2]["job"] = json!("extra");
    let report = standalone.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown);
    let report = serde_json::to_value(report).unwrap();
    assert!(report["checks"][0]["native"]["evaluation"]["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .any(|reason| reason["code"] == "BINDING_MISMATCH"
            && reason["location"]["suite_id"] == "lint"));
}

#[test]
fn shared_native_job_rejects_mismatched_members_before_reading_ci() {
    for (pointer, replacement, reason) in [
        (
            "/source/requirements/observations/0/id",
            json!("unit"),
            "observation ID",
        ),
        (
            "/source/requirements/requirements/0/id",
            json!("process"),
            "requirement ID",
        ),
        (
            "/source/requirements/approved_file_digest",
            json!(raw_digest(b"another approval")),
            "same artifact key and approved file digest",
        ),
        (
            "/source/artifact_key",
            json!("another-key"),
            "same artifact key and approved file digest",
        ),
        (
            "/source",
            json!({"kind": LIGHT}),
            "only share a workflow job between native checks",
        ),
        ("/job", json!("extra"), "duplicate workflow artifact key"),
    ] {
        let mut fixture = shared_native_job(false, &[("unit", 0)]);
        *fixture.policy.as_mut().unwrap()["checks"][2]
            .pointer_mut(pointer)
            .unwrap() = replacement;
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{pointer}: {report:?}");
        assert!(
            report.reason.contains(reason),
            "{pointer}: {}",
            report.reason
        );
        assert!(report.workflows.is_empty(), "{pointer}: {report:?}");
    }
}

fn shared_native_suite_job(optional_selected: bool, observations: &[(&str, i32)]) -> Fixture {
    let mut raw_report: Value = serde_json::from_slice(include_bytes!(
        "../../../policy-report-adapters/tests/fixtures/project-reports/vitest.json"
    ))
    .unwrap();
    raw_report["startTime"] = json!(1_795_651_680_000_u64);
    let bytes = serde_json::to_vec(&raw_report).unwrap();
    let mut fixture = shared_native_job(optional_selected, observations);
    let mut run = shared_native_run(observations);
    if observations.iter().any(|(id, _)| *id == "format") {
        run["artifacts"].as_array_mut().unwrap().push(json!({
            "id":"results","path":"results.json","role":"raw_report","digest":raw_digest(&bytes)
        }));
        fixture.ci().artifacts.clear();
        let archive = native_archive_with_files(
            &run,
            &[
                ("artifacts/command.log", b"ran verify"),
                ("artifacts/results.json", &bytes),
            ],
        );
        fixture.native_job("verify", archive, VERIFY);
    }
    let source = &mut fixture.policy.as_mut().unwrap()["checks"][2]["source"];
    source["requirements"]["observations"][1]["tests"] = json!({
        "minimum_discovered":1, "minimum_executed":1, "minimum_passed":1,
        "maximum_failed":0, "maximum_skipped":0, "maximum_retries":0
    });
    source["requirements"]["requirements"] = json!([
        {"id":"optional-process","process_checks":["lint"]},
        {"id":"coverage","kind":"acceptance_criterion","minimum_executed_tests":1,"suites":["format"]}
    ]);
    source["bindings"][1]["parser"] = json!({"id":"vitest_json","version":"vitest-json-3.2.4/v1"});
    source["reports"] = json!([{"observation_id":"format","artifact_id":"results"}]);
    source["mappings"] = json!([{"requirement_id":"coverage","suite_id":"format"}]);
    fixture
}

#[test]
fn shared_native_job_prepares_claims_for_an_observed_suite() {
    for (observations, selected, verdict, code) in [
        (vec![("unit", 0)], false, Verdict::Ready, None),
        (
            vec![("unit", 0)],
            true,
            Verdict::Unknown,
            Some("MISSING_OBSERVATION"),
        ),
        (
            vec![("unit", 0), ("lint", 0)],
            false,
            Verdict::Unknown,
            Some("MISSING_OBSERVATION"),
        ),
        (
            vec![("unit", 0), ("lint", 0), ("format", 0)],
            false,
            Verdict::Ready,
            None,
        ),
    ] {
        let fixture = shared_native_suite_job(selected, &observations);
        let report = fixture.evaluate();
        assert_eq!(report.verdict, verdict, "{observations:?}: {report:?}");
        let report = serde_json::to_value(report).unwrap();
        let native = &report["checks"][0]["native"];
        if let Some(code) = code {
            assert!(native["evaluation"]["reasons"]
                .as_array()
                .unwrap()
                .iter()
                .any(|reason| {
                    reason["code"] == code && reason["location"]["suite_id"] == "format"
                }));
        } else if observations.len() == 3 {
            assert_eq!(native["import"]["reports"][0]["observation_id"], "format");
            assert_eq!(native["evaluation"]["requirements"][2]["id"], "coverage");
            assert_eq!(
                native["evaluation"]["requirements"][2]["status"],
                "satisfied"
            );
        } else {
            assert_eq!(native["import"]["reports"], json!([]));
        }
    }
}

#[test]
fn shared_native_job_withholds_readiness_for_mistyped_suite_selections() {
    let observations = [("unit", 0), ("lint", 0), ("format", 0)];
    let unapproved = "mapping selection is outside its check";
    let unobserved = "report selection is outside its check";
    for (reports, suites, reason) in [
        (vec!["format"], vec!["format", "mistyped"], unapproved),
        (vec!["format"], vec!["mistyped"], unapproved),
        (vec!["format", "mistyped"], vec!["format"], unobserved),
        (vec!["mistyped"], vec!["format"], unobserved),
        (vec!["mistyped"], vec![], unobserved),
    ] {
        for selected in [false, true] {
            let mut fixture = shared_native_suite_job(selected, &observations);
            let source = &mut fixture.policy.as_mut().unwrap()["checks"][2]["source"];
            source["reports"] = reports
                .iter()
                .map(|id| json!({"observation_id":id,"artifact_id":if *id == "format" { "results" } else { "other" }}))
                .collect();
            source["mappings"] = suites
                .iter()
                .map(|id| json!({"requirement_id":"coverage","suite_id":id}))
                .collect();
            let report = fixture.evaluate();
            assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
            assert!(report.reason.contains(reason), "{report:?}");
            assert!(report.workflows.is_empty(), "{report:?}");
        }
    }
}

#[test]
fn shared_native_job_rejects_cross_member_selections_at_policy_load() {
    for (field, reference, reason) in [
        (
            "/reports/0/observation_id",
            json!("unit"),
            "report selection is outside its check",
        ),
        (
            "/mappings/0/suite_id",
            json!("unit"),
            "mapping selection is outside its check",
        ),
        (
            "/mappings/0/requirement_id",
            json!("process"),
            "mapping selection is outside its check",
        ),
    ] {
        let mut fixture = shared_native_suite_job(false, &[("unit", 0)]);
        let source = &mut fixture.policy.as_mut().unwrap()["checks"][2]["source"];
        *source.pointer_mut(field).unwrap() = reference;
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{field}: {report:?}");
        assert!(report.reason.contains(reason), "{field}: {report:?}");
        assert!(report.workflows.is_empty(), "{field}: {report:?}");
    }
}

#[test]
fn shared_native_job_rejects_cross_member_requirements_when_a_member_participates() {
    let all = [("unit", 0), ("lint", 0), ("format", 0)];
    let unknown_suite = "mapping rule references unknown suite";
    let unknown_process = "process requirement references unknown process check";
    let suite = |id: &str, suites: &str| json!({"id":id,"kind":"acceptance_criterion","minimum_executed_tests":1,"suites":[suites]});
    let mapping = |id: &str, suite: &str| json!([{"requirement_id":id,"suite_id":suite}]);
    for (check, pointer, requirement, mappings, reason) in [
        (
            2,
            "/requirements/requirements/1",
            suite("coverage", "unit"),
            Some(mapping("coverage", "unit")),
            unknown_suite,
        ),
        (
            2,
            "/requirements/requirements/0",
            json!({"id":"optional-process","process_checks":["unit"]}),
            None,
            unknown_process,
        ),
        (
            0,
            "/requirements/requirements/0",
            suite("borrowed", "format"),
            Some(mapping("borrowed", "format")),
            unknown_suite,
        ),
    ] {
        for (selected, observations) in [
            (false, all.as_slice()),
            (true, all.as_slice()),
            (true, &all[..1]),
            (false, &all[..1]),
        ] {
            let mut fixture = shared_native_suite_job(selected, observations);
            let source = &mut fixture.policy.as_mut().unwrap()["checks"][check]["source"];
            *source.pointer_mut(pointer).unwrap() = requirement.clone();
            if let Some(mappings) = &mappings {
                source["mappings"] = mappings.clone();
            }
            let label = format!("{check} {pointer} {selected} {observations:?}");
            let report = fixture.evaluate();
            if check == 2 && !selected && observations.len() == 1 {
                assert_eq!(report.verdict, Verdict::Ready, "{label}: {report:?}");
                continue;
            }
            assert_eq!(report.verdict, Verdict::Unknown, "{label}: {report:?}");
            assert!(report.reason.contains(reason), "{label}: {report:?}");
            assert!(!report.workflows.is_empty(), "{label}: {report:?}");
            let report = serde_json::to_value(report).unwrap();
            let native = &report["checks"][0]["native"];
            assert!(native["artifact"].is_object(), "{label}: {report}");
            assert!(native["evaluation"].is_null(), "{label}: {report}");
        }
    }
}

#[test]
fn activating_an_optional_member_never_exempts_a_selected_member() {
    for (observations, verdict, code) in [
        (vec![("unit", 1)], Verdict::NotReady, "SCOPE_UNSATISFIED"),
        (
            vec![("unit", 1), ("lint", 0), ("format", 0)],
            Verdict::NotReady,
            "SCOPE_UNSATISFIED",
        ),
        (
            vec![("lint", 0), ("format", 0)],
            Verdict::Unknown,
            "MISSING_OBSERVATION",
        ),
    ] {
        let exemptions =
            json!([{"id":"approved-omission","scope":"unit","reason":"excluded coverage notes"}]);
        let mut fixture = shared_native_job(false, &observations);
        let mut run = shared_native_run(&observations);
        if observations.contains(&("lint", 0)) {
            run["exclusions"] = exemptions.clone();
        }
        fixture.ci().artifacts.clear();
        let archive = native_archive(&run, b"ran verify");
        fixture.native_job("verify", archive, VERIFY);
        fixture.policy.as_mut().unwrap()["checks"][2]["source"]["requirements"]["exemptions"] =
            exemptions;
        let report = fixture.evaluate();
        assert_eq!(report.verdict, verdict, "{observations:?}: {report:?}");
        let report = serde_json::to_value(report).unwrap();
        let evaluation = &report["checks"][0]["native"]["evaluation"];
        assert_eq!(evaluation["exclusions"], run["exclusions"]);
        assert!(evaluation["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == code && reason["location"]["suite_id"] == "unit"));
    }
}

#[test]
fn merge_preserves_same_named_sensors_across_jobs_and_runs() {
    let mut fixture = Fixture::new();
    let mut run = fixture.ci().run.clone();
    run["id"] = json!(EXTRA.run);
    run["workflow_id"] = json!(78);
    run["path"] = json!(".github/workflows/extra.yml");
    let mut job = fixture.ci().jobs.pop().unwrap();
    job["run_id"] = json!(EXTRA.run);
    fixture.workflows.insert(
        EXTRA.workflow.into(),
        Workflow {
            run,
            listing: vec![],
            jobs: vec![job],
            artifacts: vec![],
            final_run: None,
        },
    );
    fixture.native_job(
        "verify",
        native_zip("verify", VERIFY, b"ran verify", 0),
        VERIFY,
    );
    fixture.native_job("extra", native_zip("extra", EXTRA, b"ran verify", 9), EXTRA);
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::NotReady, "{report:?}");
    assert_eq!(report.reason, "extra: verified native scope did not pass");
    let value = serde_json::to_value(report).unwrap();
    assert_eq!(value["workflows"].as_object().unwrap().len(), 2);
    for check in value["checks"].as_array().unwrap() {
        assert_eq!(check["kind"], "native_run_v1");
        assert_eq!(check["native"]["observations"], json!(["unit"]));
        match check["check"].as_str() {
            Some("extra") => {
                assert_eq!(check["native"]["evaluation"]["status"], "non_pass");
                assert_eq!(
                    check["native"]["evaluation"]["subject"]["run_id"],
                    "2001-extra"
                );
            }
            Some("verify") => {
                assert_eq!(check["native"]["evaluation"]["status"], "satisfied");
                assert_eq!(
                    check["native"]["evaluation"]["subject"]["run_id"],
                    "1001-verify"
                );
            }
            other => panic!("unexpected check {other:?}"),
        }
        assert_eq!(check["native"]["import"]["issues"], json!([]));
    }
    assert_ne!(
        value["checks"][0]["native"]["evaluation"]["subject"]["run_id"],
        value["checks"][1]["native"]["evaluation"]["subject"]["run_id"]
    );
}

#[test]
fn rejects_multiple_pr_links_even_on_a_skipped_candidate() {
    for skipped in [false, true] {
        let mut fixture = Fixture::new();
        let run = if skipped {
            &mut fixture.ci().listing[0]
        } else {
            &mut fixture.ci().run
        };
        let mut sibling = run["pull_requests"][0].clone();
        sibling["id"] = json!(56);
        sibling["number"] = json!(43);
        sibling["base"]["ref"] = json!("release");
        run["pull_requests"].as_array_mut().unwrap().push(sibling);
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown);
        assert!(
            report.reason.contains("multiple pull requests"),
            "{}",
            report.reason
        );
    }
}

#[test]
fn rejects_an_open_sibling_even_when_the_run_has_one_link() {
    let fixture = Fixture::new();
    let get = |route: &str| {
        if route.contains("/pulls?state=open") {
            let mut sibling = fixture.pull.clone();
            sibling["id"] = json!(56);
            sibling["number"] = json!(43);
            return Ok(serde_json::to_vec(&json!([fixture.pull, sibling]))?);
        }
        fixture.response(route)
    };
    let report = evaluate(&get, "owner/repo", 42, PATH, &NOW);
    assert_eq!(report.verdict, Verdict::Unknown);
    assert!(report.reason.contains("multiple open pull requests"));
}

#[test]
fn policy_uses_the_base_branch_tip_even_when_pr_base_sha_is_stale() {
    let mut fixture = Fixture::new();
    fixture.base_tip["object"]["sha"] = json!(NEW_BASE);
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Ready, "{}", report.reason);
    let value = serde_json::to_value(report).unwrap();
    assert_eq!(value["pull"]["base"]["sha"], BASE);
    assert_eq!(value["base_tip"], NEW_BASE);
    assert_eq!(value["final_base_tip"], NEW_BASE);
}

#[test]
fn a_base_tip_move_invalidates_an_unchanged_pr_snapshot() {
    let mut fixture = Fixture::new();
    let mut moved = fixture.base_tip.clone();
    moved["object"]["sha"] = json!(NEW_BASE);
    fixture.final_base_tip = Some(moved);
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown);
    assert!(report.reason.contains("base branch tip changed"));
    let value = serde_json::to_value(report).unwrap();
    assert_eq!(value["pull"], value["final_pull"]);
    assert_eq!(value["base_tip"], BASE);
    assert_eq!(value["final_base_tip"], NEW_BASE);
}

#[test]
fn reads_the_second_page_of_pr_files_before_accepting_evidence() {
    let mut fixture = Fixture::new();
    fixture.pull["changed_files"] = json!(101);
    fixture.files = json!((0..100)
        .map(|id| json!({"filename":format!("src/file-{id}.rs"),"status":"modified"}))
        .collect::<Vec<_>>());
    let get = |route: &str| {
        if route.ends_with("/pulls/42/files?per_page=100&page=2") {
            return Ok(
                br#"[{"filename":".github/actions/check/action.yml","status":"added"}]"#.to_vec(),
            );
        }
        fixture.response(route)
    };
    let report = evaluate(&get, "owner/repo", 42, PATH, &NOW);
    assert_eq!(report.verdict, Verdict::Unknown);
    assert!(report.reason.contains(".github/actions/check/action.yml"));
    assert_eq!(report.changed_paths.unwrap().len(), 101);
}

#[test]
fn rejects_a_total_count_change_between_job_pages() {
    let fixture = Fixture::new();
    let get = |route: &str| {
        if let Some(page) = route.split("/attempts/2/jobs?per_page=100&page=").nth(1) {
            let jobs = if page == "1" {
                (0..100)
                    .map(|id| {
                        let mut job = recorded()["job"].clone();
                        job["id"] = json!(2001 + id);
                        job
                    })
                    .collect::<Vec<_>>()
            } else {
                vec![]
            };
            let total = if page == "1" { 101 } else { 100 };
            return Ok(serde_json::to_vec(
                &json!({"total_count":total,"jobs":jobs}),
            )?);
        }
        fixture.response(route)
    };
    let report = evaluate(&get, "owner/repo", 42, PATH, &NOW);
    assert_eq!(report.verdict, Verdict::Unknown);
    assert!(report
        .reason
        .contains("GitHub collection changed while reading"));
}

#[test]
fn protected_producer_changes_withhold_readiness() {
    let protected = "tools/evidence/recorder.rs";
    let other = "tools/support/recorder.rs";
    for change in [
        json!({"filename":protected,"status":"added"}),
        json!({"filename":protected,"status":"modified"}),
        json!({"filename":protected,"status":"removed"}),
        json!({"filename":other,"status":"renamed","previous_filename":protected}),
        json!({"filename":protected,"status":"renamed","previous_filename":other}),
    ] {
        let mut fixture = Fixture::new();
        fixture.policy.as_mut().unwrap()["protected_producer_paths"] = json!(["tools/evidence/**"]);
        let status = change["status"].clone();
        fixture.files = json!([change]);

        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{status}: {report:?}");
        assert_eq!(
            report.reason,
            "PR modifies a protected evidence producer path: tools/evidence/recorder.rs",
            "{status}"
        );
        assert!(report.workflows.is_empty());
    }
}

#[test]
fn protected_producer_paths_ignore_case() {
    for (pattern, path) in [
        ("tools/evidence/recorder.rs", "Tools/EVIDENCE/Recorder.rs"),
        (
            "tools/evidence/**/record-*.rs",
            "TOOLS/Evidence/lib/Record-CI.RS",
        ),
        ("Tools/Evidence/*.RS", "tools/evidence/recorder.rs"),
        ("tools/checks/run.sh", "tools/chec\u{212a}\u{017f}/run.sh"),
        ("tools/filter/run.sh", "tools/\u{fb01}lter/run.sh"),
        ("tools/ss/run.sh", "tools/\u{00df}/run.sh"),
        ("tools/ss/run.sh", "tools/\u{1e9e}/run.sh"),
        ("tools/ff/run.sh", "tools/\u{fb00}/run.sh"),
        ("tools/fl/run.sh", "tools/\u{fb02}/run.sh"),
        ("tools/ffi/run.sh", "tools/\u{fb03}/run.sh"),
        ("tools/ffl/run.sh", "tools/\u{fb04}/run.sh"),
        ("tools/st/run.sh", "tools/\u{fb05}/run.sh"),
        ("tools/st/run.sh", "tools/\u{fb06}/run.sh"),
        (".github/workflows/*.yml", ".github/work\u{fb02}ows/ci.yml"),
    ] {
        let mut fixture = Fixture::new();
        fixture.policy.as_mut().unwrap()["protected_producer_paths"] = json!([pattern]);
        fixture.files = json!([{"filename":path,"status":"added"}]);

        let report = fixture.evaluate();
        assert_eq!(
            report.verdict,
            Verdict::Unknown,
            "{pattern}, {path}: {report:?}"
        );
        assert_eq!(
            report.reason,
            format!("PR modifies a protected evidence producer path: {path}")
        );
        assert_eq!(report.changed_paths, Some(vec![path.to_owned()]));
        assert!(report.workflows.is_empty());
    }
}

#[test]
fn protected_producer_renames_ignore_case_in_both_directions() {
    let protected = "Tools/Evidence/Recorder.rs";
    let unrelated = "src/lib.rs";
    for (filename, previous) in [(protected, unrelated), (unrelated, protected)] {
        let mut fixture = Fixture::new();
        fixture.policy.as_mut().unwrap()["protected_producer_paths"] = json!(["tools/evidence/**"]);
        fixture.files =
            json!([{"filename":filename,"status":"renamed","previous_filename":previous}]);

        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert_eq!(
            report.reason,
            format!("PR modifies a protected evidence producer path: {protected}")
        );
        assert!(report.workflows.is_empty());
    }
}

#[test]
fn directory_case_variants_withhold_readiness_for_every_change_side() {
    let unrelated = "src/lib.rs";
    for (pattern, path, reason) in [
        (
            "tools/evidence/recorder.rs",
            "tool\u{017f}",
            "protected evidence producer path",
        ),
        (
            "tools/evidence/recorder.rs",
            "Tools/Evidence",
            "protected evidence producer path",
        ),
        (
            "tools/evidence/**",
            "toolS",
            "protected evidence producer path",
        ),
        (
            "tools/evidence/**",
            "tools/Evidence",
            "protected evidence producer path",
        ),
        (
            "Tools/evidence-*/run.sh",
            "tools",
            "protected evidence producer path",
        ),
        ("tools/evidence/**", ".GITHUB", "CI workflow or action"),
        (
            "tools/evidence/**",
            ".github/work\u{fb02}ows",
            "CI workflow or action",
        ),
        (
            "tools/evidence/**",
            ".github/action\u{017f}",
            "CI workflow or action",
        ),
    ] {
        for change in [
            json!({"filename":path,"status":"added"}),
            json!({"filename":path,"status":"modified"}),
            json!({"filename":path,"status":"renamed","previous_filename":unrelated}),
            json!({"filename":unrelated,"status":"renamed","previous_filename":path}),
        ] {
            let mut fixture = Fixture::new();
            fixture.policy.as_mut().unwrap()["protected_producer_paths"] = json!([pattern]);
            fixture.files = json!([change]);

            let report = fixture.evaluate();
            assert_eq!(report.verdict, Verdict::Unknown, "{change}: {report:?}");
            assert!(report.reason.contains(reason), "{change}: {report:?}");
            assert!(report.reason.ends_with(&format!(": {path}")), "{report:?}");
            assert!(report.workflows.is_empty());
        }
    }
}

#[test]
fn case_insensitive_change_guards_preserve_path_boundaries() {
    for (pattern, path) in [
        ("tools/evidence/**", "Tools/Evidence-Extra/Recorder.rs"),
        ("tools/evidence/**", ".GitHub/Workflows-Extra/ci.yml"),
        ("tools/evidence/**", "toolSet"),
        ("tools/evidence/**", "Tools/Evidences"),
        ("tools/evidence/recorder.rs", "Tools/Evi"),
        ("tools/evidence/**", ".githubs"),
        ("tools/evidence/**", ".GitHub/Action"),
        ("tools/evidence/**", ".GitHub/Workflows2"),
        ("tools/evidence/**", ".GitHub/CODEOWNERS"),
        ("tools/evidence-*/lib/run.sh", "tools/evidence-ci"),
        ("**/recorder.rs", "Tools"),
        ("*/recorder.rs", "Tools"),
    ] {
        let mut fixture = Fixture::new();
        fixture.policy.as_mut().unwrap()["protected_producer_paths"] = json!([pattern]);
        fixture.files = json!([{"filename":path,"status":"added"}]);

        let report = fixture.evaluate();
        assert_eq!(
            report.verdict,
            Verdict::Ready,
            "{pattern}, {path}: {report:?}"
        );
    }
}

#[test]
fn invalid_protected_producer_glob_keeps_its_original_case_in_the_error() {
    let mut fixture = Fixture::new();
    fixture.policy.as_mut().unwrap()["protected_producer_paths"] = json!(["Tools/[ABC].rs"]);

    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert_eq!(
        report.reason,
        "invalid gate policy protected_producer_paths: sensor condition contains an invalid glob: Tools/[ABC].rs"
    );
}

#[test]
fn nonmatching_producer_paths_preserve_check_verdicts() {
    for (protected, path) in [
        (None, "tools/evidence/recorder.rs"),
        (
            Some("tools/evidence/**"),
            "tools/evidence-extra/recorder.rs",
        ),
        (
            Some("tools/*/recorder.rs"),
            "tools/nested/evidence/recorder.rs",
        ),
    ] {
        for (conclusion, verdict) in [
            ("success", Verdict::Ready),
            ("failure", Verdict::NotReady),
            ("cancelled", Verdict::Unknown),
        ] {
            let mut fixture = Fixture::new();
            if let Some(pattern) = protected {
                fixture.policy.as_mut().unwrap()["protected_producer_paths"] = json!([pattern]);
            }
            fixture.files = json!([{"filename":path,"status":"modified"}]);
            fixture.ci().jobs[0]["conclusion"] = json!(conclusion);
            fixture.ci().run["conclusion"] = json!(conclusion);

            let report = fixture.evaluate();
            assert_eq!(report.verdict, verdict, "{protected:?}, {path}: {report:?}");
        }
    }
}

#[test]
fn invalid_protected_producer_paths_are_policy_errors() {
    for (value, expected) in [
        (json!([]), "protected_producer_paths must not be empty"),
        (json!(null), "invalid type: null"),
        (json!(["src/**", "tools/[abc].rs"]), "tools/[abc].rs"),
    ] {
        let mut fixture = Fixture::new();
        fixture.policy.as_mut().unwrap()["protected_producer_paths"] = value;
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert!(report.reason.contains("invalid gate policy"), "{report:?}");
        assert!(report.reason.contains(expected), "{report:?}");
        assert!(report.workflows.is_empty());
    }
}

#[test]
fn a_pr_cannot_replace_the_base_producer_path_list() {
    let mut fixture = Fixture::new();
    let protected = "tools/evidence/recorder.rs";
    fixture.policy.as_mut().unwrap()["protected_producer_paths"] = json!([protected]);
    fixture.pull["changed_files"] = json!(3);
    fixture.files = json!([
        {"filename":PATH,"status":"modified"},
        {"filename":protected,"status":"modified"},
        {"filename":".github/workflows/other.yaml","status":"modified"},
    ]);
    let mut head_policy = policy();
    head_policy["protected_producer_paths"] = json!(["tools/unrelated/**"]);
    let head_route = format!("/repos/owner/repo/contents/{PATH}?ref={HEAD}");
    let head_policy_read = Cell::new(false);
    let get = |route: &str| {
        if route == head_route {
            head_policy_read.set(true);
            return Ok(serde_json::to_vec(&json!({
                "type":"file","encoding":"base64","path":PATH,
                "content":STANDARD.encode(serde_json::to_vec(&head_policy)?)
            }))?);
        }
        fixture.response(route)
    };

    let report = evaluate(&get, "owner/repo", 42, PATH, &NOW);
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert_eq!(
        report.reason,
        "PR modifies a protected evidence producer path: tools/evidence/recorder.rs"
    );
    assert!(!head_policy_read.get());
}

#[test]
fn workflow_and_action_change_guards_ignore_case() {
    for path in [
        ".GitHub/Workflows/ci.yml",
        ".github/Actions/check/action.yml",
        ".github/wor\u{212a}flow\u{017f}/ci.yml",
        ".github/work\u{fb02}ows/ci.yml",
        ".GitHub",
        ".github/work\u{fb02}ows",
        ".github/Workflow\u{017f}",
        ".github/action\u{017f}",
    ] {
        let mut fixture = Fixture::new();
        fixture.files =
            json!([{"filename":"src/lib.rs","status":"renamed","previous_filename":path}]);

        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{path}: {report:?}");
        assert_eq!(
            report.reason,
            format!(
                "PR modifies a CI workflow or action, so its evidence cannot be trusted: {path}"
            )
        );
        assert!(report.workflows.is_empty());
    }
}

#[test]
fn workflow_and_action_changes_cannot_supply_required_evidence() {
    for path in [
        ".github/workflows/ci.yml",
        ".github/workflows/other.yaml",
        ".github/actions/check/action.yml",
    ] {
        let mut fixture = Fixture::new();
        fixture.files =
            json!([{"filename":"src/lib.rs","status":"renamed","previous_filename":path}]);
        let get = |route: &str| {
            assert!(!route.contains("/actions/"), "unexpected read: {route}");
            fixture.response(route)
        };
        let report = evaluate(&get, "owner/repo", 42, PATH, &NOW);
        assert_eq!(report.verdict, Verdict::Unknown);
        assert!(
            report.reason.contains(&format!(
                "PR modifies a CI workflow or action, so its evidence cannot be trusted: {path}"
            )),
            "{}",
            report.reason
        );
    }
}

#[test]
fn only_open_pull_requests_are_evaluated_and_closure_invalidates_evidence() {
    for merged in [false, true] {
        let mut fixture = Fixture::new();
        fixture.pull["state"] = json!("closed");
        fixture.pull["merged"] = json!(merged);
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown);
        assert!(report.reason.contains("not open"), "{}", report.reason);
    }
    let mut fixture = Fixture::new();
    let mut closed = fixture.pull.clone();
    closed["state"] = json!("closed");
    fixture.final_pull = Some(closed);
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown);
    assert!(report.reason.contains("obsolete"), "{}", report.reason);
}

#[test]
fn synthetic_checkout_must_match_the_pr_head_tree() {
    let mut fixture = Fixture::new();
    fixture.commits = BTreeMap::from([
        (
            HEAD.into(),
            json!({"sha":HEAD,"tree":{"sha":"d".repeat(40)},"parents":[]}),
        ),
        (
            MERGE.into(),
            json!({"sha":MERGE,"tree":{"sha":"d".repeat(40)},"parents":[{"sha":BASE},{"sha":HEAD}]}),
        ),
    ]);
    fixture.native_job(
        "verify",
        native_zip_at("verify", VERIFY, b"ran verify", 0, MERGE),
        VERIFY,
    );
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
    fixture.commits.get_mut(MERGE).unwrap()["tree"]["sha"] = json!("e".repeat(40));
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    assert!(report.reason.contains("does not match the PR head"));
}

#[test]
fn missing_expired_and_conflicting_artifacts_fail_closed() {
    let with_native = || {
        let mut fixture = Fixture::new();
        fixture.native_job(
            "verify",
            native_zip("verify", VERIFY, b"ran verify", 0),
            VERIFY,
        );
        fixture
    };
    let mut fixture = with_native();
    fixture.ci().artifacts[0]["created_at"] = json!("2026-11-25T14:57:00Z");
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown);
    assert!(report.reason.contains("missing artifact native-run-verify"));

    let mut fixture = with_native();
    fixture.ci().artifacts[0]["expired"] = json!(true);
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown);
    assert!(report.reason.contains("expired"));

    let mut fixture = with_native();
    let mut duplicate = fixture.ci().artifacts[0].clone();
    duplicate["id"] = json!(3003);
    fixture.ci().artifacts.push(duplicate);
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown);
    assert!(report.reason.contains("conflicting duplicate"));
}

#[test]
fn failed_native_job_without_artifact_is_not_ready() {
    for (conclusion, verdict, reason) in [
        (
            "failure",
            Verdict::NotReady,
            "required job concluded failure",
        ),
        (
            "timed_out",
            Verdict::NotReady,
            "required job concluded timed_out",
        ),
        (
            "cancelled",
            Verdict::Unknown,
            "required job concluded cancelled",
        ),
    ] {
        let mut fixture = Fixture::new();
        fixture.native_job(
            "verify",
            native_zip("verify", VERIFY, b"ran verify", 0),
            VERIFY,
        );
        fixture.ci().artifacts.clear();
        let job = fixture
            .ci()
            .jobs
            .iter_mut()
            .find(|job| job["name"] == "verify")
            .unwrap();
        job["conclusion"] = json!(conclusion);
        fixture.ci().run["conclusion"] = json!("failure");
        let get = |route: &str| {
            assert!(!route.contains("/artifacts"), "unexpected read: {route}");
            fixture.response(route)
        };
        let report = evaluate(&get, "owner/repo", 42, PATH, &NOW);
        assert_eq!(report.verdict, verdict, "{conclusion}: {report:?}");
        assert!(report.reason.contains(reason), "{report:?}");
    }
}

#[test]
fn unsuccessful_native_job_with_valid_artifact_is_unknown() {
    for conclusion in ["cancelled", "skipped", "neutral"] {
        let mut fixture = Fixture::new();
        fixture.native_job(
            "verify",
            native_zip("verify", VERIFY, b"ran verify", 0),
            VERIFY,
        );
        fixture.ci().jobs[0]["conclusion"] = json!(conclusion);

        let get = |route: &str| {
            assert!(!route.contains("/artifacts"), "unexpected read: {route}");
            fixture.response(route)
        };
        let report = evaluate(&get, "owner/repo", 42, PATH, &NOW);
        assert_eq!(report.verdict, Verdict::Unknown, "{conclusion}: {report:?}");
        assert!(report.reason.contains(conclusion), "{report:?}");
    }
}

#[test]
fn native_importer_rejects_inconsistent_raw_bytes_and_verifier_reports_nonpass() {
    let mut fixture = Fixture::new();
    fixture.native_job(
        "verify",
        native_zip("verify", VERIFY, b"other bytes", 0),
        VERIFY,
    );
    let report = fixture.evaluate();
    assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
    let json = serde_json::to_string(&report).unwrap();
    assert!(json.contains("raw SHA-256 mismatch"));

    fixture.ci().artifacts.clear();
    fixture.native_job(
        "verify",
        native_zip("verify", VERIFY, b"ran verify", 9),
        VERIFY,
    );
    assert_eq!(fixture.evaluate().verdict, Verdict::NotReady);
}

// Policy-kernel's own gate policy must stay valid for the gate parser and the v5
// scope resolver, and every job it names must exist in a PR-triggered workflow.
#[test]
fn own_gate_policy_scopes_jobs_present_in_pull_request_workflows() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let settings: GatePolicy =
        serde_json::from_slice(&std::fs::read(root.join(PATH)).unwrap()).unwrap();
    settings.validate().unwrap();
    let profile = scope_profile(&settings.checks);
    let scope = |labels: &[&str]| {
        let labels: Vec<_> = labels.iter().map(ToString::to_string).collect();
        resolve_required_scope(&settings.policy, &profile, &["README.md".into()], &labels)
            .unwrap()
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(scope(&[]), ["verify"]);
    assert_eq!(scope(&["run-ci"]), ["knowledge-graph", "verify"]);

    for check in &settings.checks {
        let source = std::fs::read_to_string(root.join(&check.workflow)).unwrap();
        let workflow = YamlLoader::load_from_str(&source).unwrap().remove(0);
        let on_pull_request = workflow["on"]
            .as_hash()
            .is_some_and(|events| events.contains_key(&Yaml::String("pull_request".into())));
        assert!(
            on_pull_request,
            "{} lacks a pull_request trigger",
            check.workflow
        );
        let jobs = workflow["jobs"].as_hash().unwrap();
        let names: Vec<_> = jobs
            .iter()
            .map(|(key, job)| job["name"].as_str().or(key.as_str()).unwrap())
            .collect();
        assert!(
            names.contains(&check.job.as_str()),
            "{} has no job named {:?}: {names:?}",
            check.workflow,
            check.job
        );
    }
}

#[test]
fn own_gate_policy_withholds_readiness_for_producer_inputs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let policy: Value = serde_json::from_slice(&fs::read(root.join(PATH)).unwrap()).unwrap();

    for path in [
        ".cargo/config.toml",
        ".cargo/config",
        ".cargo/audit.toml",
        ".cargo/deny.toml",
        ".clippy.toml",
        ".deny.toml",
        "crates/policy-core/Cargo.toml",
        "crates/policy-core/clippy.toml",
        "crates/policy-core/.clippy.toml",
        "rustfmt.toml",
        ".rustfmt.toml",
        "crates/policy-core/rustfmt.toml",
        "crates/policy-core/.rustfmt.toml",
        ".gitignore",
        "schemas/.gitignore",
        "schemas/v1/.gitignore",
        "rust-toolchain.toml",
        "rust-toolchain",
        "Cargo.lock",
        "xtask/src/main.rs",
    ] {
        let mut fixture = Fixture::new();
        fixture.policy = Some(policy.clone());
        fixture.pull["changed_files"] = json!(1);
        fixture.pull["labels"] = json!([{"name":"run-ci"}]);
        fixture.files = json!([{"filename":path,"status":"modified"}]);

        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{path}");
        assert_eq!(
            report.reason,
            format!("PR modifies a protected evidence producer path: {path}")
        );
        assert_eq!(fixture.run_reads.get(), 0, "{path}");
    }
}

// Intent: "Require the base branch tip" in docs/integrations/ci-gate.md.
fn base_tip_fixture(comparison: &str) -> Fixture {
    let mut fixture = Fixture::new();
    fixture.policy.as_mut().unwrap()["require_base_tip"] = json!(true);
    fixture.compare = Some(recorded()[comparison].clone());
    fixture
}

#[test]
fn a_head_without_the_required_base_tip_is_not_ready_before_ci_is_read() {
    // A workflow edit is otherwise unknown; a stale head stays not ready.
    for file in ["src/lib.rs", ".github/workflows/ci.yml"] {
        let mut fixture = base_tip_fixture("compare_behind");
        fixture.files = json!([{"filename":file,"status":"modified"}]);
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::NotReady, "{report:?}");
        assert_eq!(report.verdict.exit_code(), 2);
        assert_eq!(
            report.line(&report.reason),
            format!("not ready: PR head does not contain the base branch tip {BASE} (behind by 2); update the branch")
        );
        assert!(report.checks.is_empty());
        assert!(report.evidence_classes.is_empty());
        assert_eq!(fixture.run_reads.get(), 0);
    }
}

#[test]
fn another_open_pr_on_the_head_branch_keeps_a_stale_head_not_ready() {
    let fixture = base_tip_fixture("compare_behind");
    let get = |route: &str| {
        if route.contains("/pulls?state=open") {
            let mut sibling = fixture.pull.clone();
            sibling["id"] = json!(56);
            sibling["number"] = json!(43);
            return Ok(serde_json::to_vec(&json!([fixture.pull, sibling]))?);
        }
        fixture.response(route)
    };
    let report = evaluate(&get, "owner/repo", 42, PATH, &NOW);
    assert_eq!(report.verdict, Verdict::NotReady, "{report:?}");
    assert!(report.final_pull.is_some() && report.final_base_tip.is_some());
}

#[test]
fn a_head_containing_the_required_base_tip_keeps_the_check_verdict() {
    for (conclusion, verdict) in [
        ("success", Verdict::Ready),
        ("failure", Verdict::NotReady),
        ("cancelled", Verdict::Unknown),
    ] {
        let mut fixture = base_tip_fixture("compare_current");
        fixture.ci().jobs[0]["conclusion"] = json!(conclusion);
        let report = fixture.evaluate();
        assert_eq!(report.verdict, verdict, "{report:?}");
        assert_eq!(report.checks.len(), 2, "{report:?}");
    }
}

#[test]
fn a_stale_head_passes_when_the_policy_leaves_the_base_tip_requirement_off() {
    for setting in [None, Some(false)] {
        let mut fixture = base_tip_fixture("compare_behind");
        let policy = fixture.policy.as_mut().unwrap().as_object_mut().unwrap();
        match setting {
            Some(value) => policy.insert("require_base_tip".into(), json!(value)),
            None => policy.remove("require_base_tip"),
        };
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Ready, "{report:?}");
    }
}

#[test]
fn an_unconfirmed_base_comparison_is_unknown() {
    let mut other_base = recorded()["compare_current"].clone();
    other_base["base_commit"]["sha"] = json!(NEW_BASE);
    let mut contradicts_count = recorded()["compare_current"].clone();
    contradicts_count["behind_by"] = json!(2);
    let mut contradicts_merge_base = recorded()["compare_behind"].clone();
    contradicts_merge_base["behind_by"] = json!(0);
    for comparison in [
        None,
        Some(other_base),
        Some(contradicts_count),
        Some(contradicts_merge_base),
    ] {
        let mut fixture = base_tip_fixture("compare_current");
        fixture.compare = comparison;
        let report = fixture.evaluate();
        assert_eq!(report.verdict, Verdict::Unknown, "{report:?}");
        assert!(report.checks.is_empty(), "{report:?}");
    }
}
