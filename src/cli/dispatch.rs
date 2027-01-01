use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use polyfw::{
    Check, ErrorKind, FirmwareChoice, FirmwareTarget, InfoQuery, LocalConfig, Options, OutputMode,
    PickRequest, ProgressEvent, Project, SavedSelection,
};

use crate::Result;
use crate::args::{FirmwareArgs, InfoJsonVersion, Invocation, Task};
use crate::probe::{self, Action};
use crate::ui::Ui;

const ACTION_PICKER_HINT: &str = "pass a firmware name or run plfw select in a terminal";

pub(crate) fn run(invocation: Invocation, ui: &Ui) -> Result<ExitCode> {
    let cli = invocation.options();
    let root = cli.project_root.as_deref();
    let task = cli.command.as_ref().expect("a command was requested");
    if let Task::Schema { output, local } = task {
        match (output, *local) {
            (Some(path), true) => polyfw::write_local_configuration_schema(path)?,
            (Some(path), false) => polyfw::write_configuration_schema(path)?,
            (None, _) => {
                let schema = if *local {
                    polyfw::local_configuration_schema()?
                } else {
                    polyfw::configuration_schema()?
                };
                io::stdout().lock().write_all(schema.as_bytes())?;
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    if let Task::Lock {
        working_dir: Some(directory),
        ..
    } = task
    {
        let mut progress = |event: ProgressEvent<'_>| ui.progress_event(event);
        let options = Options::new(OutputMode::Inherit).with_progress(&mut progress);
        polyfw::sync_lockfile(directory, options)?;
        return Ok(ExitCode::SUCCESS);
    }
    let directory = std::env::current_dir()?;
    if let Task::Probes = task {
        probe::list(&directory, ui)?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Task::Init = task {
        let root = directory.join(root.unwrap_or(Path::new(".")));
        let report = polyfw::initialize(root)?;
        ui.initialized(&report);
        return Ok(ExitCode::SUCCESS);
    }
    let local = if cli.no_local {
        LocalConfig::Ignore
    } else {
        LocalConfig::Load
    };
    let project = match root {
        Some(root) => Project::open_with(directory.join(root), local)?,
        None => match Project::discover_with(directory, local) {
            Err(error) if error.kind() == ErrorKind::ProjectRoot => {
                if let Err(parse_error) = &invocation.standard {
                    parse_error.exit();
                }
                if let Task::Exec(args) = task
                    && let Some(unknown) = &args.direct
                {
                    unknown.exit();
                }
                return Err(error.into());
            }
            result => result?,
        },
    };
    if let Some((name, alternative)) = invocation.hardware
        && let Some((builtin, target)) = project.command_overrides().find(|(key, _)| *key == name)
    {
        ui.command_override(builtin, target);
        let cli = alternative.unwrap_or_else(|error| {
            eprintln!("Use plfw --builtin {builtin} for the built-in arguments.");
            error.exit()
        });
        let Some(Task::Exec(mut args)) = cli.command else {
            unreachable!("hardware alternative is parsed through exec")
        };
        args.name = Some(target.to_owned());
        args.overridden = Some(builtin);
        return run_project(&project, Task::Exec(args), ui);
    }
    let cli = invocation.standard.unwrap_or_else(|error| error.exit());
    run_project(&project, cli.command.expect("a command was requested"), ui)
}

fn run_project(project: &Project, task: Task, ui: &Ui) -> Result<ExitCode> {
    let picker_hint = if matches!(
        &task,
        Task::Info {
            firmware: Some(None),
            ..
        }
    ) {
        "pass a firmware name with `plfw info --firmware <FIRMWARE>`"
    } else {
        ACTION_PICKER_HINT
    };
    let mut picker = |request: PickRequest<'_>| ui.prompt_firmware(request, picker_hint);
    let mut progress = |event: ProgressEvent<'_>| ui.progress_event(event);
    let mut saved = |selection: &SavedSelection| {
        ui.selected(&selection.firmware, selection.profile.as_ref());
    };
    let options = Options::new(OutputMode::Inherit)
        .with_picker(&mut picker)
        .with_progress(&mut progress)
        .on_selection_saved(&mut saved);
    match task {
        Task::Exec(args) => return crate::exec::run(project, args, options, ui),
        Task::Info { firmware, json } => {
            let query = match &firmware {
                None => InfoQuery::Overview,
                Some(Some(id)) => InfoQuery::Firmware(id),
                Some(None) => InfoQuery::Pick,
            };
            let report = project.info(query, options)?;
            match json {
                Some(InfoJsonVersion::V2) => {
                    println!("{}", crate::json::info_v2(&report)?);
                }
                None => ui.print_info(&report, !matches!(query, InfoQuery::Pick)),
            }
        }
        Task::Select { clear: true, .. } => {
            let report = project.clear_selection()?;
            for removal in &report.files {
                ui.removal(removal.path, &removal.result);
            }
            return Ok(if report.success() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            });
        }
        Task::Select {
            firmware, profile, ..
        } => {
            project.save_selection(firmware.as_deref(), profile.explicit().as_ref(), options)?;
        }
        Task::Lock {
            firmware,
            select,
            all_firmwares,
            working_dir: None,
        } => {
            if all_firmwares {
                project.sync_all_lockfiles(options)?;
            } else {
                let choice = match (select, firmware.as_deref()) {
                    (true, firmware) => FirmwareChoice::Save(firmware),
                    (false, Some(id)) => FirmwareChoice::Explicit(id),
                    (false, None) => FirmwareChoice::WithSaved(None),
                };
                project.sync_lockfile(choice, options)?;
            }
        }
        Task::Build { firmwares, profile } => {
            project.build(target(&firmwares), profile.explicit().as_ref(), options)?;
        }
        Task::Clean(firmwares) => {
            project.clean(target(&firmwares), options)?;
        }
        Task::Fmt(firmwares) => {
            project.check(Check::Format, target(&firmwares), options)?;
        }
        Task::Lint(firmwares) => {
            project.check(Check::Lint, target(&firmwares), options)?;
        }
        Task::Test(firmwares) => {
            project.check(Check::Test, target(&firmwares), options)?;
        }
        Task::Verify(firmwares) => {
            project.check(Check::Verify, target(&firmwares), options)?;
        }
        Task::Run {
            target,
            profile,
            monitor,
        } => {
            probe::run(
                project,
                ui,
                Action::Run { monitor: &monitor },
                &target,
                profile.explicit().as_ref(),
                options,
            )?;
        }
        Task::Flash { target, profile } => {
            probe::run(
                project,
                ui,
                Action::Flash,
                &target,
                profile.explicit().as_ref(),
                options,
            )?;
        }
        Task::Attach {
            target,
            profile,
            monitor,
        } => {
            probe::run(
                project,
                ui,
                Action::Attach { monitor: &monitor },
                &target,
                profile.explicit().as_ref(),
                options,
            )?;
        }
        Task::Reset(target) => {
            probe::run(project, ui, Action::Reset, &target, None, options)?;
        }
        Task::Init
        | Task::Lock {
            working_dir: Some(_),
            ..
        }
        | Task::Schema { .. }
        | Task::Probes => {
            unreachable!("handled before opening the project")
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn target(args: &FirmwareArgs) -> FirmwareTarget<'_> {
    if args.all_firmwares {
        FirmwareTarget::All
    } else {
        FirmwareTarget::One(choice(args.firmware.as_deref(), args.select))
    }
}

pub(crate) fn choice(firmware: Option<&str>, save: bool) -> FirmwareChoice<'_> {
    if save {
        FirmwareChoice::Save(firmware)
    } else {
        FirmwareChoice::WithSaved(firmware)
    }
}
