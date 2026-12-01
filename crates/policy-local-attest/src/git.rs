//! Read Git state without the owner's environment or configuration.
use policy_contracts::CommitSha;
use policy_native_importer::raw_digest;
use policy_native_verifier::contracts::RawByteDigest;
use std::{path::Path, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn git(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("git")
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .current_dir(repo)
        .env_clear()
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr).trim()
        )
        .into());
    }
    Ok(out.stdout)
}

/// The inventory that the gate recomputes from the commit's GitHub tree.
pub fn source_inventory(repo: &Path, commit: &CommitSha) -> Result<RawByteDigest> {
    let tree = git(repo, &["ls-tree", "-r", "-z", commit.as_str()])?;
    Ok(raw_digest(&tree))
}
