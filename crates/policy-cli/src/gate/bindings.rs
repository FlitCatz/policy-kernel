//! Render the base policy's approved command and configuration digests.
use super::Result;
use policy_contracts::SensorId;
use policy_native_contracts::{
    canonical_digest, CommandV1, DigestRole, ObservationBindingV1, ObservationV1, ParserBindingV1,
    RawByteDigest,
};
use policy_native_importer::raw_digest;
use serde::{de::Error, Deserialize, Deserializer, Serialize};
use serde_json::Value;

const MAX_CANDIDATES: usize = 16;

#[derive(Debug, PartialEq)]
pub(super) enum Binding {
    Fixed(ObservationBindingV1),
    Contextual(Contextual),
}

#[derive(Debug, PartialEq)]
pub(super) struct Contextual {
    pub id: SensorId,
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

pub(super) struct BindingValues<'a> {
    pub base: &'a str,
    pub head: &'a str,
    pub inventory: Option<&'a RawByteDigest>,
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

    pub fn document(&self) -> &Value {
        &self.document
    }

    pub fn uses_inventory(&self) -> bool {
        self.command.uses_inventory() || self.configuration.uses_inventory()
    }

    pub fn matches(
        &self,
        values: &BindingValues<'_>,
        signed: &ObservationBindingV1,
    ) -> Result<bool> {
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
