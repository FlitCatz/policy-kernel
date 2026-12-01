#![forbid(unsafe_code)]
//! The single trust rule for registered hardware keys and their SSH signatures.
//! Callers own the namespace, the signed statement and the registry source.
use base64::{engine::general_purpose::STANDARD, Engine};
use policy_contracts::UtcTimestamp;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::{
    collections::BTreeSet,
    error::Error,
    io::{Seek, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

const ED25519: &str = "sk-ssh-ed25519@openssh.com";
const ECDSA: &str = "sk-ecdsa-sha2-nistp256@openssh.com";
const HARDWARE_KEYS: [&str; 2] = [ED25519, ECDSA];
const USER_PRESENCE: u8 = 0x01;
const MAX_SIGNATURE_BYTES: usize = 16_384;
const CRYPTO_TIMEOUT: Duration = Duration::from_secs(10);

/// Deliberately narrower than OpenSSH's pattern registry: one key and one exact
/// principal per entry. OpenSSH enforces namespaces and key validity options.
pub struct RegisteredKey {
    runner_id: String,
    entry: String,
    blob: Vec<u8>,
}

pub struct SignedStatement<'a> {
    pub namespace: &'a str,
    pub payload: &'a [u8],
    pub signature: &'a str,
}

impl RegisteredKey {
    /// Parse one `allowed_signers` entry with an exact runner ID as its principal.
    pub fn parse(entry: &str) -> Result<Self> {
        if entry.chars().any(|c| c.is_control() && c != '\t') {
            return Err("invalid local runner registry entry".into());
        }
        let fields: Vec<_> = entry.split_ascii_whitespace().collect();
        let key = match fields.get(1) {
            Some(field) if HARDWARE_KEYS.contains(field) => 1,
            _ => 2,
        };
        let algorithm = fields
            .get(key)
            .filter(|field| HARDWARE_KEYS.contains(field))
            .ok_or("local runner key type is not hardware backed")?;
        let options = fields[1..key].join(" ").to_ascii_lowercase();
        if options.contains("no-touch-required") {
            return Err("local runner no-touch-required option is forbidden".into());
        }
        let runner_id = fields[0];
        if !runner_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.@".contains(&b))
            || options.contains("cert-authority")
        {
            return Err("local runner registry requires an exact principal and direct key".into());
        }
        let encoded = fields
            .get(key + 1)
            .ok_or("missing local runner key bytes")?;
        let blob = STANDARD.decode(encoded)?;
        if hardware_type(&blob)? != algorithm.as_bytes() {
            return Err("local runner key type does not match key bytes".into());
        }
        Ok(Self {
            runner_id: runner_id.to_owned(),
            entry: entry.to_owned(),
            blob,
        })
    }

    pub fn runner_id(&self) -> &str {
        &self.runner_id
    }

    /// OpenSSH verifies FIDO cryptography but does not enforce the user-presence
    /// bit in SSHSIG. Inspect the signed flags byte, then require the crypto.
    pub fn verify(
        &self,
        ssh_keygen: &Path,
        signed: &SignedStatement<'_>,
        now: &UtcTimestamp,
    ) -> Result<()> {
        require_user_presence(signed.signature, &self.blob, signed.namespace)?;
        let mut signers = tempfile::NamedTempFile::new()?;
        writeln!(signers, "{}", self.entry)?;
        let mut signature = tempfile::NamedTempFile::new()?;
        signature.write_all(signed.signature.as_bytes())?;
        let mut payload = tempfile::tempfile()?;
        payload.write_all(signed.payload)?;
        payload.rewind()?;
        let mut command = Command::new(ssh_keygen);
        command
            .args(["-Y", "verify", "-f"])
            .arg(signers.path())
            .args(["-I", &self.runner_id, "-n", signed.namespace, "-s"])
            .arg(signature.path())
            .arg("-O")
            .arg(format!(
                "verify-time={}",
                now.truncated_to_seconds()
                    .to_string()
                    .replace(['-', ':', 'T', 'Z'], "")
            ))
            .stdin(payload);
        bounded_crypto(&mut command, &[("TZ", "UTC0")])
    }
}

/// One owner key must never identify two runners, nor one runner two keys.
pub fn require_distinct(keys: &[RegisteredKey]) -> Result<()> {
    let mut ids = BTreeSet::new();
    let mut blobs = BTreeSet::new();
    if keys
        .iter()
        .all(|key| ids.insert(&key.runner_id) && blobs.insert(&key.blob))
    {
        Ok(())
    } else {
        Err("local runner keys must be distinct and unambiguous".into())
    }
}

/// Run a verifier with only the supplied environment variables and a time bound.
/// On Unix, stop the verifier's entire process group on timeout.
pub fn bounded_crypto(command: &mut Command, environment: &[(&str, &str)]) -> Result<()> {
    #[cfg(unix)]
    command.process_group(0);
    let mut child = command
        .env_clear()
        .envs(environment.iter().copied())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let deadline = Instant::now() + CRYPTO_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err("signature authentication failed".into())
            };
        }
        if Instant::now() >= deadline {
            #[cfg(unix)]
            {
                use rustix::process::{kill_process_group, Pid, Signal};
                let _ = kill_process_group(Pid::from_child(&child), Signal::KILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err("signature verification timed out".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub fn require_user_presence(signature: &str, key: &[u8], namespace: &str) -> Result<()> {
    if signature.len() > MAX_SIGNATURE_BYTES {
        return Err("local SSH signature exceeds size limit".into());
    }
    let decoded = wire::unarmor(signature, "SSH SIGNATURE")?;
    let mut data = decoded
        .strip_prefix(b"SSHSIG")
        .ok_or("malformed local SSH signature")?;
    if wire::uint32(&mut data)? != 1 {
        return Err("malformed local SSH signature version".into());
    }
    if wire::string(&mut data)? != key {
        return Err("local signature key mismatch".into());
    }
    if wire::string(&mut data)? != namespace.as_bytes() {
        return Err("local signature domain mismatch".into());
    }
    if !wire::string(&mut data)?.is_empty() {
        return Err("local signature reserved field is not empty".into());
    }
    if ![b"sha256".as_slice(), b"sha512".as_slice()].contains(&wire::string(&mut data)?) {
        return Err("unsupported local signature hash".into());
    }
    let mut signature = wire::string(&mut data)?;
    if !data.is_empty() || wire::string(&mut signature)? != hardware_type(key)? {
        return Err("local signature key algorithm mismatch".into());
    }
    let _crypto = wire::string(&mut signature)?;
    let flags = wire::byte(&mut signature)?;
    let _counter = wire::uint32(&mut signature)?;
    if !signature.is_empty() {
        return Err("malformed local SSH signature trailing data".into());
    }
    if flags & USER_PRESENCE == 0 {
        return Err("local signature requires user presence".into());
    }
    Ok(())
}

/// Require a complete OpenSSH hardware public key and return its type.
pub fn hardware_type(mut blob: &[u8]) -> Result<&[u8]> {
    let kind = wire::string(&mut blob)?;
    if kind == ED25519.as_bytes() {
        if wire::string(&mut blob)?.len() != 32 {
            return Err("invalid OpenSSH hardware public key".into());
        }
    } else if kind == ECDSA.as_bytes() {
        if wire::string(&mut blob)? != b"nistp256" || wire::string(&mut blob)?.is_empty() {
            return Err("invalid OpenSSH hardware public key".into());
        }
    } else {
        return Err("use an OpenSSH hardware security key (ed25519-sk or ecdsa-sk)".into());
    }
    if wire::string(&mut blob)?.is_empty() || !blob.is_empty() {
        return Err("invalid OpenSSH hardware public key".into());
    }
    Ok(kind)
}

/// Bounded readers for armored OpenSSH documents and their binary fields.
pub mod wire {
    use crate::Result;
    use base64::{engine::general_purpose::STANDARD, Engine};

    pub fn unarmor(text: &str, label: &str) -> Result<Vec<u8>> {
        let mut lines = text.trim_end().lines();
        if lines.next() != Some(format!("-----BEGIN {label}-----").as_str())
            || lines.next_back() != Some(format!("-----END {label}-----").as_str())
        {
            return Err(format!("invalid {label} armor").into());
        }
        Ok(STANDARD.decode(lines.collect::<String>())?)
    }

    pub fn byte(reader: &mut &[u8]) -> Result<u8> {
        Ok(bytes(reader, 1)?[0])
    }

    pub fn uint32(reader: &mut &[u8]) -> Result<u32> {
        Ok(u32::from_be_bytes(bytes(reader, 4)?.try_into()?))
    }

    pub fn string<'a>(reader: &mut &'a [u8]) -> Result<&'a [u8]> {
        let length = uint32(reader)? as usize;
        bytes(reader, length)
    }

    fn bytes<'a>(reader: &mut &'a [u8], length: usize) -> Result<&'a [u8]> {
        let (value, tail) = reader
            .split_at_checked(length)
            .ok_or("truncated OpenSSH field")?;
        *reader = tail;
        Ok(value)
    }
}
