//! Regenerates the signed local gate fixtures after a verifier version change.
//!
//! The signed result digest embeds the verifier version, so every recorded
//! signature must be replaced. Two paths do this, both run deliberately:
//!
//! - `refresh_signed_local_fixtures` (ignored) re-signs `gate-local-signed.json`
//!   and `gate-local-variants.json` from their stored statements.
//! - With `POLICY_REFRESH_FIXTURE_SIGNATURES` set, each recorded-signature test
//!   signs the statement it builds and rewrites its fixture. Run the whole gate
//!   suite that way once, then run it again without the variable.
//!
//! Each fixture file gets one fresh Ed25519 key, held only in this process and
//! removed when it exits. Only the public registry line is written to a fixture.
//! The sshsig construction mirrors `crates/policy-ci/tests/support/local_signing.rs`.

use base64::{engine::general_purpose::STANDARD, Engine};
use policy_core::canonical_json;
use policy_local_attest::GateStatement;
use policy_native_contracts::ExpectedScopeV1;
use policy_native_verifier::{evaluate_scope, ImportedObservationsV1};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
const REFRESH_ENV: &str = "POLICY_REFRESH_FIXTURE_SIGNATURES";
const GATE_NAMESPACE: &str = "policy-kernel/gate-local-attestation/v1";
const OTHER_NAMESPACE: &str = "policy-kernel/local-runner-attestation/v1";
const SK: &str = "sk-ssh-ed25519@openssh.com";
const APPLICATION: &[u8] = b"ssh:fixture";
const USER_PRESENCE: u8 = 0x01;

/// A recorded-signature fixture: its file name for a refresh, and its text for a normal run.
#[derive(Clone, Copy)]
pub(super) struct Recorded {
    file: &'static str,
    text: &'static str,
}

impl Recorded {
    pub(super) const fn new(file: &'static str, text: &'static str) -> Self {
        Self { file, text }
    }

    /// The signature and signers line for one case.
    ///
    /// A normal run reads the recorded pair. A refresh run signs `statement` with
    /// this file's key and rewrites the file's signers line and this case's signature.
    pub(super) fn signature_for(&self, case: &str, statement: &Value) -> (String, String) {
        if std::env::var_os(REFRESH_ENV).is_none() {
            let recorded: Value = serde_json::from_str(self.text).unwrap();
            return (
                recorded["signatures"][case].as_str().unwrap().into(),
                recorded["signers"].as_str().unwrap().into(),
            );
        }
        let mut signers = SIGNERS.get_or_init(Default::default).lock().unwrap();
        let signer = signers.entry(self.file).or_insert_with(Signer::new);
        let signature = signer.sign_statement(statement, USER_PRESENCE, GATE_NAMESPACE);
        let registry = signer.registry_line(GATE_NAMESPACE);
        let mut document = read(self.file);
        document["signers"] = json!(registry);
        document["signatures"][case] = json!(signature);
        write(self.file, &document);
        (signature, registry)
    }
}

/// One ephemeral key per fixture file, shared by the cases that file records.
static SIGNERS: OnceLock<Mutex<BTreeMap<&'static str, Signer>>> = OnceLock::new();

/// Ephemeral signer: its private key lives only in `dir`, removed on drop.
struct Signer {
    dir: tempfile::TempDir,
    blob: Vec<u8>,
}

fn string(bytes: &[u8]) -> Vec<u8> {
    let mut out = (bytes.len() as u32).to_be_bytes().to_vec();
    out.extend(bytes);
    out
}

fn openssl_program() -> String {
    std::env::var("POLICY_TEST_OPENSSL").unwrap_or_else(|_| "openssl".into())
}

fn openssl_stdout(dir: &Path, args: &[&str], input: &Path) -> Vec<u8> {
    let output = Command::new(openssl_program())
        .args(args)
        .arg(input)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

impl Signer {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("local.key");
        let status = Command::new(openssl_program())
            .args(["genpkey", "-algorithm", "ED25519", "-out"])
            .arg(&key)
            .status()
            .unwrap();
        assert!(status.success());
        let der = Command::new(openssl_program())
            .args(["pkey", "-in"])
            .arg(&key)
            .args(["-pubout", "-outform", "DER"])
            .output()
            .unwrap()
            .stdout;
        let public = &der[der.len() - 32..];
        let mut blob = string(SK.as_bytes());
        blob.extend(string(public));
        blob.extend(string(APPLICATION));
        Self { dir, blob }
    }

    fn key(&self) -> PathBuf {
        self.dir.path().join("local.key")
    }

    /// The registry line the gate reads, with the same shape as the recorded fixtures.
    fn registry_line(&self, namespace: &str) -> String {
        format!(
            "runner-test namespaces=\"{namespace}\" {SK} {}\n",
            STANDARD.encode(&self.blob)
        )
    }

    fn sign(&self, payload: &[u8], flags: u8, namespace: &str) -> String {
        let work = self.dir.path();
        let input = work.join("input");
        fs::write(&input, payload).unwrap();
        let hash = openssl_stdout(work, &["dgst", "-sha512", "-binary"], &input);
        let mut message = b"SSHSIG".to_vec();
        message.extend(string(namespace.as_bytes()));
        message.extend(string(b""));
        message.extend(string(b"sha512"));
        message.extend(string(&hash));

        fs::write(&input, APPLICATION).unwrap();
        let mut fido = openssl_stdout(work, &["dgst", "-sha256", "-binary"], &input);
        fido.push(flags);
        fido.extend(1u32.to_be_bytes());
        fs::write(&input, &message).unwrap();
        fido.extend(openssl_stdout(
            work,
            &["dgst", "-sha256", "-binary"],
            &input,
        ));
        fs::write(&input, &fido).unwrap();
        let signature = Command::new(openssl_program())
            .args(["pkeyutl", "-sign", "-rawin", "-inkey"])
            .arg(self.key())
            .arg("-in")
            .arg(&input)
            .output()
            .unwrap();
        assert!(signature.status.success());

        let mut inner = string(SK.as_bytes());
        inner.extend(string(&signature.stdout));
        inner.push(flags);
        inner.extend(1u32.to_be_bytes());

        let mut outer = b"SSHSIG".to_vec();
        outer.extend(1u32.to_be_bytes());
        outer.extend(string(&self.blob));
        outer.extend(string(namespace.as_bytes()));
        outer.extend(string(b""));
        outer.extend(string(b"sha512"));
        outer.extend(string(&inner));
        format!(
            "-----BEGIN SSH SIGNATURE-----\n{}\n-----END SSH SIGNATURE-----\n",
            STANDARD.encode(outer)
        )
    }

    /// Sign the gate statement exactly as the gate canonicalizes it.
    fn sign_statement(&self, statement: &Value, flags: u8, namespace: &str) -> String {
        let typed: GateStatement = serde_json::from_value(statement.clone()).unwrap();
        self.sign(&canonical_json(&typed).unwrap(), flags, namespace)
    }
}

fn read(name: &str) -> Value {
    serde_json::from_str(&fs::read_to_string(Path::new(FIXTURES).join(name)).unwrap()).unwrap()
}

fn write(name: &str, document: &Value) {
    let mut text = serde_json::to_string_pretty(document).unwrap();
    text.push('\n');
    fs::write(Path::new(FIXTURES).join(name), text).unwrap();
}

#[test]
#[ignore = "regenerates signed fixtures; run deliberately after a verifier version change"]
fn refresh_signed_local_fixtures() {
    let mut signed = read("gate-local-signed.json");
    let mut variants = read("gate-local-variants.json");
    let signer = Signer::new();
    signed["signers"] = json!(signer.registry_line(GATE_NAMESPACE));

    let expected: ExpectedScopeV1 = serde_json::from_value(signed["expected"].clone()).unwrap();
    let observations: ImportedObservationsV1 =
        serde_json::from_value(signed["observations"].clone()).unwrap();
    let result = evaluate_scope(&expected, &observations).unwrap().result;
    let digest = serde_json::to_value(result.digest().unwrap()).unwrap();

    for (envelope, flags) in [("attestation", USER_PRESENCE), ("no_presence", 0)] {
        let statement = &mut signed[envelope]["statement"];
        statement["run"]["result_digest"] = digest.clone();
        let value = signer.sign_statement(statement, flags, GATE_NAMESPACE);
        signed[envelope]["signature"]["value"] = json!(value);
    }

    let main = signed["attestation"]["statement"].clone();

    let mut interval = main.clone();
    interval["run"]["started_at"] = variants["interval_start"].clone();
    variants["interval_signature"] =
        json!(signer.sign_statement(&interval, USER_PRESENCE, GATE_NAMESPACE));

    variants["other_namespace_signature"] =
        json!(signer.sign_statement(&main, USER_PRESENCE, OTHER_NAMESPACE));

    for case in variants["policies"].as_object_mut().unwrap().values_mut() {
        let mut statement = main.clone();
        statement["policy_sha256"] = case["policy_sha256"].clone();
        case["signature"] = json!(signer.sign_statement(&statement, USER_PRESENCE, GATE_NAMESPACE));
    }

    let mut previous = main.clone();
    previous["run"]["result_digest"] = variants["previous_verifier"]["result_digest"].clone();
    variants["previous_verifier"]["signature"] =
        json!(signer.sign_statement(&previous, USER_PRESENCE, GATE_NAMESPACE));
    variants["previous_verifier"]["signers"] = json!(signer.registry_line(GATE_NAMESPACE));

    write("gate-local-signed.json", &signed);
    write("gate-local-variants.json", &variants);
}
