use std::process::{Command, ExitCode, ExitStatus};

use clap::CommandFactory;
use polyfw::{CommandRequest, Options, Project};

use crate::Result;
use crate::args::{Cli, ExecArgs};
use crate::dispatch::choice;
use crate::ui::Ui;

const OVERRIDE_CHAIN: &str = "_PLFW_OVERRIDE_CHAIN";

pub(crate) fn run(
    project: &Project,
    args: ExecArgs,
    options: Options<'_>,
    ui: &Ui,
) -> Result<ExitCode> {
    if args.list {
        let commands = project.commands().collect::<Vec<_>>();
        let cli = builtins();
        let overrides = project.command_overrides().collect::<Vec<_>>();
        ui.print_commands(
            &commands,
            |name, primary| {
                cli.find_subcommand(name)
                    .is_some_and(|cmd| !overrides.contains(&(cmd.get_name(), primary)))
            },
            &overrides,
        );
        return Ok(ExitCode::SUCCESS);
    }
    let Some(name) = args.name.as_deref() else {
        let inline = args
            .trailing
            .into_iter()
            .map(|arg| {
                arg.into_string()
                    .map_err(|_| "inline templates must be valid UTF-8")
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let (program, argv) = inline.split_first().ok_or("expected a program after --")?;
        let mut command = project.prepare_inline_command(program, argv)?;
        if args.dry_run {
            ui.preview_command(&command, None);
            return Ok(ExitCode::SUCCESS);
        }
        ctrlc::set_handler(|| {})?;
        return Ok(child_exit_code(launch(&mut command)?));
    };

    let Some(entry) = project.command(name) else {
        let direct = args.direct.is_some();
        let mut message = format!("unknown command {name:?}.");
        if let Some(suggestion) = suggest(project, name, direct) {
            message.push_str(&format!(" Did you mean {suggestion:?}?"));
        }
        message.push_str(" Run `plfw exec --list` to see project commands.");
        ui.error(&message);
        return Ok(if direct {
            ExitCode::from(2)
        } else {
            ExitCode::FAILURE
        });
    };
    if entry.is_composite && !args.trailing.is_empty() {
        return Err(format!("composite command {name:?} cannot accept arguments after --").into());
    }

    let chain = args
        .overridden
        .map(|builtin| override_chain(project, builtin, entry.name))
        .transpose()?;
    let profile = args.profile.explicit();
    let request = CommandRequest {
        name: entry.name,
        choice: choice(args.firmware.as_deref(), args.select),
        profile: profile.as_ref(),
        dry_run: args.dry_run,
    };
    let plan = project.prepare_command_plan(request, options)?;
    if !args.dry_run {
        // Install one handler for the entire plan and let the child handle the interrupt.
        ctrlc::set_handler(|| {})?;
    }
    let total = plan.len();
    for (index, step) in plan.enumerate() {
        let mut step = step?;
        if let Some(chain) = &chain {
            step.command.env(OVERRIDE_CHAIN, chain);
        }
        if step.name == entry.name {
            step.command.args(&args.trailing);
        }
        let header = (total > 1).then(|| ui.command_header(index + 1, total, step.name));
        if args.dry_run {
            if index > 0 {
                println!();
            }
            ui.preview_command(&step.command, header.as_deref());
            for warning in step.warnings {
                ui.warning(&format!("{}: {warning}", step.name));
            }
            continue;
        }
        if let Some(header) = header {
            eprintln!("{header}");
        }
        let status = launch(&mut step.command)?;
        if !status.success() {
            if total > 1 {
                ui.error(&format!("command {:?} failed with {status}", step.name));
            }
            return Ok(child_exit_code(status));
        }
    }
    Ok(ExitCode::SUCCESS)
}

// Pass the chain only to children of this invocation. Sibling steps can each
// run the same override. Escape newlines and non-UTF-8 bytes in canonical roots.
fn override_chain(project: &Project, builtin: &str, target: &str) -> Result<String> {
    let root = project.root().as_os_str().as_encoded_bytes().escape_ascii();
    let key = format!("{builtin}={target}@{root}");
    let mut chain = std::env::var(OVERRIDE_CHAIN).unwrap_or_default();
    if chain.lines().any(|item| item == key) {
        return Err(format!(
            "recursive override of {builtin:?} by {target:?}. Use plfw --builtin {builtin} to call the built-in command"
        ).into());
    }
    chain.push_str(&key);
    chain.push('\n');
    Ok(chain)
}

fn launch(command: &mut Command) -> Result<ExitStatus> {
    command
        .status()
        .map_err(|error| format!("could not run {:?}: {error}", command.get_program()).into())
}

fn builtins() -> clap::Command {
    let mut cli = Cli::command();
    // Include clap's generated help command alongside the declared names and aliases.
    cli.build();
    cli
}

fn suggest(project: &Project, name: &str, direct: bool) -> Option<String> {
    let cli = direct.then(builtins);
    let builtins = cli
        .iter()
        .flat_map(|cli| cli.get_subcommands())
        .flat_map(|cmd| std::iter::once(cmd.get_name()).chain(cmd.get_all_aliases()));
    let commands = project
        .commands()
        .flat_map(|cmd| std::iter::once(cmd.name).chain(cmd.aliases.iter().map(String::as_str)));
    // Match clap's spelling heuristic. Only exact names ever reach the runner.
    builtins
        .chain(commands)
        .map(|candidate| (strsim::jaro(name, candidate), candidate))
        .filter(|(score, _)| *score > 0.7)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, candidate)| candidate.to_owned())
}

fn child_exit_code(status: ExitStatus) -> ExitCode {
    if let Some(code) = status.code() {
        return match u8::try_from(code) {
            Ok(code) => ExitCode::from(code),
            // Windows process exit codes can span all 32 bits.
            Err(_) => std::process::exit(code),
        };
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return ExitCode::from((128 + signal) as u8);
        }
    }
    ExitCode::FAILURE
}
