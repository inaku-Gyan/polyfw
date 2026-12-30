use std::process::{ExitCode, ExitStatus};

use polyfw::{CommandRequest, Options, Project};

use crate::Result;
use crate::args::ExecArgs;
use crate::dispatch::choice;

pub(crate) fn run(project: &Project, args: ExecArgs, options: Options<'_>) -> Result<ExitCode> {
    if args.list {
        for command in project.commands() {
            match command.description {
                Some(description) => println!("{}\t{description}", command.name),
                None => println!("{}", command.name),
            }
        }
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
        let mut command = project.prepare_command(request, options)?;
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
