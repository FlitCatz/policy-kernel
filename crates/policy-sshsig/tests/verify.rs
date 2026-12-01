#![cfg(unix)]
use base64::{engine::general_purpose::STANDARD, Engine};
use policy_contracts::UtcTimestamp;
use policy_sshsig::{
    bounded_crypto, hardware_type, require_distinct, require_user_presence, wire, RegisteredKey,
    SignedStatement,
};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

const ED25519: &str = "sk-ssh-ed25519@openssh.com";
const ECDSA: &str = "sk-ecdsa-sha2-nistp256@openssh.com";
const SSH_KEYGEN: &str = "/usr/bin/ssh-keygen";

/// Software-generated FIDO-format vector following OpenSSH PROTOCOL.sshsig and
/// PROTOCOL.u2f. OpenSSH is the independent cryptographic oracle.
struct Vector(Value);

impl Vector {
    fn new() -> Self {
        Self(serde_json::from_str(include_str!("fixtures/sshsig.json")).unwrap())
    }

    fn text(&self, field: &str) -> &str {
        self.0[field].as_str().unwrap()
    }

    fn blob(&self) -> Vec<u8> {
        STANDARD.decode(self.text("public_key")).unwrap()
    }

    fn entry(&self, options: &str) -> String {
        format!("runner-1 {options} {ED25519} {}", self.text("public_key"))
    }

    fn verify(&self, options: &str, signature: &str, ssh_keygen: &Path) -> Result<(), String> {
        RegisteredKey::parse(&self.entry(options))
            .unwrap()
            .verify(
                ssh_keygen,
                &SignedStatement {
                    namespace: self.text("namespace"),
                    payload: self.text("payload").as_bytes(),
                    signature,
                },
                &UtcTimestamp::parse("2026-11-26T00:10:00.5Z").unwrap(),
            )
            .map_err(|error| error.to_string())
    }
}

fn string(value: &[u8]) -> Vec<u8> {
    let mut out = (value.len() as u32).to_be_bytes().to_vec();
    out.extend(value);
    out
}

fn key(fields: &[&[u8]]) -> Vec<u8> {
    fields.iter().flat_map(|field| string(field)).collect()
}

fn ecdsa() -> Vec<u8> {
    key(&[ECDSA.as_bytes(), b"nistp256", &[4; 65], b"ssh:"])
}

fn rejection(entry: &str) -> String {
    RegisteredKey::parse(entry)
        .err()
        .unwrap_or_else(|| panic!("accepted {entry:?}"))
        .to_string()
}

fn armor(bytes: &[u8]) -> String {
    format!(
        "-----BEGIN SSH SIGNATURE-----\n{}\n-----END SSH SIGNATURE-----\n",
        STANDARD.encode(bytes)
    )
}

struct Envelope {
    version: u32,
    key: Vec<u8>,
    namespace: &'static [u8],
    reserved: &'static [u8],
    hash: &'static [u8],
    algorithm: Vec<u8>,
    flags: u8,
    inner_tail: &'static [u8],
    outer_tail: &'static [u8],
}

impl Envelope {
    fn new(key: Vec<u8>, algorithm: &str) -> Self {
        Self {
            version: 1,
            key,
            namespace: b"fixture",
            reserved: b"",
            hash: b"sha512",
            algorithm: algorithm.into(),
            flags: 1,
            inner_tail: b"",
            outer_tail: b"",
        }
    }

    fn check(&self, key: &[u8]) -> Result<(), String> {
        let mut inner = string(&self.algorithm);
        inner.extend(string(b"opaque"));
        inner.push(self.flags);
        inner.extend(7u32.to_be_bytes());
        inner.extend(self.inner_tail);
        let mut outer = b"SSHSIG".to_vec();
        outer.extend(self.version.to_be_bytes());
        for field in [&self.key, self.namespace, self.reserved, self.hash, &inner] {
            outer.extend(string(field));
        }
        outer.extend(self.outer_tail);
        require_user_presence(&armor(&outer), key, "fixture").map_err(|error| error.to_string())
    }
}

#[test]
fn registered_hardware_signature_verifies_and_changed_payload_does_not() {
    let vector = Vector::new();
    let options = format!("namespaces=\"{}\"", vector.text("namespace"));
    let signature = vector.text("signature");
    vector
        .verify(&options, signature, Path::new(SSH_KEYGEN))
        .unwrap();
    let mut changed = Vector::new();
    changed.0["payload"] = "other payload".into();
    let error = changed
        .verify(&options, signature, Path::new(SSH_KEYGEN))
        .unwrap_err();
    assert!(error.contains("signature authentication failed"), "{error}");
    let error = vector
        .verify("namespaces=\"other\"", signature, Path::new(SSH_KEYGEN))
        .unwrap_err();
    assert!(error.contains("signature authentication failed"), "{error}");
}

#[test]
fn absent_user_presence_is_refused_before_the_verifier_starts() {
    let vector = Vector::new();
    let error = vector
        .verify(
            "namespaces=\"*\"",
            vector.text("signature_without_presence"),
            Path::new("/no-such-verifier"),
        )
        .unwrap_err();
    assert!(error.contains("requires user presence"), "{error}");
}

#[test]
fn key_validity_windows_are_read_in_utc() {
    let vector = Vector::new();
    let signature = vector.text("signature");
    let temp = tempfile::tempdir().unwrap();
    // Check the pin before running the real verifier, even when the host uses UTC.
    let path = verifier(
        temp.path(),
        &format!("test \"$TZ\" = UTC0 || exit 1\nexec {SSH_KEYGEN} \"$@\""),
    );
    let window = |from: &str, until: &str| {
        vector.verify(
            &format!("valid-after=\"{from}\",valid-before=\"{until}\""),
            signature,
            &path,
        )
    };
    window("20261126000900", "20261126001100").unwrap();
    for (from, until) in [
        ("20261126001001", "20261126001100"),
        ("20261126000800", "20261126000959"),
    ] {
        let error = window(from, until).unwrap_err();
        assert!(error.contains("signature authentication failed"), "{error}");
    }
}

fn verifier(directory: &Path, script: &str) -> PathBuf {
    let path = directory.join("verifier");
    // Another process writes the executable, so no concurrent test can inherit
    // a writable descriptor and make it busy on Linux.
    assert!(Command::new("/bin/sh")
        .args(["-c", "printf '%s' \"$2\" >\"$1\" && chmod 700 \"$1\"", "sh"])
        .arg(&path)
        .arg(format!("#!/bin/sh\n{script}\n"))
        .status()
        .unwrap()
        .success());
    path
}

#[test]
fn verifier_receives_the_openssh_8_9_time_format_in_a_clean_utc_environment() {
    let temp = tempfile::tempdir().unwrap();
    let vector = Vector::new();
    let path = verifier(
        temp.path(),
        "test \"$TZ\" = UTC0 || exit 1\ntest -z \"$HOME\" || exit 1\ncase \"$*\" in *' -O verify-time=20261126001000') ;; *) exit 1 ;; esac",
    );
    vector
        .verify("namespaces=\"*\"", vector.text("signature"), &path)
        .unwrap();
}

#[test]
fn verifier_that_never_finishes_is_stopped_after_ten_seconds() {
    let temp = tempfile::tempdir().unwrap();
    let vector = Vector::new();
    let path = verifier(
        temp.path(),
        r#"/bin/sh -c '
            while test -d "${1%/*}" && test ! -e "$1.stop"; do
                printf . >>"$1"
                /bin/sleep 0.05
            done
        ' sh "$0.heartbeat" &
        wait"#,
    );
    let start = Instant::now();
    let error = vector
        .verify("namespaces=\"*\"", vector.text("signature"), &path)
        .unwrap_err();
    assert!(error.contains("timed out"), "{error}");
    assert!(start.elapsed() >= Duration::from_secs(10));
    assert!(start.elapsed() < Duration::from_secs(30));
    let heartbeat = path.with_extension("heartbeat");
    let stopped = fs::read(&heartbeat).unwrap();
    std::thread::sleep(Duration::from_millis(250));
    let later = fs::read(&heartbeat).unwrap();
    fs::write(path.with_extension("heartbeat.stop"), "").unwrap();
    assert!(!stopped.is_empty(), "the verifier descendant did not run");
    assert_eq!(
        later.len(),
        stopped.len(),
        "the verifier descendant survived"
    );
}

#[test]
fn bounded_crypto_uses_only_explicitly_allowed_environment() {
    let temp = tempfile::tempdir().unwrap();
    let output = temp.path().join("variables");
    let mut command = Command::new("/bin/sh");
    command
        .args([
            "-c",
            r#"printf '%s/%s' "${EXCLUDED_VALUE-unset}" "${ALLOWED_VALUE-unset}" >"$1""#,
            "sh",
        ])
        .arg(&output)
        .env("EXCLUDED_VALUE", "discard me")
        .env("ALLOWED_VALUE", "replace me");

    bounded_crypto(&mut command, &[("ALLOWED_VALUE", "allowed")]).unwrap();

    assert_eq!(fs::read_to_string(output).unwrap(), "unset/allowed");
}

#[test]
fn verifier_status_decides_authentication() {
    bounded_crypto(Command::new("/bin/sh").args(["-c", "/bin/sleep 0.2"]), &[]).unwrap();
    let error = bounded_crypto(Command::new("/bin/sh").args(["-c", "exit 1"]), &[]).unwrap_err();
    assert!(error.to_string().contains("authentication failed"));
}

#[test]
fn registry_entries_require_an_exact_principal_and_direct_touch_key() {
    for (algorithm, blob) in [(ED25519, Vector::new().blob()), (ECDSA, ecdsa())] {
        let encoded = STANDARD.encode(&blob);
        for principal in [
            "runner-1",
            "sk-runner",
            algorithm,
            "A_b.c@d",
            "cert-authority-01",
            "NO-TOUCH-REQUIRED-runner",
        ] {
            for entry in [
                format!("{principal} {algorithm} {encoded}"),
                format!("{principal}\t{algorithm} {encoded} comment"),
                format!("{principal} namespaces=\"a\" {algorithm} {encoded}"),
            ] {
                assert_eq!(RegisteredKey::parse(&entry).unwrap().runner_id(), principal);
            }
        }
        for principal in ["*", "runner?", "runner-1,runner-2", "!runner", "\"runner\""] {
            let error = rejection(&format!("{principal} {algorithm} {encoded}"));
            assert!(error.contains("exact principal"), "{error}");
        }
        for options in ["no-touch-required", "namespaces=\"a\",NO-TOUCH-REQUIRED"] {
            let error = rejection(&format!("runner-1 {options} {algorithm} {encoded}"));
            assert!(error.contains("no-touch-required"), "{error}");
        }
        for options in ["cert-authority", "namespaces=\"a\",Cert-Authority"] {
            let error = rejection(&format!("runner-1 {options} {algorithm} {encoded}"));
            assert!(error.contains("direct key"), "{error}");
        }
        for control in ['\0', '\r', '\n', '\u{7f}'] {
            let error = rejection(&format!("runner-1 {algorithm} {encoded} a{control}b"));
            assert!(
                error.contains("invalid local runner registry entry"),
                "{error}"
            );
        }
        for entry in [
            String::new(),
            "runner-1".into(),
            format!("{algorithm} {encoded}"),
            format!("runner-1 ssh-ed25519 {encoded}"),
            format!("runner-1 namespaces=\"a\" other {algorithm} {encoded}"),
        ] {
            let error = rejection(&entry);
            assert!(error.contains("not hardware backed"), "{entry:?}: {error}");
        }
        assert!(rejection(&format!("runner-1 {algorithm}")).contains("missing"));
        rejection(&format!("runner-1 {algorithm} not-base64!"));
    }
    let error = rejection(&format!("runner-1 {ED25519} {}", STANDARD.encode(ecdsa())));
    assert!(error.contains("does not match key bytes"), "{error}");
}

#[test]
fn key_bytes_must_be_one_complete_hardware_public_key() {
    let ed25519 = Vector::new().blob();
    assert_eq!(hardware_type(&ed25519).unwrap(), ED25519.as_bytes());
    assert_eq!(hardware_type(&ecdsa()).unwrap(), ECDSA.as_bytes());
    let kind = ED25519.as_bytes();
    let curve = ECDSA.as_bytes();
    for blob in [
        key(&[kind]),
        key(&[kind, &[1; 31], b"ssh:"]),
        key(&[kind, &[1; 33], b"ssh:"]),
        key(&[kind, &[1; 32], b""]),
        key(&[kind, &[1; 32], b"ssh:", b""]),
        key(&[curve, b"nistp384", &[4; 65], b"ssh:"]),
        key(&[curve, b"nistp256", b"", b"ssh:"]),
        key(&[curve, b"nistp256", &[4; 65], b""]),
        key(&[b"ssh-ed25519", &[1; 32], b"ssh:"]),
        ed25519[..ed25519.len() - 1].to_vec(),
    ] {
        assert!(hardware_type(&blob).is_err(), "{blob:?}");
    }
}

#[test]
fn one_key_cannot_identify_two_runners_and_one_runner_cannot_hold_two_keys() {
    let parse = |runner: &str, algorithm: &str, blob: &[u8]| {
        RegisteredKey::parse(&format!("{runner} {algorithm} {}", STANDARD.encode(blob))).unwrap()
    };
    let ed25519 = Vector::new().blob();
    require_distinct(&[
        parse("runner-1", ED25519, &ed25519),
        parse("runner-2", ECDSA, &ecdsa()),
    ])
    .unwrap();
    for keys in [
        [
            parse("runner-1", ED25519, &ed25519),
            parse("runner-2", ED25519, &ed25519),
        ],
        [
            parse("runner-1", ED25519, &ed25519),
            parse("runner-1", ECDSA, &ecdsa()),
        ],
    ] {
        let error = require_distinct(&keys).unwrap_err().to_string();
        assert!(error.contains("distinct and unambiguous"), "{error}");
    }
}

#[test]
fn every_signature_envelope_field_is_bound() {
    for (algorithm, other, blob) in [
        (ED25519, ECDSA, Vector::new().blob()),
        (ECDSA, ED25519, ecdsa()),
    ] {
        let envelope = || Envelope::new(blob.clone(), algorithm);
        envelope().check(&blob).unwrap();
        for hash in [b"sha256".as_slice(), b"sha512"] {
            Envelope { hash, ..envelope() }.check(&blob).unwrap();
        }
        for (changed, reason) in [
            (
                Envelope {
                    version: 2,
                    ..envelope()
                },
                "version",
            ),
            (
                Envelope {
                    key: blob[1..].to_vec(),
                    ..envelope()
                },
                "key mismatch",
            ),
            (
                Envelope {
                    namespace: b"other",
                    ..envelope()
                },
                "domain mismatch",
            ),
            (
                Envelope {
                    reserved: b"x",
                    ..envelope()
                },
                "reserved",
            ),
            (
                Envelope {
                    hash: b"sha1",
                    ..envelope()
                },
                "hash",
            ),
            (
                Envelope {
                    algorithm: other.into(),
                    ..envelope()
                },
                "algorithm",
            ),
            (
                Envelope {
                    inner_tail: b"x",
                    ..envelope()
                },
                "trailing",
            ),
            (
                Envelope {
                    outer_tail: b"x",
                    ..envelope()
                },
                "algorithm",
            ),
            (
                Envelope {
                    flags: 0,
                    ..envelope()
                },
                "user presence",
            ),
            (
                Envelope {
                    flags: 4,
                    ..envelope()
                },
                "user presence",
            ),
        ] {
            let error = changed.check(&blob).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
    }
}

#[test]
fn signature_armor_is_exact_and_bounded() {
    let vector = Vector::new();
    let blob = vector.blob();
    let check = |signature: &str| {
        require_user_presence(signature, &blob, vector.text("namespace"))
            .map_err(|error| error.to_string())
    };
    let signature = vector.text("signature");
    check(signature).unwrap();
    let padding = 16_384 - signature.len();
    let at_limit = format!("{signature}{}", "\n".repeat(padding));
    check(&at_limit).unwrap();
    let error = check(&format!("{at_limit}\n")).unwrap_err();
    assert!(error.contains("size limit"), "{error}");
    for malformed in [
        format!(" {signature}"),
        format!("\n{signature}"),
        signature.replace("U1NI", "U1 NI"),
        signature.replacen('\n', "", 1),
        signature.replace("BEGIN SSH", "BEGIN OPENSSH"),
        signature.replace("-----END SSH SIGNATURE-----", ""),
        "opaque".into(),
        armor(b""),
        armor(b"SSHSI"),
    ] {
        assert!(check(&malformed).is_err(), "{malformed:?}");
    }
}

#[test]
fn wire_fields_are_big_endian_and_bounded() {
    let mut reader = [0, 0, 1, 2, 9, 0, 0, 0, 2, 5, 6, 7].as_slice();
    assert_eq!(wire::uint32(&mut reader).unwrap(), 258);
    assert_eq!(wire::byte(&mut reader).unwrap(), 9);
    assert_eq!(wire::string(&mut reader).unwrap(), [5, 6]);
    assert_eq!(reader, [7]);
    assert!(wire::uint32(&mut reader).is_err());
    assert!(wire::byte(&mut [].as_slice()).is_err());
    assert!(wire::string(&mut [0, 0, 0, 2, 1].as_slice()).is_err());
}
