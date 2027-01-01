mod plan;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cargo::{context::configured_cargo, model::Selection, runner::firmware_elf_path};
use crate::config::model::CommandConfig;
use crate::{Error, ErrorKind, Profile, Result};

use super::{CargoScope, FirmwareChoice, Options, Project, context::Context};
use plan::Process;
pub use plan::{CommandPlan, CommandStep};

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
    /// A command with `steps` has no program of its own to receive extra arguments.
    pub is_composite: bool,
}

impl<'a> CommandSummary<'a> {
    fn new(name: &'a str, command: &'a CommandConfig) -> Self {
        Self {
            name,
            aliases: &command.aliases,
            description: command.description.as_deref(),
            allow_selection_args: command.allow_selection_args,
            is_composite: command.steps.is_some(),
        }
    }
}

/// Inputs to [`Project::prepare_command`] or [`Project::prepare_command_plan`].
/// Only the requested command controls whether selection overrides are allowed.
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
    /// Lists active CLI overrides as (built-in name, primary project command name) pairs.
    /// Local settings are applied when opening the project. These mappings do not affect
    /// [`Self::command`], command references or other library operations.
    pub fn command_overrides(&self) -> impl ExactSizeIterator<Item = (&'static str, &str)> {
        self.context
            .registry
            .config
            .command_overrides
            .iter()
            .map(|(builtin, name)| (builtin.name(), name.as_str()))
    }

    /// Lists each command once in primary name order, including private local commands.
    pub fn commands(&self) -> impl ExactSizeIterator<Item = CommandSummary<'_>> {
        self.context
            .registry
            .commands
            .iter()
            .map(|(name, command)| CommandSummary::new(name, command))
    }

    /// Finds one command by primary name or alias without resolving a firmware.
    pub fn command(&self, name: &str) -> Option<CommandSummary<'_>> {
        self.context
            .registry
            .commands
            .get_key_value(name)
            .map(|(name, command)| CommandSummary::new(name, command))
            .or_else(|| {
                self.commands()
                    .find(|cmd| cmd.aliases.iter().any(|alias| alias == name))
            })
    }

    /// Expands one process by name or alias. Returns [`ErrorKind::InvalidCommand`] before
    /// choosing or saving a firmware if the command requires more than one process.
    /// Use [`Self::prepare_command_plan`] to handle commands of either form.
    pub fn prepare_command(
        &self,
        request: CommandRequest<'_>,
        options: Options<'_>,
    ) -> Result<Command> {
        let mut plan = self.plan(request, options, true)?;
        Ok(plan.next().expect("one process")?.command)
    }

    /// Prepares an ordered sequence of processes without launching them.
    ///
    /// Expands the reachable templates with a single firmware choice and commits a requested
    /// save once, unless `dry_run` is set. Iterate the plan one step at a time so earlier
    /// processes can create later inputs. Stop on the first error or unsuccessful exit.
    ///
    /// ```no_run
    /// # fn run(project: &polyfw::Project) -> Result<(), Box<dyn std::error::Error>> {
    /// use polyfw::{CommandRequest, Options};
    ///
    /// let plan = project.prepare_command_plan(CommandRequest::new("deploy"), Options::default())?;
    /// for step in plan {
    ///     let mut step = step?;
    ///     let status = step.command.status()?;
    ///     if !status.success() {
    ///         return Err(format!("{} failed with {status}", step.name).into());
    ///     }
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn prepare_command_plan(
        &self,
        request: CommandRequest<'_>,
        options: Options<'_>,
    ) -> Result<CommandPlan<'_>> {
        self.plan(request, options, false)
    }

    fn plan(
        &self,
        request: CommandRequest<'_>,
        options: Options<'_>,
        single: bool,
    ) -> Result<CommandPlan<'_>> {
        let entry = self.command(request.name).ok_or_else(|| {
            Error::new(
                ErrorKind::UnknownCommand,
                format!("unknown command {:?}", request.name),
            )
        })?;
        let registry = &self.context.registry;
        let order = registry
            .command_order([entry.name])
            .map_err(|error| Error::new(ErrorKind::Configuration, error))?;
        let mut counts = BTreeMap::new();
        let mut templates = Vec::new();
        let mut scope = Scope::Project;
        for name in order {
            let config = &registry.commands[name];
            // Count repeated subcommands without expanding a potentially very large tree.
            let own = usize::from(config.program.is_some());
            let count = config.references().try_fold(own, |total, (_, child)| {
                total
                    .checked_add(counts[child])
                    .ok_or_else(|| invalid(format!("too many steps in command {name:?}")))
            })?;
            counts.insert(name, count);
            if let Some(program) = &config.program {
                let template = ProcessTemplate::parse(program, config)
                    .map_err(|error| step_error(name, error))?;
                scope = scope.max(template.scope);
                templates.push((name, template));
            }
        }
        let total = counts[entry.name];
        if single && total > 1 {
            return Err(invalid(format!(
                "command {:?} has multiple processes. Use Project::prepare_command_plan",
                request.name
            )));
        }
        let values = self.command_values(request, scope, entry.allow_selection_args, options)?;
        let processes = templates
            .into_iter()
            .map(|(name, template)| {
                let process = template
                    .expand(self.root(), &values)
                    .map_err(|error| step_error(name, error))?;
                Ok((name, process))
            })
            .collect::<Result<_>>()?;
        Ok(CommandPlan::new(
            entry.name,
            &registry.commands,
            processes,
            values.image,
            total,
            request.dry_run,
        ))
    }

    /// Expands a one-off program and its arguments with the saved selection when required.
    /// No picker, state writes or implicit shell are involved.
    pub fn prepare_inline_command(&self, program: &str, args: &[String]) -> Result<Command> {
        let config = CommandConfig {
            args: Some(args.to_vec()),
            ..CommandConfig::default()
        };
        let template = ProcessTemplate::parse(program, &config)?;
        let values = self.command_values(
            CommandRequest::new("<inline>"),
            template.scope,
            false,
            Options::default(),
        )?;
        let process = template.expand(self.root(), &values)?;
        Ok(process
            .prepare("<inline>", values.image.as_deref(), false)?
            .command)
    }

    fn command_values(
        &self,
        request: CommandRequest<'_>,
        scope: Scope,
        allow_selection_args: bool,
        mut options: Options<'_>,
    ) -> Result<Values> {
        let overrides =
            !matches!(request.choice, FirmwareChoice::WithSaved(None)) || request.profile.is_some();
        if overrides && !allow_selection_args {
            return Err(invalid(format!(
                "command {:?} does not accept selection arguments. Set allow-selection-args = true to enable them",
                request.name
            )));
        }
        let mut values = Values::default();
        values.set("project.root", self.root());
        values.custom("vars", &self.context.registry.vars);
        if scope >= Scope::Selection || overrides {
            if !allow_selection_args {
                options.picker = None;
            }
            self.command_selection(request, scope, &mut values, &mut options)?;
        }
        Ok(values)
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
        let path = firmware_elf_path(&selection, None);
        if scope == Scope::Image || (editor && request.dry_run) {
            context.validate_artifact(&selection, &path)?;
        }
        values.set("elf", &path);
        values.set("elf-path", &path);
        if scope == Scope::Image {
            values.image = Some(Box::new(Image {
                context,
                selection,
                path,
            }));
        }
        Ok(())
    }
}

struct Image {
    context: Context,
    selection: Selection,
    path: PathBuf,
}

fn step_error(name: &str, error: Error) -> Error {
    Error::context(error.kind(), format!("command {name:?}"), error)
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidCommand, message.into())
}

#[derive(Default)]
struct Values {
    variables: BTreeMap<String, OsString>,
    image: Option<Box<Image>>,
}

impl Values {
    fn set(&mut self, name: &str, value: impl Into<OsString>) {
        self.variables.insert(name.to_owned(), value.into());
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

struct ProcessTemplate<'a> {
    scope: Scope,
    program: Template<'a>,
    directory: Option<Template<'a>>,
    args: Vec<Template<'a>>,
    env: Vec<(&'a str, Template<'a>)>,
}

impl<'a> ProcessTemplate<'a> {
    fn parse(program: &'a str, config: &'a CommandConfig) -> Result<Self> {
        let mut scope = Scope::Project;
        let program = Template::parse(program, &mut scope)?;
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
            .map(|(key, value)| Ok((key.as_str(), Template::parse(value, &mut scope)?)))
            .collect::<Result<Vec<_>>>()?;

        Ok(Self {
            scope,
            program,
            directory,
            args,
            env,
        })
    }

    fn expand(self, root: &Path, values: &Values) -> Result<Process<'a>> {
        let program = self.program.expand_path(values, "program")?;
        let program = if program.parent() == Some(Path::new("")) {
            program
        } else {
            root.join(program)
        };
        let directory = match self.directory {
            Some(template) => root.join(template.expand_path(values, "working-dir")?),
            None => root.to_owned(),
        };
        let args = self
            .args
            .iter()
            .map(|arg| arg.expand(values))
            .collect::<Result<_>>()?;
        let env = self
            .env
            .iter()
            .map(|(key, value)| Ok((*key, value.expand(values)?)))
            .collect::<Result<_>>()?;
        Ok(Process {
            program,
            directory,
            args,
            env,
            needs_image: self.scope == Scope::Image,
        })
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
                    output.push(values.variables.get(*name).ok_or_else(|| {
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
