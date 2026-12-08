#![cfg(unix)]
use policy_contracts::{ExecutionId, UtcTimestamp};
use policy_native_contracts::*;
use policy_native_importer::*;
use policy_report_adapters::{parse_report, ReportFormat};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

struct Fixture {
    temp: tempfile::TempDir,
    input: PathBuf,
    expected: ExpectedScopeV1,
    identity: ExpectedIdentity,
    run: NativeRunV1,
}
impl Fixture {
    fn new(format: ReportFormat) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let input = temp.path().canonicalize().unwrap().join("input");
        fs::create_dir(&input).unwrap();
        let corpus: Value = serde_json::from_str(include_str!(
            "../../policy-native-contracts/tests/corpus/v1.json"
        ))
        .unwrap();
        let mut expected: ExpectedScopeV1 =
            serde_json::from_value(corpus["valid"]["expected"].clone()).unwrap();
        let mut run: NativeRunV1 = serde_json::from_value(corpus["valid"]["run"].clone()).unwrap();
        let (id, bytes, parts): (&str, &[u8], [&str; 2]) = match format {
            ReportFormat::VitestJson => (
                "vitest_json",
                include_bytes!(
                    "../../policy-report-adapters/tests/fixtures/project-reports/vitest.json"
                ),
                [
                    "/repo/test/login.test.ts",
                    "login accepts valid credentials",
                ],
            ),
            ReportFormat::JestJson => (
                "jest_json",
                include_bytes!(
                    "../../policy-report-adapters/tests/fixtures/project-reports/jest.json"
                ),
                [
                    "/repo/test/login.test.ts",
                    "login accepts valid credentials",
                ],
            ),
            ReportFormat::PlaywrightJson => (
                "playwright_json",
                include_bytes!(
                    "../../policy-report-adapters/tests/fixtures/project-reports/playwright.json"
                ),
                ["login-spec", "chromium"],
            ),
            ReportFormat::Trx => (
                "trx",
                include_bytes!(
                    "../../policy-report-adapters/tests/fixtures/project-reports/vstest.trx"
                ),
                ["login-test", "Login.AcceptsCredentials"],
            ),
        };
        let parsed = parse_report(format, "unit", bytes).unwrap();
        let parser = ParserBindingV1 {
            id: RecordId::parse(id).unwrap(),
            version: RecordId::parse(format.parser_version()).unwrap(),
        };
        let mut bindings = expected.bindings.observations.as_slice().to_vec();
        bindings[0].parser = Some(parser.clone());
        bindings[0].command_digest =
            canonical_digest(DigestRole::Command, &run.observations[0].command).unwrap();
        expected.bindings.observations = RequiredSet::new(bindings).unwrap();
        expected.bindings.evaluated_at = UtcTimestamp::parse("2025-09-01T00:01:00Z").unwrap();
        run.observations[0].started_at = parsed.started_at.clone();
        run.observations[0].completed_at = UtcTimestamp::parse("2025-09-01T00:00:10Z").unwrap();
        run.observations[0].observed_at = UtcTimestamp::parse("2025-09-01T00:00:11Z").unwrap();
        run.artifacts[0].digest = raw_digest(bytes);
        let test = &mut run.test_observations[0];
        test.parser = parser;
        test.raw_report.digest = raw_digest(bytes);
        test.tests[0].id = RecordId::parse(parsed.tests[0].id.clone()).unwrap();
        test.tests[0].raw_identity =
            RecordId::parse(serde_json::to_string(&parts).unwrap()).unwrap();
        if format == ReportFormat::JestJson {
            test.tests = parsed
                .tests
                .iter()
                .zip(["renders the selected greeting", "rejects an empty greeting"])
                .map(|(parsed, title)| TestV1 {
                    id: RecordId::parse(parsed.id.clone()).unwrap(),
                    raw_identity: RecordId::parse(
                        serde_json::to_string(&["tests/Greeting.test.cjs", title]).unwrap(),
                    )
                    .unwrap(),
                    outcome: TestOutcome::Passed,
                    attempts: 1,
                })
                .collect();
            test.counts.discovered = 2;
            test.counts.executed = 2;
            test.counts.passed = 2;
        }
        for mapping in &mut run.mappings {
            mapping.tests = RequiredSet::new(vec![TestRefV1 {
                suite_id: test.observation_id.clone(),
                test_id: test.tests[0].id.clone(),
            }])
            .unwrap();
        }
        fs::write(input.join("raw.json"), bytes).unwrap();
        let identity = ExpectedIdentity {
            run_id: run.subject.run_id.clone(),
            scope_id: run.subject.scope_id.clone(),
        };
        Self {
            temp,
            input,
            expected,
            identity,
            run,
        }
    }
    fn output(&self) -> PathBuf {
        self.temp.path().canonicalize().unwrap().join("output")
    }
    fn import(&self) -> ImportRecord {
        let result = import_run(
            &self.input,
            &self.output(),
            &self.expected,
            &self.identity,
            &self.run,
        )
        .unwrap();
        assert!(self.output().join("complete").exists());
        assert!(self.output().join("import.json").exists());
        assert!(!self.output().join("complete.pending").exists());
        result
    }
    fn replace_raw(&mut self, value: Value) {
        let bytes = serde_json::to_vec(&value).unwrap();
        fs::write(self.input.join("raw.json"), &bytes).unwrap();
        self.run.artifacts[0].digest = raw_digest(&bytes);
        self.run.test_observations[0].raw_report.digest = raw_digest(&bytes);
    }
    fn raw(&self) -> Value {
        serde_json::from_slice(&fs::read(self.input.join("raw.json")).unwrap()).unwrap()
    }
    fn command(&self) -> assert_cmd::Command {
        let root = self.temp.path().canonicalize().unwrap();
        let expected = root.join("approved.json");
        let run = root.join("native-run.json");
        fs::write(&expected, serde_json::to_vec(&self.expected).unwrap()).unwrap();
        fs::write(&run, serde_json::to_vec(&self.run).unwrap()).unwrap();
        let mut command =
            assert_cmd::Command::new(assert_cmd::cargo::cargo_bin!("policy-native-importer"));
        command
            .arg("--run-directory")
            .arg(&self.input)
            .arg("--output")
            .arg(self.output())
            .arg("--expected")
            .arg(expected)
            .arg("--run")
            .arg(run)
            .arg("--run-id")
            .arg(self.identity.run_id.as_str())
            .arg("--scope-id")
            .arg(self.identity.scope_id.as_str());
        command
    }
}

#[test]
fn native_import_and_cli_evaluate_process_scope_without_reports() {
    let mut f = Fixture::new(ReportFormat::VitestJson);
    let id = policy_contracts::SensorId::parse("format").unwrap();
    let observation = &mut f.run.observations[0];
    observation.id = id.clone();
    observation.command.argv = vec!["formatter".into(), "--check".into()];
    let mut rule = f.expected.requirements.observations.as_slice()[0].clone();
    rule.id = id.clone();
    rule.tests = None;
    f.expected.requirements.observations = RequiredSet::new(vec![rule]).unwrap();
    let mut binding = f.expected.bindings.observations.as_slice()[0].clone();
    binding.id = id.clone();
    binding.command_digest = canonical_digest(DigestRole::Command, &observation.command).unwrap();
    binding.parser = None;
    f.expected.bindings.observations = RequiredSet::new(vec![binding]).unwrap();
    f.expected.requirements.requirements =
        RequiredSet::new(vec![ScopeRequirementV1::Process(ProcessRequirementV1 {
            id: RecordId::parse("formatting").unwrap(),
            process_checks: RequiredSet::new(vec![id]).unwrap(),
        })])
        .unwrap();
    f.run.test_observations.clear();
    f.run.mappings.clear();
    f.run.artifacts.clear();
    fs::remove_file(f.input.join("raw.json")).unwrap();

    f.command().assert().success();
    let observations = f.output().join("observations.json");
    let (result, code) = policy_cli::evaluate_scope_json(
        &serde_json::to_vec(&f.expected).unwrap(),
        &fs::read(observations).unwrap(),
    )
    .unwrap();
    assert_eq!(code, 0);
    assert_eq!(result.status, ScopeStatus::Satisfied);
    assert_eq!(result.requirements[0].id.as_str(), "formatting");
}

#[test]
fn claim_preparation_uses_shared_parsers_and_explicit_mappings() {
    for format in [
        ReportFormat::Trx,
        ReportFormat::VitestJson,
        ReportFormat::PlaywrightJson,
    ] {
        let mut f = Fixture::new(format);
        let claims = f.run.test_observations.clone();
        let report = format!("unit={}", f.run.artifacts[0].id.as_str());
        f.run.test_observations.clear();
        f.run.mappings.clear();
        let mut command = f.command();
        command.args(["--report", &report]);
        for requirement in f.expected.requirements.requirements.as_slice() {
            command
                .arg("--map")
                .arg(format!("{}=unit", requirement.id().as_str()));
        }
        command.assert().success();
        let imported: NativeRunV1 =
            serde_json::from_slice(&fs::read(f.output().join("run.json")).unwrap()).unwrap();
        assert_eq!(imported.test_observations, claims);
        let observations = fs::read(f.output().join("observations.json")).unwrap();
        let (result, code) = policy_cli::evaluate_scope_json(
            &serde_json::to_vec(&f.expected).unwrap(),
            &observations,
        )
        .unwrap();
        assert_eq!(code, 0);
        assert_eq!(result.trust, LocalTrust::LocalUntrusted);
        assert_eq!(result.review, ReviewGate::Unmet);
    }
}

#[test]
fn native_import_exports_trx_skips_for_scope_evaluation() {
    let skipped = "Browser.RequiresFlag";
    for clean in [true, false] {
        let mut f = Fixture::new(ReportFormat::Trx);
        let raw_path = f.input.join("raw.json");
        let mut raw = fs::read_to_string(&raw_path)
            .unwrap()
            .replace(
                "</Results>",
                &format!(
                    r#"<UnitTestResult testId="browser-test" testName="{skipped}" outcome="NotExecuted"/></Results>"#
                ),
            )
            .replace(r#"total="1""#, r#"total="2""#);
        if !clean {
            raw = raw.replace(r#"outcome="Completed""#, r#"outcome="Failed""#);
        }
        let strict = parse_report(ReportFormat::Trx, "unit", raw.as_bytes()).unwrap();
        assert!(!strict.successful);
        fs::write(&raw_path, &raw).unwrap();
        f.run.artifacts[0].digest = raw_digest(raw.as_bytes());
        f.run.test_observations.clear();
        f.run.mappings.clear();
        let skipped_identity =
            RecordId::parse(serde_json::to_string(&["browser-test", skipped]).unwrap()).unwrap();
        let mut rules = f.expected.requirements.observations.as_slice().to_vec();
        let rule = rules[0].tests.as_mut().unwrap();
        rule.maximum_skipped = 1;
        rule.allowed_skipped_tests = Some(vec![skipped_identity.clone()]);
        f.expected.requirements.observations = RequiredSet::new(rules).unwrap();

        let mut command = f.command();
        command.args(["--report", "unit=raw-1"]);
        for requirement in f.expected.requirements.requirements.as_slice() {
            command
                .arg("--map")
                .arg(format!("{}=unit", requirement.id().as_str()));
        }
        command.assert().success();
        let observations = fs::read(f.output().join("observations.json")).unwrap();
        let imported: policy_native_verifier::ImportedObservationsV1 =
            serde_json::from_slice(&observations).unwrap();
        let report = &imported.run.test_observations[0];
        assert_eq!(report.counts.skipped, 1);
        assert_eq!(report.tests[1].raw_identity, skipped_identity);
        assert_eq!(report.tests[1].outcome, TestOutcome::Skipped);
        assert_eq!(report.tests[1].attempts, 0);
        assert_eq!(imported.unsuccessful_reports.is_empty(), clean);
        let (_, code) = policy_cli::evaluate_scope_json(
            &serde_json::to_vec(&f.expected).unwrap(),
            &observations,
        )
        .unwrap();
        assert_eq!(code, if clean { 0 } else { 2 });
    }
}

#[test]
fn native_import_evaluates_named_trx_skips_with_xunit_warnings() {
    let raw = include_bytes!(
        "../../policy-report-adapters/tests/fixtures/project-reports/vstest-xunit-skip.trx"
    );
    let skipped_identity =
        RecordId::parse(r#"["browser-test","Sample.Tests.BrowserTests.RequiresFlag"]"#).unwrap();
    for named in [true, false] {
        let mut f = Fixture::new(ReportFormat::Trx);
        fs::write(f.input.join("raw.json"), raw).unwrap();
        f.run.artifacts[0].digest = raw_digest(raw);
        f.run.test_observations.clear();
        f.run.mappings.clear();
        let mut rules = f.expected.requirements.observations.as_slice().to_vec();
        let rule = rules[0].tests.as_mut().unwrap();
        rule.maximum_skipped = 1;
        rule.allowed_skipped_tests = named.then(|| vec![skipped_identity.clone()]);
        f.expected.requirements.observations = RequiredSet::new(rules).unwrap();

        let mut command = f.command();
        command.args(["--report", "unit=raw-1"]);
        for requirement in f.expected.requirements.requirements.as_slice() {
            command
                .arg("--map")
                .arg(format!("{}=unit", requirement.id().as_str()));
        }
        command.assert().success();

        let observations = fs::read(f.output().join("observations.json")).unwrap();
        let imported: policy_native_verifier::ImportedObservationsV1 =
            serde_json::from_slice(&observations).unwrap();
        let report = &imported.run.test_observations[0];
        assert_eq!(report.counts.skipped, 1);
        assert_eq!(report.tests[1].raw_identity, skipped_identity);
        assert_eq!(report.tests[1].outcome, TestOutcome::Skipped);
        assert_eq!(report.tests[1].attempts, 0);
        assert!(imported.unsuccessful_reports.is_empty());
        let (result, code) = policy_cli::evaluate_scope_json(
            &serde_json::to_vec(&f.expected).unwrap(),
            &observations,
        )
        .unwrap();
        assert_eq!(
            (result.status, code),
            if named {
                (ScopeStatus::Satisfied, 0)
            } else {
                (ScopeStatus::NonPass, 2)
            }
        );
        let unexpected_skip = result
            .reasons
            .iter()
            .find(|reason| reason.code == ReasonCode::UnexpectedSkippedTest);
        assert_eq!(
            unexpected_skip.map(|reason| reason.location.test_identity.as_ref()),
            (!named).then_some(Some(&skipped_identity))
        );
    }
}

#[test]
fn native_import_judges_trx_from_dotnet_10_and_11_ga() {
    for (case, raw, producer_exit) in [
        (
            ".NET 10 mixed",
            include_bytes!("../../policy-report-adapters/tests/fixtures/project-reports/dotnet-ga/dotnet-10-mixed.trx").as_slice(),
            1,
        ),
        (
            ".NET 10 clean",
            include_bytes!("../../policy-report-adapters/tests/fixtures/project-reports/dotnet-ga/dotnet-10-clean.trx").as_slice(),
            0,
        ),
        (
            ".NET 11 mixed",
            include_bytes!("../../policy-report-adapters/tests/fixtures/project-reports/dotnet-ga/dotnet-11-mixed.trx").as_slice(),
            1,
        ),
        (
            ".NET 11 clean",
            include_bytes!("../../policy-report-adapters/tests/fixtures/project-reports/dotnet-ga/dotnet-11-clean.trx").as_slice(),
            0,
        ),
    ] {
        assert_dotnet_ga_scope(case, raw, producer_exit, true);
        if producer_exit == 0 {
            assert_dotnet_ga_scope(case, raw, producer_exit, false);
        }
    }
}

fn assert_dotnet_ga_scope(case: &str, raw: &[u8], producer_exit: i32, allow_skip: bool) {
    let passed = r#"["3d5510b8-6534-54d5-4e6d-e0b1c94cab67","TrxFixture.OutcomeTests.Passes"]"#;
    let failed = r#"["27f25644-724e-a748-db88-c3c087c8ecd2","TrxFixture.OutcomeTests.Fails"]"#;
    let skipped = r#"["65f13708-5d2f-6d5b-7dca-d28a6bfffd6d","TrxFixture.OutcomeTests.Skips"]"#;
    let skipped_identity = RecordId::parse(skipped).unwrap();
    let mut f = Fixture::new(ReportFormat::Trx);
    fs::write(f.input.join("raw.json"), raw).unwrap();
    f.run.artifacts[0].digest = raw_digest(raw);
    f.run.test_observations.clear();
    f.run.mappings.clear();
    // Use an observation window that contains all four captured TRX start times.
    let observation = &mut f.run.observations[0];
    observation.started_at = UtcTimestamp::parse("2026-12-08T05:12:20Z").unwrap();
    observation.completed_at = UtcTimestamp::parse("2026-12-08T05:13:00Z").unwrap();
    observation.observed_at = UtcTimestamp::parse("2026-12-08T05:13:01Z").unwrap();
    observation.completion = CompletionV1::Exited {
        code: producer_exit,
    };
    f.expected.bindings.evaluated_at = UtcTimestamp::parse("2026-12-08T05:13:05Z").unwrap();
    let mut rules = f.expected.requirements.observations.as_slice().to_vec();
    let rule = rules[0].tests.as_mut().unwrap();
    rule.maximum_skipped = 1;
    rule.allowed_skipped_tests = allow_skip.then(|| vec![skipped_identity.clone()]);
    f.expected.requirements.observations = RequiredSet::new(rules).unwrap();

    let mut command = f.command();
    command.args(["--report", "unit=raw-1"]);
    for requirement in f.expected.requirements.requirements.as_slice() {
        command
            .arg("--map")
            .arg(format!("{}=unit", requirement.id().as_str()));
    }
    command.assert().success();

    let observations = fs::read(f.output().join("observations.json")).unwrap();
    let imported: policy_native_verifier::ImportedObservationsV1 =
        serde_json::from_slice(&observations).unwrap();
    let clean = producer_exit == 0;
    assert_eq!(imported.unsuccessful_reports.is_empty(), clean, "{case}");
    let report = &imported.run.test_observations[0];
    assert_eq!(
        report.parser.version.as_str(),
        "vstest-trx-17.14.1/v1",
        "{case}"
    );
    let mut outcomes = vec![
        (passed, TestOutcome::Passed, 1),
        (skipped, TestOutcome::Skipped, 0),
    ];
    if !clean {
        outcomes.push((failed, TestOutcome::Failed, 1));
    }
    assert_eq!(report.tests.len(), outcomes.len(), "{case}");
    for (identity, outcome, attempts) in outcomes {
        assert!(
            report.tests.iter().any(|test| {
                test.raw_identity.as_str() == identity
                    && test.outcome == outcome
                    && test.attempts == attempts
            }),
            "{case}: missing {identity} with {outcome:?}"
        );
    }
    let (result, code) =
        policy_cli::evaluate_scope_json(&serde_json::to_vec(&f.expected).unwrap(), &observations)
            .unwrap();
    assert_eq!(
        (result.status, code),
        if clean && allow_skip {
            (ScopeStatus::Satisfied, 0)
        } else {
            (ScopeStatus::NonPass, 2)
        },
        "{case}: {:?}",
        result.reasons
    );

    assert_eq!(
        result.reasons.iter().any(|reason| {
            reason.code == ReasonCode::UnexpectedSkippedTest
                && reason.location.test_identity.as_ref() == Some(&skipped_identity)
        }),
        !allow_skip,
        "{case}"
    );
}

#[test]
fn multiple_trx_reports_use_distinct_observations_and_approved_suites() {
    let mut f = Fixture::new(ReportFormat::Trx);
    let mut observation = f.run.observations[0].clone();
    observation.id = policy_contracts::SensorId::parse("unit-second").unwrap();
    observation.execution_id = ExecutionId::parse("project-second-execution").unwrap();
    f.run.observations.push(observation.clone());
    let mut artifact = f.run.artifacts[0].clone();
    artifact.id = RecordId::parse("second-report").unwrap();
    artifact.path = "second.trx".into();
    fs::write(
        f.input.join(&artifact.path),
        fs::read(f.input.join("raw.json")).unwrap(),
    )
    .unwrap();
    f.run.artifacts.push(artifact);
    let mut rules = f.expected.requirements.observations.as_slice().to_vec();
    let mut rule = rules[0].clone();
    rule.id = observation.id.clone();
    rules.push(rule);
    f.expected.requirements.observations = RequiredSet::new(rules).unwrap();
    let mut bindings = f.expected.bindings.observations.as_slice().to_vec();
    let mut binding = bindings[0].clone();
    binding.id = observation.id.clone();
    bindings.push(binding);
    f.expected.bindings.observations = RequiredSet::new(bindings).unwrap();
    let mut requirements = f.expected.requirements.requirements.as_slice().to_vec();
    for requirement in &mut requirements {
        let ScopeRequirementV1::Suite(requirement) = requirement else {
            panic!("fixture requires a suite requirement");
        };
        requirement.suites = RequiredSet::new(vec![
            f.run.observations[0].id.clone(),
            observation.id.clone(),
        ])
        .unwrap();
    }
    f.expected.requirements.requirements = RequiredSet::new(requirements).unwrap();
    f.run.test_observations.clear();
    f.run.mappings.clear();
    let mut command = f.command();
    command
        .arg("--report")
        .arg(format!("unit={}", f.run.artifacts[0].id.as_str()))
        .args(["--report", "unit-second=second-report"]);
    for requirement in f.expected.requirements.requirements.as_slice() {
        for suite in ["unit", "unit-second"] {
            command
                .arg("--map")
                .arg(format!("{}={suite}", requirement.id().as_str()));
        }
    }
    command.assert().success();
    let imported: NativeRunV1 =
        serde_json::from_slice(&fs::read(f.output().join("run.json")).unwrap()).unwrap();
    assert_eq!(imported.test_observations.len(), 2);
    assert_ne!(
        imported.test_observations[0].observation_id,
        imported.test_observations[1].observation_id
    );
    assert_ne!(
        imported.test_observations[0].tests[0].id,
        imported.test_observations[1].tests[0].id
    );
    let (_, code) = policy_cli::evaluate_scope_json(
        &serde_json::to_vec(&f.expected).unwrap(),
        &fs::read(f.output().join("observations.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(code, 0);
}

#[test]
fn claim_preparation_rejects_ambiguous_unsafe_or_unapproved_inputs_without_output() {
    for case in 0..9 {
        let mut f = Fixture::new(ReportFormat::VitestJson);
        let mut report = format!("unit={}", f.run.artifacts[0].id.as_str());
        if case != 0 {
            f.run.test_observations.clear();
            f.run.mappings.clear();
        }
        match case {
            1 => report = "unit=missing-artifact".into(),
            3 => fs::write(f.input.join("raw.json"), b"tampered report").unwrap(),
            4 => {
                let original = f.temp.path().canonicalize().unwrap().join("original.json");
                fs::rename(f.input.join("raw.json"), &original).unwrap();
                std::os::unix::fs::symlink(&original, f.input.join("raw.json")).unwrap();
            }
            5 => {
                let mut bindings = f.expected.bindings.observations.as_slice().to_vec();
                bindings[0].parser.as_mut().unwrap().version =
                    RecordId::parse("unsupported/v9").unwrap();
                f.expected.bindings.observations = RequiredSet::new(bindings).unwrap();
            }
            8 => report = "missing-equals".into(),
            _ => (),
        }
        let mut command = f.command();
        command.args(["--report", &report]);
        match case {
            2 => {
                command.args(["--report", &report]);
            }
            6 => {
                command.args(["--map", "unknown-requirement=unit"]);
            }
            7 => {
                let mapping = format!(
                    "{}=unit",
                    f.expected.requirements.requirements.as_slice()[0]
                        .id()
                        .as_str()
                );
                command.args(["--map", &mapping, "--map", &mapping]);
            }
            _ => (),
        }
        command.assert().code(64);
        assert!(!f.output().exists(), "case {case}");
        assert!(f.input.join("raw.json").exists());
    }
}

#[test]
fn prepared_claims_preserve_native_and_parser_failures_without_inventing_coverage() {
    for case in 0..3 {
        let mut f = Fixture::new(ReportFormat::VitestJson);
        if case < 2 {
            let mut raw = f.raw();
            if case == 0 {
                raw["numPassedTests"] = json!(0);
                raw["numFailedTests"] = json!(1);
                raw["success"] = json!(false);
                raw["testResults"][0]["assertionResults"][0]["status"] = json!("failed");
                f.run.observations[0].completion = CompletionV1::Exited { code: 1 };
            } else {
                raw["testResults"][0]["message"] = json!("suite teardown failed");
            }
            f.replace_raw(raw);
        }
        f.run.test_observations.clear();
        f.run.mappings.clear();
        let mut command = f.command();
        command
            .arg("--report")
            .arg(format!("unit={}", f.run.artifacts[0].id.as_str()));
        if case < 2 {
            for requirement in f.expected.requirements.requirements.as_slice() {
                command
                    .arg("--map")
                    .arg(format!("{}=unit", requirement.id().as_str()));
            }
        }
        command.assert().success();
        let observations = fs::read(f.output().join("observations.json")).unwrap();
        let imported: policy_native_verifier::ImportedObservationsV1 =
            serde_json::from_slice(&observations).unwrap();
        if case == 0 {
            assert_eq!(
                imported.run.test_observations[0].tests[0].outcome,
                TestOutcome::Failed
            );
        }
        if case == 1 {
            assert_eq!(imported.unsuccessful_reports.len(), 1);
        }
        if case == 2 {
            assert!(imported.run.mappings.is_empty());
        }
        let (_, code) = policy_cli::evaluate_scope_json(
            &serde_json::to_vec(&f.expected).unwrap(),
            &observations,
        )
        .unwrap();
        assert_eq!(code, 2, "case {case}");
    }
}

#[test]
fn native_import_command_exports_only_verified_observations() {
    for rejected in [false, true] {
        let f = Fixture::new(ReportFormat::VitestJson);
        let root = f.temp.path().canonicalize().unwrap();
        let expected = root.join("approved.json");
        let run = root.join("native-run.json");
        fs::write(&expected, serde_json::to_vec(&f.expected).unwrap()).unwrap();
        fs::write(&run, serde_json::to_vec(&f.run).unwrap()).unwrap();
        if rejected {
            fs::write(f.input.join("raw.json"), b"changed raw bytes").unwrap();
        }
        let mut command =
            assert_cmd::Command::new(assert_cmd::cargo::cargo_bin!("policy-native-importer"));
        command
            .arg("--run-directory")
            .arg(&f.input)
            .arg("--output")
            .arg(f.output())
            .arg("--expected")
            .arg(&expected)
            .arg("--run")
            .arg(&run)
            .arg("--run-id")
            .arg(f.identity.run_id.as_str())
            .arg("--scope-id")
            .arg(f.identity.scope_id.as_str());
        command.assert().code(if rejected { 2 } else { 0 });
        assert!(f.output().join("complete").is_file());
        assert!(f.output().join("import.json").is_file());
        assert_eq!(f.output().join("observations.json").exists(), !rejected);
        if !rejected {
            let observations = fs::read(f.output().join("observations.json")).unwrap();
            let (result, code) =
                policy_cli::evaluate_scope_json(&fs::read(&expected).unwrap(), &observations)
                    .unwrap();
            assert_eq!(code, 0);
            assert_eq!(result.trust, LocalTrust::LocalUntrusted);
            assert_eq!(result.review, ReviewGate::Unmet);
        }
        let record = fs::read(f.output().join("import.json")).unwrap();
        command.assert().code(64);
        assert_eq!(fs::read(f.output().join("import.json")).unwrap(), record);
    }
}

#[test]
fn native_import_command_requires_independent_identity_and_valid_documents() {
    let f = Fixture::new(ReportFormat::VitestJson);
    let root = f.temp.path().canonicalize().unwrap();
    let expected = root.join("approved.json");
    let run = root.join("native-run.json");
    fs::write(&expected, serde_json::to_vec(&f.expected).unwrap()).unwrap();
    fs::write(&run, serde_json::to_vec(&f.run).unwrap()).unwrap();
    let mut command =
        assert_cmd::Command::new(assert_cmd::cargo::cargo_bin!("policy-native-importer"));
    command
        .arg("--run-directory")
        .arg(&f.input)
        .arg("--output")
        .arg(f.output())
        .arg("--expected")
        .arg(&expected)
        .arg("--run")
        .arg(&run);
    command.assert().code(64);
    assert!(!f.output().exists());
    command
        .args(["--run-id", "independently-wrong-run", "--scope-id"])
        .arg(f.identity.scope_id.as_str());
    command.assert().code(2);
    assert!(!f.output().join("observations.json").exists());
    let mut value = serde_json::to_value(&f.run).unwrap();
    value["unknown"] = json!(true);
    fs::write(&run, serde_json::to_vec(&value).unwrap()).unwrap();
    command.assert().code(64);
    for arg in ["--help", "--version"] {
        assert_cmd::Command::new(assert_cmd::cargo::cargo_bin!("policy-native-importer"))
            .arg(arg)
            .assert()
            .success();
    }
}

#[test]
fn shared_corpus_imports_all_formats_and_preserves_exact_bytes() {
    for format in [
        ReportFormat::VitestJson,
        ReportFormat::JestJson,
        ReportFormat::PlaywrightJson,
        ReportFormat::Trx,
    ] {
        let f = Fixture::new(format);
        let result = f.import();
        assert!(result.issues.is_empty(), "{format:?}: {:?}", result.issues);
        assert_eq!(result.reports.len(), 1);
        assert_eq!(result.trust, LocalTrust::LocalUntrusted);
        assert_eq!(
            fs::read(f.output().join(&result.artifacts[0].stored_file)).unwrap(),
            fs::read(f.input.join("raw.json")).unwrap()
        );
    }
}

#[test]
fn wrong_subject_identity_stale_future_and_replayed_raw_are_rejected() {
    for case in 0..10 {
        let mut f = Fixture::new(ReportFormat::VitestJson);
        match case {
            0 => {
                f.expected.subject.head =
                    policy_contracts::CommitSha::parse("2".repeat(40)).unwrap()
            }
            1 => {
                f.expected.subject.source_set_digest.sha256 =
                    policy_contracts::Sha256Digest::parse("2".repeat(64)).unwrap()
            }
            2 => {
                f.expected.subject.repository =
                    policy_contracts::RepositoryId::parse("other/repo").unwrap()
            }
            3 => f.identity.run_id = ExecutionId::parse("fresh-run").unwrap(),
            4 => f.identity.scope_id = RecordId::parse("other-scope").unwrap(),
            5 => f.expected.bindings.maximum_age_seconds = 59,
            6 => {
                f.expected.bindings.evaluated_at =
                    UtcTimestamp::parse("2025-09-01T00:00:05Z").unwrap()
            }
            7 => {
                let mut v = f.raw();
                v["startTime"] = json!(1756684799000i64);
                f.replace_raw(v);
            }
            8 => {
                f.expected.bindings.maximum_age_seconds = 60;
                f.expected.bindings.evaluated_at =
                    UtcTimestamp::parse("2025-09-01T00:01:00.001Z").unwrap();
            }
            _ => f.run.observations[0].subject.run_id = ExecutionId::parse("other-child").unwrap(),
        }
        let result = f.import();
        assert!(!result.issues.is_empty(), "case {case}");
        assert_eq!(result.artifacts.len(), 1);
    }
}

#[test]
fn missing_hash_malformed_mismatched_outcome_retry_duplicate_and_summary_fail_closed() {
    for case in 0..9 {
        let mut f = Fixture::new(if case == 4 {
            ReportFormat::PlaywrightJson
        } else {
            ReportFormat::VitestJson
        });
        match case {
            0 => fs::remove_file(f.input.join("raw.json")).unwrap(),
            1 => fs::write(f.input.join("raw.json"), b"changed").unwrap(),
            2 => {
                fs::write(f.input.join("raw.json"), b"{").unwrap();
                f.run.artifacts[0].digest = raw_digest(b"{");
                f.run.test_observations[0].raw_report.digest = raw_digest(b"{");
            }
            3 => {
                let mut v = f.raw();
                v["testResults"][0]["assertionResults"][0]["status"] = json!("skipped");
                v["numPassedTests"] = json!(0);
                v["numPendingTests"] = json!(1);
                f.replace_raw(v);
            }
            4 => {
                let mut v = f.raw();
                let attempt = v["suites"][0]["specs"][0]["tests"][0]["results"][0].clone();
                v["suites"][0]["specs"][0]["tests"][0]["results"]
                    .as_array_mut()
                    .unwrap()
                    .push(attempt);
                f.replace_raw(v);
            }
            5 => f
                .run
                .test_observations
                .push(f.run.test_observations[0].clone()),
            6 => {
                let mut v = f.raw();
                v["numTotalTests"] = json!(9);
                f.replace_raw(v);
            }
            7 => {
                let mut v = f.raw();
                v["testResults"][0]["assertionResults"][0]["retryCount"] = json!(1);
                f.replace_raw(v);
            }
            _ => {
                let mut v = f.raw();
                let suite = v["testResults"][0].clone();
                v["testResults"].as_array_mut().unwrap().push(suite);
                f.replace_raw(v);
            }
        }
        let result = f.import();
        assert!(!result.issues.is_empty(), "case {case}");
        if case != 0 {
            assert_eq!(result.artifacts.len(), 1);
        }
    }
}

#[test]
fn forged_tests_identities_counts_attempts_and_parser_bindings_are_rejected() {
    for case in 0..6 {
        let mut f = Fixture::new(ReportFormat::VitestJson);
        match case {
            0 => {
                f.run.test_observations[0].tests[0].raw_identity =
                    RecordId::parse("forged").unwrap()
            }
            1 => {
                f.run.test_observations[0].tests[0].outcome = TestOutcome::Failed;
                f.run.test_observations[0].counts.passed = 0;
                f.run.test_observations[0].counts.failed = 1;
            }
            2 => {
                f.run.test_observations[0].tests[0].attempts = 2;
                f.run.test_observations[0].counts.retries = 1;
            }
            3 => f.run.test_observations[0].parser.version = RecordId::parse("unknown").unwrap(),
            4 => {
                let mut bindings = f.expected.bindings.observations.as_slice().to_vec();
                bindings[0].parser.as_mut().unwrap().id = RecordId::parse("unknown").unwrap();
                f.run.test_observations[0].parser = bindings[0].parser.clone().unwrap();
                f.expected.bindings.observations = RequiredSet::new(bindings).unwrap();
            }
            _ => {
                f.run.test_observations.clear();
                f.run.mappings.clear();
            }
        }
        assert!(!f.import().issues.is_empty(), "case {case}");
    }
}

#[test]
fn path_attacks_and_extra_entries_preserve_safe_artifacts() {
    for case in 0..8 {
        let mut f = Fixture::new(ReportFormat::VitestJson);
        match case {
            0 => {
                fs::remove_file(f.input.join("raw.json")).unwrap();
                std::os::unix::fs::symlink("../secret", f.input.join("raw.json")).unwrap();
                fs::write(f.temp.path().join("secret"), "secret").unwrap();
            }
            1 => fs::write(f.input.join("extra"), "retained extra").unwrap(),
            2 => fs::create_dir(f.input.join("extra-dir")).unwrap(),
            3 => f.run.artifacts[0].path = "../outside".into(),
            4 => f.run.artifacts[0].path = "/absolute".into(),
            5 => {
                std::os::unix::fs::symlink(f.temp.path(), f.input.join("dir")).unwrap();
                f.run.artifacts[0].path = "dir/raw.json".into();
            }
            6 => f.run.artifacts[0].path = "a\\b".into(),
            _ => {
                std::os::unix::net::UnixListener::bind(f.input.join("socket")).unwrap();
            }
        }
        let result = f.import();
        assert!(!result.issues.is_empty(), "case {case}");
        if case == 1 {
            assert_eq!(result.artifacts.len(), 2);
        }
        if case == 0 {
            assert!(result.artifacts.is_empty());
        }
    }
}

#[test]
fn imports_large_raw_artifacts_without_changing_bytes_or_digest() {
    // SHA-256 of the JSON below padded with ASCII spaces to each size.
    for (size, sha256) in [
        (
            18_227_388,
            "cd6879c59ae565384faba7384e9254a2c7cf606cbac82c81a75ca34ad369763c",
        ),
        (
            64 * 1024 * 1024,
            "4e452fbb764a9cedcb50690ff49d00eb101b74ef603843aeb8c83d2bfbb4d854",
        ),
    ] {
        let mut f = Fixture::new(ReportFormat::VitestJson);
        let mut bytes = b"{\n  \"symbols\": [\"Example\"]\n}\n".to_vec();
        bytes.resize(size, b' ');
        let digest = RawByteDigest {
            kind: RawHashKind::RawByteSha256,
            sha256: policy_contracts::Sha256Digest::parse(sha256).unwrap(),
        };
        let path = "symbols.json";
        fs::write(f.input.join(path), &bytes).unwrap();
        f.run.artifacts.push(ArtifactV1 {
            id: RecordId::parse("symbols").unwrap(),
            path: path.into(),
            role: ArtifactRole::Other,
            digest: digest.clone(),
        });

        let record = f.import();
        assert!(record.issues.is_empty(), "{:?}", record.issues);
        let artifact = record
            .artifacts
            .iter()
            .find(|artifact| artifact.original_path == path)
            .unwrap();
        assert_eq!(artifact.size, size as u64);
        assert_eq!(artifact.digest, digest);
        assert!(
            fs::read(f.output().join(&artifact.stored_file)).unwrap() == bytes,
            "preserved bytes differ for the {size}-byte artifact"
        );

        let (_, code) = policy_cli::evaluate_scope_json(
            &serde_json::to_vec(&f.expected).unwrap(),
            &fs::read(f.output().join("observations.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(code, 0);
    }
}

#[test]
fn rejects_artifact_one_byte_over_64_mib() {
    let f = Fixture::new(ReportFormat::VitestJson);
    let path = f.input.join("raw.json");
    let size = 64 * 1024 * 1024 + 1;
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(size)
        .unwrap();

    let record = f.import();
    assert!(record.issues.iter().any(|issue| {
        matches!(issue.code, IssueCode::Artifact)
            && issue.location == "raw.json"
            && issue.detail == "artifact size or total 256 MiB limit exceeded; original retained"
    }));
    assert!(record.artifacts.is_empty());
    assert!(record.verified_observations().is_none());
    assert_eq!(fs::metadata(path).unwrap().len(), size);
}

#[test]
fn output_is_fresh_disjoint_and_never_overwritten() {
    let f = Fixture::new(ReportFormat::VitestJson);
    assert!(import_run(
        &f.input,
        &f.input.join("out"),
        &f.expected,
        &f.identity,
        &f.run
    )
    .is_err());
    assert!(!f.input.join("out").exists());
    f.import();
    let before = fs::read(f.output().join("import.json")).unwrap();
    assert!(import_run(&f.input, &f.output(), &f.expected, &f.identity, &f.run).is_err());
    assert_eq!(before, fs::read(f.output().join("import.json")).unwrap());
}

#[test]
fn failed_native_tests_are_retained_without_a_scope_decision() {
    let mut f = Fixture::new(ReportFormat::VitestJson);
    let mut v = f.raw();
    v["numPassedTests"] = json!(0);
    v["numFailedTests"] = json!(1);
    v["success"] = json!(false);
    v["testResults"][0]["assertionResults"][0]["status"] = json!("failed");
    f.replace_raw(v);
    f.run.test_observations[0].counts.passed = 0;
    f.run.test_observations[0].counts.failed = 1;
    f.run.test_observations[0].tests[0].outcome = TestOutcome::Failed;
    f.run.observations[0].completion = CompletionV1::Exited { code: 1 };
    let result = f.import();
    assert!(result.issues.is_empty(), "{:?}", result.issues);
    assert_eq!(result.reports[0].observation.counts.failed, 1);
    assert!(!result.reports[0].report.successful);
    let wire = serde_json::to_value(result).unwrap();
    assert!(wire.get("status").is_none());
    assert!(wire.get("evidence").is_none());
}

#[test]
fn nested_artifacts_and_symlinked_roots_have_no_implicit_path_exceptions() {
    let mut f = Fixture::new(ReportFormat::VitestJson);
    fs::create_dir(f.input.join("reports")).unwrap();
    fs::rename(f.input.join("raw.json"), f.input.join("reports/raw.json")).unwrap();
    f.run.artifacts[0].path = "reports/raw.json".into();
    assert!(f.import().issues.is_empty());

    let f = Fixture::new(ReportFormat::VitestJson);
    let alias = f.temp.path().canonicalize().unwrap().join("alias");
    std::os::unix::fs::symlink(&f.input, &alias).unwrap();
    let record = import_run(&alias, &f.output(), &f.expected, &f.identity, &f.run).unwrap();
    assert!(!record.issues.is_empty());
    assert!(record.artifacts.is_empty());
    assert!(f.output().join("complete").exists());
    assert!(import_run(
        &f.input,
        &alias.join("output"),
        &f.expected,
        &f.identity,
        &f.run
    )
    .is_err());
    assert!(!f.input.join("output").exists());
}

#[test]
fn failed_process_logs_survive_even_when_no_raw_report_was_produced() {
    let mut f = Fixture::new(ReportFormat::VitestJson);
    f.run.observations[0].completion = CompletionV1::Error {
        detail: RecordId::parse("native tool failed").unwrap(),
    };
    f.run.test_observations.clear();
    f.run.mappings.clear();
    fs::remove_file(f.input.join("raw.json")).unwrap();
    let log = b"native tool failed before producing report\n";
    fs::write(f.input.join("stderr.log"), log).unwrap();
    f.run.artifacts.push(ArtifactV1 {
        id: RecordId::parse("stderr").unwrap(),
        path: "stderr.log".into(),
        role: ArtifactRole::CommandLog,
        digest: raw_digest(log),
    });
    let record = f.import();
    assert!(!record.issues.is_empty());
    assert_eq!(record.artifacts.len(), 1);
    assert_eq!(
        fs::read(f.output().join(&record.artifacts[0].stored_file)).unwrap(),
        log
    );
    assert!(fs::read_to_string(f.output().join("run.json"))
        .unwrap()
        .contains("native tool failed"));
    assert!(record.reports.is_empty());
}

#[path = "../../project-verification/tests/common/mod.rs"]
mod project_fixture;

#[test]
fn importer_verifier_command_and_project_normalization_agree_on_failed_fixture() {
    for failed in [false, true] {
        let mut f = Fixture::new(ReportFormat::VitestJson);
        if failed {
            let mut v = f.raw();
            v["numPassedTests"] = json!(0);
            v["numFailedTests"] = json!(1);
            v["success"] = json!(false);
            v["testResults"][0]["assertionResults"][0]["status"] = json!("failed");
            f.replace_raw(v);
            f.run.test_observations[0].counts.passed = 0;
            f.run.test_observations[0].counts.failed = 1;
            f.run.test_observations[0].tests[0].outcome = TestOutcome::Failed;
            f.run.observations[0].completion = CompletionV1::Exited { code: 1 };
        }
        let record = f.import();
        assert!(record.issues.is_empty(), "{:?}", record.issues);
        let imported = record.verified_observations().unwrap();
        let evaluation = policy_native_verifier::evaluate_scope(&f.expected, imported).unwrap();
        let (result, exit) = policy_cli::evaluate_scope_json(
            &serde_json::to_vec(&f.expected).unwrap(),
            &fs::read(f.output().join("observations.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(exit, if failed { 2 } else { 0 });
        assert_eq!(result, evaluation.result);
        assert_eq!(result.trust, LocalTrust::LocalUntrusted);
        assert_eq!(result.review, ReviewGate::Unmet);

        // Feed exactly the same report bytes through the compatibility normalizer.
        let root = tempfile::tempdir().unwrap();
        let request = project_fixture::request(root.path());
        let config = project_verification::run::prepare(&request)
            .unwrap()
            .configurations
            .remove(0);
        let raw = fs::read(f.input.join("raw.json")).unwrap();
        fs::create_dir(root.path().join("reports")).unwrap();
        fs::write(root.path().join("reports/unit.json"), &raw).unwrap();
        let mut collection = project_fixture::collection(&request, &config, &raw);
        if failed {
            collection.record.execution.exit_code = Some(1);
            collection.record.execution.status = policy_contracts::ExecutionStatus::Failed;
            collection.evidence.status = policy_contracts::ExecutionStatus::Failed;
            project_fixture::reseal(&mut collection);
        }
        let normalized =
            project_verification::run::normalize_collection(&request, config, collection).unwrap();
        let native_evidence = evaluation.evidence.as_ref().unwrap();
        assert_eq!(
            normalized.evidence.status,
            native_evidence.sensors[0].status
        );
        let mut sensor = normalized.evidence;
        sensor.sensor_id = native_evidence.sensors[0].sensor_id.clone();
        let comparison = policy_core::evaluate_sensor_evidence(
            &evaluation.profile,
            &[sensor.sensor_id.clone()],
            &[sensor],
            native_evidence.test_adequacy.as_ref(),
        );
        assert_eq!(comparison.reasons, evaluation.core_reasons);
        if failed {
            assert!(comparison.has_reason("PK-SENSOR-FAILED"));
        }
    }
}

#[test]
fn rejected_imports_never_export_verified_observations() {
    let f = Fixture::new(ReportFormat::VitestJson);
    fs::write(f.input.join("raw.json"), b"tampered").unwrap();
    let record = f.import();
    assert!(record.verified_observations().is_none());
    assert!(!f.output().join("observations.json").exists());
}

#[test]
fn parser_level_failure_survives_even_when_all_tests_pass() {
    let mut f = Fixture::new(ReportFormat::VitestJson);
    let mut raw = f.raw();
    raw["testResults"][0]["message"] = json!("suite teardown failed");
    f.replace_raw(raw);
    let record = f.import();
    assert!(record.issues.is_empty(), "{:?}", record.issues);
    let observations = record.verified_observations().unwrap();
    assert_eq!(observations.unsuccessful_reports.len(), 1);
    let e = policy_native_verifier::evaluate_scope(&f.expected, observations).unwrap();
    assert_eq!(e.result.status, ScopeStatus::NonPass);
    assert!(e.core_reasons.iter().any(|r| r.code == "PK-SENSOR-FAILED"));
}
