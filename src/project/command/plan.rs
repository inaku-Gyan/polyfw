use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cargo::runner::workspace_command;
use crate::config::model::CommandConfig;
use crate::{Error, ErrorKind, Profile, Result};

use super::{Image, invalid, step_error};

/// An ordered sequence of processes from [`crate::Project::prepare_command_plan`].
///
/// Each call to [`Iterator::next`] checks that process's working directory and required
/// image against the current filesystem. Run each process before requesting the next.
/// In a dry run, missing inputs after the first step produce [`CommandStep::warnings`].
pub struct CommandPlan<'a> {
    commands: &'a BTreeMap<String, CommandConfig>,
    processes: BTreeMap<&'a str, Process<'a>>,
    image: Option<Box<Image>>,
    pending: Vec<Action<'a>>,
    total: usize,
    remaining: usize,
    dry_run: bool,
}

impl fmt::Debug for CommandPlan<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandPlan")
            .field("total", &self.total)
            .field("remaining", &self.remaining)
            .field("dry_run", &self.dry_run)
            .finish_non_exhaustive()
    }
}

/// One executable process. A composite command contributes only its children's processes.
#[derive(Debug)]
#[non_exhaustive]
pub struct CommandStep<'a> {
    /// The primary project command name, even when invoked through an alias.
    pub name: &'a str,
    /// A prepared child with its own arguments, environment and working directory.
    pub command: Command,
    /// Missing inputs that earlier steps might produce. Empty outside dry runs.
    pub warnings: Vec<Error>,
}

enum Action<'a> {
    Call(&'a str),
    Run(&'a str),
}

impl<'a> CommandPlan<'a> {
    pub(super) fn new(
        entry: &'a str,
        commands: &'a BTreeMap<String, CommandConfig>,
        processes: BTreeMap<&'a str, Process<'a>>,
        image: Option<Box<Image>>,
        total: usize,
        dry_run: bool,
    ) -> Self {
        Self {
            commands,
            processes,
            image,
            pending: vec![Action::Call(entry)],
            total,
            remaining: total,
            dry_run,
        }
    }

    // Push in reverse order so popping visits pre, the body, then post. Expand a
    // repeated command only when reached, without allocating the entire sequence.
    fn schedule(&mut self, name: &'a str) {
        let command = &self.commands[name];
        let calls = |names: &'a [String]| names.iter().rev().map(|id| Action::Call(id));
        self.pending.extend(calls(&command.post));
        match &command.steps {
            Some(steps) => self.pending.extend(calls(steps)),
            None => self.pending.push(Action::Run(name)),
        }
        self.pending.extend(calls(&command.pre));
    }

    fn step(&self, name: &'a str, first: bool) -> Result<CommandStep<'a>> {
        let process = &self.processes[name];
        let image = self.image.as_deref().filter(|_| process.needs_image);
        // An earlier child can change the paths that resolve to the same image.
        if !first
            && !self.dry_run
            && let Some(image) = image
        {
            image
                .context
                .validate_artifact(&image.selection, &image.path)?;
        }
        process.prepare(name, image, self.dry_run && !first)
    }
}

impl<'a> Iterator for CommandPlan<'a> {
    type Item = Result<CommandStep<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        let name = loop {
            match self.pending.pop()? {
                Action::Call(name) => self.schedule(name),
                Action::Run(name) => break name,
            }
        };
        let first = self.remaining == self.total;
        self.remaining -= 1;
        Some(
            self.step(name, first)
                .map_err(|error| step_error(name, error)),
        )
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl ExactSizeIterator for CommandPlan<'_> {}

pub(super) struct Process<'a> {
    pub(super) program: PathBuf,
    pub(super) directory: PathBuf,
    pub(super) args: Vec<OsString>,
    pub(super) env: Vec<(&'a str, OsString)>,
    pub(super) needs_image: bool,
}

impl Process<'_> {
    pub(super) fn prepare<'a>(
        &self,
        name: &'a str,
        image: Option<&Image>,
        allow_missing: bool,
    ) -> Result<CommandStep<'a>> {
        let mut warnings = Vec::new();
        let mut missing = |path: &Path, error: Error| {
            if allow_missing && matches!(path.try_exists(), Ok(false)) {
                warnings.push(error);
                Ok(())
            } else {
                Err(error)
            }
        };
        if let Some(image) = image
            && !image.path.is_file()
        {
            let profile = image
                .selection
                .profile
                .as_ref()
                .map_or("dev", Profile::name);
            missing(
                &image.path,
                Error::new(
                    ErrorKind::MissingArtifact,
                    format!(
                        "ELF not found: {}. Build it with `plfw build {} --profile {profile}`",
                        image.path.display(),
                        image.selection.id
                    ),
                ),
            )?;
        }
        if !self.directory.is_dir() {
            missing(
                &self.directory,
                invalid(format!(
                    "command working-dir is not a directory: {}",
                    self.directory.display()
                )),
            )?;
        }
        let mut command = workspace_command(&self.directory, &self.program);
        command
            .args(&self.args)
            .envs(self.env.iter().map(|(key, value)| (*key, value)));
        Ok(CommandStep {
            name,
            command,
            warnings,
        })
    }
}
