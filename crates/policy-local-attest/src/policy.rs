//! The part of a gate policy that decides which scope template may be signed.
use crate::{Binding, ScopeTemplates, Snapshot, TemplateError};
use policy_contracts::{PolicySnapshot, SensorId, Sha256Digest};
use policy_native_verifier::contracts::{
    ExpectedScopeV1, RawByteDigest, RequiredSet, RequirementsV1,
};
use serde::{de, Deserialize, Deserializer};
use serde_json::Value;
use std::collections::BTreeSet;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A gate policy with local bindings that need preflight approval.
pub struct LocalTemplatePolicy {
    checks: Vec<NativeBindings>,
    approved: Vec<Sha256Digest>,
}

// The gate validates the whole document. This view reads only what the template needs.
#[derive(Deserialize)]
struct PolicyDocument {
    #[serde(default)]
    policy: Value,
    #[serde(default)]
    checks: Vec<CheckDocument>,
    local_attestation: Option<LocalDocument>,
}

#[derive(Deserialize)]
struct LocalDocument {
    checks: BTreeSet<SensorId>,
}

#[derive(Deserialize)]
struct CheckDocument {
    id: SensorId,
    source: SourceDocument,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SourceDocument {
    Light(LightSource),
    Native(NativeBindings),
}

#[derive(Deserialize)]
struct NativeBindings {
    bindings: Vec<Binding>,
    #[serde(default, deserialize_with = "deserialize_local_bindings")]
    local_bindings: Option<RequiredSet<Binding>>,
    #[serde(default)]
    requirements: Value,
}

impl NativeBindings {
    fn for_local(&self) -> LocalBindings<'_> {
        LocalBindings::new(&self.bindings, self.local_bindings.as_ref())
    }
}

/// A light source preserves legacy extra fields and rejects a local override.
#[derive(Debug, Deserialize)]
pub struct LightSource {
    #[serde(
        default,
        rename = "local_bindings",
        deserialize_with = "reject_light_local_bindings"
    )]
    _local_bindings: (),
}

fn reject_light_local_bindings<'de, D: Deserializer<'de>>(
    _: D,
) -> std::result::Result<(), D::Error> {
    Err(de::Error::custom("local_bindings requires a native check"))
}

/// Deserialize a declared override as a nonempty set. Omission uses the field default.
pub fn deserialize_local_bindings<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<RequiredSet<Binding>>, D::Error> {
    RequiredSet::deserialize(deserializer).map(Some)
}

/// The binding list selected for local evidence on one native check.
#[derive(Clone, Copy, Debug)]
pub struct LocalBindings<'a> {
    selected: &'a [Binding],
    pub(crate) overrides_ci: bool,
}

impl<'a> LocalBindings<'a> {
    /// Use the whole override when declared, with CI bindings as the legacy fallback.
    pub fn new(ci: &'a [Binding], local: Option<&'a RequiredSet<Binding>>) -> Self {
        Self {
            selected: local.map_or(ci, RequiredSet::as_slice),
            overrides_ci: local.is_some(),
        }
    }

    /// Return the selected bindings in policy order.
    pub fn selected(self) -> &'a [Binding] {
        self.selected
    }

    /// An override requires the check to be listed for local evidence.
    pub fn validate_target(
        self,
        id: &SensorId,
        local_checks: Option<&BTreeSet<SensorId>>,
    ) -> Result<()> {
        if self.overrides_ci && !local_checks.is_some_and(|checks| checks.contains(id)) {
            return Err(format!("local_bindings requires a local check: {id}").into());
        }
        Ok(())
    }

    /// Every observation in a check must have exactly one binding in an override.
    pub fn validate_observation_rules(self, requirements: &RequirementsV1) -> Result<()> {
        if !self.overrides_ci {
            return Ok(());
        }
        let mut remaining: BTreeSet<_> = requirements
            .observations
            .as_slice()
            .iter()
            .map(|rule| &rule.id)
            .collect();
        for binding in self.selected {
            let id = match binding {
                Binding::Fixed(binding) => &binding.id,
                Binding::Contextual(binding) => binding.id(),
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
}

impl LocalTemplatePolicy {
    /// Return `None` when the local checks have neither contextual bindings nor overrides.
    pub fn read(policy: &[u8]) -> Result<Option<Self>> {
        let document: PolicyDocument = serde_json::from_slice(policy)
            .map_err(|error| format!("invalid gate policy at base: {error}"))?;
        let local_checks = document
            .local_attestation
            .as_ref()
            .map(|local| &local.checks);
        let mut checks = Vec::new();
        for check in document.checks {
            let SourceDocument::Native(native) = check.source else {
                continue;
            };
            let bindings = native.for_local();
            bindings.validate_target(&check.id, local_checks)?;
            if local_checks.is_some_and(|checks| checks.contains(&check.id)) {
                if bindings.overrides_ci {
                    let requirements = RequirementsV1::deserialize(&native.requirements)
                        .map_err(|error| format!("invalid gate policy at base: {error}"))?;
                    bindings.validate_observation_rules(&requirements)?;
                }
                checks.push(native);
            }
        }
        if ScopeTemplates::new(checks.iter().map(NativeBindings::for_local))?.is_empty() {
            return Ok(None);
        }
        let snapshot: PolicySnapshot = serde_json::from_value(document.policy)
            .map_err(|error| format!("invalid gate policy at base: {error}"))?;
        let approved = snapshot
            .local_runner_evidence
            .ok_or("local gate requires policy v5 local runner opt-in at the base commit")?
            .approved_scope_template_digests;
        Ok(Some(Self { checks, approved }))
    }

    /// Return the approved template digest of `expected` in this PR context.
    pub fn approve(
        &self,
        expected: &ExpectedScopeV1,
        snapshot: &Snapshot<'_>,
        inventory: impl FnOnce() -> Result<RawByteDigest>,
    ) -> std::result::Result<Sha256Digest, TemplateError> {
        ScopeTemplates::new(self.checks.iter().map(NativeBindings::for_local))?.approve(
            &self.approved,
            expected,
            snapshot,
            inventory,
        )
    }
}
