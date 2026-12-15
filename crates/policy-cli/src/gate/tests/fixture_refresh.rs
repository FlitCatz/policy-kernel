//! Regenerates the signed local gate fixtures after a verifier version change.
//!
//! The signed result digest embeds the verifier version, so every recorded
//! signature must be replaced. Two paths do this, both run deliberately:
//!
//! - `refresh_signed_local_fixtures` (ignored) re-signs `gate-local-signed.json`
//!   and `gate-local-variants.json` from their stored statements.
//! - With `POLICY_REFRESH_FIXTURE_SIGNATURES` set, each recorded-signature test
//!   signs the statement it builds and stages it. A fixture file is rewritten
//!   only when every case it records has been staged, so a partial run leaves
//!   the file unchanged and never mixes keys.
//!
//! Each fixture file gets one fresh Ed25519 key, held only in this process. Only
//! the public registry line is written to a fixture. The signature construction
//! is the software-key helper that `policy-ci` tests share, included by path.

#[path = "../../../../policy-ci/tests/support/local_signing.rs"]
mod local_signing;

use base64::{engine::general_purpose::STANDARD, Engine};
use local_signing::{SoftwareKey, SK};
use policy_core::canonical_json;
use policy_local_attest::GateStatement;
use policy_native_contracts::ExpectedScopeV1;
use policy_native_verifier::{evaluate_scope, ImportedObservationsV1};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
const REFRESH_ENV: &str = "POLICY_REFRESH_FIXTURE_SIGNATURES";
const GATE_NAMESPACE: &str = "policy-kernel/gate-local-attestation/v1";
const APPLICATION: &[u8] = b"ssh:fixture";
const USER_PRESENCE: u8 = 0x01;

/// A recorded-signature fixture: its file name for a refresh, and its text for a normal run.
#[derive(Clone, Copy)]
pub(super) struct Recorded {
    file: &'static str,
    text: &'static str,
}

/// One fixture file's staging: its key lives until the file is written, then is dropped.
/// Completed files keep only their signed payloads and signatures, never a key.
struct Staged {
    signer: Option<Signer>,
    registry: String,
    cases: BTreeMap<String, (Vec<u8>, String)>,
}

static STAGED: Mutex<BTreeMap<&'static str, Staged>> = Mutex::new(BTreeMap::new());

impl Recorded {
    pub(super) const fn new(file: &'static str, text: &'static str) -> Self {
        Self { file, text }
    }

    /// The signature and signers line for one case.
    ///
    /// A normal run reads the recorded pair. A refresh run signs `statement` with
    /// this file's key, stages it, and rewrites the file once every recorded case
    /// has been staged.
    pub(super) fn signature_for(&self, case: &str, statement: &Value) -> (String, String) {
        if std::env::var_os(REFRESH_ENV).is_none() {
            let recorded: Value = serde_json::from_str(self.text).unwrap();
            return (
                recorded["signatures"][case].as_str().unwrap().into(),
                recorded["signers"].as_str().unwrap().into(),
            );
        }
        let recorded: Value = serde_json::from_str(self.text).unwrap();
        let cases: BTreeSet<String> = recorded["signatures"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert!(
            cases.contains(case),
            "{case} is not a case recorded in {}",
            self.file
        );
        let payload = gate_payload(statement);
        let mut staged = STAGED.lock().unwrap();
        let entry = staged.entry(self.file).or_insert_with(|| Staged {
            signer: Some(Signer::new()),
            registry: String::new(),
            cases: BTreeMap::new(),
        });
        // A case built again, by the same or another test, reuses the signature staged for
        // it when the statement is the same, whether or not the file is complete yet.
        if let Some((staged_payload, signature)) = entry.cases.get(case) {
            assert_eq!(
                staged_payload, &payload,
                "{case} builds two different statements in {}",
                self.file
            );
            return (signature.clone(), entry.registry.clone());
        }
        let signer = entry
            .signer
            .as_ref()
            .expect("a file without a staged key has every recorded case");
        let signature = signer.sign(&payload, USER_PRESENCE, GATE_NAMESPACE);
        entry.registry = signer.registry_line(GATE_NAMESPACE);
        entry
            .cases
            .insert(case.into(), (payload, signature.clone()));
        if entry.cases.keys().eq(cases.iter()) {
            let signatures: BTreeMap<&String, &String> = entry
                .cases
                .iter()
                .map(|(name, (_, value))| (name, value))
                .collect();
            let mut document = read(self.file);
            document["signers"] = json!(entry.registry);
            document["signatures"] = json!(signatures);
            write(self.file, &document);
            entry.signer = None;
        }
        (signature, entry.registry.clone())
    }
}

/// Ephemeral signer: the private key is held in memory only. Each signature writes
/// it to a temporary folder that is removed when that signature returns, so a partial
/// or failed run leaves no key file behind.
struct Signer {
    key: Vec<u8>,
    blob: Vec<u8>,
}

fn openssl_program() -> PathBuf {
    PathBuf::from(std::env::var("POLICY_TEST_OPENSSL").unwrap_or_else(|_| "openssl".into()))
}

impl Signer {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let openssl = openssl_program();
        let path = dir.path().join("local.key");
        let status = Command::new(&openssl)
            .args(["genpkey", "-algorithm", "ED25519", "-out"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let der = Command::new(&openssl)
            .args(["pkey", "-in"])
            .arg(&path)
            .args(["-pubout", "-outform", "DER"])
            .output()
            .unwrap()
            .stdout;
        let public = &der[der.len() - 32..];
        let mut blob = local_signing::string(SK.as_bytes());
        blob.extend(local_signing::string(public));
        blob.extend(local_signing::string(APPLICATION));
        let key = fs::read(&path).unwrap();
        Self { key, blob }
    }

    /// The registry line the gate reads, with the same shape as the recorded fixtures.
    fn registry_line(&self, namespace: &str) -> String {
        format!(
            "runner-test namespaces=\"{namespace}\" {SK} {}\n",
            STANDARD.encode(&self.blob)
        )
    }

    fn sign(&self, payload: &[u8], flags: u8, namespace: &str) -> String {
        let openssl = openssl_program();
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("local.key"), &self.key).unwrap();
        SoftwareKey {
            openssl: &openssl,
            root: dir.path(),
            blob: &self.blob,
        }
        .sign(payload, flags, namespace)
    }

    fn sign_statement(&self, statement: &Value, flags: u8, namespace: &str) -> String {
        self.sign(&gate_payload(statement), flags, namespace)
    }
}

/// The bytes the gate verifies a signature over: the statement in canonical form.
fn gate_payload(statement: &Value) -> Vec<u8> {
    let typed: GateStatement = serde_json::from_value(statement.clone()).unwrap();
    canonical_json(&typed).unwrap()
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
        json!(signer.sign_statement(&main, USER_PRESENCE, local_signing::NS));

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
