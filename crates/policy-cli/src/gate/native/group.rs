use super::{
    BindingsV1, ExpectedScopeV1, NativePolicy, RequiredSet, RequirementsV1, Result, SensorId,
};
use policy_native_contracts::ScopeRequirementV1;
use policy_native_importer::{MappingSelection, ReportSelection};
use std::collections::BTreeSet;

pub(in crate::gate) struct NativeMember<'a> {
    pub id: &'a SensorId,
    pub policy: &'a NativePolicy,
    pub required: bool,
}

pub(super) struct ActiveScope<'a> {
    pub members: Vec<&'a NativePolicy>,
    pub requirements: RequirementsV1,
    pub reports: Vec<ReportSelection>,
    pub mappings: Vec<MappingSelection>,
}

impl ActiveScope<'_> {
    pub(super) fn validate_members(&self, expected: &ExpectedScopeV1) -> Result<()> {
        expected.validate()?;
        // Resolution preserves member and binding order. Validate each member
        // against only its own resolved bindings, using the native contract.
        let mut remaining = expected.bindings.observations.as_slice();
        for member in &self.members {
            let (bindings, rest) = remaining.split_at(member.bindings.as_slice().len());
            let member_scope = ExpectedScopeV1 {
                schema_version: expected.schema_version,
                subject: expected.subject.clone(),
                requirements: member.requirements.clone(),
                bindings: BindingsV1 {
                    observations: RequiredSet::new(bindings.to_vec())?,
                    evaluated_at: expected.bindings.evaluated_at.clone(),
                    maximum_age_seconds: expected.bindings.maximum_age_seconds,
                    mode: expected.bindings.mode,
                },
            };
            member_scope.validate()?;
            remaining = rest;
        }
        Ok(())
    }
}

impl NativeMember<'_> {
    pub(super) fn participates(&self, observed: &BTreeSet<&SensorId>) -> bool {
        self.required
            || self
                .policy
                .requirements
                .observations
                .as_slice()
                .iter()
                .any(|rule| observed.contains(&rule.id))
    }
}

impl NativePolicy {
    pub(in crate::gate) fn validate_group<'a>(
        members: impl Iterator<Item = &'a Self>,
    ) -> Result<()> {
        let mut observations = BTreeSet::new();
        let mut requirements = BTreeSet::new();
        for policy in members {
            if policy
                .requirements
                .observations
                .as_slice()
                .iter()
                .any(|rule| !observations.insert(&rule.id))
            {
                return Err("gate policy repeats an observation ID in a shared native job".into());
            }
            if policy
                .requirements
                .requirements
                .as_slice()
                .iter()
                .any(|requirement| !requirements.insert(requirement.id()))
            {
                return Err("gate policy repeats a requirement ID in a shared native job".into());
            }
            policy.validate_member_references()?;
        }
        Ok(())
    }

    fn validate_member_references(&self) -> Result<()> {
        let rules = self.requirements.observations.as_slice();
        let requirements = self.requirements.requirements.as_slice();
        let owns_observation = |id: &SensorId| rules.iter().any(|rule| rule.id == *id);
        for requirement in requirements {
            let ids = match requirement {
                ScopeRequirementV1::Suite(suite) => suite.suites.as_slice(),
                ScopeRequirementV1::Process(process) => process.process_checks.as_slice(),
            };
            if !ids.iter().all(owns_observation) {
                return Err(
                    "shared native job requirement references an observation outside its check"
                        .into(),
                );
            }
        }
        if self
            .reports
            .iter()
            .any(|report| !owns_observation(&report.observation_id))
        {
            return Err("shared native job report selection is outside its check".into());
        }
        if self.mappings.iter().any(|mapping| {
            !requirements
                .iter()
                .filter_map(ScopeRequirementV1::suite)
                .any(|suite| {
                    suite.id == mapping.requirement_id
                        && suite.suites.as_slice().contains(&mapping.suite_id)
                })
        }) {
            return Err("shared native job mapping selection is outside its check".into());
        }
        Ok(())
    }

    pub(super) fn active_scope<'a>(
        &self,
        members: Vec<&'a Self>,
        observed: &BTreeSet<&SensorId>,
    ) -> Result<ActiveScope<'a>> {
        let mut observations = Vec::new();
        let mut requirements = Vec::new();
        let mut exemptions = Vec::new();
        let mut reports = Vec::new();
        let mut mappings = Vec::new();
        for policy in &members {
            let rules = policy.requirements.observations.as_slice();
            observations.extend_from_slice(rules);
            requirements.extend_from_slice(policy.requirements.requirements.as_slice());
            for exemption in &policy.requirements.exemptions {
                if !exemptions.contains(exemption) {
                    exemptions.push(exemption.clone());
                }
            }
            // Omit selections only for this member's missing observations. The verifier
            // still receives every active rule and reports any missing observation.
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
        Ok(ActiveScope {
            members,
            requirements: RequirementsV1 {
                approved_file_digest: self.requirements.approved_file_digest.clone(),
                observations: RequiredSet::new(observations)?,
                requirements: RequiredSet::new(requirements)?,
                exemptions,
            },
            reports,
            mappings,
        })
    }
}
