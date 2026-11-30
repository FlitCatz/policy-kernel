use super::{JobContext, NativePolicy, NativeRunV1, RequiredSet, RequirementsV1, Result};
use policy_native_importer::{MappingSelection, ReportSelection};
use std::collections::BTreeSet;

pub(in crate::gate) struct NativeMember<'a> {
    pub policy: &'a NativePolicy,
    pub required: bool,
}

impl NativePolicy {
    pub(in crate::gate) fn validate_group<'a>(
        members: impl Iterator<Item = &'a Self>,
    ) -> Result<()> {
        let mut observations = BTreeSet::new();
        let mut requirements = BTreeSet::new();
        let mut bindings = BTreeSet::new();
        for policy in members {
            let rules = policy.requirements.observations.as_slice();
            if rules.iter().any(|rule| !observations.insert(&rule.id))
                || policy
                    .bindings
                    .as_slice()
                    .iter()
                    .any(|binding| !bindings.insert(&binding.id))
            {
                return Err("gate policy repeats an observation ID in a shared native job".into());
            }
            let declared = policy.requirements.requirements.as_slice();
            if declared
                .iter()
                .any(|requirement| !requirements.insert(requirement.id()))
            {
                return Err("gate policy repeats a requirement ID in a shared native job".into());
            }
            if policy
                .reports
                .iter()
                .any(|report| !rules.iter().any(|rule| rule.id == report.observation_id))
                || policy.mappings.iter().any(|mapping| {
                    !declared
                        .iter()
                        .filter_map(|requirement| requirement.suite())
                        .any(|requirement| {
                            requirement.id == mapping.requirement_id
                                && requirement.suites.as_slice().contains(&mapping.suite_id)
                        })
                })
            {
                return Err(
                    "shared native job report or mapping selection is outside its check".into(),
                );
            }
        }
        Ok(())
    }

    pub(super) fn active_scope(
        &self,
        members: &[NativeMember<'_>],
        context: &JobContext<'_>,
        run: &NativeRunV1,
    ) -> Result<Self> {
        let observed = run
            .observations
            .iter()
            .map(|observation| &observation.id)
            .collect::<BTreeSet<_>>();
        let mut observations = Vec::new();
        let mut requirements = Vec::new();
        let mut bindings = Vec::new();
        let mut exemptions = Vec::new();
        let mut reports = Vec::new();
        let mut mappings = Vec::new();
        for member in members {
            let policy = member.policy;
            let rules = policy.requirements.observations.as_slice();
            // Artifact contents can activate a whole check. They cannot deactivate a required check.
            if !member.required && !rules.iter().any(|rule| observed.contains(&rule.id)) {
                continue;
            }
            policy
                .expected(context, run.subject.source.clone())
                .validate()?;
            observations.extend_from_slice(rules);
            requirements.extend_from_slice(policy.requirements.requirements.as_slice());
            bindings.extend_from_slice(policy.bindings.as_slice());
            for exemption in &policy.requirements.exemptions {
                if !exemptions.contains(exemption) {
                    exemptions.push(exemption.clone());
                }
            }
            // Prepare claims only for present observations. The verifier still
            // receives every active rule and reports any missing observation.
            reports.extend(
                policy
                    .reports
                    .iter()
                    .filter(|report| observed.contains(&report.observation_id))
                    .map(|report| ReportSelection {
                        observation_id: report.observation_id.clone(),
                        artifact_id: report.artifact_id.clone(),
                    }),
            );
            mappings.extend(
                policy
                    .mappings
                    .iter()
                    .filter(|mapping| observed.contains(&mapping.suite_id))
                    .map(|mapping| MappingSelection {
                        requirement_id: mapping.requirement_id.clone(),
                        suite_id: mapping.suite_id.clone(),
                    }),
            );
        }
        Ok(Self {
            artifact_key: None,
            requirements: RequirementsV1 {
                approved_file_digest: self.requirements.approved_file_digest.clone(),
                observations: RequiredSet::new(observations)?,
                requirements: RequiredSet::new(requirements)?,
                exemptions,
            },
            bindings: RequiredSet::new(bindings)?,
            reports,
            mappings,
        })
    }
}
