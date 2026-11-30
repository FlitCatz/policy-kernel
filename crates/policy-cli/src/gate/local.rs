//! Qualify a single signed run for the base policy's locally eligible checks.
use super::{
    bindings::{BindingValues, Contextual},
    github::{GitHub, Pull},
    native::{safe_path, NativePolicy},
    Check, Evidence, Result, Source,
};
use policy_contracts::{CommitSha, PolicySnapshot, SensorId};
use policy_core::requires_ci_for_local_evidence;
use policy_local_attest::{GateAttestation, GateStatement};
use policy_native_contracts::{
    canonical_local_digest, ExpectedScopeV1, LocalDigest, LocalDigestRole, ScopeStatus,
};
use policy_native_verifier::{evaluate_scope, ImportedObservationsV1};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Read,
    path::Path,
    time::Duration,
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalPolicy {
    allowed_signers: String,
    pub checks: BTreeSet<SensorId>,
    ci_required_labels: Vec<String>,
}

pub(super) struct LocalRequest<'a> {
    pub pull: &'a Pull,
    pub base_tip: &'a CommitSha,
    pub gate: &'a Evidence<'a>,
    pub directory: Option<&'a Path>,
}

impl LocalPolicy {
    pub fn validate(&self, checks: &BTreeMap<&SensorId, &Check>) -> Result<()> {
        let mut labels = BTreeSet::new();
        if !safe_path(&self.allowed_signers)
            || self.checks.is_empty()
            || self.checks.iter().any(|id| {
                checks
                    .get(id)
                    .is_none_or(|check| !matches!(check.source, Source::Native(_)))
            })
            || self.ci_required_labels.iter().any(|label| {
                label.trim().is_empty()
                    || label.chars().any(char::is_control)
                    || !labels.insert(label.to_ascii_lowercase())
            })
        {
            return Err("invalid local gate policy: configure a registry, native checks and distinct CI-only labels".into());
        }
        let mut contextual = BTreeSet::new();
        let mut fixed = BTreeSet::new();
        for native in self.native_policies(checks) {
            for binding in native.contextual_bindings() {
                if !contextual.insert(&binding.id) {
                    return Err(ambiguous_binding(&binding.id));
                }
            }
            fixed.extend(native.fixed_bindings().map(|binding| &binding.id));
        }
        if let Some(id) = contextual.intersection(&fixed).next() {
            return Err(ambiguous_binding(id));
        }
        Ok(())
    }

    fn native_policies<'a>(
        &'a self,
        checks: &'a BTreeMap<&SensorId, &Check>,
    ) -> impl Iterator<Item = &'a NativePolicy> {
        self.checks
            .iter()
            .filter_map(|id| match &checks[id].source {
                Source::Native(native) => Some(native.as_ref()),
                Source::Light => None,
            })
    }

    pub fn needs_ci(
        &self,
        snapshot: &PolicySnapshot,
        paths: &[String],
        request: &LocalRequest<'_>,
        labels: &[String],
    ) -> Result<bool> {
        let policy = snapshot
            .local_runner_evidence
            .as_ref()
            .ok_or("local gate requires policy v5 local runner opt-in at the base commit")?;
        Ok(requires_ci_for_local_evidence(policy, paths)?
            || paths
                .iter()
                .any(|path| path == request.gate.policy_path || path == &self.allowed_signers)
            || labels.iter().any(|observed| {
                self.ci_required_labels
                    .iter()
                    .any(|label| observed.eq_ignore_ascii_case(label))
            }))
    }

    pub fn evaluate(
        &self,
        api: &GitHub<'_>,
        snapshot: &PolicySnapshot,
        request: &LocalRequest<'_>,
        checks: &BTreeMap<&SensorId, &Check>,
    ) -> Result<(GateStatement, ExpectedScopeV1)> {
        let policy = snapshot
            .local_runner_evidence
            .as_ref()
            .ok_or("local gate requires policy v5 local runner opt-in at the base commit")?;
        let directory = request
            .directory
            .ok_or("supply the signed local run with --local-attestation")?;
        let signed: GateAttestation = read_document(directory, "gate-attestation.json")?;
        let statement = &signed.statement;
        let run = &statement.run;
        let pull = request.pull;
        if statement.pr != pull.number
            || run.subject.repository != pull.base.repo.full_name
            || run.subject.head != pull.head.sha
            || run.base != *request.base_tip
            || Some(&statement.policy_sha256) != request.gate.policy_sha256.as_ref()
            || &run.head_tree != api.head_tree(&pull.head.sha)?
        {
            return Err("local attestation does not match the current repository, PR, head, tree, base or policy".into());
        }
        if !policy
            .allowed_runner_ids
            .iter()
            .any(|id| id == run.runner.runner_id.as_str())
        {
            return Err("local runner is not allowed by the base policy".into());
        }
        let registry = api
            .base_file(request.base_tip, &self.allowed_signers)
            .map_err(|error| {
                format!(
                    "could not read allowed signers at base {}: {error}",
                    request.base_tip
                )
            })?;
        signed.verify(std::str::from_utf8(&registry)?, request.gate.evaluated_at)?;

        let expected: ExpectedScopeV1 = read_document(directory, "expected.json")?;
        let observations: ImportedObservationsV1 = read_document(directory, "observations.json")?;
        let filled = expected.template_digest()?;
        let templates = self
            .native_policies(checks)
            .flat_map(NativePolicy::contextual_bindings)
            .map(|binding| (&binding.id, binding))
            .collect();
        let approved = approval_digest(api, request, &templates, &expected, &filled)?;
        if !policy
            .approved_scope_template_digests
            .contains(&approved.sha256)
        {
            return Err(format!(
                "local scope template is not approved by the base policy: {}",
                approved.sha256
            )
            .into());
        }
        if run.subject != expected.subject
            || run.run_id != observations.run.subject.run_id
            || run.scope_id != observations.run.subject.scope_id
            || run.expected_scope_digest != expected.digest()?
            || run.scope_template_digest != filled
            || run.native_run_digest != observations.run.digest()?
            || run.observations_digest
                != canonical_local_digest(LocalDigestRole::ImportedObservations, &observations)?
        {
            return Err(
                "local attestation does not match the submitted native run and scope".into(),
            );
        }
        let maximum_age = Duration::from_secs(
            policy
                .maximum_age_seconds
                .min(snapshot.max_evidence_age_seconds)
                .min(expected.bindings.maximum_age_seconds),
        );
        if [
            &run.started_at,
            &run.completed_at,
            &run.attested_at,
            &expected.bindings.evaluated_at,
        ]
        .into_iter()
        .any(|time| {
            request
                .gate
                .evaluated_at
                .duration_since(time)
                .is_none_or(|age| age > maximum_age)
        }) {
            return Err("local attestation is stale or future dated".into());
        }
        if expected.bindings.evaluated_at < run.completed_at
            || expected.bindings.evaluated_at > run.attested_at
            || observations.run.observations.iter().any(|observation| {
                observation.started_at < run.started_at
                    || observation.completed_at > run.completed_at
                    || observation.observed_at > run.completed_at
            })
        {
            return Err("local observations fall outside the signed run interval".into());
        }
        let result = evaluate_scope(&expected, &observations)?.result;
        if result.status != ScopeStatus::Satisfied || run.result_digest != result.digest()? {
            return Err("local attestation does not match a satisfied native scope".into());
        }
        Ok((signed.statement, expected))
    }
}

fn ambiguous_binding(id: &SensorId) -> Box<dyn std::error::Error> {
    format!("invalid local gate policy: ambiguous contextual binding {id}").into()
}

fn approval_digest(
    api: &GitHub<'_>,
    request: &LocalRequest<'_>,
    templates: &BTreeMap<&SensorId, &Contextual>,
    expected: &ExpectedScopeV1,
    filled: &LocalDigest,
) -> Result<LocalDigest> {
    let bindings = expected.bindings.observations.as_slice();
    let contextual = || {
        bindings
            .iter()
            .filter_map(|binding| templates.get(&binding.id))
    };
    if contextual().next().is_none() {
        return Ok(filled.clone());
    }

    let pull = request.pull;
    let inventory = if contextual().any(|template| template.uses_inventory()) {
        let inventory = api.source_inventory(&pull.head.sha)?;
        if inventory != &expected.subject.source_inventory_digest {
            return Err(
                "local subject source inventory digest does not match the PR head tree".into(),
            );
        }
        Some(inventory)
    } else {
        None
    };
    let values = BindingValues {
        base: request.base_tip.as_str(),
        head: pull.head.sha.as_str(),
        inventory,
    };
    let observations = bindings
        .iter()
        .map(|binding| {
            let Some(template) = templates.get(&binding.id) else {
                return Ok(serde_json::to_value(binding)?);
            };
            if !template.matches(&values, binding)? {
                return Err(format!(
                    "signed local binding {} does not match the base policy in this PR context",
                    binding.id
                )
                .into());
            }
            Ok(template.document().clone())
        })
        .collect::<Result<Vec<Value>>>()?;
    Ok(canonical_local_digest(
        LocalDigestRole::ScopeTemplate,
        &json!({
            "requirements": expected.requirements,
            "observations": observations,
            "maximum_age_seconds": expected.bindings.maximum_age_seconds,
            "mode": expected.bindings.mode,
        }),
    )?)
}

/// Name the first part of `check` that the signed scope does not cover.
pub(super) fn uncovered(scope: &ExpectedScopeV1, check: &Check) -> Option<String> {
    let Source::Native(native) = &check.source else {
        return Some("local check has no native requirements".into());
    };
    let declared = &native.requirements;
    let requirements = &scope.requirements;
    if declared.approved_file_digest != requirements.approved_file_digest {
        return Some("signed local scope approved requirements file differs".into());
    }
    if let Some(requirement) = declared
        .requirements
        .as_slice()
        .iter()
        .find(|requirement| !requirements.requirements.as_slice().contains(requirement))
    {
        return Some(format!(
            "signed local scope does not cover requirement {}",
            requirement.id()
        ));
    }
    if let Some(rule) = declared
        .observations
        .as_slice()
        .iter()
        .find(|rule| !requirements.observations.as_slice().contains(rule))
    {
        return Some(format!(
            "signed local scope does not cover observation {}",
            rule.id
        ));
    }
    if let Some(binding) = native
        .fixed_bindings()
        .find(|binding| !scope.bindings.observations.as_slice().contains(binding))
    {
        return Some(format!(
            "signed local scope does not cover binding {}",
            binding.id
        ));
    }
    // Approval already checked every contextual binding present in the scope.
    if let Some(binding) = native.contextual_bindings().find(|binding| {
        !scope
            .bindings
            .observations
            .as_slice()
            .iter()
            .any(|signed| signed.id == binding.id)
    }) {
        return Some(format!(
            "signed local scope does not cover binding {}",
            binding.id
        ));
    }
    requirements
        .exemptions
        .iter()
        .filter(|exemption| {
            declared
                .requirements
                .as_slice()
                .iter()
                .any(|requirement| requirement.id() == &exemption.scope)
                || declared
                    .observations
                    .as_slice()
                    .iter()
                    .any(|rule| rule.id.as_str() == exemption.scope.as_str())
        })
        .find(|exemption| !declared.exemptions.contains(exemption))
        .map(|exemption| {
            format!(
                "signed local scope has unapproved exemption {}",
                exemption.id
            )
        })
}

fn read_document<T: DeserializeOwned>(directory: &Path, name: &str) -> Result<T> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let path = directory.join(name);
    let metadata = fs::symlink_metadata(&path)
        .map_err(|error| format!("could not read local {name}: {error}"))?;
    if !metadata.is_file() || metadata.len() > LIMIT {
        return Err(format!("local {name} is not a supported JSON file").into());
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(format!("local {name} exceeds the input limit").into());
    }
    Ok(serde_json::from_slice(&bytes).map_err(|error| format!("invalid local {name}: {error}"))?)
}
