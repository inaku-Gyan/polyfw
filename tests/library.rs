#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fs;
use std::mem::DropGuard;
use std::process::Command;

use polyfw::{
    CommandRequest, ErrorKind, FirmwareChoice, FirmwareTarget, LocalConfig, Options, Profile,
    ProgressEvent, Project, StageKind,
};

#[allow(dead_code)]
mod support;

#[test]
fn local_overrides_are_optional_snapshots_and_cannot_repair_or_extend_the_registry() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let nested = root.join("subdir");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("polyfw.local.toml"), "not a project").unwrap();
    let base = root.join("polyfw.toml");
    let local = root.join("polyfw.local.toml");
    let source = r#"
config-version = "0.3.0"
min-polyfw-version = "0.3.0"
[platforms.board]
chip = "original"
target = "host-tuple"
[firmwares.demo]
platform = "board"
package = "demo"
"#;
    fs::write(&base, source).unwrap();
    fs::write(
        &local,
        "[platforms.board]\nchip = 'mine'\n[firmwares.demo]\npackage = 'custom'",
    )
    .unwrap();
    let project = Project::discover(&nested).unwrap();
    assert_eq!(project.firmware("demo").unwrap().chip, "mine");
    assert_eq!(project.firmware("demo").unwrap().package, "custom");
    assert_eq!(project.platforms().next().unwrap().1.target, "host-tuple");
    assert_eq!(
        Project::open_with(root, LocalConfig::Ignore)
            .unwrap()
            .firmware("demo")
            .unwrap()
            .chip,
        "original"
    );

    fs::write(&base, source.replace("original", "")).unwrap();
    assert_eq!(
        Project::open(root).unwrap_err().kind(),
        ErrorKind::Configuration
    );
    fs::write(&base, source).unwrap();
    for invalid in [
        "config-version = '0.3.0'",
        "min-polyfw-version = '0.3.0'",
        "[platforms.other]\nchip = 'mine'\ntarget = 'host-tuple'",
        "[firmwares.other]\npackage = 'demo'\nplatform = 'board'",
        "[firmwares.demo]\nplatform = 'missing'",
        "[platforms.board]\nchip = ''",
        "[config.vscode]\nenable = true",
        "[config]\nlocal-dependencies = 1",
    ] {
        fs::write(&local, invalid).unwrap();
        let error = Project::open(root).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Configuration);
        assert!(error.to_string().contains("polyfw.local.toml"), "{error}");
    }
    assert!(Project::discover_with(&nested, LocalConfig::Ignore).is_ok());
    assert_eq!(project.firmware("demo").unwrap().chip, "mine");
}

#[test]
fn command_aliases_resolve_once_and_local_overrides_replace_the_whole_list() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(
        root.join("polyfw.toml"),
        r#"
config-version = "0.3.0"
min-polyfw-version = "0.3.0"
[platforms.board]
chip = "chip"
target = "host-tuple"
[firmwares.demo]
platform = "board"
package = "demo"
[commands.flash]
alias = ["ocd", "f"]
program = "openocd"
[commands.size]
alias = "z"
program = "measure"
"#,
    )
    .unwrap();
    let local = root.join("polyfw.local.toml");
    fs::write(
        &local,
        "[commands.flash]\nalias = 'burn'\n[commands.size]\nalias = []\n\
         [commands.private]\nalias = ['f', 'my-2']\nprogram = 'mine'",
    )
    .unwrap();

    let shared = Project::open_with(root, LocalConfig::Ignore).unwrap();
    let commands = shared.commands().collect::<Vec<_>>();
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0].name, "flash");
    assert_eq!(commands[0].aliases, ["ocd", "f"]);
    assert_eq!(commands[1].aliases, ["z"]);
    let prepare = |project: &Project, name: &str| {
        project.prepare_command(CommandRequest::new(name), Options::default())
    };
    for name in ["flash", "ocd", "f"] {
        assert_eq!(prepare(&shared, name).unwrap().get_program(), "openocd");
    }
    let project = Project::open(root).unwrap();
    for (name, program) in [
        ("flash", "openocd"),
        ("burn", "openocd"),
        ("f", "mine"),
        ("my-2", "mine"),
        ("size", "measure"),
    ] {
        assert_eq!(prepare(&project, name).unwrap().get_program(), program);
    }
    for name in ["ocd", "z", "bur", "BURN"] {
        let error = prepare(&project, name).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownCommand);
    }
    fs::write(&local, "[commands.size]\nalias = 'ocd'").unwrap();
    let error = Project::open(root).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Configuration);
    for part in ["polyfw.local.toml", "size", "flash", "ocd"] {
        assert!(error.to_string().contains(part), "{error}");
    }
}

#[test]
fn command_overrides_track_primary_names_across_shared_and_local_snapshots() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let base = root.join("polyfw.toml");
    let local = root.join("polyfw.local.toml");
    let source = r#"
config-version = "0.7.1"
min-polyfw-version = "0.7.0"
[platforms.board]
chip = "chip"
target = "host-tuple"
[firmwares.demo]
platform = "board"
package = "demo"
[commands.flash]
alias = "burn"
program = "tool"
[commands.deploy]
steps = ["flash"]
[config.command-overrides]
flash = "flash"
run = "deploy"
reset = "flash"
"#;
    fs::write(&base, source).unwrap();
    fs::write(
        &local,
        "[config.command-overrides]\nflash = 'local'\nreset = false\nattach = 'local'\n\
         [commands.local]\nprogram = 'other'",
    )
    .unwrap();
    let shared = Project::open_with(root, LocalConfig::Ignore).unwrap();
    assert_eq!(
        shared.command_overrides().collect::<Vec<_>>(),
        [("flash", "flash"), ("reset", "flash"), ("run", "deploy")]
    );
    let project = Project::open(root).unwrap();
    assert_eq!(
        project.command_overrides().collect::<Vec<_>>(),
        [("attach", "local"), ("flash", "local"), ("run", "deploy")]
    );
    assert!(project.command("run").is_none());
    for name in ["flash", "burn", "deploy"] {
        let command = project
            .prepare_command(CommandRequest::new(name), Options::default())
            .unwrap();
        assert_eq!(command.get_program(), "tool");
    }

    // A local replacement cannot repair a missing reference in the shared file.
    fs::write(
        &base,
        source.replace("flash = \"flash\"", "flash = 'local'"),
    )
    .unwrap();
    let error = Project::open(root).unwrap_err();
    assert!(
        error.to_string().contains("config.command-overrides.flash"),
        "{error}"
    );
    fs::write(&base, source).unwrap();
    for (assignment, diagnostic) in [
        ("flash = 'burn'", "primary name"),
        ("reset = 'absent'", "absent"),
        ("run = ''", "primary name"),
        ("attach = true", "or false"),
        ("flash = []", "or false"),
        ("build = 'deploy'", "unknown variant `build`"),
        ("f = 'flash'", "unknown variant `f`"),
    ] {
        fs::write(&local, format!("[config.command-overrides]\n{assignment}")).unwrap();
        let error = Project::open(root).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Configuration);
        let message = error.to_string();
        assert!(
            message.contains("polyfw.local.toml") && message.contains(diagnostic),
            "{assignment}: {message}"
        );
    }
}

#[test]
fn preparing_a_command_only_picks_when_allowed_and_resolves_the_inherited_working_directory() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("work")).unwrap();
    fs::write(
        root.join("polyfw.toml"),
        r#"
config-version = "0.3.0"
min-polyfw-version = "0.3.0"
[platforms.board]
chip = "chip"
target = "host-tuple"
working-dir = "work"
[firmwares.demo]
platform = "board"
package = "demo"
[commands.saved]
program = "tool"
args = ["${firmware.id}"]
[commands.picked]
program = "${project.root}/tool"
allow-selection-args = true
working-dir = "${working-dir}"
args = ["${firmware.id}", "${profile}"]
"#,
    )
    .unwrap();
    let project = Project::open(root).unwrap();
    assert_eq!(
        project
            .commands()
            .map(|cmd| (cmd.name, cmd.allow_selection_args))
            .collect::<Vec<_>>(),
        [("picked", true), ("saved", false)]
    );
    let mut calls = 0;
    let mut picker = |request: polyfw::PickRequest<'_>| {
        calls += 1;
        Ok(Some(request.firmwares[0].id.into()))
    };
    let error = project
        .prepare_command(
            CommandRequest::new("saved"),
            Options::default().with_picker(&mut picker),
        )
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::SelectionRequired);
    let command = project
        .prepare_command(
            CommandRequest::new("picked"),
            Options::default().with_picker(&mut picker),
        )
        .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(
        std::path::Path::new(command.get_program()),
        project.root().join("tool")
    );
    assert_eq!(
        command.get_current_dir().unwrap(),
        project.root().join("work")
    );
    assert_eq!(command.get_args().collect::<Vec<_>>(), ["demo", "dev"]);
    assert!(!root.join(".polyfw-state").exists());
}

#[test]
fn command_plans_share_one_choice_and_check_inputs_as_steps_are_requested() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(
        root.join("polyfw.toml"),
        r#"
config-version = "0.7.1"
min-polyfw-version = "0.7.0"
[config.vscode]
enabled = false
[platforms.board]
chip = "chip"
target = "host-tuple"
[firmwares.demo]
platform = "board"
package = "demo"
[commands.setup]
program = "setup"
[commands.report]
program = "report"
args = ["${firmware.id}", "${profile}"]
working-dir = "generated"
[commands.run-tool]
pre = "setup"
program = "tool"
post = ["report", "report"]
[commands.all]
alias = "everything"
allow-selection-args = true
steps = ["run-tool"]
[commands.unused]
program = "${unknown}"
"#,
    )
    .unwrap();
    let project = Project::open(root).unwrap();
    let entry = project.command("everything").unwrap();
    assert!(entry.is_composite);
    assert_eq!(entry.name, "all");
    assert!(!project.command("run-tool").unwrap().is_composite);
    let mut calls = 0;
    let mut picker = |_: polyfw::PickRequest<'_>| {
        calls += 1;
        Ok(Some("demo".to_owned()))
    };
    let mut saves = 0;
    let mut saved = |_: &polyfw::SavedSelection| saves += 1;
    let profile = "release".parse().unwrap();
    let request = CommandRequest {
        choice: FirmwareChoice::Save(None),
        profile: Some(&profile),
        ..CommandRequest::new("everything")
    };
    let error = project
        .prepare_command(request, Options::default())
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidCommand);
    assert!(error.to_string().contains("prepare_command_plan"));
    assert!(!root.join(".polyfw-state").exists());
    let mut plan = project
        .prepare_command_plan(
            request,
            Options::default()
                .with_picker(&mut picker)
                .on_selection_saved(&mut saved),
        )
        .unwrap();
    assert_eq!((calls, saves), (1, 1));
    assert_eq!(plan.len(), 4);
    assert_eq!(plan.next().unwrap().unwrap().name, "setup");
    assert_eq!(plan.next().unwrap().unwrap().name, "run-tool");
    project.clear_selection().unwrap();
    fs::create_dir(root.join("generated")).unwrap();
    let step = plan.next().unwrap().unwrap();
    assert_eq!(step.name, "report");
    assert_eq!(
        step.command.get_args().collect::<Vec<_>>(),
        ["demo", "release"]
    );
    fs::remove_dir(root.join("generated")).unwrap();
    let error = plan.next().unwrap().unwrap_err();
    assert!(error.to_string().contains("report"), "{error}");
    assert_eq!(plan.len(), 0);
    let error = project
        .prepare_command_plan(CommandRequest::new("run-tool"), Options::default())
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::SelectionRequired);
}

#[test]
fn planning_repeated_commands_counts_their_processes_without_materializing_them() {
    use std::fmt::Write;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut source = String::from(
        "config-version = '0.7.1'\nmin-polyfw-version = '0.7.0'\n\
         [platforms.board]\nchip = 'chip'\ntarget = 'host-tuple'\n\
         [firmwares.demo]\nplatform = 'board'\npackage = 'demo'\n\
         [commands.c0]\nprogram = 'tool'\n",
    );
    for index in 0..usize::BITS {
        writeln!(
            source,
            "[commands.c{}]\nsteps = ['c{index}', 'c{index}']",
            index + 1
        )
        .unwrap();
    }
    fs::write(root.join("polyfw.toml"), source).unwrap();
    let project = Project::open(root).unwrap();
    let prepare =
        |name: &str| project.prepare_command_plan(CommandRequest::new(name), Options::default());
    let mut plan = prepare("c30").unwrap();
    assert_eq!(plan.len(), 1 << 30);
    assert_eq!(plan.next().unwrap().unwrap().name, "c0");
    assert_eq!(plan.len(), (1 << 30) - 1);
    let error = prepare(&format!("c{}", usize::BITS)).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidCommand);
    assert!(error.to_string().contains("too many steps"));
}

#[test]
fn command_artifact_scope_distinguishes_expected_paths_from_checked_images() {
    if !in_isolated_cargo_environment(
        "command_artifact_scope_distinguishes_expected_paths_from_checked_images",
        |_| {},
    ) {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(
        root.join("rust-toolchain.toml"),
        include_str!("../rust-toolchain.toml"),
    )
    .unwrap();
    fs::write(
        root.join("Cargo.toml"),
        r#"
[package]
name = "demo"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "other-name"
path = "image.rs"
"#,
    )
    .unwrap();
    fs::write(root.join("image.rs"), "fn main() {}").unwrap();
    let source = r#"
config-version = "0.3.0"
min-polyfw-version = "0.3.0"
[config.vscode]
enabled = false
[platforms.board]
target = "host-tuple"
chip = "chip"
[firmwares.demo]
platform = "board"
package = "demo"
"#;
    fs::write(root.join("polyfw.toml"), source).unwrap();
    fs::write(
        root.join("polyfw.local.toml"),
        "[firmwares.demo]\ntarget-dir = 'local out'\n",
    )
    .unwrap();
    let project = Project::open(root).unwrap();
    let profile = "test".parse().unwrap();
    project
        .save_selection(Some("demo"), Some(&profile), Options::default())
        .unwrap();
    let expected = project
        .artifact(FirmwareChoice::WithSaved(None), None, Options::default())
        .unwrap();
    assert!(!expected.exists);
    assert!(
        expected
            .path
            .ancestors()
            .any(|path| path.ends_with("local out"))
    );
    assert_eq!(
        expected.path.parent().unwrap().file_name().unwrap(),
        "debug"
    );
    let error = project
        .prepare_inline_command("tool", &["${elf}".into()])
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::MissingArtifact);
    assert!(error.to_string().contains("plfw build demo --profile test"));
    assert!(!expected.path.exists());

    fs::write(
        root.join("polyfw.toml"),
        format!(
            "{source}\n[firmwares.unrelated]\nplatform = 'board'\n\
                 package = 'unrelated'\nworking-dir = 'absent'\n"
        ),
    )
    .unwrap();
    let project = Project::open(root).unwrap();
    let command = project
        .prepare_inline_command(
            "tool",
            &[
                "${firmware.bin}".into(),
                "${profile}".into(),
                "${elf-path}".into(),
            ],
        )
        .unwrap();
    let args = command.get_args().collect::<Vec<_>>();
    assert_eq!(&args[..2], ["other-name", "test"]);
    assert_eq!(args[2], expected.path);
    let error = project
        .prepare_inline_command("tool", &["${elf}".into()])
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Cargo);
    assert!(error.to_string().contains("absent"), "{error}");
}

fn in_isolated_cargo_environment(test: &str, configure: impl FnOnce(&mut Command)) -> bool {
    const CHILD: &str = "POLYFW_TEST_LIBRARY_CHILD";
    if std::env::var(CHILD).as_deref() == Ok(test) {
        return true;
    }
    let mut command =
        support::isolate_cargo_environment(Command::new(std::env::current_exe().unwrap()));
    command
        .args(["--exact", test, "--nocapture"])
        .env(CHILD, test)
        .env("CARGO_NET_OFFLINE", "true")
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env("RUSTUP_TOOLCHAIN", "polyfw-test-unavailable")
        .env_remove("RUSTC_BOOTSTRAP");
    configure(&mut command);
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    false
}

#[test]
fn cargo_queries_preserve_the_launch_error_and_its_source() {
    use std::error::Error as _;
    use std::io;

    let root = tempfile::tempdir().unwrap();
    if !in_isolated_cargo_environment(
        "cargo_queries_preserve_the_launch_error_and_its_source",
        |command| {
            command.env("PATH", root.path());
        },
    ) {
        return;
    }

    fs::write(
        root.path().join("rust-toolchain.toml"),
        include_str!("../rust-toolchain.toml"),
    )
    .unwrap();
    for (target, command) in [
        ("host-tuple", "cargo -vV"),
        (
            "thumbv7em-none-eabihf",
            "cargo metadata --format-version 1 --locked --no-deps",
        ),
    ] {
        fs::write(
            root.path().join("polyfw.toml"),
            format!(
                r#"
config-version = "0.3.0"
min-polyfw-version = "0.3.0"
[platforms.board]
target = "{target}"
chip = "fixture"
[firmwares.demo]
platform = "board"
package = "demo"
"#
            ),
        )
        .unwrap();
        let project = Project::open(root.path()).unwrap();
        let error = project
            .info(polyfw::InfoQuery::Overview, Options::default())
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ProcessLaunch, "{error}");
        assert!(error.to_string().contains(command), "{error}");
        assert!(!error.to_string().contains("hint:"), "{error}");
        assert!(error.cargo_failure().is_none());
        assert!(error.failed_stage().is_none());
        let source = error.source().unwrap().downcast_ref::<io::Error>().unwrap();
        assert_eq!(source.kind(), io::ErrorKind::NotFound);
        #[cfg(unix)]
        assert!(source.raw_os_error().is_some());
    }
}

#[test]
fn a_host_program_can_build_with_explicit_parameters_and_opt_into_saved_selection() {
    if !in_isolated_cargo_environment(
        "a_host_program_can_build_with_explicit_parameters_and_opt_into_saved_selection",
        |_| {},
    ) {
        return;
    }

    let root = std::env::temp_dir().join(format!("polyfw-library-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let _cleanup = DropGuard::new(&root, |root| {
        let _ = fs::remove_dir_all(root);
    });
    fs::write(
        root.join("rust-toolchain.toml"),
        include_str!("../rust-toolchain.toml"),
    )
    .unwrap();
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join(".polyfw-state")).unwrap();
    let state = root.join(".polyfw-state/selected");
    fs::write(&state, "invalid = [").unwrap();
    fs::write(
        root.join("polyfw.toml"),
        r#"
config-version = "0.3.0"
min-polyfw-version = "0.3.0"

[platforms.host]
target = "host-tuple"
chip = "fixture"
target-dir = "built"

[firmwares.demo]
platform = "host"
package = "polyfw-library-demo"
"#,
    )
    .unwrap();

    let project = Project::discover(root.join("src")).unwrap();
    assert_eq!(project.root(), root.canonicalize().unwrap());
    assert_eq!(
        project
            .firmwares()
            .map(|firmware| firmware.id)
            .collect::<Vec<_>>(),
        ["demo"]
    );
    assert_eq!(project.platforms().next().unwrap().1.chip, "fixture");
    assert_eq!(
        project.saved_selection().unwrap_err().kind(),
        ErrorKind::InvalidSelection
    );
    assert!(project.clear_selection().unwrap().success());
    fs::write(&state, "invalid = [").unwrap();

    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"polyfw-library-demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(root.join("src/lib.rs"), "").unwrap();
    fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    let lock = support::workspace_cargo(&root)
        .args(["generate-lockfile", "--offline"])
        .output()
        .unwrap();
    assert!(lock.status.success(), "{lock:?}");

    let profile: Profile = "release".parse().unwrap();
    let mut events = Vec::new();
    let mut progress = |event: ProgressEvent<'_>| match event {
        ProgressEvent::Started(stage) => events.push((stage.kind, stage.index, None)),
        ProgressEvent::Finished { stage, success, .. } => {
            events.push((stage.kind, stage.index, Some(success)))
        }
        _ => {}
    };
    let built = project
        .build(
            "demo".into(),
            Some(&profile),
            Options::default().with_progress(&mut progress),
        )
        .unwrap();
    assert_eq!(
        events,
        [
            (StageKind::Build, 1, None),
            (StageKind::Build, 1, Some(true))
        ]
    );
    assert!(built.artifacts[0].exists);
    assert!(built.execution.stages[0].stderr.is_some());
    let queried = project
        .artifact(
            FirmwareChoice::Explicit("demo"),
            Some(&profile),
            Options::default(),
        )
        .unwrap();
    assert_eq!(queried.path, built.artifacts[0].path);
    assert!(queried.path.is_file());
    assert_eq!(fs::read_to_string(&state).unwrap(), "invalid = [");

    let error = project
        .build(
            FirmwareTarget::One(FirmwareChoice::WithSaved(Some("demo"))),
            Some(&profile),
            Options::default(),
        )
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidSelection);

    fs::write(
        root.join("src/main.rs"),
        "compile_error!(\"fixture build failure\");",
    )
    .unwrap();
    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        SelectionSaved,
        Started(StageKind),
        Finished(StageKind, bool),
    }
    let events = RefCell::new(Vec::new());
    let mut saved = |selection: &polyfw::SavedSelection| {
        assert_eq!(project.saved_selection().unwrap().as_ref(), Some(selection));
        events.borrow_mut().push(Event::SelectionSaved);
    };
    let mut progress = |event: ProgressEvent<'_>| {
        let event = match event {
            ProgressEvent::Started(stage) => Event::Started(stage.kind),
            ProgressEvent::Finished { stage, success, .. } => Event::Finished(stage.kind, success),
            _ => return,
        };
        events.borrow_mut().push(event);
    };
    let error = project
        .build(
            FirmwareTarget::One(FirmwareChoice::Save(Some("demo"))),
            Some(&profile),
            Options::default()
                .on_selection_saved(&mut saved)
                .with_progress(&mut progress),
        )
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ProcessFailed);
    assert_eq!(
        events.into_inner(),
        [
            Event::SelectionSaved,
            Event::Started(StageKind::Build),
            Event::Finished(StageKind::Build, false),
        ]
    );
    let failed = error.failed_stage().unwrap();
    assert!(!failed.status.success());
    assert!(
        String::from_utf8_lossy(failed.stderr.as_deref().unwrap())
            .contains("fixture build failure")
    );
    let saved = project.saved_selection().unwrap().unwrap();
    assert_eq!(saved.firmware, "demo");
    assert_eq!(saved.profile.as_ref(), Some(&profile));
}

#[cfg(target_os = "linux")]
#[test]
fn custom_target_suffix_is_used_before_and_after_the_build() {
    if !in_isolated_cargo_environment(
        "custom_target_suffix_is_used_before_and_after_the_build",
        |command| {
            command.env("RUSTC_BOOTSTRAP", "1");
        },
    ) {
        return;
    }

    let root = std::env::temp_dir().join(format!("polyfw-custom-target-{}", std::process::id()));
    let workspace = root.join("workspace");
    fs::create_dir_all(workspace.join(".cargo")).unwrap();
    fs::create_dir_all(workspace.join("boards")).unwrap();
    fs::create_dir_all(workspace.join("src")).unwrap();
    let _cleanup = DropGuard::new(&root, |root| {
        let _ = fs::remove_dir_all(root);
    });
    fs::write(
        root.join("rust-toolchain.toml"),
        include_str!("../rust-toolchain.toml"),
    )
    .unwrap();
    fs::write(
        workspace.join(".cargo/config.toml"),
        "[unstable]\njson-target-spec = true\n[build]\nrustflags = [\"-Clink-arg=-lc\"]\n",
    )
    .unwrap();
    fs::write(
        workspace.join("Cargo.toml"),
        r#"
[package]
name = "firmware"
version = "0.1.0"
edition = "2024"

[profile.custom]
inherits = "release"
"#,
    )
    .unwrap();
    fs::write(
        root.join("polyfw.toml"),
        r#"
config-version = "0.3.0"
min-polyfw-version = "0.3.0"

[platforms.custom]
target = "target-alias.json"
chip = "fixture"
working-dir = "workspace"
target-dir = "built"

[firmwares.demo]
platform = "custom"
package = "firmware"
"#,
    )
    .unwrap();

    let output = support::workspace_command(&workspace, "rustc")
        .args(["-Z", "unstable-options", "--print", "target-spec-json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut spec: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    spec["exe-suffix"] = ".elf".into();
    let spec_path = "boards/demo-windows-board.json";
    fs::write(
        workspace.join(spec_path),
        serde_json::to_vec(&spec).unwrap(),
    )
    .unwrap();
    std::os::unix::fs::symlink(spec_path, workspace.join("target-alias.json")).unwrap();

    // These lang items let the fixture link for a target with no precompiled core.
    let lang_items = r#"
#![feature(no_core, lang_items)]
#![no_core]
#[lang = "pointee_sized"] pub trait PointeeSized {}
#[lang = "meta_sized"] pub trait MetaSized: PointeeSized {}
#[lang = "sized"] pub trait Sized: MetaSized {}
#[lang = "copy"] pub trait Copy {}
"#;
    fs::write(workspace.join("src/lib.rs"), lang_items).unwrap();
    fs::write(
        workspace.join("src/main.rs"),
        format!(
            "#![no_main]\n{lang_items}\n#[unsafe(no_mangle)] pub extern \"C\" fn main() -> i32 {{ 0 }}"
        ),
    )
    .unwrap();
    let output = support::workspace_cargo(&workspace)
        .args(["generate-lockfile", "--offline"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let project = Project::open(&root).unwrap();
    let profile: Profile = "custom".parse().unwrap();
    let expected = project
        .root()
        .join("built/demo-windows-board/custom/firmware.elf");
    let lookup = || {
        project
            .artifact(
                FirmwareChoice::Explicit("demo"),
                Some(&profile),
                Options::default(),
            )
            .unwrap()
    };
    let predicted = lookup();
    assert_eq!(predicted.path, expected);
    assert!(!predicted.exists);
    project
        .save_selection(Some("demo"), Some(&profile), Options::default())
        .unwrap();
    assert!(!project.root().join("built").exists());

    let built = project
        .build("demo".into(), Some(&profile), Options::default())
        .unwrap();
    let [artifact] = built.artifacts.as_slice() else {
        panic!("expected one artifact for demo");
    };
    assert_eq!(artifact.path, expected);
    assert!(artifact.exists && artifact.path.is_file());
    let queried = lookup();
    assert_eq!(queried.path, artifact.path);
    assert!(queried.exists);
    let info = project
        .info(polyfw::InfoQuery::Overview, Options::default())
        .unwrap();
    let reported = info.firmwares["demo"]
        .artifacts
        .iter()
        .find(|artifact| artifact.profile.as_ref() == Some(&profile))
        .unwrap();
    assert_eq!(reported.path, artifact.path);
    assert!(reported.exists);

    let launch: serde_json::Value =
        serde_json::from_slice(&fs::read(project.root().join(".vscode/launch.json")).unwrap())
            .unwrap();
    for entry in launch["configurations"].as_array().unwrap() {
        let path = entry["coreConfigs"][0]["programBinary"].as_str().unwrap();
        assert_eq!(
            std::path::Path::new(path),
            artifact.path,
            "{}",
            entry["request"]
        );
    }
}
