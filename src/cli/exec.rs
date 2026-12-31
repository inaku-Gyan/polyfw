use std::process::{ExitCode, ExitStatus};

use clap::CommandFactory;
use polyfw::{CommandRequest, ErrorKind, Options, Project};

use crate::Result;
use crate::args::{Cli, ExecArgs};
use crate::dispatch::choice;
use crate::ui::Ui;

pub(crate) fn run(
    project: &Project,
    args: ExecArgs,
    options: Options<'_>,
    ui: &Ui,
) -> Result<ExitCode> {
    if args.list {
        list(project);
        return Ok(ExitCode::SUCCESS);
    }
    let profile = args.profile.explicit();
    let mut command = if let Some(name) = &args.name {
        let request = CommandRequest {
            name,
            choice: choice(args.firmware.as_deref(), args.select),
            profile: profile.as_ref(),
            dry_run: args.dry_run,
        };
        let mut command = match project.prepare_command(request, options) {
            Err(error) if error.kind() == ErrorKind::UnknownCommand => {
                let direct = args.direct.is_some();
                let mut message = format!("{error}.");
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
            }
            result => result?,
        };
        command.args(args.trailing);
        command
    } else {
        let inline = args
            .trailing
            .into_iter()
            .map(|arg| {
                arg.into_string()
                    .map_err(|_| "inline templates must be valid UTF-8")
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let (program, args) = inline.split_first().ok_or("expected a program after --")?;
        project.prepare_inline_command(program, args)?
    };

    if args.dry_run {
        // Show argument boundaries without dumping the child's environment.
        println!("program = {:?}", command.get_program());
        println!("args = {:?}", command.get_args().collect::<Vec<_>>());
        println!(
            "working-dir = {:?}",
            command.get_current_dir().unwrap_or(project.root())
        );
        return Ok(ExitCode::SUCCESS);
    }

    // Wait for the child to handle a terminal interrupt, just as for probe-rs.
    ctrlc::set_handler(|| {})?;
    let status = command
        .status()
        .map_err(|error| format!("could not run {:?}: {error}", command.get_program()))?;
    Ok(child_exit_code(status))
}

fn builtins() -> clap::Command {
    let mut cli = Cli::command();
    // Include clap's generated help command alongside the declared names and aliases.
    cli.build();
    cli
}

fn list(project: &Project) {
    let cli = builtins();
    let label = |name: &str| {
        if cli.find_subcommand(name).is_some() {
            format!("{name} (exec only)")
        } else {
            name.to_owned()
        }
    };
    for command in project.commands() {
        let mut heading = label(command.name);
        if !command.aliases.is_empty() {
            let aliases = command.aliases.iter().map(|a| label(a)).collect::<Vec<_>>();
            heading.push_str(&format!(" [aliases: {}]", aliases.join(", ")));
        }
        if let Some(description) = command.description {
            let separator = if heading == command.name {
                "\t"
            } else {
                "\n    "
            };
            println!("{heading}{separator}{description}");
        } else {
            println!("{heading}");
        }
    }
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
