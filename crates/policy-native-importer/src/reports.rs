//! Convert shared parser output into Native Contracts test observations.
use policy_contracts::SensorId;
use policy_native_contracts::*;
use policy_report_adapters::{parse_native_report, ParsedReport, ReportFormat};

type Result<T> = std::result::Result<T, String>;

fn format(binding: &ParserBindingV1) -> Result<ReportFormat> {
    let format = match binding.id.as_str() {
        "vitest_json" => ReportFormat::VitestJson,
        "playwright_json" => ReportFormat::PlaywrightJson,
        "trx" => ReportFormat::Trx,
        _ => return Err("unsupported parser ID".into()),
    };
    if binding.version.as_str() != format.parser_version() {
        return Err("unsupported parser version".into());
    }
    Ok(format)
}
fn identity(parts: &[String; 2]) -> RecordId {
    RecordId::parse(serde_json::to_string(parts).expect("string pair serializes"))
        .expect("nonempty identity")
}

pub(crate) fn recompute(
    observation_id: &SensorId,
    parser: &ParserBindingV1,
    raw_report: &ArtifactRefV1,
    bytes: &[u8],
) -> Result<(ParsedReport, TestObservationV1)> {
    let format = format(parser)?;
    let (parsed, details) =
        parse_native_report(format, observation_id.as_str(), bytes).map_err(|e| e.to_string())?;
    let tests: Vec<_> = parsed
        .tests
        .iter()
        .zip(details)
        .map(|(test, details)| TestV1 {
            id: RecordId::parse(test.id.clone()).expect("parser supplies nonempty ID"),
            raw_identity: identity(&details.raw_identity),
            attempts: details.attempts,
            outcome: match test.outcome {
                policy_report_adapters::TestOutcome::Passed => TestOutcome::Passed,
                policy_report_adapters::TestOutcome::Failed => TestOutcome::Failed,
                policy_report_adapters::TestOutcome::Skipped => TestOutcome::Skipped,
            },
        })
        .collect();
    let recomputed = TestObservationV1 {
        observation_id: observation_id.clone(),
        parser: parser.clone(),
        raw_report: raw_report.clone(),
        counts: TestCountsV1 {
            discovered: parsed.discovered,
            executed: parsed.executed,
            passed: parsed.passed,
            failed: parsed.failed,
            skipped: parsed.skipped,
            retries: tests
                .iter()
                .map(|t| u64::from(t.attempts.saturating_sub(1)))
                .sum(),
        },
        tests,
    };
    Ok((parsed, recomputed))
}
