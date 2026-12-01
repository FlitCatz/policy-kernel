//! Binds a GitHub Actions artifact to its job and imports its raw native evidence.
mod group;

use super::{
    bindings::{Binding, BindingValues, Contextual},
    github::{Artifact, GitHub, Job, Pull, Run},
    CheckEvidence, Result, Verdict,
};
use flate2::bufread::DeflateDecoder;
use group::ActiveScope;
pub(super) use group::NativeMember;
use policy_contracts::{ExecutionId, SensorId, UtcTimestamp};
use policy_native_contracts::{
    ArtifactRole, BindingsV1, ExpectedScopeV1, LocalMode, LocalScopeResultV1, NativeRunV1,
    ObservationBindingV1, RecordId, RequiredSet, RequirementsV1, ScopeStatus, VersionV1,
};
use policy_native_importer::{
    import_run, populate_claims, raw_digest, ExpectedIdentity, ImportRecord, MappingSelection,
    ReportSelection,
};
use policy_native_verifier::evaluate_scope;
use rawzip::{CompressionMethod, ZipArchive};
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read},
    path::Path,
    rc::Rc,
};

pub(super) const MAX_ARCHIVE: usize = 64 * 1024 * 1024;
const MAX_UNCOMPRESSED: u64 = 256 * 1024 * 1024;
const MAX_ENTRIES: u64 = 4_096;
const MANIFEST: &str = "run.json";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NativePolicy {
    artifact_key: Option<SensorId>,
    pub requirements: RequirementsV1,
    bindings: RequiredSet<Binding>,
    #[serde(default, deserialize_with = "deserialize_local_bindings")]
    pub(super) local_bindings: Option<RequiredSet<Binding>>,
    #[serde(default)]
    reports: Vec<ReportSelection>,
    #[serde(default)]
    mappings: Vec<MappingSelection>,
}

fn deserialize_local_bindings<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<RequiredSet<Binding>>, D::Error> {
    RequiredSet::deserialize(deserializer).map(Some)
}

#[derive(Debug, Serialize)]
pub(super) struct NativeEvidence {
    artifact: Artifact,
    import: Option<ImportRecord>,
    evaluation: Option<LocalScopeResultV1>,
    observations: Vec<SensorId>,
    #[serde(skip)]
    pub participating_checks: BTreeSet<SensorId>,
}

pub(super) struct JobContext<'a> {
    pub api: &'a GitHub<'a>,
    pub pull: &'a Pull,
    pub run: &'a Run,
    pub job: &'a Job,
    pub evaluated_at: &'a UtcTimestamp,
    pub maximum_age_seconds: u64,
}

impl NativePolicy {
    pub fn artifact_key<'a>(&'a self, check: &'a SensorId) -> &'a SensorId {
        self.artifact_key.as_ref().unwrap_or(check)
    }

    fn bindings_for_local(&self) -> &[Binding] {
        self.local_bindings
            .as_ref()
            .unwrap_or(&self.bindings)
            .as_slice()
    }

    pub fn validate_local_bindings(&self) -> Result<()> {
        let Some(bindings) = &self.local_bindings else {
            return Ok(());
        };
        let mut remaining: BTreeSet<_> = self
            .requirements
            .observations
            .as_slice()
            .iter()
            .map(|rule| &rule.id)
            .collect();
        for binding in bindings.as_slice() {
            let id = match binding {
                Binding::Fixed(binding) => &binding.id,
                Binding::Contextual(binding) => &binding.id,
            };
            if !remaining.remove(id) {
                return Err(format!(
                    "local_bindings contains a duplicate or undeclared observation ID: {id}"
                )
                .into());
            }
        }
        if let Some(id) = remaining.first() {
            return Err(format!("local_bindings is missing required observation {id}").into());
        }
        Ok(())
    }

    pub fn local_contextual_bindings(&self) -> impl Iterator<Item = &Contextual> {
        self.bindings_for_local()
            .iter()
            .filter_map(|binding| match binding {
                Binding::Fixed(_) => None,
                Binding::Contextual(binding) => Some(binding),
            })
    }

    pub fn local_fixed_bindings(&self) -> impl Iterator<Item = &ObservationBindingV1> {
        self.bindings_for_local()
            .iter()
            .filter_map(|binding| match binding {
                Binding::Fixed(binding) => Some(binding),
                Binding::Contextual(_) => None,
            })
    }

    pub fn evaluate(
        &self,
        context: &JobContext<'_>,
        evidence: &mut CheckEvidence,
        artifacts: &[Artifact],
        members: &[NativeMember<'_>],
    ) -> Result<Verdict> {
        let key = self.artifact_key(&evidence.check);
        let name = format!("native-run-{key}");
        // Artifacts are listed by run, including older attempts. Job timestamps
        // and the upload window bind a stable artifact name to the latest attempt.
        let mut matches = artifacts.iter().filter(|artifact| {
            artifact.name == name && artifact.created_at >= context.run.run_started_at
        });
        let artifact = matches
            .next()
            .ok_or_else(|| format!("missing artifact {name}"))?;
        if matches.next().is_some() {
            return Err(format!("conflicting duplicate artifact {name}").into());
        }
        let mut details = NativeEvidence {
            artifact: artifact.clone(),
            import: None,
            evaluation: None,
            observations: vec![],
            participating_checks: BTreeSet::new(),
        };
        let verdict = self.import(context, key, &mut details, members);
        evidence.native = Some(Rc::new(details));
        verdict
    }

    fn expected(
        &self,
        context: &JobContext<'_>,
        run: &NativeRunV1,
        group: Option<&ActiveScope<'_>>,
    ) -> Result<ExpectedScopeV1> {
        let subject = &run.subject.source;
        let members = group.map_or(std::slice::from_ref(&self), |scope| {
            scope.members.as_slice()
        });
        let bindings = members.iter().flat_map(|member| member.bindings.as_slice());
        let needs_inventory = bindings.clone().any(|binding| {
            matches!(binding, Binding::Contextual(contextual) if contextual.uses_inventory())
        });
        let inventory = if needs_inventory {
            let inventory = context.api.source_inventory(&context.pull.head.sha)?;
            if inventory != &subject.source_inventory_digest {
                return Err(
                    "native subject source inventory digest does not match the PR head tree".into(),
                );
            }
            Some(inventory)
        } else {
            None
        };
        let values = BindingValues {
            base: context.pull.base.sha.as_str(),
            head: context.pull.head.sha.as_str(),
            inventory,
        };
        let observations = bindings
            .map(|binding| match binding {
                Binding::Fixed(binding) => Ok(binding.clone()),
                Binding::Contextual(binding) => binding.resolve(&values, &run.observations),
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(ExpectedScopeV1 {
            schema_version: VersionV1::default(),
            subject: subject.clone(),
            requirements: group
                .map_or(&self.requirements, |scope| &scope.requirements)
                .clone(),
            bindings: BindingsV1 {
                observations: RequiredSet::new(observations)?,
                evaluated_at: context.evaluated_at.clone(),
                maximum_age_seconds: context.maximum_age_seconds,
                mode: LocalMode::LocalAdvisory,
            },
        })
    }

    fn import(
        &self,
        context: &JobContext<'_>,
        key: &SensorId,
        evidence: &mut NativeEvidence,
        members: &[NativeMember<'_>],
    ) -> Result<Verdict> {
        let artifact = &evidence.artifact;
        let end = context
            .job
            .completed_at
            .as_ref()
            .ok_or("job has no completion time")?;
        if artifact.id == 0
            || artifact.expired
            || artifact.expires_at <= *context.evaluated_at
            || artifact.size_in_bytes == 0
            || artifact.size_in_bytes > MAX_ARCHIVE as u64
            || artifact.created_at < context.job.started_at
            || artifact.created_at > *end
            || !artifact.workflow_run.as_ref().is_some_and(|binding| {
                binding.id == context.run.id
                    && binding.repository_id == context.pull.base.repo.id
                    && binding.head_repository_id == context.pull.head.repo.id
                    && binding.head_sha == context.pull.head.sha
            })
        {
            return Err("artifact is expired, oversized, or outside the selected run attempt and job time window".into());
        }
        let archive = context.api.archive(artifact.id)?;
        let digest = format!("sha256:{}", raw_digest(&archive).sha256);
        if artifact.size_in_bytes != archive.len() as u64
            || artifact.digest.as_deref() != Some(digest.as_str())
        {
            return Err("artifact archive size or SHA-256 does not match GitHub metadata".into());
        }
        let scratch = tempfile::tempdir()?;
        let root = scratch.path().canonicalize()?;
        let input = root.join("artifacts");
        fs::create_dir(&input)?;
        let mut run = unpack(&archive, &input)?;
        if run.observations.iter().any(|observation| {
            observation.started_at.truncated_to_seconds() < context.job.started_at
                || observation.observed_at.truncated_to_seconds() > *end
        }) {
            return Err(
                "native observations occurred outside the selected job's time window".into(),
            );
        }
        let subject = &run.subject.source;
        if !subject
            .repository
            .as_str()
            .eq_ignore_ascii_case(context.pull.base.repo.full_name.as_str())
        {
            return Err("native repository does not match the PR base repository".into());
        }
        context
            .api
            .confirm_checkout(&subject.head, &context.pull.head.sha)?;
        let mut inventories = run
            .artifacts
            .iter()
            .filter(|item| item.role == ArtifactRole::SourceInventory);
        if inventories
            .next()
            .is_some_and(|item| item.digest != subject.source_inventory_digest)
            || inventories.next().is_some()
        {
            return Err("native source inventory digest is inconsistent or ambiguous".into());
        }
        // Source/scope set digests are producer metadata. The repository and
        // checkout above are independently bound by GitHub, and the policy
        // supplies the approved commands, configurations and test requirements.
        let combined = if members.len() > 1 {
            let observed = run
                .observations
                .iter()
                .map(|observation| &observation.id)
                .collect();
            // Artifact contents can activate a whole check. They cannot deactivate a required check.
            let active = members
                .iter()
                .filter(|member| member.participates(&observed));
            evidence.participating_checks =
                active.clone().map(|member| member.id.clone()).collect();
            Some(self.active_scope(active.map(|member| member.policy).collect(), &observed)?)
        } else {
            None
        };
        let expected = self.expected(context, &run, combined.as_ref())?;
        let (reports, mappings) = if let Some(group) = &combined {
            group.validate_members(&expected)?;
            (group.reports.as_slice(), group.mappings.as_slice())
        } else {
            (self.reports.as_slice(), self.mappings.as_slice())
        };
        let identity = ExpectedIdentity {
            run_id: ExecutionId::parse(format!("{}-{key}", context.run.id))?,
            scope_id: RecordId::parse(key.as_str())?,
        };
        if !reports.is_empty() || !mappings.is_empty() {
            run = populate_claims(&input, &expected, &run, reports, mappings)?;
        }
        evidence.import = Some(import_run(
            &input,
            &root.join("import"),
            &expected,
            &identity,
            &run,
        )?);
        let verified = evidence
            .import
            .as_ref()
            .and_then(ImportRecord::verified_observations)
            .ok_or("NativeRunV1 importer rejected the artifact")?;
        let evaluation = evaluate_scope(&expected, verified)?.result;
        evidence.observations = verified
            .run
            .observations
            .iter()
            .map(|observation| observation.id.clone())
            .collect();
        let status = evaluation.status;
        evidence.evaluation = Some(evaluation);
        match status {
            ScopeStatus::Satisfied => Ok(Verdict::Ready),
            ScopeStatus::NonPass => Ok(Verdict::NotReady),
            ScopeStatus::Error => Err("native scope evidence is incomplete or invalid".into()),
        }
    }
}

fn unpack(bytes: &[u8], destination: &Path) -> Result<NativeRunV1> {
    let archive = ZipArchive::from_slice(bytes)?;
    let count = archive.entries_hint();
    if count == 0 || count > MAX_ENTRIES {
        return Err("invalid artifact ZIP entry count".into());
    }
    let mut total = 0;
    let mut paths = BTreeSet::new();
    let mut ranges = Vec::new();
    let mut manifest = None;
    let mut entries = archive.entries();
    while let Some(entry) = entries.next_entry()? {
        let path = entry.file_path();
        let path = std::str::from_utf8(path.as_ref())?;
        let path = if entry.is_dir() {
            path.strip_suffix('/').unwrap_or(path)
        } else {
            path
        };
        let mode = entry.mode().value() & 0o170000;
        if !safe_path(path)
            || !paths.insert(path.to_owned())
            || paths.len() as u64 > count
            || entry.flags().is_encrypted()
            || (if entry.is_dir() {
                mode != 0 && mode != 0o040000
            } else {
                mode != 0 && mode != 0o100000
            })
        {
            return Err("artifact ZIP contains a duplicate or unsupported path or entry".into());
        }
        if entry.is_dir() {
            if path != "artifacts" && !path.starts_with("artifacts/") {
                return Err("artifact ZIP directory is outside artifacts/".into());
            }
            continue;
        }
        let size = entry.uncompressed_size_hint();
        let limit = (MAX_ARCHIVE as u64).min(MAX_UNCOMPRESSED - total);
        if size > limit {
            return Err("artifact ZIP exceeds extraction limits".into());
        }
        let local = archive.get_entry(entry.wayfinder())?;
        if local.local_header().file_path().as_ref() != entry.file_path().as_ref() {
            return Err("artifact ZIP local and central entry paths differ".into());
        }
        let range = local.compressed_data_range();
        if range.0 != range.1 {
            ranges.push(range);
        }
        let reader: Box<dyn Read> = match entry.compression_method() {
            CompressionMethod::STORE => Box::new(local.data()),
            CompressionMethod::DEFLATE => Box::new(DeflateDecoder::new(local.data())),
            _ => return Err("unsupported ZIP compression in artifact".into()),
        };
        let mut reader = local.verifying_reader(reader).take(size + 1);
        if path == MANIFEST {
            let mut data = Vec::new();
            reader.read_to_end(&mut data)?;
            if data.len() as u64 != size {
                return Err("artifact ZIP manifest size differs from metadata".into());
            }
            manifest = Some(serde_json::from_slice(&data)?);
        } else {
            let relative = path
                .strip_prefix("artifacts/")
                .ok_or("native artifact ZIP entries must be under artifacts/")?;
            let path = destination.join(relative);
            fs::create_dir_all(path.parent().ok_or("missing ZIP entry parent")?)?;
            let mut file = File::create_new(path)?;
            if io::copy(&mut reader, &mut file)? != size {
                return Err("artifact ZIP entry size differs from metadata".into());
            }
        }
        total += size;
    }
    if paths.len() as u64 != count {
        return Err("artifact ZIP entry count differs from metadata".into());
    }
    ranges.sort_unstable();
    if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return Err("artifact ZIP contains overlapping file data".into());
    }
    manifest.ok_or_else(|| format!("artifact ZIP is missing {MANIFEST}").into())
}

pub(super) fn safe_path(path: &str) -> bool {
    !path.bytes().any(|byte| byte.is_ascii_control())
        && !path.contains(['\\', ':'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}
