#![cfg(unix)]
use std::{fs, process::Command};

#[test]
fn refusals_never_send_control_characters_to_the_terminal() {
    let temp = tempfile::tempdir().unwrap();
    let expected = temp.path().join("expected.json");
    fs::write(&expected, r#"{"\u001b[2J\u009b\nSigned\u0007é":1}"#).unwrap();
    let path = |name: &str| temp.path().join(name);
    let output = Command::new(env!("CARGO_BIN_EXE_policy-local-attest"))
        .args(["--base", "HEAD", "--run-id", "run", "--scope-id", "scope"])
        .args(["--runner-id", "runner", "--signer", "/usr/bin/false"])
        .arg("--repo")
        .arg(temp.path())
        .arg("--expected")
        .arg(&expected)
        .arg("--run")
        .arg(path("run.json"))
        .arg("--artifacts")
        .arg(path("raw"))
        .arg("--output")
        .arg(path("out"))
        .args(["--", "/usr/bin/false"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let error = String::from_utf8(output.stderr).unwrap();
    let line = error.strip_suffix('\n').unwrap();
    assert!(!line.chars().any(char::is_control), "{line:?}");
    assert!(line.contains(r"\u{1b}[2J\u{9b}\nSigned\u{7}é"), "{line:?}");
}
