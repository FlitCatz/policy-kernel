#![forbid(unsafe_code)]

#[cfg(unix)]
mod inputs;
#[cfg(unix)]
mod record;

#[cfg(unix)]
mod cli {
    use crate::{inputs::Inputs, record};
    use clap::{error::ErrorKind, Args, Parser, Subcommand};
    use policy_contracts::{ExecutionId, RepositoryId, UtcTimestamp};
    use policy_native_contracts::{ExpectedScopeV1, RecordId};
    use serde::Serialize;
    use std::{
        fs, io,
        path::{Path, PathBuf},
        process::ExitCode,
        time::SystemTime,
    };

    pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    #[derive(Parser)]
    #[command(
        version,
        about = "Record approved project checks for the native importer"
    )]
    struct Cli {
        #[command(subcommand)]
        action: Action,
    }

    #[derive(Subcommand)]
    enum Action {
        /// Prepare local expectations from committed inputs before running any checks.
        PrepareScope {
            #[command(flatten)]
            inputs: InputArgs,
            #[arg(long)]
            repository: String,
            /// New ExpectedScopeV1 file, outside the checkout.
            #[arg(long)]
            output: PathBuf,
        },
        /// Run the approved commands and preserve a raw NativeRunV1 envelope.
        Record {
            #[command(flatten)]
            inputs: InputArgs,
            /// Previously prepared ExpectedScopeV1 file.
            #[arg(long)]
            expected: PathBuf,
            #[arg(long)]
            run_id: String,
            #[arg(long)]
            scope_id: String,
            /// New output directory, outside the checkout.
            #[arg(long)]
            output: PathBuf,
        },
    }

    #[derive(Args)]
    struct InputArgs {
        /// Git checkout root.
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Checkout-relative JSON file describing commands and reports.
        #[arg(long)]
        checks: String,
        /// Checkout-relative JSON file describing approved requirements.
        #[arg(long)]
        template: String,
    }

    pub(crate) fn invalid(message: impl Into<String>) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, message.into())
    }

    pub(crate) fn now() -> Result<UtcTimestamp> {
        Ok(UtcTimestamp::try_from(SystemTime::now())?)
    }

    pub(crate) fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let file = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(file.as_file(), value)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path)?;
        Ok(())
    }

    fn execute(action: Action) -> Result<()> {
        match action {
            Action::PrepareScope {
                inputs,
                repository,
                output,
            } => {
                let inputs = Inputs::load(&inputs.root, &inputs.checks, &inputs.template)?;
                let expected = inputs.prepare(RepositoryId::parse(repository)?)?;
                write_json(&inputs.external_output(&output)?, &expected)
            }
            Action::Record {
                inputs,
                expected,
                run_id,
                scope_id,
                output,
            } => {
                let inputs = Inputs::load(&inputs.root, &inputs.checks, &inputs.template)?;
                let expected: ExpectedScopeV1 = serde_json::from_slice(&fs::read(expected)?)?;
                record::run(
                    &inputs,
                    &expected,
                    ExecutionId::parse(run_id)?,
                    RecordId::parse(scope_id)?,
                    &output,
                )
            }
        }
    }

    pub(super) fn main() -> ExitCode {
        let args = match Cli::try_parse() {
            Ok(args) => args,
            Err(error) => {
                let code = if matches!(
                    error.kind(),
                    ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
                ) {
                    0
                } else {
                    64
                };
                let _ = error.print();
                return ExitCode::from(code);
            }
        };
        match execute(args.action) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("policy-record: {error}");
                ExitCode::from(64)
            }
        }
    }
}

fn main() -> std::process::ExitCode {
    #[cfg(unix)]
    {
        cli::main()
    }
    #[cfg(not(unix))]
    {
        eprintln!("policy-record: Unix is required");
        std::process::ExitCode::from(64)
    }
}
