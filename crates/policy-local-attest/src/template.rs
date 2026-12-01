//! Render the base policy's approved command and configuration digests, and
//! identify the scope template the base policy approves.
use crate::LocalBindings;
use policy_contracts::{CommitSha, SensorId, Sha256Digest};
use policy_native_importer::raw_digest;
use policy_native_verifier::contracts::{
    canonical_digest, CommandV1, DigestRole, ExpectedScopeV1, LocalDigest, ObservationBindingV1,
    ObservationV1, ParserBindingV1, RawByteDigest,
};
use serde::{de::Error, Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_CANDIDATES: usize = 16;

#[derive(Debug, PartialEq)]
pub enum Binding {
    Fixed(ObservationBindingV1),
    Contextual(Contextual),
}

#[derive(Debug, PartialEq)]
pub struct Contextual {
    id: SensorId,
    document: Value,
    command: Template,
    configuration: Template,
    parser: Option<ParserBindingV1>,
    candidates: usize,
}

#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "expected a fixed binding (id, command_digest, configuration_digest, parser) or a contextual binding (id, command, configuration, parser)"
)]
enum BindingDocument {
    Fixed(ObservationBindingV1),
    Contextual(ContextualDocument),
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ContextualDocument {
    id: SensorId,
    command: Value,
    configuration: Value,
    // The approval hashes the policy document, including whether parser was present.
    #[serde(
        default,
        deserialize_with = "present_parser",
        skip_serializing_if = "Option::is_none"
    )]
    parser: Option<Option<ParserBindingV1>>,
}

fn present_parser<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Option<ParserBindingV1>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

#[derive(Debug, PartialEq)]
struct Template {
    value: TemplateValue,
    candidates: usize,
}

#[derive(Debug, PartialEq)]
enum TemplateValue {
    Literal(Value),
    Source(BindingSource),
    Choice(Vec<Template>),
    Array(Vec<Template>),
    Object(Vec<(String, Template)>),
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum BindingSource {
    PullBaseSha,
    PullHeadSha,
    SourceInventory,
}

pub struct BindingValues<'a> {
    pub base: &'a str,
    pub head: &'a str,
    pub inventory: Option<&'a RawByteDigest>,
}

/// Binding expectations of checks the base policy routes to local evidence.
pub struct ScopeTemplates<'a> {
    contextual: BTreeMap<&'a SensorId, &'a Contextual>,
    fixed_overrides: BTreeMap<&'a SensorId, Vec<&'a ObservationBindingV1>>,
}

/// The PR snapshot that fills a scope template.
pub struct Snapshot<'a> {
    pub base: &'a CommitSha,
    pub head: &'a CommitSha,
}

/// Why a filled scope is not the approved template in its PR context.
#[derive(Debug)]
pub enum TemplateError {
    Inventory,
    Binding(SensorId),
    Unapproved(Sha256Digest),
    Other(Box<dyn std::error::Error>),
}

impl fmt::Display for TemplateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inventory => formatter
                .write_str("local subject source inventory digest does not match the PR head tree"),
            Self::Binding(id) => write!(
                formatter,
                "signed local binding {id} does not match the base policy in this PR context"
            ),
            Self::Unapproved(digest) => write!(
                formatter,
                "local scope template is not approved by the base policy: {digest}"
            ),
            Self::Other(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for TemplateError {}

impl From<Box<dyn std::error::Error>> for TemplateError {
    fn from(error: Box<dyn std::error::Error>) -> Self {
        Self::Other(error)
    }
}

impl<'a> ScopeTemplates<'a> {
    /// Refuse a contextual ID that another binding of these checks also declares.
    pub fn new(checks: impl IntoIterator<Item = LocalBindings<'a>>) -> Result<Self> {
        let mut contextual = BTreeMap::new();
        let mut fixed = BTreeMap::<_, Vec<_>>::new();
        let mut overridden = BTreeSet::new();
        for check in checks {
            for binding in check.selected() {
                match binding {
                    Binding::Fixed(binding) => {
                        fixed.entry(&binding.id).or_default().push(binding);
                        if check.overrides_ci {
                            overridden.insert(&binding.id);
                        }
                    }
                    Binding::Contextual(binding) => {
                        if contextual.insert(&binding.id, binding).is_some() {
                            return Err(ambiguous_binding(&binding.id));
                        }
                    }
                }
            }
        }
        if let Some(id) = contextual.keys().find(|id| fixed.contains_key(*id)) {
            return Err(ambiguous_binding(id));
        }
        // A fixed ID can be shared across checks. Template preflight does not know
        // which check is required, so retain every local candidate for overridden IDs.
        fixed.retain(|id, _| overridden.contains(id));
        Ok(Self {
            contextual,
            fixed_overrides: fixed,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.contextual.is_empty() && self.fixed_overrides.is_empty()
    }

    /// Return the template digest of `expected` if it is in `approved`.
    /// `inventory` is read only when a binding of the scope uses it.
    pub fn approve(
        &self,
        approved: &[Sha256Digest],
        expected: &ExpectedScopeV1,
        snapshot: &Snapshot<'_>,
        inventory: impl FnOnce() -> Result<RawByteDigest>,
    ) -> std::result::Result<Sha256Digest, TemplateError> {
        let digest = self.digest(expected, snapshot, inventory)?.sha256;
        if approved.contains(&digest) {
            Ok(digest)
        } else {
            Err(TemplateError::Unapproved(digest))
        }
    }

    fn digest(
        &self,
        expected: &ExpectedScopeV1,
        snapshot: &Snapshot<'_>,
        inventory: impl FnOnce() -> Result<RawByteDigest>,
    ) -> std::result::Result<LocalDigest, TemplateError> {
        let bindings = expected.bindings.observations.as_slice();
        let inventory = if bindings
            .iter()
            .filter_map(|binding| self.contextual.get(&binding.id))
            .any(|template| template.uses_inventory())
        {
            let inventory = inventory()?;
            if inventory != expected.subject.source_inventory_digest {
                return Err(TemplateError::Inventory);
            }
            Some(inventory)
        } else {
            None
        };
        let values = BindingValues {
            base: snapshot.base.as_str(),
            head: snapshot.head.as_str(),
            inventory: inventory.as_ref(),
        };
        let observations = bindings
            .iter()
            .map(|binding| {
                let Some(template) = self.contextual.get(&binding.id) else {
                    if self
                        .fixed_overrides
                        .get(&binding.id)
                        .is_some_and(|candidates| !candidates.contains(&binding))
                    {
                        return Err(TemplateError::Binding(binding.id.clone()));
                    }
                    return serde_json::to_value(binding)
                        .map_err(|error| TemplateError::Other(error.into()));
                };
                if !template.matches(&values, binding)? {
                    return Err(TemplateError::Binding(binding.id.clone()));
                }
                Ok(template.document.clone())
            })
            .collect::<std::result::Result<Vec<Value>, _>>()?;
        expected
            .template_digest_with(&observations)
            .map_err(|error| TemplateError::Other(error.into()))
    }
}

fn ambiguous_binding(id: &SensorId) -> Box<dyn std::error::Error> {
    format!("invalid local gate policy: ambiguous contextual binding {id}").into()
}

impl<'de> Deserialize<'de> for Binding {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        match BindingDocument::deserialize(deserializer)? {
            BindingDocument::Fixed(binding) => Ok(Self::Fixed(binding)),
            BindingDocument::Contextual(document) => Contextual::parse(document)
                .map(Self::Contextual)
                .map_err(D::Error::custom),
        }
    }
}

impl Contextual {
    fn parse(document: ContextualDocument) -> Result<Self> {
        let original = serde_json::to_value(&document)?;
        let command = Template::parse(document.command)?;
        let configuration = Template::parse(document.configuration)?;
        let candidates = check_count(command.candidates * configuration.candidates)?;
        let binding = Self {
            id: document.id,
            document: original,
            command,
            configuration,
            parser: document.parser.flatten(),
            candidates,
        };
        // Each source has a stable JSON shape. Check every alternative at policy load.
        let inventory = raw_digest(b"");
        let sample = BindingValues {
            base: "0",
            head: "0",
            inventory: Some(&inventory),
        };
        for index in 0..candidates {
            binding.candidate(&sample, index)?;
        }
        Ok(binding)
    }

    pub fn id(&self) -> &SensorId {
        &self.id
    }

    pub fn uses_inventory(&self) -> bool {
        self.command.uses_inventory() || self.configuration.uses_inventory()
    }

    fn matches(&self, values: &BindingValues<'_>, signed: &ObservationBindingV1) -> Result<bool> {
        for index in 0..self.candidates {
            if &self.candidate(values, index)? == signed {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn resolve(
        &self,
        values: &BindingValues<'_>,
        observations: &[ObservationV1],
    ) -> Result<ObservationBindingV1> {
        let first = self.candidate(values, 0)?;
        let Some(observed) = observations.iter().find(|observed| observed.id == self.id) else {
            return Ok(first);
        };
        let command = canonical_digest(DigestRole::Command, &observed.command)?;
        let matches = |candidate: &ObservationBindingV1| {
            candidate.command_digest == command
                && candidate.configuration_digest == observed.configuration_digest
        };
        if matches(&first) {
            return Ok(first);
        }
        for index in 1..self.candidates {
            let candidate = self.candidate(values, index)?;
            if matches(&candidate) {
                return Ok(candidate);
            }
        }
        // Let the verifier report the mismatch against a policy-derived candidate.
        Ok(first)
    }

    fn candidate(&self, values: &BindingValues<'_>, index: usize) -> Result<ObservationBindingV1> {
        let command: CommandV1 = serde_json::from_value(
            self.command
                .render(values, index % self.command.candidates)?,
        )
        .map_err(|error| format!("invalid contextual command for {}: {error}", self.id))?;
        let configuration = self
            .configuration
            .render(values, index / self.command.candidates)?;
        Ok(ObservationBindingV1 {
            id: self.id.clone(),
            command_digest: canonical_digest(DigestRole::Command, &command)?,
            configuration_digest: canonical_digest(DigestRole::Configuration, &configuration)?,
            parser: self.parser.clone(),
        })
    }
}

impl Template {
    fn parse(value: Value) -> Result<Self> {
        let (value, candidates) = match value {
            Value::Object(mut fields) if fields.keys().any(|key| key.starts_with('$')) => {
                if fields.len() != 1 {
                    return Err("a contextual binding operator must occupy a whole value".into());
                }
                if let Some(source) = fields.remove("$from") {
                    let source = serde_json::from_value(source)
                        .map_err(|error| format!("invalid contextual binding source: {error}"))?;
                    (TemplateValue::Source(source), 1)
                } else if let Some(Value::Array(choices)) = fields.remove("$one_of") {
                    check_count(choices.len())?;
                    let choices = parse_values(choices)?;
                    let count = choices.iter().map(|choice| choice.candidates).sum();
                    (TemplateValue::Choice(choices), check_count(count)?)
                } else {
                    return Err("invalid contextual binding operator or $one_of value".into());
                }
            }
            Value::Object(fields) => {
                let fields = fields
                    .into_iter()
                    .map(|(key, value)| Ok((key, Self::parse(value)?)))
                    .collect::<Result<Vec<_>>>()?;
                let count = product(fields.iter().map(|(_, value)| value))?;
                (TemplateValue::Object(fields), count)
            }
            Value::Array(items) => {
                let items = parse_values(items)?;
                let count = product(items.iter())?;
                (TemplateValue::Array(items), count)
            }
            literal => (TemplateValue::Literal(literal), 1),
        };
        Ok(Self { value, candidates })
    }

    fn uses_inventory(&self) -> bool {
        match &self.value {
            TemplateValue::Source(BindingSource::SourceInventory) => true,
            TemplateValue::Choice(values) | TemplateValue::Array(values) => {
                values.iter().any(Self::uses_inventory)
            }
            TemplateValue::Object(fields) => fields.iter().any(|(_, value)| value.uses_inventory()),
            _ => false,
        }
    }

    fn render(&self, values: &BindingValues<'_>, mut index: usize) -> Result<Value> {
        let mut part = |value: &Template| {
            let rendered = value.render(values, index % value.candidates);
            index /= value.candidates;
            rendered
        };
        match &self.value {
            TemplateValue::Literal(value) => Ok(value.clone()),
            TemplateValue::Source(BindingSource::PullBaseSha) => Ok(values.base.into()),
            TemplateValue::Source(BindingSource::PullHeadSha) => Ok(values.head.into()),
            TemplateValue::Source(BindingSource::SourceInventory) => Ok(serde_json::to_value(
                values.inventory.ok_or("source inventory unavailable")?,
            )?),
            TemplateValue::Choice(choices) => {
                for choice in choices {
                    if index < choice.candidates {
                        return choice.render(values, index);
                    }
                    index -= choice.candidates;
                }
                Err("invalid contextual binding candidate index".into())
            }
            TemplateValue::Array(items) => items.iter().map(part).collect(),
            TemplateValue::Object(fields) => fields
                .iter()
                .map(|(key, value)| Ok((key.clone(), part(value)?)))
                .collect(),
        }
    }
}

fn parse_values(values: Vec<Value>) -> Result<Vec<Template>> {
    values.into_iter().map(Template::parse).collect()
}

fn product<'a>(mut values: impl Iterator<Item = &'a Template>) -> Result<usize> {
    values.try_fold(1, |count, value| check_count(count * value.candidates))
}

fn check_count(count: usize) -> Result<usize> {
    if (1..=MAX_CANDIDATES).contains(&count) {
        Ok(count)
    } else {
        Err(format!("contextual binding must have 1 to {MAX_CANDIDATES} candidates").into())
    }
}
