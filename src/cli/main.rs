#![forbid(unsafe_code)]

mod args;
mod dispatch;
mod exec;
mod json;
mod probe;
mod ui;

use std::error::Error as _;
use std::io;
use std::process::ExitCode;

use polyfw::ErrorKind;

use crate::args::Cli;
use crate::ui::Ui;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn advice(error: &polyfw::Error) -> &'static str {
    match error.kind() {
        ErrorKind::ProjectRoot => "; use --project-root <DIR>",
        ErrorKind::UnknownFirmware => "; run plfw info for valid names",
        ErrorKind::SelectionRequired => ". Run `plfw select` to save a firmware",
        ErrorKind::StaleSelection => {
            ";\n    run `plfw select [FIRMWARE]` to replace it or `plfw select --clear` to reset selection"
        }
        ErrorKind::InvalidSelection => "; run plfw select FIRMWARE or plfw select --clear",
        ErrorKind::ProcessLaunch
            if error
                .source()
                .and_then(|source| source.downcast_ref::<io::Error>())
                .is_some_and(|source| source.kind() == io::ErrorKind::NotFound) =>
        {
            "\n    hint: Check that Cargo is on PATH and the working directory exists."
        }
        _ => "",
    }
}

fn main() -> ExitCode {
    let (invocation, mut command) = Cli::parse_with_color();
    let cli = invocation.options();
    let ui = Ui::new(cli.color);
    let result = match cli.command {
        None => command
            .print_help()
            .map(|()| ExitCode::SUCCESS)
            .map_err(Into::into),
        Some(_) => dispatch::run(invocation, &ui),
    };
    match result {
        Ok(exit) => exit,
        Err(error) => {
            let library_error = error.downcast_ref::<polyfw::Error>();
            let advice = library_error.map(advice).unwrap_or_default();
            ui.error(&format!("{error}{advice}"));
            if let Some(failure) = library_error.and_then(polyfw::Error::cargo_failure)
                && failure.locked
            {
                if let Some(directory) = failure.working_dir.to_str() {
                    #[cfg(windows)]
                    let quoted = directory.replace('\'', "''");
                    #[cfg(not(windows))]
                    let quoted = directory.replace('\'', "'\\''");
                    eprintln!(
                        "    If Cargo reports a missing or stale lockfile, run plfw lock --working-dir '{quoted}'"
                    );
                } else {
                    eprintln!(
                        "    If Cargo reports a missing or stale lockfile, pass the Cargo working directory above to plfw lock --working-dir"
                    );
                }
            }
            ExitCode::FAILURE
        }
    }
}
