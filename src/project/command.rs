use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cargo::{context::configured_cargo, runner::workspace_command};
use crate::config::model::CommandConfig;
use crate::{Error, ErrorKind, Profile, Result};

use super::{Artifact, CargoScope, FirmwareChoice, Options, Project};

/// A configured command available without reading saved state or running Cargo.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct CommandSummary<'a> {
    /// Primary name under `[commands]`.
    pub name: &'a str,
    /// Alternative names in declaration order, after applying local overrides.
    pub aliases: &'a [String],
    pub description: Option<&'a str>,
    pub allow_selection_args: bool,
}

/// Inputs to [`Project::prepare_command`]. Selection overrides require the command's opt-in.
#[derive(Clone, Copy, Debug)]
pub struct CommandRequest<'a> {
    /// An exact project command name or alias.
    pub name: &'a str,
    pub choice: FirmwareChoice<'a>,
    pub profile: Option<&'a Profile>,
    /// Resolve a requested save and perform image checks without writing selection or editor files.
    pub dry_run: bool,
}

impl<'a> CommandRequest<'a> {
    /// Use the saved selection only if referenced by the command.
    pub fn new(name: &'a str) -> Self {
        Self {
            name,
            choice: FirmwareChoice::WithSaved(None),
            profile: None,
            dry_run: false,
        }
    }
}

impl Project {
    /// Lists each command once in primary name order, including private local commands.
    pub fn commands(&self) -> impl ExactSizeIterator<Item = CommandSummary<'_>> {
        self.context
            .registry
            .commands
            .iter()
            .map(|(name, command)| CommandSummary {
                name,
                aliases: &command.aliases,
                description: command.description.as_deref(),
                allow_selection_args: command.allow_selection_args,
            })
    }

    /// Expands a configured command by name or alias without spawning it. The caller can append literal
    /// arguments with [`Command::args`] and launch the process with [`Command::status`].
    /// A requested selection save commits during preparation unless `dry_run` is set.
    pub fn prepare_command(
        &self,
        request: CommandRequest<'_>,
        options: Options<'_>,
    ) -> Result<Command> {
        let commands = &self.context.registry.commands;
        let config = commands
            .get(request.name)
            .or_else(|| {
                commands
                    .values()
                    .find(|command| command.aliases.iter().any(|alias| alias == request.name))
            })
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::UnknownCommand,
                    format!("unknown command {:?}", request.name),
                )
            })?;
        self.expand_command(config, request, options)
    }

    /// Expands a one-off program and its arguments with the saved selection when required.
    /// No picker, state writes or implicit shell are involved.
    pub fn prepare_inline_command(&self, program: &str, args: &[String]) -> Result<Command> {
        let config = CommandConfig {
            program: Some(program.into()),
            args: Some(args.to_vec()),
            ..CommandConfig::default()
        };
        self.expand_command(&config, CommandRequest::new("<inline>"), Options::default())
    }

    fn expand_command(
        &self,
        config: &CommandConfig,
        request: CommandRequest<'_>,
        mut options: Options<'_>,
    ) -> Result<Command> {
        if !config.pre.is_empty() || !config.post.is_empty() || config.steps.is_some() {
            return Err(invalid(format!(
                "command {:?} requires an execution plan",
                request.name
            )));
        }
        let overrides =
            !matches!(request.choice, FirmwareChoice::WithSaved(None)) || request.profile.is_some();
        if overrides && !config.allow_selection_args {
            return Err(invalid(format!(
                "command {:?} does not accept selection arguments. Set allow-selection-args = true to enable them",
                request.name
            )));
        }

        let mut scope = Scope::Project;
        let program = Template::parse(
            config.program.as_deref().expect("validated program"),
            &mut scope,
        )?;
        let directory = config
            .working_dir
            .as_deref()
            .map(|dir| Template::parse(dir, &mut scope))
            .transpose()?;
        let args = config
            .args
            .iter()
            .flatten()
            .map(|arg| Template::parse(arg, &mut scope))
            .collect::<Result<Vec<_>>>()?;
        let env = config
            .env
            .iter()
            .flatten()
            .map(|(key, value)| Ok((key, Template::parse(value, &mut scope)?)))
            .collect::<Result<Vec<_>>>()?;

        let mut values = Values::default();
        values.set("project.root", self.root());
        values.custom("vars", &self.context.registry.vars);
        if scope >= Scope::Selection || overrides {
            if !config.allow_selection_args {
                options.picker = None;
            }
            self.command_selection(request, scope, &mut values, &mut options)?;
        }

        let program = program.expand_path(&values, "program")?;
        let program = if program.parent() == Some(Path::new("")) {
            program
        } else {
            self.root().join(program)
        };
        let directory = match directory {
            Some(template) => self
                .root()
                .join(template.expand_path(&values, "working-dir")?),
            None => self.root().to_owned(),
        };
        if !directory.is_dir() {
            return Err(invalid(format!(
                "command working-dir is not a directory: {}",
                directory.display()
            )));
        }
        let mut command = workspace_command(&directory, program);
        for arg in args {
            command.arg(arg.expand(&values)?);
        }
        for (key, value) in env {
            command.env(key, value.expand(&values)?);
        }
        Ok(command)
    }

    fn command_selection(
        &self,
        request: CommandRequest<'_>,
        scope: Scope,
        values: &mut Values,
        options: &mut Options<'_>,
    ) -> Result<()> {
        let mut chosen = self.context.choose_firmware(
            request.choice,
            request.profile,
            options.picker.as_deref_mut(),
        )?;
        let registry = &self.context.registry;
        let firmware = &registry.firmwares[&chosen.id];
        let platform = &registry.platforms[&firmware.platform];
        values.set("firmware.id", &chosen.id);
        values.set("firmware.package", &firmware.package);
        values.set("platform.id", &firmware.platform);
        values.set("platform.target", &platform.target);
        values.set("platform.chip", &platform.chip);
        values.set(
            "profile",
            chosen.profile.as_ref().map_or("dev", Profile::name),
        );
        values.custom("platform.vars", &platform.vars);
        values.custom("firmware.vars", &firmware.vars);

        let editor = chosen.save && registry.config.vscode.enabled;
        if scope < Scope::Cargo && !editor {
            if scope == Scope::WorkingDirectory {
                let cargo = configured_cargo(self.root(), &chosen.id, firmware, platform)
                    .map_err(|error| Error::new(ErrorKind::Cargo, error))?;
                values.set("working-dir", cargo.working_dir);
            }
            if chosen.save && !request.dry_run {
                self.context
                    .save_with_observer(&chosen.id, chosen.profile.as_ref(), options)?;
            }
            return Ok(());
        }

        let cargo_scope = if scope == Scope::Image {
            CargoScope::Registry
        } else {
            CargoScope::Firmware
        };
        let context = self.resolve_for_choice(&chosen, cargo_scope)?;
        // Keep the profile semantics of Save, even when simulating a save without writes.
        if request.dry_run {
            chosen.save = false;
        }
        let selection = context.select_firmware(chosen, options)?;
        values.set("firmware.bin", &selection.resolved_bin.name);
        values.set("target-dir", &selection.cargo.target_dir);
        values.set("working-dir", &selection.cargo.working_dir);
        let artifact = Artifact::from_selection(&selection, None);
        if scope == Scope::Image || (editor && request.dry_run) {
            context.validate_artifact(&selection, &artifact.path)?;
        }
        if scope == Scope::Image && !artifact.exists {
            let profile = artifact.profile.as_ref().map_or("dev", Profile::name);
            return Err(Error::new(
                ErrorKind::MissingArtifact,
                format!(
                    "ELF not found: {}. Build it with `plfw build {} --profile {profile}`",
                    artifact.path.display(),
                    artifact.firmware
                ),
            ));
        }
        values.set("elf", &artifact.path);
        values.set("elf-path", artifact.path);
        Ok(())
    }
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidCommand, message.into())
}

#[derive(Default)]
struct Values(BTreeMap<String, OsString>);

impl Values {
    fn set(&mut self, name: &str, value: impl Into<OsString>) {
        self.0.insert(name.to_owned(), value.into());
    }

    fn custom(&mut self, namespace: &str, vars: &BTreeMap<String, String>) {
        for (name, value) in vars {
            self.set(&format!("{namespace}.{name}"), value);
        }
    }
}

// Each scope includes the data of the preceding scopes.
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
enum Scope {
    Project,
    Selection,
    WorkingDirectory,
    Cargo,
    Image,
}

impl Scope {
    fn for_variable(name: &str) -> Result<Self> {
        match name {
            "project.root" => Ok(Self::Project),
            "firmware.id" | "firmware.package" | "platform.id" | "platform.target"
            | "platform.chip" | "profile" => Ok(Self::Selection),
            "working-dir" => Ok(Self::WorkingDirectory),
            "firmware.bin" | "target-dir" | "elf-path" => Ok(Self::Cargo),
            "elf" => Ok(Self::Image),
            _ if name.starts_with("vars.") => Ok(Self::Project),
            _ if name.starts_with("platform.vars.") || name.starts_with("firmware.vars.") => {
                Ok(Self::Selection)
            }
            _ => Err(invalid(format!("unknown command variable ${{{name}}}"))),
        }
    }
}

struct Template<'a>(Vec<Part<'a>>);

enum Part<'a> {
    Text(&'a str),
    Variable(&'a str),
}

impl<'a> Template<'a> {
    // Discover the strongest required Cargo scope before choosing a firmware or saving state.
    fn parse(mut text: &'a str, scope: &mut Scope) -> Result<Self> {
        let mut parts = Vec::new();
        while let Some((prefix, rest)) = text.split_once("${") {
            if let Some(literal) = prefix.strip_suffix('$') {
                parts.push(Part::Text(literal));
                parts.push(Part::Text("${"));
                text = rest;
                continue;
            }
            let (name, tail) = rest
                .split_once('}')
                .ok_or_else(|| invalid("unclosed command variable"))?;
            *scope = (*scope).max(Scope::for_variable(name)?);
            parts.push(Part::Text(prefix));
            parts.push(Part::Variable(name));
            text = tail;
        }
        parts.push(Part::Text(text));
        Ok(Self(parts))
    }

    fn expand_path(&self, values: &Values, field: &str) -> Result<PathBuf> {
        let path = self.expand(values)?;
        if path.to_str().is_some_and(|s| s.trim().is_empty()) {
            return Err(invalid(format!(
                "command {field} expanded to an empty value"
            )));
        }
        // A canonical Windows root can have a verbatim prefix. Windows no longer
        // converts slashes after that prefix in templates like ${project.root}/tools.
        #[cfg(windows)]
        if let Some(text) = path.to_str()
            && text.starts_with(r"\\?\")
            && text.contains('/')
        {
            return Ok(text.replace('/', r"\").into());
        }
        Ok(path.into())
    }

    fn expand(&self, values: &Values) -> Result<OsString> {
        let mut output = OsString::new();
        for part in &self.0 {
            match part {
                Part::Text(text) => output.push(text),
                Part::Variable(name) => {
                    output.push(values.0.get(*name).ok_or_else(|| {
                        invalid(format!("undefined command variable ${{{name}}}"))
                    })?)
                }
            }
        }
        if output.as_encoded_bytes().contains(&0) {
            return Err(invalid(
                "command template expanded to a value containing NUL",
            ));
        }
        Ok(output)
    }
}
