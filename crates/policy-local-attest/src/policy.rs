//! The part of a gate policy that decides which scope template may be signed.
use crate::{Binding, ScopeTemplates, Snapshot, TemplateError};
use policy_contracts::{PolicySnapshot, SensorId, Sha256Digest};
use policy_native_verifier::contracts::{ExpectedScopeV1, RawByteDigest};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A gate policy whose locally routed checks use contextual bindings.
pub struct LocalTemplatePolicy {
    bindings: Vec<Binding>,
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
    Light,
    Native { bindings: Vec<Binding> },
}

impl LocalTemplatePolicy {
    /// Return `None` for a policy whose local checks have no contextual binding.
    pub fn read(policy: &[u8]) -> Result<Option<Self>> {
        let document: PolicyDocument = serde_json::from_slice(policy)
            .map_err(|error| format!("invalid gate policy at base: {error}"))?;
        let Some(local) = document.local_attestation else {
            return Ok(None);
        };
        let bindings: Vec<Binding> = document
            .checks
            .into_iter()
            .filter(|check| local.checks.contains(&check.id))
            .filter_map(|check| match check.source {
                SourceDocument::Native { bindings } => Some(bindings),
                SourceDocument::Light => None,
            })
            .flatten()
            .collect();
        if ScopeTemplates::new(&bindings)?.is_empty() {
            return Ok(None);
        }
        let snapshot: PolicySnapshot = serde_json::from_value(document.policy)
            .map_err(|error| format!("invalid gate policy at base: {error}"))?;
        let approved = snapshot
            .local_runner_evidence
            .ok_or("local gate requires policy v5 local runner opt-in at the base commit")?
            .approved_scope_template_digests;
        Ok(Some(Self { bindings, approved }))
    }

    /// Return the approved template digest of `expected` in this PR context.
    pub fn approve(
        &self,
        expected: &ExpectedScopeV1,
        snapshot: &Snapshot<'_>,
        inventory: impl FnOnce() -> Result<RawByteDigest>,
    ) -> std::result::Result<Sha256Digest, TemplateError> {
        ScopeTemplates::new(&self.bindings)?.approve(&self.approved, expected, snapshot, inventory)
    }
}
