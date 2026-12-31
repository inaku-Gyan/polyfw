use std::path::{Path, PathBuf};
use std::{fmt, io};

use crate::BoxError;
use crate::process::StageOutput;

/// Result of a polyfw library operation.
pub type Result<T> = std::result::Result<T, Error>;

/// The operation or condition that caused a failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ErrorKind {
    ProjectRoot,
    Configuration,
    Initialization,
    InvalidProfile,
    UnknownFirmware,
    /// The requested command is not configured.
    UnknownCommand,
    /// A command cannot be expanded with the given arguments and project context.
    InvalidCommand,
    /// A command needs an existing firmware image.
    MissingArtifact,
    SelectionRequired,
    SelectionCancelled,
    SelectionPicker,
    InvalidSelection,
    /// The project's saved-selection directory is inaccessible or has the wrong file type.
    InvalidStateDirectory,
    StaleSelection,
    SelectionWrite,
    Cargo,
    AmbiguousArtifact,
    /// Cargo could not start. The direct error source is the original [`io::Error`].
    ProcessLaunch,
    /// A Cargo stage ran and returned an unsuccessful exit status.
    ProcessFailed,
}

/// Execution context for a Cargo command that exited unsuccessfully.
#[derive(Debug)]
#[non_exhaustive]
pub struct CargoFailure {
    /// The directory from which Cargo ran.
    pub working_dir: PathBuf,
    /// The owning workspace when it was resolved before running the command.
    pub workspace: Option<PathBuf>,
    /// Whether the invocation required an existing, current lockfile.
    pub locked: bool,
    message: String,
}

impl CargoFailure {
    pub(crate) fn new(working_dir: &Path, workspace: &Path, locked: bool, message: String) -> Self {
        Self {
            working_dir: working_dir.to_path_buf(),
            workspace: (!workspace.as_os_str().is_empty()).then(|| workspace.to_path_buf()),
            locked,
            message,
        }
    }
}

impl fmt::Display for CargoFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}\n    Cargo working directory {}",
            self.message,
            self.working_dir.display()
        )?;
        if let Some(workspace) = &self.workspace
            && *workspace != self.working_dir
        {
            write!(formatter, "\n    Cargo workspace {}", workspace.display())?;
        }
        Ok(())
    }
}

impl std::error::Error for CargoFailure {}

/// A library failure with an error category and its underlying cause.
#[derive(Debug)]
pub struct Error {
    kind: ErrorKind,
    context: Option<String>,
    source: BoxError,
    stage: Option<Box<StageOutput>>,
}

impl Error {
    /// Classifies the failure for callers that need to handle it programmatically.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Returns the failed stage's Cargo exit status and any captured output.
    pub fn failed_stage(&self) -> Option<&StageOutput> {
        self.stage.as_deref()
    }

    /// Returns the command's Cargo execution context, including for metadata failures.
    pub fn cargo_failure(&self) -> Option<&CargoFailure> {
        self.source.downcast_ref()
    }

    pub(crate) fn new(kind: ErrorKind, source: impl Into<BoxError>) -> Self {
        Self {
            kind,
            context: None,
            source: source.into(),
            stage: None,
        }
    }

    pub(crate) fn context(kind: ErrorKind, context: String, source: impl Into<BoxError>) -> Self {
        Self {
            kind,
            context: Some(context),
            source: source.into(),
            stage: None,
        }
    }

    pub(crate) fn from_cargo(source: BoxError) -> Self {
        // Resolution can propagate an already classified process error through InternalResult.
        match source.downcast::<Self>() {
            Ok(error) => *error,
            Err(source) => Self::new(ErrorKind::Cargo, source),
        }
    }

    pub(crate) fn process_launch(
        command: &str,
        working_dir: Option<&Path>,
        source: io::Error,
    ) -> Self {
        let directory = working_dir.unwrap_or(Path::new(".")).display();
        Self::context(
            ErrorKind::ProcessLaunch,
            format!(
                "failed to start `{command}`\n    working directory: {directory}\n    caused by"
            ),
            source,
        )
    }

    pub(crate) fn process_failed(
        stage: StageOutput,
        working_dir: Option<&Path>,
        workspace: &Path,
        locked: bool,
    ) -> Self {
        let message = format!("{} failed with {}", stage.command, stage.status);
        let error = match working_dir {
            Some(directory) => Self::new(
                ErrorKind::ProcessFailed,
                CargoFailure::new(directory, workspace, locked, message),
            ),
            None => Self::new(ErrorKind::ProcessFailed, message),
        };
        error.with_stage(stage)
    }

    pub(crate) fn with_stage(mut self, stage: StageOutput) -> Self {
        self.stage = Some(Box::new(stage));
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(context) = &self.context {
            write!(formatter, "{context}: ")?;
        }
        fmt::Display::fmt(&self.source, formatter)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}
