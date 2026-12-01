//! Signature and key handling for evidence issued to the advisory PR gate.
use policy_contracts::{Sha256Digest, UtcTimestamp};
use policy_core::canonical_json;
use policy_native_verifier::contracts::{LocalAttestationV1, LocalSignatureV1};
use policy_sshsig::{
    hardware_type, require_distinct, require_user_presence, wire, RegisteredKey, SignedStatement,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const DEFAULT_SSH_KEYGEN: &str = "/usr/bin/ssh-keygen";
const NAMESPACE: &str = "policy-kernel/gate-local-attestation/v1";
const USER_PRESENCE: u8 = 0x01;
const MAX_KEY_BYTES: usize = 16 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateStatement {
    pub pr: u64,
    pub policy_sha256: Sha256Digest,
    pub run: LocalAttestationV1,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateAttestation {
    pub statement: GateStatement,
    pub signature: LocalSignatureV1,
}

impl GateAttestation {
    /// Require a direct, exact-principal key registered by the repository owner.
    /// Every nonblank, noncomment line must parse before a runner is selected.
    pub fn verify(&self, registry: &str, now: &UtcTimestamp) -> Result<()> {
        let statement = &self.statement;
        statement.run.validate()?;
        if self.signature.runner_id != statement.run.runner.runner_id {
            return Err("signature runner differs from statement runner".into());
        }
        let runner = statement.run.runner.runner_id.as_str();
        let keys = registry
            .lines()
            .enumerate()
            .map(|(index, line)| (index + 1, line.trim()))
            .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
            .map(|(number, line)| {
                RegisteredKey::parse(line)
                    .map_err(|error| format!("allowed signers line {number}: {error}").into())
            })
            .collect::<Result<Vec<_>>>()?;
        require_distinct(&keys)?;
        let key = keys
            .iter()
            .find(|key| key.runner_id() == runner)
            .ok_or("local runner has no allowed-signers entry at the base commit")?;
        key.verify(
            Path::new(DEFAULT_SSH_KEYGEN),
            &SignedStatement {
                namespace: NAMESPACE,
                payload: &canonical_json(statement)?,
                signature: self.signature.value.as_str(),
            },
            now,
        )
    }
}

pub struct SigningKey {
    encoded: Vec<u8>,
    public_key: Vec<u8>,
}

impl SigningKey {
    /// Inspect the actual handle flags before invoking OpenSSH. A public key
    /// alone does not carry these flags.
    pub fn read(path: &Path) -> Result<Self> {
        let mut encoded = Vec::new();
        File::open(path)?
            .take((MAX_KEY_BYTES + 1) as u64)
            .read_to_end(&mut encoded)?;
        if encoded.len() > MAX_KEY_BYTES {
            return Err("OpenSSH key file is too large".into());
        }
        let decoded = wire::unarmor(std::str::from_utf8(&encoded)?, "OPENSSH PRIVATE KEY")?;
        let public_key = touch_key(&decoded)?.to_owned();
        Ok(Self {
            encoded,
            public_key,
        })
    }

    /// Use the bytes that passed preflight, with no SSH-agent or provider override.
    pub fn command(
        &self,
        ssh_keygen: &Path,
        copy: &mut tempfile::NamedTempFile,
    ) -> Result<Command> {
        if !ssh_keygen.is_absolute() {
            return Err("ssh-keygen must be an absolute executable path".into());
        }
        copy.write_all(&self.encoded)?;
        let mut command = Command::new(ssh_keygen);
        command
            .args(["-Y", "sign", "-f"])
            .arg(copy.path())
            .args(["-n", NAMESPACE]);
        command
            .env_remove("SSH_AUTH_SOCK")
            .env_remove("SSH_SK_PROVIDER");
        Ok(command)
    }

    pub fn check_signature(&self, signature: &str) -> Result<()> {
        require_user_presence(signature, &self.public_key, NAMESPACE)
    }
}

fn touch_key(mut decoded: &[u8]) -> Result<&[u8]> {
    decoded = decoded
        .strip_prefix(b"openssh-key-v1\0")
        .ok_or("expected an OpenSSH private key")?;
    let cipher = wire::string(&mut decoded)?;
    let kdf = wire::string(&mut decoded)?;
    let options = wire::string(&mut decoded)?;
    if wire::uint32(&mut decoded)? != 1 {
        return Err("expected one OpenSSH private key".into());
    }
    let public_key = wire::string(&mut decoded)?;
    hardware_type(public_key)?;
    if cipher != b"none" || kdf != b"none" || !options.is_empty() {
        return Err("use a dedicated OpenSSH hardware key handle without a file passphrase so its touch setting can be checked".into());
    }
    let mut private = wire::string(&mut decoded)?;
    if !decoded.is_empty() || wire::uint32(&mut private)? != wire::uint32(&mut private)? {
        return Err("invalid OpenSSH key encoding".into());
    }
    private = private
        .strip_prefix(public_key)
        .ok_or("OpenSSH private and public key fields differ")?;
    if wire::byte(&mut private)? & USER_PRESENCE == 0 {
        return Err(
            "no-touch-required keys are refused. Use a hardware key that requires touch".into(),
        );
    }
    if wire::string(&mut private)?.is_empty() {
        return Err("missing hardware key handle".into());
    }
    let _reserved = wire::string(&mut private)?;
    let _comment = wire::string(&mut private)?;
    if private.len() > 8 || private.iter().copied().ne((1u8..).take(private.len())) {
        return Err("invalid OpenSSH key encoding".into());
    }
    Ok(public_key)
}
