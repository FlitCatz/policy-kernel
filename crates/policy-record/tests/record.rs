#![cfg(unix)]

use policy_native_contracts::{CompletionV1, NativeRunV1};
use serde_json::json;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

struct Checkout {
    _temp: TempDir,
    root: std::path::PathBuf,
    output: std::path::PathBuf,
}

impl Checkout {
    fn new(checks: serde_json::Value, template: serde_json::Value) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join("run");
        let root = temp.path().join("repo");
        fs::create_dir_all(root.join("app")).unwrap();
        fs::write(root.join("app/source.txt"), "source\n").unwrap();
        fs::write(root.join(".gitignore"), "app/result.json\n").unwrap();
        write_json(&root.join("checks.json"), &checks);
        write_json(&root.join("scope.json"), &template);
        for args in [
            vec!["init", "-q"],
            vec!["add", "."],
            vec![
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "fixture",
            ],
        ] {
            assert!(Command::new("git")
                .args(args)
                .current_dir(&root)
                .status()
                .unwrap()
                .success());
        }
        Self {
            _temp: temp,
            root,
            output,
        }
    }

    fn invoke(&self, action: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_policy-record"))
            .args([
                action,
                "--checks",
                "checks.json",
                "--template",
                "scope.json",
            ])
            .args(args)
            .current_dir(&self.root)
            .output()
            .unwrap()
    }

    fn expected(&self) -> std::path::PathBuf {
        self.output.with_file_name("expected.json")
    }

    fn prepare(&self) -> Output {
        self.invoke(
            "prepare-scope",
            &[
                "--repository",
                "example/repo",
                "--output",
                self.expected().to_str().unwrap(),
            ],
        )
    }

    fn record(&self) -> Output {
        self.invoke(
            "record",
            &[
                "--expected",
                self.expected().to_str().unwrap(),
                "--run-id",
                "test-run",
                "--scope-id",
                "test-scope",
                "--output",
                self.output.to_str().unwrap(),
            ],
        )
    }

    fn read_run(&self) -> NativeRunV1 {
        serde_json::from_slice(&fs::read(self.output.join("run.json")).unwrap()).unwrap()
    }
}

fn write_json(path: &Path, value: &serde_json::Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

fn success(result: Output) {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn records_checked_out_head_and_runs_literal_argv_in_relative_cwd() {
    let checkout = Checkout::new(
        json!({
            "configuration_files": ["app/source.txt"],
            "observations": [{"id":"check","command":{"cwd":"app","argv":["test","source.txt","-ef","source.txt"]}}]
        }),
        json!({
            "maximum_age_seconds": 600,
            "observations": [{"rule":{"id":"check","accepted_exit_codes":[0],"tests":null}}],
            "requirements":[{"id":"app","process_checks":["check"]}]
        }),
    );
    success(checkout.prepare());
    success(checkout.record());
    let run = checkout.read_run();
    let git = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&checkout.root)
        .output()
        .unwrap();
    assert_eq!(
        run.subject.source.head.as_str(),
        String::from_utf8(git.stdout).unwrap().trim()
    );
    let observed = &run.observations[0];
    assert_eq!(observed.command.cwd, "app");
    assert_eq!(
        observed.command.argv,
        ["test", "source.txt", "-ef", "source.txt"]
    );
    assert!(matches!(
        observed.completion,
        CompletionV1::Exited { code: 0 }
    ));
    assert!(observed.started_at <= observed.completed_at);
}

fn suite_checkout(argv: &[&str]) -> Checkout {
    Checkout::new(
        json!({
            "configuration_files": [],
            "observations": [
                {"id":"frontend-build", "command":{"cwd":".","argv":["true"]}},
                {"id":"backend-test", "command":{"cwd":"app","argv":argv},"report":"app/result.json"}
            ]
        }),
        json!({
            "maximum_age_seconds": 600,
            "observations": [
                {"rule":{"id":"frontend-build","accepted_exit_codes":[0],"tests":null}},
                {"rule":{"id":"backend-test","accepted_exit_codes":[0],"tests":{
                    "minimum_discovered":1,"minimum_executed":1,"minimum_passed":1,
                    "maximum_failed":0,"maximum_skipped":0,"maximum_retries":0
                }},"parser":{"id":"trx","version":"vstest-trx-17.14.1/v1"}}
            ],
            "requirements":[
                {"id":"frontend","process_checks":["frontend-build"]},
                {"id":"backend","kind":"changed_behavior","minimum_executed_tests":1,"suites":["backend-test"]}
            ]
        }),
    )
}

#[test]
fn preserves_failed_command_and_hashes_report_before_import() {
    let checkout = suite_checkout(&["sh", "-c", "printf abc > result.json; exit 7"]);
    success(checkout.prepare());
    success(checkout.record());
    let run = checkout.read_run();
    assert!(matches!(
        run.observations[1].completion,
        CompletionV1::Exited { code: 7 }
    ));
    assert_eq!(run.artifacts.len(), 1);
    let artifact = &run.artifacts[0];
    assert_eq!(artifact.id.as_str(), "backend-test");
    assert_eq!(
        artifact.digest.sha256.as_str(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        fs::read(checkout.output.join("artifacts").join(&artifact.path)).unwrap(),
        b"abc"
    );
    assert!(run.test_observations.is_empty());
    assert!(run.mappings.is_empty());
}

#[test]
fn importer_rejects_a_mixed_scope_with_a_missing_backend_report() {
    use policy_contracts::ExecutionId;
    use policy_native_contracts::RecordId;
    use policy_native_importer::{import_run, ExpectedIdentity};

    let checkout = suite_checkout(&["true"]);
    success(checkout.prepare());
    success(checkout.record());

    let run = checkout.read_run();
    assert_eq!(run.observations.len(), 2);
    assert!(run.artifacts.is_empty());
    let expected = serde_json::from_slice(&fs::read(checkout.expected()).unwrap()).unwrap();
    let imported = import_run(
        &checkout.output.join("artifacts").canonicalize().unwrap(),
        &checkout
            .output
            .parent()
            .unwrap()
            .canonicalize()
            .unwrap()
            .join("imported"),
        &expected,
        &ExpectedIdentity {
            run_id: ExecutionId::parse("test-run").unwrap(),
            scope_id: RecordId::parse("test-scope").unwrap(),
        },
        &run,
    )
    .unwrap();
    assert!(imported.verified_observations().is_none());
    assert!(imported.issues.iter().any(|issue| issue
        .detail
        .contains("suite observation has no raw report claim")));
}

#[test]
fn refuses_stale_reports_without_running_the_checks() {
    let checkout = suite_checkout(&["sh", "-c", "printf new > result.json"]);
    success(checkout.prepare());
    let report = checkout.root.join("app/result.json");
    fs::write(&report, b"old").unwrap();

    let result = checkout.record();
    assert_eq!(result.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&result.stderr).contains("report already exists"));
    assert!(!checkout.output.exists());
    assert_eq!(fs::read(report).unwrap(), b"old");
}

#[test]
fn refuses_a_scope_prepared_for_an_older_commit() {
    let checkout = suite_checkout(&["sh", "-c", "printf new > result.json"]);
    success(checkout.prepare());
    assert!(Command::new("git")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-qm",
            "new head"
        ])
        .current_dir(&checkout.root)
        .status()
        .unwrap()
        .success());

    let result = checkout.record();
    assert_eq!(result.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&result.stderr).contains("differ from the prepared scope"));
    assert!(!checkout.output.exists());
    assert!(!checkout.root.join("app/result.json").exists());
}

fn git(root: &Path, args: &[&str]) {
    assert!(Command::new("git")
        .args(args)
        .current_dir(root)
        .status()
        .unwrap()
        .success());
}

fn process_checkout(maximum_age_seconds: u64, argv: &[&str]) -> Checkout {
    Checkout::new(
        json!({
            "configuration_files": ["app/source.txt"],
            "observations": [{"id":"check","command":{"cwd":".","argv":argv}}]
        }),
        json!({
            "maximum_age_seconds": maximum_age_seconds,
            "observations": [{"rule":{"id":"check","accepted_exit_codes":[0],"tests":null}}],
            "requirements":[{"id":"app","process_checks":["check"]}]
        }),
    )
}

fn check_out_with_crlf(checkout: &Checkout) {
    fs::write(
        checkout.root.join(".gitattributes"),
        "app/source.txt text eol=crlf\n",
    )
    .unwrap();
    git(&checkout.root, &["add", ".gitattributes"]);
    git(
        &checkout.root,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "crlf checkout",
        ],
    );
    fs::remove_file(checkout.root.join("app/source.txt")).unwrap();
    git(&checkout.root, &["checkout", "--", "app/source.txt"]);
    assert_eq!(
        fs::read(checkout.root.join("app/source.txt")).unwrap(),
        b"source\r\n"
    );
}

#[test]
fn accepts_clean_configuration_checked_out_with_crlf() {
    let checkout = process_checkout(600, &["true"]);
    check_out_with_crlf(&checkout);
    success(checkout.prepare());
    success(checkout.record());
    assert_eq!(checkout.read_run().observations.len(), 1);
}

#[test]
fn refuses_configuration_edits_hidden_from_git_status() {
    let checkout = process_checkout(600, &["true"]);
    check_out_with_crlf(&checkout);
    fs::write(checkout.root.join("app/source.txt"), b"edited\r\n").unwrap();
    git(
        &checkout.root,
        &["update-index", "--assume-unchanged", "app/source.txt"],
    );

    let result = checkout.prepare();
    assert_eq!(result.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&result.stderr)
        .contains("input differs from committed bytes: app/source.txt"));
    assert!(!checkout.expected().exists());
}

#[test]
fn refuses_to_publish_checks_that_finish_after_the_recording_window() {
    let checkout = process_checkout(3, &["sleep", "5"]);
    success(checkout.prepare());

    let result = checkout.record();
    assert_eq!(result.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&result.stderr).contains("run prepare-scope again"));
    assert!(!checkout.output.join("run.json").exists());
}

#[test]
fn refuses_source_edits_hidden_by_index_flags() {
    for flag in ["--skip-worktree", "--assume-unchanged"] {
        let checkout = suite_checkout(&["true"]);
        success(checkout.prepare());
        fs::write(checkout.root.join("app/source.txt"), "edited\n").unwrap();
        git(&checkout.root, &["update-index", flag, "app/source.txt"]);

        for result in [checkout.record(), checkout.prepare()] {
            assert_eq!(result.status.code(), Some(64), "{flag}");
            assert!(
                String::from_utf8_lossy(&result.stderr).contains("skip-worktree"),
                "{flag}"
            );
        }
        assert!(!checkout.output.exists(), "{flag}");
    }
}
