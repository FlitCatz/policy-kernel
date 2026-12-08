use crate::cli::{invalid, now, Result};
use policy_contracts::{CommitSha, RepositoryId, SensorId, UtcTimestamp};
use policy_native_contracts::*;
use policy_native_importer::raw_digest;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckList {
    configuration_files: Vec<String>,
    observations: Vec<Check>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Check {
    pub id: SensorId,
    pub command: CommandV1,
    pub report: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeTemplate {
    maximum_age_seconds: u64,
    observations: Vec<Approval>,
    requirements: RequiredSet<ScopeRequirementV1>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    rule: ObservationRuleV1,
    parser: Option<ParserBindingV1>,
}

pub(crate) struct Inputs {
    pub root: PathBuf,
    pub checks: Vec<Check>,
    head: CommitSha,
    inventory: RawByteDigest,
    checks_digest: RawByteDigest,
    template_digest: RawByteDigest,
    configuration: CanonicalDigest,
    template: ScopeTemplate,
}

impl Inputs {
    pub fn load(root: &Path, checks: &str, template: &str) -> Result<Self> {
        let root = root.canonicalize()?;
        if git_path(&root, "--show-toplevel")?.canonicalize()? != root {
            return Err(invalid("--root must be the Git checkout root").into());
        }
        let head = head(&root)?;
        let inventory = raw_digest(&git(
            &root,
            &["ls-tree", "-r", "-z", "--full-tree", head.as_str()],
        )?);
        let checks_bytes = committed_bytes(&root, &head, checks)?;
        let template_bytes = committed_bytes(&root, &head, template)?;
        let list: CheckList = serde_json::from_slice(&checks_bytes)?;
        validate_checks(&root, &list.observations)?;

        let mut configuration = BTreeMap::new();
        for path in &list.configuration_files {
            let digest = raw_digest(&committed_bytes(&root, &head, path)?);
            if configuration.insert(path, digest).is_some() {
                return Err(invalid(format!("duplicate configuration path {path}")).into());
            }
        }

        let inputs = Self {
            root,
            checks: list.observations,
            head,
            inventory,
            checks_digest: raw_digest(&checks_bytes),
            template_digest: raw_digest(&template_bytes),
            configuration: canonical_digest(DigestRole::Configuration, &configuration)?,
            template: serde_json::from_slice(&template_bytes)?,
        };
        inputs.check_checkout()?;
        Ok(inputs)
    }

    pub fn prepare(&self, repository: RepositoryId) -> Result<ExpectedScopeV1> {
        let evaluated_at = now()?
            .checked_add(Duration::from_secs(self.template.maximum_age_seconds))
            .ok_or_else(|| invalid("maximum age exceeds the timestamp range"))?;
        self.expected(repository, evaluated_at)
    }

    pub fn expected(
        &self,
        repository: RepositoryId,
        evaluated_at: UtcTimestamp,
    ) -> Result<ExpectedScopeV1> {
        if self.checks.len() != self.template.observations.len() {
            return Err(invalid("check IDs differ from the approved observation IDs").into());
        }
        let mut bindings = Vec::new();
        for approval in &self.template.observations {
            let check = self
                .checks
                .iter()
                .find(|c| c.id == approval.rule.id)
                .ok_or_else(|| invalid(format!("no command for {}", approval.rule.id)))?;
            if approval.parser.is_some() != check.report.is_some() {
                return Err(invalid(format!(
                    "report declaration disagrees with the parser for {}",
                    check.id
                ))
                .into());
            }
            bindings.push(ObservationBindingV1 {
                id: check.id.clone(),
                command_digest: canonical_digest(DigestRole::Command, &check.command)?,
                configuration_digest: self.configuration.clone(),
                parser: approval.parser.clone(),
            });
        }
        let scope = ExpectedScopeV1 {
            schema_version: VersionV1::default(),
            subject: SubjectV1 {
                repository,
                head: self.head.clone(),
                source_set_digest: canonical_digest(DigestRole::SourceSet, &self.inventory)?,
                source_inventory_digest: self.inventory.clone(),
                scope_definition_digest: canonical_digest(
                    DigestRole::ScopeDefinition,
                    &(&self.checks_digest, &self.template_digest),
                )?,
            },
            requirements: RequirementsV1 {
                approved_file_digest: self.template_digest.clone(),
                observations: RequiredSet::new(
                    self.template
                        .observations
                        .iter()
                        .map(|a| a.rule.clone())
                        .collect(),
                )?,
                requirements: self.template.requirements.clone(),
                exemptions: Vec::new(),
            },
            bindings: BindingsV1 {
                observations: RequiredSet::new(bindings)?,
                evaluated_at,
                maximum_age_seconds: self.template.maximum_age_seconds,
                mode: LocalMode::LocalAdvisory,
            },
        };
        scope.validate()?;
        Ok(scope)
    }

    pub fn check_checkout(&self) -> Result<()> {
        let status = git(
            &self.root,
            &[
                "status",
                "--porcelain=v1",
                "--untracked-files=normal",
                "--ignore-submodules=none",
            ],
        )?;
        if !status.is_empty() {
            return Err(invalid("checkout has changes or unignored files").into());
        }
        if git(&self.root, &["ls-files", "-v", "-z"])?
            .split(|byte| *byte == 0)
            .any(|entry| !entry.is_empty() && !entry.starts_with(b"H "))
        {
            return Err(invalid(
                "checkout has assume-unchanged, skip-worktree or unmerged index entries",
            )
            .into());
        }
        if head(&self.root)? != self.head {
            return Err(invalid("checkout HEAD changed").into());
        }
        Ok(())
    }

    pub fn external_output(&self, path: &Path) -> Result<PathBuf> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()?;
        let name = path
            .file_name()
            .ok_or_else(|| invalid("output needs a file or directory name"))?;
        // Path prefix tests can miss case aliases on case-insensitive volumes.
        use std::os::unix::fs::MetadataExt;
        let root = self.root.metadata()?;
        for ancestor in parent.ancestors() {
            let metadata = ancestor.metadata()?;
            if (metadata.dev(), metadata.ino()) == (root.dev(), root.ino()) {
                return Err(invalid("output must be outside the checkout").into());
            }
        }
        Ok(parent.join(name))
    }
}

fn validate_checks(root: &Path, checks: &[Check]) -> Result<()> {
    let mut ids = BTreeSet::new();
    let mut reports = BTreeSet::new();
    for check in checks {
        if check.id.as_str().contains('=') || !ids.insert(&check.id) {
            return Err(
                invalid(format!("invalid or duplicate observation ID {}", check.id)).into(),
            );
        }
        if check
            .command
            .argv
            .first()
            .is_none_or(|arg| arg.trim().is_empty())
            || check.command.argv.iter().any(|arg| arg.contains('\0'))
        {
            return Err(invalid(format!("invalid argv for {}", check.id)).into());
        }
        command_directory(root, &check.command)?;
        if let Some(report) = &check.report {
            repo_path(root, report)?;
            if !reports.insert(report) {
                return Err(invalid(format!("duplicate report path {report}")).into());
            }
        }
    }
    Ok(())
}

pub(crate) fn command_directory(root: &Path, command: &CommandV1) -> Result<PathBuf> {
    let directory = if command.cwd == "." {
        root.to_owned()
    } else {
        repo_path(root, &command.cwd)?
    };
    if !directory.is_dir() {
        return Err(invalid(format!("working directory is missing: {}", command.cwd)).into());
    }
    Ok(directory)
}

/// Validate the spelling and walk existing components. Commands operate in a
/// trusted checkout, while accidental symlink escapes and stale reports fail closed.
pub(crate) fn repo_path(root: &Path, relative: &str) -> Result<PathBuf> {
    if relative.contains(['\\', ':', '\0'])
        || relative
            .split('/')
            .any(|part| matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case(".git"))
    {
        return Err(invalid(format!("expected a checkout-relative path: {relative}")).into());
    }
    let mut path = root.to_owned();
    for part in relative.split('/') {
        path.push(part);
        match path.symlink_metadata() {
            Ok(metadata) if metadata.is_symlink() => {
                return Err(invalid(format!("symlink in checkout path {relative}")).into());
            }
            Ok(_) => (),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
    }
    Ok(path)
}

fn committed_bytes(root: &Path, head: &CommitSha, relative: &str) -> Result<Vec<u8>> {
    let path = repo_path(root, relative)?;
    if !path.metadata()?.is_file() {
        return Err(invalid(format!("input is not a regular file: {relative}")).into());
    }
    let committed = git_line(
        root,
        &[
            "rev-parse",
            "--verify",
            &format!("{}:{relative}", head.as_str()),
        ],
    )?;
    let checked_out = git_line(
        root,
        &["hash-object", &format!("--path={relative}"), "--", relative],
    )?;
    if checked_out != committed {
        return Err(invalid(format!("input differs from committed bytes: {relative}")).into());
    }
    git(root, &["cat-file", "blob", &committed])
}

fn head(root: &Path) -> Result<CommitSha> {
    Ok(CommitSha::parse(git_line(
        root,
        &["rev-parse", "--verify", "HEAD^{commit}"],
    )?)?)
}

pub(crate) fn git_path(root: &Path, flag: &str) -> Result<PathBuf> {
    Ok(PathBuf::from(git_line(root, &["rev-parse", flag])?))
}

fn git_line(root: &Path, args: &[&str]) -> Result<String> {
    let mut value = String::from_utf8(git(root, args)?)?;
    if value.ends_with('\n') {
        value.pop();
    }
    Ok(value)
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .args(["--no-optional-locks", "--no-replace-objects"])
        .args(args)
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(invalid(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
        .into());
    }
    Ok(output.stdout)
}
