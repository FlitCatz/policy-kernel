use crate::{
    cli::{invalid, now, write_json, Result},
    inputs::{command_directory, git_path, repo_path, Check, Inputs},
};
use policy_contracts::ExecutionId;
use policy_native_contracts::*;
use policy_native_importer::raw_digest;
use rustix::fs::{flock, open, FlockOperation, Mode, OFlags};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::unix::{fs::DirBuilderExt, process::CommandExt},
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

// The importer's raw evidence limits also bound the work done by the producer.
const REPORT_LIMIT: u64 = 64 * 1024 * 1024;
const TOTAL_LIMIT: u64 = 256 * 1024 * 1024;
const REPORT_COUNT_LIMIT: usize = 4096;

pub(crate) fn run(
    inputs: &Inputs,
    expected: &ExpectedScopeV1,
    run_id: ExecutionId,
    scope_id: RecordId,
    output: &Path,
) -> Result<()> {
    let _lock = lock_checkout(inputs)?;
    inputs.check_checkout()?;
    if &inputs.expected(
        expected.subject.repository.clone(),
        expected.bindings.evaluated_at.clone(),
    )? != expected
    {
        return Err(invalid("checkout, checks or template differ from the prepared scope").into());
    }
    let window = Duration::from_secs(expected.bindings.maximum_age_seconds);
    if expected
        .bindings
        .evaluated_at
        .duration_since(&now()?)
        .is_none_or(|until| until > window)
    {
        return Err(invalid("the prepared scope is outside its recording window").into());
    }
    let reports = inputs
        .checks
        .iter()
        .filter_map(|check| check.report.as_deref());
    if reports.clone().count() > REPORT_COUNT_LIMIT {
        return Err(invalid("too many reports for one import").into());
    }
    for report in reports {
        require_absent_report(&inputs.root, report)?;
    }

    let output = inputs.external_output(output)?;
    let artifacts_root = output.join("artifacts");
    fs::DirBuilder::new().mode(0o700).create(&output)?;
    fs::create_dir(&artifacts_root)?;

    let mut run = NativeRunV1 {
        schema_version: VersionV1::default(),
        subject: RunSubjectV1 {
            source: expected.subject.clone(),
            run_id,
            scope_id,
        },
        observations: Vec::new(),
        test_observations: Vec::new(),
        artifacts: Vec::new(),
        mappings: Vec::new(),
        exclusions: Vec::new(),
    };
    let mut report_bytes_remaining = TOTAL_LIMIT;
    for (index, check) in inputs.checks.iter().enumerate() {
        if let Some(report) = &check.report {
            require_absent_report(&inputs.root, report)?;
        }
        run.observations
            .push(observe(inputs, expected, &run.subject, check)?);
        if let Some(report) = &check.report {
            if let Some(bytes) = read_report(&inputs.root, report, report_bytes_remaining)? {
                report_bytes_remaining -= bytes.len() as u64;
                let path = format!("report-{index}");
                fs::write(artifacts_root.join(&path), &bytes)?;
                run.artifacts.push(ArtifactV1 {
                    id: RecordId::parse(check.id.as_str())?,
                    path,
                    role: ArtifactRole::RawReport,
                    digest: raw_digest(&bytes),
                });
            } else {
                eprintln!("policy-record: {} did not produce {report}", check.id);
            }
        }
    }

    inputs.check_checkout()?;
    if run
        .observations
        .iter()
        .any(|observation| observation.observed_at > expected.bindings.evaluated_at)
    {
        return Err(invalid(
            "the recording window ended before the checks finished; run prepare-scope again",
        )
        .into());
    }
    run.validate()?;
    write_json(&output.join("run.json"), &run)
}

fn lock_checkout(inputs: &Inputs) -> Result<File> {
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(git_path(&inputs.root, "--absolute-git-dir")?.join("policy-record.lock"))?;
    flock(&file, FlockOperation::NonBlockingLockExclusive)
        .map_err(|error| invalid(format!("cannot lock checkout for recording: {error}")))?;
    Ok(file)
}

fn observe(
    inputs: &Inputs,
    expected: &ExpectedScopeV1,
    subject: &RunSubjectV1,
    check: &Check,
) -> Result<ObservationV1> {
    let binding = expected
        .bindings
        .observations
        .as_slice()
        .iter()
        .find(|b| b.id == check.id)
        .ok_or_else(|| invalid(format!("missing command binding for {}", check.id)))?;
    let cwd = command_directory(&inputs.root, &check.command)?;
    let (program, args) = check
        .command
        .argv
        .split_first()
        .ok_or_else(|| invalid("missing program"))?;
    let mut command = if program.contains('/') {
        // Resolve relative executable paths the same way on both supported hosts.
        let mut command = Command::new(cwd.join(program));
        command.arg0(program);
        command
    } else {
        Command::new(program)
    };
    eprintln!("policy-record: running {}", check.id);
    let started_at = now()?;
    let status = command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .status();
    let completed_at = now()?;
    let completion = match status {
        Ok(status) => match status.code() {
            Some(code) => CompletionV1::Exited { code },
            None => CompletionV1::Interrupted {
                detail: RecordId::parse(status.to_string())?,
            },
        },
        Err(error) => CompletionV1::Error {
            detail: RecordId::parse(error.to_string())?,
        },
    };
    Ok(ObservationV1 {
        id: check.id.clone(),
        execution_id: ExecutionId::parse(format!("{}:{}", subject.run_id, check.id))?,
        subject: subject.clone(),
        command: check.command.clone(),
        configuration_digest: binding.configuration_digest.clone(),
        started_at,
        observed_at: completed_at.clone(),
        completed_at,
        completion,
    })
}

fn require_absent_report(root: &Path, relative: &str) -> Result<()> {
    match repo_path(root, relative)?.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => Err(invalid(format!("report already exists: {relative}")).into()),
    }
}

fn read_report(root: &Path, relative: &str, remaining: u64) -> Result<Option<Vec<u8>>> {
    let path = repo_path(root, relative)?;
    let file: File = match open(
        &path,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(file) => file.into(),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let metadata = file.metadata()?;
    let limit = REPORT_LIMIT.min(remaining);
    if !metadata.is_file() || metadata.len() > limit {
        return Err(invalid(format!(
            "report must be a regular file within the import limits: {relative}"
        ))
        .into());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != metadata.len() {
        return Err(invalid(format!("report size changed while recording: {relative}")).into());
    }
    Ok(Some(bytes))
}
