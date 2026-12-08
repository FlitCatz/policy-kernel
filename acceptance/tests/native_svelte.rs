//! SvelteKit consumer acceptance on both supported paths: the project-owned
//! schema-4 profile and Native Contracts v1. Only the installer test runs by default.
use policy_bootstrap::{apply, plan, Installation, Operation, Request, UserProfile};
use policy_contracts::{
    ArtifactDigest, ExecutionId, SensorId, SensorStatus, TrustClass, UtcTimestamp,
};
use policy_core::canonical_sha256;
use policy_native_contracts::*;
use policy_native_importer::{
    import_run, populate_claims, raw_digest, ExpectedIdentity, MappingSelection, ReportSelection,
};
use project_verification::{bytes_digest, parse_profile, RunRequest};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const PROFILE: &str = "project-profile.json";

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("examples/svelte-kit")
}

fn process(root: &Path, argv: &[&str]) -> std::process::Output {
    Command::new(argv[0])
        .args(&argv[1..])
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Svelte fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
        .env("GIT_COMMITTER_NAME", "Svelte fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
        .output()
        .unwrap()
}

fn command(root: &Path, argv: &[&str]) -> Vec<u8> {
    let output = process(root, argv);
    assert!(
        output.status.success(),
        "{argv:?}\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn commit(root: &Path, label: &str) {
    command(root, &["git", "add", "--all"]);
    command(root, &["git", "commit", "--quiet", "-m", label]);
}

fn head(root: &Path) -> String {
    String::from_utf8(command(root, &["git", "rev-parse", "HEAD"]))
        .unwrap()
        .trim()
        .to_owned()
}

fn source_files(root: &Path) -> Vec<ArtifactDigest> {
    let listing = String::from_utf8(command(root, &["git", "ls-files", "-z"])).unwrap();
    let mut files: Vec<_> = listing
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(|path| ArtifactDigest {
            path: path.into(),
            digest: bytes_digest(&fs::read(root.join(path)).unwrap()),
        })
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

fn write_json(path: &Path, value: &impl serde::Serialize) {
    fs::write(path, serde_json::to_vec_pretty(value).unwrap()).unwrap();
}

/// Every phase starts like a fresh CI checkout, so no earlier report or build is reused.
fn remove_generated(root: &Path) {
    for directory in [".svelte-kit", "build", ".policy-reports", "test-results"] {
        let path = root.join(directory);
        if path.exists() {
            fs::remove_dir_all(path).unwrap();
        }
    }
}

fn installation_request(root: &Path, operation: Operation) -> Request {
    Request {
        target: root.into(),
        installation: Installation {
            profile: String::new(),
            release: "1.3.0".into(),
            components: BTreeMap::new(),
            user_profile: Some(UserProfile {
                path: PROFILE.into(),
                digest: String::new(),
            }),
        },
        operation,
    }
}

fn uninstall(root: &Path) {
    let profile = fs::read(root.join(PROFILE)).unwrap();
    let removal = plan(installation_request(root, Operation::Uninstall)).unwrap();
    assert!(removal.conflicts.is_empty(), "{:?}", removal.conflicts);
    apply(&removal).unwrap();
    assert!(!root.join(".policy/USAGE.md").exists());
    assert!(!root.join(".policy/bootstrap-manifest.json").exists());
    assert_eq!(fs::read(root.join(PROFILE)).unwrap(), profile);
    assert!(root.join("package.json").exists());
}

// @lat: [[native-contracts#Native contracts#SvelteKit consumer]]
#[test]
fn svelte_profile_installs_and_uninstalls_with_release_1_3_0() {
    let output = tempfile::tempdir().unwrap();
    let root = output.path().canonicalize().unwrap().join("consumer");
    policy_acceptance::stage_profile(&example(), PROFILE, &root).unwrap();
    let receipt: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(".policy/bootstrap-manifest.json")).unwrap())
            .unwrap();
    assert_eq!(receipt["installation"]["release"], "1.3.0");
    assert!(root.join(".policy/ci/verification.yml").exists());
    assert!(!root.join(".policy/project-profile.json").exists());
    uninstall(&root);
}

fn request(root: &Path) -> RunRequest {
    let profile = parse_profile(&fs::read_to_string(root.join(PROFILE)).unwrap()).unwrap();
    let files = source_files(root);
    serde_json::from_value(json!({
        "schema_version": 1,
        "expected_profile_digest": canonical_sha256(&profile).unwrap(),
        "profile": profile,
        "root": root,
        "repository": "acceptance/svelte-kit",
        "head_sha": head(root),
        "expected_source_digest": canonical_sha256(&files).unwrap(),
        "source_files": files,
        "provider": "local",
        "model": "native-svelte",
        "execution_id": format!("svelte-{}", head(root)),
        "impact": {"kind": "unknown"},
        "mappings": {"acceptance_criteria": [], "changed_behaviors": [], "negative_case_ids": []}
    }))
    .unwrap()
}

/// Runs the schema-4 profile and returns the sensors that did not pass.
fn profile_run(root: &Path, evidence: &Path, label: &str) -> Vec<String> {
    remove_generated(root);
    let request = request(root);
    write_json(&evidence.join(format!("{label}-request.json")), &request);
    let result = project_verification::run(request).unwrap();
    write_json(&evidence.join(format!("{label}-result.json")), &result);
    for sensor in &result.sensors {
        assert_eq!(sensor.evidence.trust, TrustClass::LocalUntrusted);
        if sensor.configuration.sensor.report.is_some() {
            assert!(
                sensor.evidence.executed.is_some_and(|count| count > 0),
                "{label}: {} {:?}",
                sensor.evidence.sensor_id,
                sensor.result.errors
            );
        }
    }
    result
        .sensors
        .iter()
        .filter(|sensor| sensor.evidence.status != SensorStatus::Passed)
        .map(|sensor| sensor.evidence.sensor_id.to_string())
        .collect()
}

/// The consumer-owned check list for Native Contracts v1.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckList {
    maximum_age_seconds: u64,
    configuration_files: Vec<String>,
    observations: Vec<Check>,
    requirements: Vec<ScopeRequirementV1>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    rule: ObservationRuleV1,
    command: CommandV1,
    parser: Option<ParserBindingV1>,
    report: Option<String>,
}

fn now() -> UtcTimestamp {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    UtcTimestamp::from_unix_millis(elapsed.as_millis().try_into().unwrap()).unwrap()
}

fn record_id(value: &str) -> RecordId {
    RecordId::parse(value).unwrap()
}

/// Approves the scope from the check list and the committed source, before any check runs.
fn expected_scope(root: &Path, list: &CheckList, list_bytes: &[u8]) -> ExpectedScopeV1 {
    let configuration: BTreeMap<_, _> = list
        .configuration_files
        .iter()
        .map(|path| (path, raw_digest(&fs::read(root.join(path)).unwrap())))
        .collect();
    let configuration = canonical_digest(DigestRole::Configuration, &configuration).unwrap();
    ExpectedScopeV1 {
        schema_version: VersionV1::default(),
        subject: SubjectV1 {
            repository: serde_json::from_value(json!("acceptance/svelte-kit")).unwrap(),
            head: serde_json::from_value(json!(head(root))).unwrap(),
            source_set_digest: canonical_digest(DigestRole::SourceSet, &source_files(root))
                .unwrap(),
            source_inventory_digest: raw_digest(&command(
                root,
                &["git", "ls-tree", "-r", "-z", "HEAD"],
            )),
            scope_definition_digest: canonical_digest(
                DigestRole::ScopeDefinition,
                &serde_json::from_slice::<serde_json::Value>(list_bytes).unwrap(),
            )
            .unwrap(),
        },
        requirements: RequirementsV1 {
            approved_file_digest: raw_digest(list_bytes),
            observations: RequiredSet::new(
                list.observations
                    .iter()
                    .map(|check| check.rule.clone())
                    .collect(),
            )
            .unwrap(),
            requirements: RequiredSet::new(list.requirements.clone()).unwrap(),
            exemptions: vec![],
        },
        bindings: BindingsV1 {
            observations: RequiredSet::new(
                list.observations
                    .iter()
                    .map(|check| ObservationBindingV1 {
                        id: check.rule.id.clone(),
                        command_digest: canonical_digest(DigestRole::Command, &check.command)
                            .unwrap(),
                        configuration_digest: configuration.clone(),
                        parser: check.parser.clone(),
                    })
                    .collect(),
            )
            .unwrap(),
            evaluated_at: now(),
            maximum_age_seconds: list.maximum_age_seconds,
            mode: LocalMode::LocalAdvisory,
        },
    }
}

/// Plays the consumer's recorder, then imports and evaluates the run with policy-kernel.
fn native_run(root: &Path, evidence: &Path, label: &str) -> BTreeMap<String, ScopeStatus> {
    remove_generated(root);
    let list_bytes = fs::read(root.join("native-checks.json")).unwrap();
    let list: CheckList = serde_json::from_slice(&list_bytes).unwrap();
    let mut expected = expected_scope(root, &list, &list_bytes);
    let phase = evidence.join(label);
    let artifacts_root = phase.join("artifacts");
    fs::create_dir_all(&artifacts_root).unwrap();
    let subject = RunSubjectV1 {
        source: expected.subject.clone(),
        run_id: ExecutionId::parse(format!("svelte-{label}")).unwrap(),
        scope_id: record_id("svelte-kit"),
    };
    let mut observations = Vec::new();
    let mut artifacts = Vec::new();
    let mut reports = Vec::new();
    let mut keep = |id: String, role: ArtifactRole, bytes: &[u8]| {
        fs::write(artifacts_root.join(&id), bytes).unwrap();
        artifacts.push(ArtifactV1 {
            id: record_id(&id),
            path: id,
            role,
            digest: raw_digest(bytes),
        });
    };
    for (check, binding) in list
        .observations
        .iter()
        .zip(expected.bindings.observations.as_slice())
    {
        let id = &check.rule.id;
        let argv: Vec<_> = check.command.argv.iter().map(String::as_str).collect();
        let started_at = now();
        let output = process(&root.join(&check.command.cwd), &argv);
        let completed_at = now();
        keep(
            format!("{}.log", id.as_str()),
            ArtifactRole::CommandLog,
            &[&output.stdout[..], &output.stderr[..]].concat(),
        );
        if let Some(report) = &check.report {
            let artifact = format!("{}.json", id.as_str());
            keep(
                artifact.clone(),
                ArtifactRole::RawReport,
                &fs::read(root.join(report)).unwrap(),
            );
            reports.push(ReportSelection {
                observation_id: id.clone(),
                artifact_id: record_id(&artifact),
            });
        }
        observations.push(ObservationV1 {
            id: id.clone(),
            execution_id: ExecutionId::parse(format!("{label}-{}", id.as_str())).unwrap(),
            subject: subject.clone(),
            command: check.command.clone(),
            configuration_digest: binding.configuration_digest.clone(),
            started_at,
            observed_at: completed_at.clone(),
            completed_at,
            completion: CompletionV1::Exited {
                code: output.status.code().expect("check was not signalled"),
            },
        });
    }
    expected.bindings.evaluated_at = now();
    let envelope = NativeRunV1 {
        schema_version: VersionV1::default(),
        subject: subject.clone(),
        observations,
        test_observations: vec![],
        artifacts,
        mappings: vec![],
        exclusions: vec![],
    };
    let mappings: Vec<_> = list
        .requirements
        .iter()
        .filter_map(ScopeRequirementV1::suite)
        .flat_map(|requirement| {
            requirement
                .suites
                .as_slice()
                .iter()
                .map(|suite: &SensorId| MappingSelection {
                    requirement_id: requirement.id.clone(),
                    suite_id: suite.clone(),
                })
        })
        .collect();
    let run = populate_claims(&artifacts_root, &expected, &envelope, &reports, &mappings).unwrap();
    let imported = phase.join("imported");
    let identity = ExpectedIdentity {
        run_id: subject.run_id,
        scope_id: subject.scope_id,
    };
    let record = import_run(&artifacts_root, &imported, &expected, &identity, &run).unwrap();
    assert!(
        record.verified_observations().is_some(),
        "{label}: see {}",
        imported.join("import.json").display()
    );
    write_json(&phase.join("expected.json"), &expected);
    let (result, code) = policy_cli::evaluate_scope_json(
        &fs::read(phase.join("expected.json")).unwrap(),
        &fs::read(imported.join("observations.json")).unwrap(),
    )
    .unwrap();
    write_json(&phase.join("result.json"), &result);
    assert_eq!(result.trust, LocalTrust::LocalUntrusted);
    assert_eq!(result.review, ReviewGate::Unmet);
    assert_eq!(code == 0, result.status == ScopeStatus::Satisfied);
    result
        .requirements
        .into_iter()
        .map(|requirement| (requirement.id.as_str().to_owned(), requirement.status))
        .collect()
}

fn unsatisfied(requirements: &BTreeMap<String, ScopeStatus>) -> Vec<&str> {
    assert_eq!(requirements.len(), 5);
    requirements
        .iter()
        .filter(|(_, status)| **status != ScopeStatus::Satisfied)
        .map(|(id, _)| id.as_str())
        .collect()
}

#[test]
#[ignore = "requires Node, npm, Chromium for Playwright, audit network and POLICY_SVELTE_OUTPUT"]
fn native_svelte_consumer_on_both_paths() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let output =
        PathBuf::from(std::env::var_os("POLICY_SVELTE_OUTPUT").expect("fresh output path"));
    fs::create_dir(&output).unwrap();
    let output = output.canonicalize().unwrap();
    write_json(
        &output.join("harness.json"),
        &policy_acceptance::harness::observe(workspace).unwrap(),
    );
    let root = output.join("consumer");
    policy_acceptance::stage_profile(&example(), PROFILE, &root).unwrap();
    command(
        &root,
        &[
            "npm",
            "ci",
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
            "--include=dev",
            "--include=optional",
            "--include=peer",
        ],
    );
    command(&root, &["git", "init", "--quiet"]);
    commit(&root, "baseline");

    assert_eq!(profile_run(&root, &output, "profile"), Vec::<String>::new());
    assert_eq!(
        unsatisfied(&native_run(&root, &output, "native")),
        Vec::<&str>::new()
    );
    let mut unaccepted = request(&root);
    let selection = unaccepted.profile.selection.as_mut().unwrap();
    for package in &mut selection.packages {
        package.acceptance =
            Some(serde_json::from_value(json!({"kind": "exact", "value": "0.0.0"})).unwrap());
    }
    unaccepted.expected_profile_digest = canonical_sha256(&unaccepted.profile).unwrap();
    remove_generated(&root);
    assert!(project_verification::run::prepare(&unaccepted).is_err());

    // A type error leaves the rendered page unchanged, so only type checking may fail.
    let page = root.join("src/routes/+page.svelte");
    let original_page = fs::read_to_string(&page).unwrap();
    fs::write(
        &page,
        original_page.replace("</script>", "  const total: number = 'one';\n</script>"),
    )
    .unwrap();
    commit(&root, "type error");
    assert_eq!(
        profile_run(&root, &output, "profile-type-error"),
        ["frontend:check"]
    );
    assert_eq!(
        unsatisfied(&native_run(&root, &output, "native-type-error")),
        ["types"]
    );
    fs::write(&page, original_page).unwrap();

    let component = root.join("src/lib/Greeting.svelte");
    let original_component = fs::read_to_string(&component).unwrap();
    assert!(original_component.contains("Hello {name}"));
    fs::write(
        &component,
        original_component.replace("Hello {name}", "Welcome {name}"),
    )
    .unwrap();
    commit(&root, "changed greeting");
    assert_eq!(
        profile_run(&root, &output, "profile-greeting"),
        ["frontend:unit", "frontend:e2e"]
    );
    assert_eq!(
        unsatisfied(&native_run(&root, &output, "native-greeting")),
        ["greeting-component", "greeting-page"]
    );

    fs::write(&component, original_component).unwrap();
    commit(&root, "restored greeting");
    assert_eq!(
        profile_run(&root, &output, "profile-restored"),
        Vec::<String>::new()
    );
    assert_eq!(
        unsatisfied(&native_run(&root, &output, "native-restored")),
        Vec::<&str>::new()
    );
    uninstall(&root);
}
