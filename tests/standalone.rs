#![cfg(feature = "cli")]
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[test]
fn help_version_and_schema_work_without_a_project_or_rust_tools() {
    let fixture = Fixture::new("project-free");
    fs::write(fixture.root.join("polyfw.toml"), "invalid TOML").unwrap();
    for args in [
        vec![],
        vec!["--help"],
        vec!["help", "build"],
        vec!["help", "init"],
        vec!["help", "lock"],
        vec!["help", "schema"],
        vec!["help", "exec"],
        vec!["init", "--help"],
    ] {
        let output = fixture.command().args(args).output().unwrap();
        succeeded(&output);
        assert!(String::from_utf8(output.stdout).unwrap().contains("plfw"));
    }
    let output = fixture.command().arg("--version").output().unwrap();
    succeeded(&output);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        concat!("plfw ", env!("CARGO_PKG_VERSION"))
    );
    let output = fixture
        .command()
        .args(["schema", "--project-root", "missing"])
        .output()
        .unwrap();
    succeeded(&output);
    assert_eq!(
        output.stdout,
        include_bytes!("../assets/polyfw.schema.json")
    );
    let output = fixture
        .command()
        .args(["schema", "--output", "polyfw.schema.json"])
        .output()
        .unwrap();
    succeeded(&output);
    assert!(output.stdout.is_empty());
    assert_eq!(
        fs::read(fixture.root.join("polyfw.schema.json")).unwrap(),
        include_bytes!("../assets/polyfw.schema.json")
    );
    let output = fixture
        .command()
        .args(["schema", "--local"])
        .output()
        .unwrap();
    succeeded(&output);
    assert_eq!(
        output.stdout,
        include_bytes!("../assets/polyfw.local.schema.json")
    );
    let output = fixture
        .command()
        .args(["schema", "--local", "-o", "out/schema.json"])
        .output()
        .unwrap();
    succeeded(&output);
    assert_eq!(
        fs::read(fixture.root.join("out/schema.json")).unwrap(),
        include_bytes!("../assets/polyfw.local.schema.json")
    );
}

fn launch_error<'a>(output: &'a Output, command: &str, directory: &Path) -> &'a str {
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = std::str::from_utf8(&output.stderr).unwrap();
    // Progress can already contain both the command and the directory.
    let (_, error) = stderr.split_once("error: ").unwrap();
    assert!(
        error.starts_with(&format!("failed to start `{command}`")),
        "{stderr}"
    );
    let cwd = error
        .lines()
        .find_map(|line| line.trim().strip_prefix("working directory: "))
        .unwrap();
    assert_eq!(
        Path::new(cwd).canonicalize().unwrap(),
        directory.canonicalize().unwrap()
    );
    assert!(error.contains("caused by: "), "{stderr}");
    error
}

#[test]
fn info_reports_the_missing_cargo_command_and_firmware_directory_on_stderr() {
    let fixture = Fixture::new("info-missing-cargo");
    fixture.project(false);
    let directory = fixture.root.join("missing");
    fs::create_dir(&directory).unwrap();

    let output = fixture
        .command()
        .args(["info", "--json=2"])
        .output()
        .unwrap();
    let error = launch_error(
        &output,
        "cargo metadata --format-version 1 --locked --no-deps",
        &directory,
    );
    #[cfg(unix)]
    assert!(error.contains("os error 2"), "{error}");
    assert!(error.contains("Cargo is on PATH"), "{error}");
    assert!(!error.contains("plfw lock"), "{error}");
}

#[cfg(unix)]
#[test]
fn cargo_permission_errors_do_not_suggest_changing_path() {
    let fixture = Fixture::new("non-executable-cargo");
    fs::write(fixture.root.join("tools/cargo"), "").unwrap();
    let output = fixture
        .command()
        .args(["lock", "--working-dir", "."])
        .output()
        .unwrap();
    let error = launch_error(&output, "cargo metadata --format-version 1", &fixture.root);
    assert!(error.contains("os error 13"), "{error}");
    assert!(!error.contains("hint:"), "{error}");
}

#[test]
fn lock_includes_the_missing_cargo_command_in_the_error_after_progress() {
    let fixture = Fixture::new("lock-missing-cargo");
    let directory = fixture.root.join("workspace with spaces");
    fs::create_dir(&directory).unwrap();
    let output = fixture
        .command()
        .args(["lock", "--working-dir", "workspace with spaces"])
        .output()
        .unwrap();
    let error = launch_error(&output, "cargo metadata --format-version 1", &directory);
    assert!(error.contains("Cargo is on PATH"), "{error}");
    assert!(
        std::str::from_utf8(&output.stderr)
            .unwrap()
            .contains("[fail]")
    );
}

#[test]
fn a_missing_probe_reports_the_invocation_directory_and_installation_hint() {
    let fixture = Fixture::new("missing-probe");
    fixture.project(false);
    let caller = fixture.root.join("tools");
    for (args, command, directory) in [
        (&["probes"][..], "probe-rs list", &caller),
        (
            &["reset", "firmware"][..],
            "probe-rs reset --chip test-chip",
            &fixture.root,
        ),
    ] {
        let output = fixture
            .command()
            .current_dir(&caller)
            .args(args)
            .output()
            .unwrap();
        let error = launch_error(&output, command, directory);
        assert!(
            error.contains("https://probe.rs/docs/getting-started/installation/"),
            "{error}"
        );
        assert!(!error.contains("Cargo"), "{error}");
    }
}

#[test]
fn probe_diagnostics_keep_argument_boundaries_and_escape_control_characters() {
    let fixture = Fixture::new("quoted-probe");
    fixture.project(false);
    let output = fixture
        .command()
        .args(["reset", "firmware", "--probe", "1234:5678:serial \"A\"\nB"])
        .output()
        .unwrap();
    let command = r#"probe-rs reset --chip test-chip --probe "1234:5678:serial \"A\"\nB""#;
    launch_error(&output, command, &fixture.root);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(&format!("$ {command}\n")), "{stderr}");
}

#[test]
fn info_rejects_unsupported_json_versions_before_opening_a_project() {
    let fixture = Fixture::new("info-json-version");
    fs::write(fixture.root.join("polyfw.toml"), "invalid TOML").unwrap();
    for (args, version) in [
        (vec!["--json=1"], "1"),
        (vec!["--json", "1"], "1"),
        (vec!["--json=9999"], "9999"),
        (vec!["--json", "9999"], "9999"),
        (vec!["--json=latest"], "latest"),
        (vec!["--json", "latest"], "latest"),
    ] {
        let output = fixture.command().arg("info").args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains(&format!("invalid value '{version}'")),
            "{stderr}"
        );
        assert!(stderr.contains("possible values: 2"), "{stderr}");
    }
}

#[test]
fn initialization_creates_template_and_state_ignore_without_tools_or_ancestor_discovery() {
    let fixture = Fixture::new("init-current-directory");
    fs::write(
        fixture.root.join("polyfw.toml"),
        "invalid ancestor configuration",
    )
    .unwrap();
    let root = fixture.root.join("firmware-demos");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Cargo.toml"), "unread Cargo manifest").unwrap();
    fs::write(root.join(".gitignore"), "existing ignores\n").unwrap();

    let output = fixture
        .command()
        .current_dir(&root)
        .arg("init")
        .output()
        .unwrap();
    succeeded(&output);
    let message = String::from_utf8(output.stdout).unwrap();
    let canonical_root = root.canonicalize().unwrap();
    let state = canonical_root.join(".polyfw-state");
    let ignore = state.join(".gitignore");
    for path in [canonical_root.join("polyfw.toml"), ignore.clone()] {
        let expected = format!("created {}", path.display());
        assert!(message.lines().any(|line| line == expected), "{message}");
    }
    assert!(message.contains("TODO"), "{message}");
    assert!(
        message.contains("Add /target/ and /.vscode/launch.json"),
        "{message}"
    );
    assert!(message.contains("plfw info"), "{message}");
    assert_eq!(fs::read(ignore).unwrap(), b"*\n");
    assert_eq!(fs::read_dir(state).unwrap().count(), 1);

    // Exercise version, model and structural validation without invoking Cargo.
    let output = fixture
        .command()
        .current_dir(&root)
        .args(["select", "--clear"])
        .output()
        .unwrap();
    succeeded(&output);
    assert_eq!(
        fs::read_to_string(root.join("Cargo.toml")).unwrap(),
        "unread Cargo manifest"
    );
    assert_eq!(
        fs::read_to_string(root.join(".gitignore")).unwrap(),
        "existing ignores\n/polyfw.local.toml\n"
    );
    assert_eq!(
        fs::read_to_string(fixture.root.join("polyfw.toml")).unwrap(),
        "invalid ancestor configuration"
    );
    let mut entries = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect::<Vec<_>>();
    entries.sort();
    assert_eq!(
        entries,
        [".gitignore", ".polyfw-state", "Cargo.toml", "polyfw.toml"]
    );
}

#[test]
fn initialization_uses_the_exact_explicit_directory_relative_to_the_caller() {
    for (label, absolute, root_first) in [
        ("relative-before", false, true),
        ("relative-after", false, false),
        ("absolute-before", true, true),
        ("absolute-after", true, false),
    ] {
        let fixture = Fixture::new(&format!("init-{label}"));
        fs::write(
            fixture.root.join("polyfw.toml"),
            "invalid ancestor configuration",
        )
        .unwrap();
        let caller = fixture.root.join("caller");
        let destination = fixture.root.join("firmware-demos");
        fs::create_dir(&caller).unwrap();
        fs::create_dir(&destination).unwrap();
        let argument = if absolute {
            destination.clone()
        } else {
            PathBuf::from("../firmware-demos")
        };
        let mut command = fixture.command();
        command.current_dir(&caller);
        if !root_first {
            command.arg("init");
        }
        command.arg("--project-root").arg(argument);
        if root_first {
            command.arg("init");
        }
        succeeded(&command.output().unwrap());
        assert!(destination.join("polyfw.toml").is_file());
        assert_eq!(
            fs::read(destination.join(".gitignore")).unwrap(),
            b"/polyfw.local.toml\n"
        );
        assert_eq!(
            fs::read(destination.join(".polyfw-state/.gitignore")).unwrap(),
            b"*\n"
        );
        assert!(!caller.join("polyfw.toml").exists());
        assert!(!caller.join(".polyfw-state").exists());
        assert_eq!(
            fs::read_to_string(fixture.root.join("polyfw.toml")).unwrap(),
            "invalid ancestor configuration"
        );
    }
}

#[test]
fn initialization_preserves_ignore_rules_and_rolls_back_on_invalid_project_ignore() {
    for (label, original, expected) in [
        ("rooted", "/polyfw.local.toml\r\n", "/polyfw.local.toml\r\n"),
        ("plain", "polyfw.local.toml", "polyfw.local.toml"),
        ("crlf", "foo\r\nbar", "foo\r\nbar\r\n/polyfw.local.toml\r\n"),
    ] {
        let fixture = Fixture::new(label);
        let path = fixture.root.join(".gitignore");
        fs::write(&path, original).unwrap();
        succeeded(&fixture.command().arg("init").output().unwrap());
        assert_eq!(fs::read_to_string(path).unwrap(), expected);
    }
    let fixture = Fixture::new("invalid-project-ignore");
    let path = fixture.root.canonicalize().unwrap().join(".gitignore");
    fs::create_dir(&path).unwrap();
    assert_init_state_conflict(&fixture, &path);
    assert!(!fixture.root.join(".polyfw-state").exists());
    assert!(path.is_dir());
}

#[test]
fn no_local_bypasses_invalid_overrides_and_uses_the_same_selection_directory() {
    let fixture = Fixture::new("no-local");
    succeeded(&fixture.command().arg("init").output().unwrap());
    let local = fixture.root.join("polyfw.local.toml");
    fs::write(&local, "[config.vscode]\nenabled = false\n").unwrap();
    let editor = fixture.root.join(".vscode/launch.json");
    fs::create_dir(editor.parent().unwrap()).unwrap();
    fs::write(&editor, "manual").unwrap();
    let saved = fixture.root.join(".polyfw-state/selected");
    fs::write(&saved, "broken").unwrap();
    succeeded(
        &fixture
            .command()
            .args(["select", "--clear"])
            .output()
            .unwrap(),
    );
    assert!(!saved.exists() && editor.is_file());
    fs::write(&saved, "broken").unwrap();
    fs::write(&local, "invalid [").unwrap();
    let output = fixture
        .command()
        .args(["select", "--clear"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("polyfw.local.toml"));
    assert!(saved.is_file() && editor.is_file());
    succeeded(
        &fixture
            .command()
            .args(["select", "--clear", "--no-local"])
            .output()
            .unwrap(),
    );
    assert!(!saved.exists() && !editor.exists());
}

#[test]
fn initialization_requires_an_existing_directory() {
    let fixture = Fixture::new("init-invalid-root");
    fs::write(fixture.root.join("not a directory"), "existing file").unwrap();
    for root in ["missing/child", "not a directory"] {
        let output = fixture
            .command()
            .args(["init", "--project-root", root])
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(root), "{error}");
    }
    assert!(!fixture.root.join("missing").exists());
    assert!(!fixture.root.join("polyfw.toml").exists());
    assert_eq!(
        fs::read_to_string(fixture.root.join("not a directory")).unwrap(),
        "existing file"
    );
}

#[test]
fn initialization_preserves_existing_configuration_files_and_directories() {
    for directory in [false, true] {
        let fixture = Fixture::new(&format!("init-existing-{directory}"));
        let path = fixture.root.join("polyfw.toml");
        let original = b"existing configuration\xff";
        let protected = if directory {
            fs::create_dir(&path).unwrap();
            path.join("keep")
        } else {
            path.clone()
        };
        fs::write(&protected, original).unwrap();
        let output = fixture.command().arg("init").output().unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("polyfw.toml"), "{error}");
        if !directory {
            assert!(error.contains("already exists"), "{error}");
        }
        assert_eq!(fs::read(protected).unwrap(), original);
        assert!(!fixture.root.join(".polyfw-state").exists());
    }
}

#[cfg(unix)]
#[test]
fn initialization_preserves_existing_configuration_symlinks_including_dangling_ones() {
    for dangling in [false, true] {
        let fixture = Fixture::new(&format!("init-symlink-{dangling}"));
        let target = fixture.root.join("target.toml");
        if !dangling {
            fs::write(&target, "existing configuration").unwrap();
        }
        let path = fixture.root.join("polyfw.toml");
        std::os::unix::fs::symlink(&target, &path).unwrap();
        let output = fixture.command().arg("init").output().unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("already exists"), "{error}");
        assert_eq!(fs::read_link(path).unwrap(), target);
        if dangling {
            assert!(!target.exists());
        } else {
            assert_eq!(
                fs::read_to_string(target).unwrap(),
                "existing configuration"
            );
        }
        assert!(!fixture.root.join(".polyfw-state").exists());
    }
}

#[test]
fn initialization_uses_an_existing_state_ignore_file() {
    let fixture = Fixture::new("init-existing-ignore");
    let root = fixture.root.canonicalize().unwrap();
    let state = root.join(".polyfw-state");
    let ignore = state.join(".gitignore");
    fs::create_dir(&state).unwrap();
    fs::write(&ignore, b"selected\r\n").unwrap();

    let output = fixture.command().arg("init").output().unwrap();
    succeeded(&output);
    let message = String::from_utf8(output.stdout).unwrap();
    let created = format!("created {}", root.join("polyfw.toml").display());
    assert_eq!(
        message
            .lines()
            .filter(|line| line.starts_with("created "))
            .collect::<Vec<_>>(),
        [created.as_str()]
    );
    assert!(message.contains(&format!(
        "Using existing ignore rules in {}",
        ignore.display()
    )));
    assert_eq!(fs::read(ignore).unwrap(), b"selected\r\n");
}

#[test]
fn initialization_can_be_retried_after_state_path_conflicts() {
    let fixture = Fixture::new("init-state-path-conflicts");
    let state = fixture.root.canonicalize().unwrap().join(".polyfw-state");
    fs::write(&state, b"existing file").unwrap();
    assert_init_state_conflict(&fixture, &state);
    assert_eq!(fs::read(&state).unwrap(), b"existing file");
    fs::remove_file(&state).unwrap();

    let ignore = state.join(".gitignore");
    fs::create_dir_all(&ignore).unwrap();
    assert_init_state_conflict(&fixture, &ignore);
    fs::remove_dir(&ignore).unwrap();

    succeeded(&fixture.command().arg("init").output().unwrap());
    assert!(fixture.root.join("polyfw.toml").is_file());
    assert_eq!(fs::read(ignore).unwrap(), b"*\n");
}

#[cfg(unix)]
#[test]
fn initialization_rejects_symlinked_state_paths() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new("init-state-symlinks");
    let root = fixture.root.canonicalize().unwrap();
    let target = root.join("target-directory");
    fs::create_dir(&target).unwrap();
    let state = root.join(".polyfw-state");
    symlink(&target, &state).unwrap();
    assert_init_state_conflict(&fixture, &state);
    assert_eq!(fs::read_link(&state).unwrap(), target);
    assert!(!target.join(".gitignore").exists());
    fs::remove_file(&state).unwrap();

    fs::create_dir(&state).unwrap();
    let ignore = state.join(".gitignore");
    let target = root.join("target-file");
    fs::write(&target, b"existing rules").unwrap();
    symlink(&target, &ignore).unwrap();
    assert_init_state_conflict(&fixture, &ignore);
    assert_eq!(fs::read_link(ignore).unwrap(), target);
    assert_eq!(fs::read(target).unwrap(), b"existing rules");
}

fn assert_init_state_conflict(fixture: &Fixture, path: &Path) {
    let output = fixture.command().arg("init").output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains(&path.display().to_string()), "{error}");
    assert!(!fixture.root.join("polyfw.toml").exists());
}

#[test]
fn a_project_command_outside_a_project_reports_how_to_select_one() {
    let fixture = Fixture::new("missing-project");
    let output = fixture.command().arg("info").output().unwrap();
    assert!(!output.status.success());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("no polyfw.toml found"), "{error}");
    assert!(error.contains("--project-root <DIR>"), "{error}");
}

#[test]
fn configuration_versions_are_checked_before_tools_state_and_unknown_fields() {
    for (label, declarations, expected) in [
        (
            "missing-versions",
            "",
            "missing required top-level config-version",
        ),
        (
            "missing-minimum",
            "config-version = \"0.2.0\"\n",
            "missing required top-level min-polyfw-version",
        ),
        (
            "wrong-version-type",
            "config-version = 1\nmin-polyfw-version = \"0.2.0\"\n",
            "config-version must be a string",
        ),
        (
            "invalid-version",
            "config-version = \"0.1\"\nmin-polyfw-version = \"0.2.0\"\n",
            "not a full SemVer",
        ),
        (
            "inconsistent-versions",
            "config-version = \"0.2.0\"\nmin-polyfw-version = \"999.0.0\"\n",
            "exceeds config-version",
        ),
        (
            "old-config",
            "config-version = \"0.2.0\"\nmin-polyfw-version = \"0.2.0\"\n",
            "is too old",
        ),
        (
            "old-cli",
            "config-version = \"999.0.0\"\nmin-polyfw-version = \"999.0.0\"\n",
            "Upgrade the CLI",
        ),
    ] {
        let fixture = Fixture::new(label);
        fixture.project(true);
        let path = fixture.root.join("polyfw.toml");
        let source = fs::read_to_string(&path).unwrap();
        let body = source.split_once("[config.vscode]").unwrap().1;
        fs::write(
            &path,
            format!("future-field = true\n{declarations}[config.vscode]{body}"),
        )
        .unwrap();
        fs::create_dir_all(fixture.root.join(".polyfw-state")).unwrap();
        fs::write(
            fixture.root.join(".polyfw-state/selected"),
            "original state",
        )
        .unwrap();
        fs::create_dir_all(fixture.root.join(".vscode")).unwrap();
        fs::write(
            fixture.root.join(".vscode/launch.json"),
            "original editor file",
        )
        .unwrap();

        for args in [
            vec!["info", "--json"],
            vec!["select", "--clear"],
            vec!["reset", "firmware"],
            vec!["reset", "firmware", "--select"],
            vec!["build", "--select", "firmware"],
        ] {
            let output = fixture.command().args(args).output().unwrap();
            assert!(!output.status.success());
            assert!(output.stdout.is_empty());
            let error = String::from_utf8(output.stderr).unwrap();
            assert!(error.contains(expected), "{error}");
            assert!(error.contains(&path.display().to_string()), "{error}");
            assert!(error.contains(env!("CARGO_PKG_VERSION")), "{error}");
            assert!(!error.contains("unknown field"), "{error}");
            assert_eq!(
                fs::read_to_string(fixture.root.join(".polyfw-state/selected")).unwrap(),
                "original state"
            );
            assert_eq!(
                fs::read_to_string(fixture.root.join(".vscode/launch.json")).unwrap(),
                "original editor file"
            );
        }
    }
}

#[test]
fn a_compatible_version_does_not_bypass_strict_configuration_validation() {
    let fixture = Fixture::new("compatible-unknown-field");
    fixture.project(true);
    let path = fixture.root.join("polyfw.toml");
    let source = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("future-field = true\n{source}")).unwrap();
    let output = fixture
        .command()
        .args(["select", "--clear"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("unknown field `future-field`"), "{error}");
}

#[test]
fn saving_selection_with_editor_generation_disabled_needs_no_cargo() {
    let fixture = Fixture::new("select-no-cargo");
    fixture.project(false);
    fs::create_dir(fixture.root.join(".vscode")).unwrap();
    let launch = fixture.root.join(".vscode/launch.json");
    let previous_launch = b"{ \"configurations\": [] }\n";
    fs::write(&launch, previous_launch).unwrap();

    let output = fixture
        .command()
        .args(["select", "firmware", "--release"])
        .output()
        .unwrap();
    succeeded(&output);
    assert_eq!(
        fs::read_to_string(fixture.root.join(".polyfw-state/selected")).unwrap(),
        "firmware = \"firmware\"\nprofile = \"release\"\n"
    );
    assert!(fixture.root.join(".polyfw-state/selection.lock").is_file());
    assert_eq!(fs::read(&launch).unwrap(), previous_launch);
}

#[test]
fn clearing_selection_needs_no_cargo_and_obeys_the_projects_vscode_setting() {
    for enabled in [true, false] {
        let fixture = Fixture::new(&format!("clear-{enabled}"));
        fixture.project(enabled);
        fs::create_dir_all(fixture.root.join(".polyfw-state")).unwrap();
        fs::write(fixture.root.join(".polyfw-state/selected"), "invalid state").unwrap();
        fs::create_dir_all(fixture.root.join(".vscode")).unwrap();
        let launch = fixture.root.join(".vscode/launch.json");
        fs::write(&launch, "handwritten configuration").unwrap();
        let output = fixture
            .command()
            .args(["select", "--clear"])
            .output()
            .unwrap();
        succeeded(&output);
        assert!(!fixture.root.join(".polyfw-state/selected").exists());
        assert!(fixture.root.join(".polyfw-state/selection.lock").is_file());
        if enabled {
            assert!(!launch.exists());
        } else {
            assert_eq!(
                fs::read_to_string(launch).unwrap(),
                "handwritten configuration"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn listing_probes_uses_only_probe_rs_and_ignores_project_configuration() {
    let fixture = Fixture::new("probes");
    fixture.probe();
    fs::write(fixture.root.join("polyfw.toml"), "invalid TOML").unwrap();
    let output = fixture
        .command()
        .args(["probes", "--project-root", "missing"])
        .output()
        .unwrap();
    succeeded(&output);
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "list\n");
}

#[cfg(unix)]
#[test]
fn resetting_needs_no_cargo_unless_saving_an_enabled_debug_configuration() {
    for enabled in [true, false] {
        let fixture = Fixture::new(&format!("reset-{enabled}"));
        fixture.project(enabled);
        fixture.probe();
        let output = fixture
            .command()
            .args(["reset", "firmware"])
            .output()
            .unwrap();
        succeeded(&output);
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            "reset\n--chip\ntest-chip\n"
        );
        assert!(!fixture.root.join(".polyfw-state/selected").exists());

        let output = fixture
            .command()
            .args(["reset", "firmware", "--select"])
            .output()
            .unwrap();
        if enabled {
            assert!(!output.status.success());
            assert!(!fixture.root.join(".polyfw-state/selected").exists());
        } else {
            succeeded(&output);
            assert_eq!(
                fs::read_to_string(fixture.root.join(".polyfw-state/selected")).unwrap(),
                "firmware = \"firmware\"\n"
            );
        }
        assert!(!fixture.root.join(".vscode/launch.json").exists());
    }
}

#[test]
fn direct_and_explicit_commands_share_selection_globals_and_literal_arguments() {
    let fixture = Fixture::new("direct");
    fixture.commands(
        r#"
[commands.flash-openocd]
alias = ["fo", "ocd"]
program = "shared"
allow-selection-args = true
args = ["${firmware.id}/${profile}"]
[commands.size]
alias = "sz"
program = "measure"
"#,
    );
    fs::write(
        fixture.root.join("polyfw.local.toml"),
        "[commands.flash-openocd]\nprogram = 'local'\n[commands.only-here]\nalias = 'mine'\nprogram = 'private'",
    )
    .unwrap();
    let preview = |prefix: &[&str]| {
        let output = fixture
            .command()
            .current_dir(fixture.root.join("tools"))
            .args(prefix)
            .args([
                "firmware",
                "-r",
                "-s",
                "--dry-run",
                "--",
                "--no-local",
                "--project-root",
                "missing",
                "${elf}",
                "--help",
            ])
            .output()
            .unwrap();
        succeeded(&output);
        String::from_utf8(output.stdout).unwrap()
    };
    let expected = preview(&["exec", "flash-openocd"]);
    assert!(expected.contains("program = \"local\""));
    assert!(expected.contains(
        r#"["firmware/release", "--no-local", "--project-root", "missing", "${elf}", "--help"]"#
    ));
    for prefix in [
        &["flash-openocd"][..],
        &["fo"],
        &["x", "ocd"],
        &["--project-root", "fo", "fo", "--project-root=.."],
        &["--color=never", "--project-root", "..", "ocd"],
    ] {
        assert_eq!(preview(prefix), expected);
    }
    assert!(!fixture.root.join(".polyfw-state").exists());
    for args in [["fo", "--no-local"], ["--no-local", "ocd"]] {
        assert!(preview(&args).contains("program = \"shared\""));
    }
    let output = fixture.command().args(["sz", "firmware"]).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("allow-selection-args"));
    succeeded(
        &fixture
            .command()
            .args(["mine", "--dry-run"])
            .output()
            .unwrap(),
    );
    let output = fixture
        .command()
        .args(["mine", "--no-local"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn builtin_names_aliases_and_help_take_priority_even_when_arguments_are_invalid() {
    let fixture = Fixture::new("direct-builtins");
    fixture.commands(
        r#"
[commands.flash]
alias = ["f", "burn", "download"]
description = "Use a project tool"
program = "custom"
[commands.help]
program = "another"
[commands.size]
alias = "sz"
program = "measure"
[commands.x]
alias = "exec"
program = "other"
"#,
    );
    let run = |args: &[&str]| {
        let output = fixture.command().args(args).output().unwrap();
        succeeded(&output);
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(
        run(&["x", "--list"]),
        "commands (4)
  name    aliases              description
  flash*  f*, burn, download*  Use a project tool
  help*
  size    sz
  x*      exec*

  * Use plfw x <name> to avoid conflicts with built-in commands.
"
    );
    assert!(run(&["help"]).contains("plfw exec --list"));
    assert!(run(&["help", "flash"]).contains("plfw flash"));
    let preview = run(&["burn", "--dry-run"]);
    assert!(preview.contains("custom"));
    for name in ["flash", "f", "download"] {
        assert_eq!(run(&["x", name, "--dry-run"]), preview);
        let output = fixture
            .command()
            .args([name, "--dry-run"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains("plfw flash"));
    }
    assert!(run(&["exec", "help", "--dry-run"]).contains("another"));
    assert!(run(&["exec", "x", "--dry-run"]).contains("other"));
    for args in [["help", "burn"], ["--", "burn"], ["--", "flash"]] {
        let output = fixture.command().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?} {output:?}");
    }
}

#[test]
fn hardware_overrides_route_aliases_through_exec_and_list_only_real_conflicts() {
    let fixture = Fixture::new("override-routing");
    fixture.commands(
        r#"
[config.command-overrides]
flash = "burn"
attach = "attach"
run = "both"
[commands.flash]
program = "another"
alias = "download"
[commands.burn]
program = "shared"
alias = ["f", "d"]
allow-selection-args = true
args = ["${firmware.id}/${profile}"]
[commands.attach]
program = "monitor"
[commands.both]
steps = ["burn", "attach"]
allow-selection-args = true
"#,
    );
    fs::write(
        fixture.root.join("polyfw.local.toml"),
        "[commands.burn]\nprogram = 'local'",
    )
    .unwrap();
    let run = |args: &[&str]| {
        let output = fixture.command().args(args).output().unwrap();
        succeeded(&output);
        output
    };
    let list = String::from_utf8(run(&["x", "--list"]).stdout).unwrap();
    assert!(
        list.contains("flash*") && list.contains("download*"),
        "{list}"
    );
    assert!(list.contains("f, d") && !list.contains("attach*"), "{list}");
    assert!(
        list.contains("overrides (3)") && list.contains("--builtin"),
        "{list}"
    );
    assert!(
        list.contains("  attach  ->  attach\n  flash   ->  burn\n  run     ->  both"),
        "{list}"
    );
    let preview = |prefix: &[&str]| {
        let mut args = prefix.to_vec();
        args.extend([
            "firmware",
            "--select",
            "-r",
            "--dry-run",
            "--",
            "--builtin",
            "--no-local",
            "--help",
        ]);
        run(&args)
    };
    let expected = preview(&["x", "burn"]);
    assert!(expected.stderr.is_empty());
    let stdout = String::from_utf8_lossy(&expected.stdout);
    assert!(stdout.contains(r#"program = "local""#));
    assert!(stdout.contains(r#"["firmware/release", "--builtin", "--no-local", "--help"]"#));
    for name in ["flash", "f", "download", "d"] {
        let output = preview(&["--project-root", "flash", name, "--project-root=."]);
        assert_eq!(output.stdout, expected.stdout);
        assert_eq!(output.stderr, b"flash -> burn\n");
    }
    assert!(String::from_utf8_lossy(&preview(&["f", "--no-local"]).stdout).contains("shared"));
    assert!(
        String::from_utf8_lossy(&run(&["x", "download", "--dry-run"]).stdout).contains("another")
    );
    assert_eq!(run(&["attach", "--dry-run"]).stderr, b"attach -> attach\n");
    let output = run(&["run", "--dry-run", "firmware"]);
    assert_eq!(
        output.stdout,
        run(&["x", "both", "firmware", "--dry-run"]).stdout
    );
    assert_eq!(output.stderr, b"run -> both\n");
    for args in [
        ["flash", "--dry-run", "--speed", "4000"],
        ["d", "--speed", "4000", "--dry-run"],
    ] {
        let output = fixture.command().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("--dry-run")
                && error.contains("--speed")
                && error.contains("project command"),
            "{error}"
        );
    }
    for (args, diagnostic) in [
        (&["attach", "firmware"][..], "allow-selection-args"),
        (&["run", "--select", "firmware", "--", "arg"], "composite"),
    ] {
        let output = fixture.command().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(diagnostic),
            "{output:?}"
        );
    }
    assert!(!fixture.root.join(".polyfw-state").exists());
}

#[test]
fn hardware_help_stays_project_free_and_builtin_only_applies_to_hardware() {
    let fixture = Fixture::new("override-help");
    fs::write(fixture.root.join("polyfw.toml"), "invalid TOML").unwrap();
    for name in ["flash", "f", "download", "d", "run", "attach", "reset"] {
        for args in [[name, "--help"], ["help", name]] {
            let output = fixture.command().args(args).output().unwrap();
            succeeded(&output);
            let help = String::from_utf8_lossy(&output.stdout);
            assert!(
                help.contains("--builtin")
                    && help.contains("--probe")
                    && help.contains("plfw x --list"),
                "{help}"
            );
        }
    }
    let help = fixture.command().args(["help", "build"]).output().unwrap();
    succeeded(&help);
    assert!(!String::from_utf8_lossy(&help.stdout).contains("--builtin"));
    for args in [
        &["--builtin"][..],
        &["--builtin", "build"],
        &["probes", "--builtin"],
        &["--builtin", "x", "--list"],
        &["mine", "--builtin"],
        &["--builtin", "f", "--dry-run"],
    ] {
        let output = fixture.command().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    }
    let output = fixture
        .command()
        .args(["flash", "--builtin"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid registry"));
}

#[cfg(unix)]
#[test]
fn hardware_overrides_never_fall_back_and_builtin_keeps_other_local_settings() {
    let fixture = Fixture::new("override-probe");
    fixture.probe();
    fixture.commands(
        r#"
[config.command-overrides]
reset = "shared"
attach = "shared"
[commands.shared]
allow-selection-args = true
program = "/bin/echo"
args = ["${platform.chip}", "${profile}"]
"#,
    );
    let local = fixture.root.join("polyfw.local.toml");
    fs::write(
        &local,
        r#"
[platforms.model]
chip = "mine"
[config.command-overrides]
reset = "private"
[commands.private]
allow-selection-args = true
program = "/bin/sh"
args = ["-c", 'echo private && exit 27']
"#,
    )
    .unwrap();
    let run = |args: &[&str]| fixture.command().args(args).output().unwrap();
    for args in [
        &["reset", "firmware", "-s", "--probe", "1234:5678"][..],
        &["reset", "firmware", "-s", "--speed", "1000"],
        &["attach", "firmware", "-s", "--no-catch-reset"],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(&format!("--builtin {}", args[0]))
        );
    }
    assert!(!fixture.root.join(".polyfw-state").exists());
    let output = run(&["reset", "-s", "firmware", "-r"]);
    assert_eq!(output.status.code(), Some(27), "{output:?}");
    assert_eq!(output.stdout, b"selected firmware (release)\nprivate\n");
    assert_eq!(output.stderr, b"reset -> private\n");
    let output = run(&["--no-local", "reset", "--", "--builtin"]);
    succeeded(&output);
    assert_eq!(output.stdout, b"test-chip release --builtin\n");
    for args in [
        ["--builtin", "reset", "--speed", "4000"],
        ["reset", "--speed", "4000", "--builtin"],
    ] {
        let output = run(&args);
        succeeded(&output);
        assert_eq!(output.stdout, b"reset\n--chip\nmine\n--speed\n4000\n");
    }
    fs::write(&local, "[config.command-overrides]\nreset = false").unwrap();
    let output = run(&["reset"]);
    succeeded(&output);
    assert_eq!(output.stdout, b"reset\n--chip\ntest-chip\n");
    assert_eq!(run(&["reset", "--dry-run"]).status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn hardware_override_recursion_is_scoped_to_the_project_and_active_call_chain() {
    let fixture = Fixture::new("override-chain");
    let other = Fixture::new("override-other");
    fixture.probe();
    other.commands(
        r#"
[config.command-overrides]
run = "multi"
[commands.multi]
program = "/bin/echo"
args = ["other project"]
"#,
    );
    // Bound the subprocess chain independently of plfw's recursion check.
    fixture.commands(
        r#"
[config.command-overrides]
flash = "flash"
attach = "again"
reset = "wrapper"
run = "multi"
[commands.flash]
allow-selection-args = true
program = "/bin/sh"
args = ["-c", 'test -z "$ENTERED" || exit 92; export ENTERED=yes; exec "$PLFW" "$NEXT"']
[commands.again]
program = "/bin/sh"
args = ["-c", 'exec "$PLFW" d --select firmware']
[commands.wrapper]
program = "/bin/sh"
args = ["-c", 'exec "$PLFW" --builtin reset firmware']
[commands.multi]
steps = ["call-reset", "call-reset", "call-other"]
[commands.call-reset]
program = "/bin/sh"
args = ["-c", 'exec "$PLFW" reset']
[commands.call-other]
program = "/bin/sh"
args = ["-c", 'exec "$PLFW" --project-root "$OTHER" run']
"#,
    );
    let run = |name: &str, next: &str| {
        fixture
            .command()
            .arg(name)
            .env("PLFW", env!("CARGO_BIN_EXE_plfw"))
            .env("OTHER", &other.root)
            .env_remove("ENTERED")
            .env("NEXT", next)
            .output()
            .unwrap()
    };
    for next in ["download", "attach"] {
        let output = run("f", next);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("recursive override") && error.contains("plfw --builtin flash"),
            "{error}"
        );
        assert!(output.stdout.is_empty());
        assert!(!fixture.root.join(".polyfw-state").exists());
    }
    let output = run("run", "");
    succeeded(&output);
    assert_eq!(
        output.stdout,
        b"reset\n--chip\ntest-chip\nreset\n--chip\ntest-chip\nother project\n"
    );
}

#[test]
fn command_list_explains_an_empty_project_and_omits_empty_columns() {
    let fixture = Fixture::new("command-list");
    let list = || {
        let output = fixture.command().args(["x", "--list"]).output().unwrap();
        succeeded(&output);
        assert!(output.stderr.is_empty());
        String::from_utf8(output.stdout).unwrap()
    };
    fixture.project(false);
    assert_eq!(
        list(),
        "commands (0)
  No project commands configured.

  Define [commands.NAME] in polyfw.toml or polyfw.local.toml.
"
    );
    fixture.commands("[commands.size]\nprogram = 'tool'\ndescription = ''");
    assert_eq!(list(), "commands (1)\n  name\n  size\n");

    fixture.commands("[commands.burn]\nprogram = 'tool'\nalias = ['ocd', 'f']");
    assert_eq!(
        list(),
        "commands (1)
  name  aliases
  burn  ocd, f*

  * Use plfw x <name> to avoid conflicts with built-in commands.
"
    );
}

#[test]
fn command_list_wraps_long_aliases_and_descriptions_consistently_with_color() {
    let fixture = Fixture::new("command-list-color");
    fixture.commands(
        r#"
[commands.flash-openocd]
alias = ["fo", "ocd", "program-board", "flash-local-firmware"]
description = "Program, verify and reset the selected firmware image with OpenOCD"
program = "openocd"
"#,
    );
    let list = |color: &str| {
        let output = fixture
            .command()
            .args(["exec", "--list", "--color", color])
            .output()
            .unwrap();
        succeeded(&output);
        String::from_utf8(output.stdout).unwrap()
    };
    let plain = list("never");
    let colored = list("always");
    assert!(!plain.contains("\x1b["));
    assert!(colored.contains("\x1b["));
    assert_eq!(dialoguer::console::strip_ansi_codes(&colored), plain);
}

#[test]
fn direct_command_help_and_typos_respect_project_boundaries() {
    let fixture = Fixture::new("direct-errors");
    let error = |args: &[&str], code| {
        let output = fixture.command().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(code), "{args:?} {output:?}");
        assert!(output.stdout.is_empty());
        String::from_utf8(output.stderr).unwrap()
    };
    let outside = error(&["buid"], 2);
    assert!(outside.contains("build") && !outside.contains("polyfw.toml"));
    fixture.commands("[commands.flash-openocd]\nalias = 'program-board'\nprogram = 'tool'\n");
    assert!(error(&["buid"], 2).contains("build"));
    assert!(!error(&["exec", "buid"], 1).contains("build"));
    assert!(error(&["flash-opencd"], 2).contains("flash-openocd"));
    for (args, code) in [(vec!["prgram-board"], 2), (vec!["x", "prgram-board"], 1)] {
        assert!(error(&args, code).contains("program-board"));
    }
    for name in ["program", "zzzzzz", "plfw", "cargo"] {
        assert!(error(&[name], 2).contains("plfw exec --list"));
    }
    fs::write(fixture.root.join("polyfw.toml"), "invalid [").unwrap();
    assert!(error(&["program-board"], 1).contains("polyfw.toml"));
    assert!(error(&["help", "program-board"], 2).contains("unrecognized subcommand"));
    let help = |args: &[&str]| {
        let output = fixture.command().args(args).output().unwrap();
        succeeded(&output);
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(help(&["--help"]).contains("plfw <COMMAND>"));
    assert_eq!(
        help(&["program-board", "--help"]),
        help(&["exec", "program-board", "--help"])
    );
}

#[test]
fn listing_and_expanding_project_commands_ignore_cargo_and_broken_selection() {
    let fixture = Fixture::new("exec-project");
    fixture.commands(
        r#"
[vars]
greeting = "hello world"
literal = "${elf}"
[commands.show]
description = "Print details"
program = "shared"
args = ["${vars.greeting}", "${vars.literal}", "$${firmware.id}", "first${project.root}last"]
[commands.unused]
program = "other"
args = ["${unknown}"]
"#,
    );
    fs::write(
        fixture.root.join("polyfw.local.toml"),
        r#"
[commands.show]
program = "local"
[commands.private]
program = "extra"
"#,
    )
    .unwrap();
    fs::create_dir(fixture.root.join(".polyfw-state")).unwrap();
    fs::write(fixture.root.join(".polyfw-state/selected"), "broken [").unwrap();
    let run = |args: &[&str]| {
        let output = fixture.command().args(args).output().unwrap();
        succeeded(&output);
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(
        run(&["x", "--list"]),
        "commands (3)\n  name     description\n  private\n  show     Print details\n  unused\n"
    );
    assert_eq!(
        run(&["--no-local", "exec", "--list"]),
        "commands (2)\n  name    description\n  show    Print details\n  unused\n"
    );
    let preview = run(&["exec", "show", "--dry-run", "--", "${elf}", "--no-local"]);
    assert!(preview.contains("program = \"local\""), "{preview}");
    assert!(
        preview.contains(r#""hello world", "${elf}", "${firmware.id}", "first"#),
        "{preview}"
    );
    assert!(
        preview.contains(r#"last", "${elf}", "--no-local"]"#),
        "{preview}"
    );
    assert!(run(&["exec", "show", "--no-local", "--dry-run"]).contains("program = \"shared\""));
    for (args, expected) in [
        (vec!["exec", "unknown"], "plfw exec --list"),
        (vec!["exec", "unused"], "${unknown}"),
        (
            vec!["exec", "--", "abc", "${vars.missing}"],
            "${vars.missing}",
        ),
        (vec!["exec", "--", "abc", "${unfinished"], "unclosed"),
        (vec!["exec", "--dry-run", "--", "  "], "empty value"),
        (
            vec!["exec", "--", "abc", "${firmware.id}"],
            "invalid saved selection",
        ),
    ] {
        let output = fixture.command().args(args).output().unwrap();
        assert!(!output.status.success());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn command_selection_arguments_are_opt_in_and_dry_run_never_saves() {
    let fixture = Fixture::new("exec-selection");
    fixture.commands(
        r#"
[platforms.model.vars]
target-name = "custom"
[firmwares.firmware.vars]
address = "0x08000000"
[commands.saved]
program = "tool"
env.CHIP = "${platform.chip}"
[commands.choose]
program = "missing-tool"
allow-selection-args = true
args = [
  "${firmware.id}/${firmware.package}/${profile}",
  "${platform.id}:${platform.target}:${platform.chip}",
  "${platform.vars.target-name}@${firmware.vars.address}",
]
"#,
    );
    let state = fixture.root.join(".polyfw-state/selected");
    let failed = |args: &[&str], message: &str| {
        let output = fixture.command().args(args).output().unwrap();
        assert!(!output.status.success());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(message), "{args:?} {error}");
    };
    failed(&["exec", "saved", "--dry-run"], "plfw select");
    failed(&["x", "--", "tool", "${profile}"], "plfw select");
    failed(&["x", "choose"], "pass a firmware name");
    for arg in [
        "firmware",
        "--dev",
        "--release",
        "--select",
        "--profile=checked",
    ] {
        failed(&["exec", "saved", arg], "allow-selection-args");
    }
    let preview = |args: &[&str]| {
        let output = fixture
            .command()
            .args(["exec", "choose", "--dry-run"])
            .args(args)
            .output()
            .unwrap();
        succeeded(&output);
        String::from_utf8(output.stdout).unwrap()
    };
    let output = preview(&["--select", "firmware", "--release"]);
    for value in [
        "firmware/application/release",
        "model:thumbv7em-none-eabihf:test-chip",
        "custom@0x08000000",
    ] {
        assert!(output.contains(value), "{output}");
    }
    assert!(!fixture.root.join(".polyfw-state").exists());
    failed(
        &[
            "x",
            "choose",
            "firmware",
            "--select",
            "--profile",
            "checked",
        ],
        "missing-tool",
    );
    let saved = fs::read_to_string(&state).unwrap();
    assert!(saved.contains("checked"));
    assert!(preview(&[]).contains("firmware/application/checked"));
    assert!(preview(&["firmware"]).contains("firmware/application/checked"));
    assert!(preview(&["firmware", "--dev"]).contains("firmware/application/dev"));
    assert!(preview(&["--select", "firmware"]).contains("firmware/application/dev"));
    assert_eq!(fs::read_to_string(&state).unwrap(), saved);
}

#[cfg(unix)]
#[test]
fn exec_preserves_argument_boundaries_environment_cwd_and_child_status() {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new("exec-child");
    let root = fixture.root.canonicalize().unwrap();
    fs::create_dir(root.join("work area")).unwrap();
    let tool = root.join("tools/show args");
    fs::write(
        &tool,
        r#"#!/bin/sh
printf '%s\0' "$PWD" "$FROM_PROJECT" "$FROM_LOCAL" "$INHERITED" "$RUSTUP_TOOLCHAIN" "$@"
printf 'child stderr\n' >&2
exit 37
"#,
    )
    .unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    fixture.commands(
        r#"
[vars]
tool = "show args"
dir = "work area"
[commands.show]
alias = "shw"
program = "./tools/${vars.tool}"
args = ["should be replaced"]
working-dir = "${vars.dir}"
env.FROM_PROJECT = "root=${project.root}"
env.FROM_LOCAL = "old"
"#,
    );
    fs::write(
        root.join("polyfw.local.toml"),
        r#"
[commands.show]
args = ["", "a b", "$(echo unsafe)", "*", "$${elf}"]
env.FROM_LOCAL = "${vars.tool}"
"#,
    )
    .unwrap();
    let output = fixture
        .command()
        .current_dir(root.join("tools"))
        .env("INHERITED", "outer")
        .args(["x", "show", "--", "${firmware.id}", "--color", "other"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(37), "{output:?}");
    assert_eq!(output.stderr, b"child stderr\n");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout.split_terminator('\0').collect::<Vec<_>>(),
        [
            root.join("work area").to_str().unwrap(),
            &format!("root={}", root.display()),
            "show args",
            "outer",
            "",
            "",
            "a b",
            "$(echo unsafe)",
            "*",
            "${elf}",
            "${firmware.id}",
            "--color",
            "other",
        ]
    );
    let direct = fixture
        .command()
        .args(["shw", "--", "--help"])
        .arg(std::ffi::OsStr::from_bytes(b"raw-\xff"))
        .output()
        .unwrap();
    assert_eq!(direct.status.code(), Some(37), "{direct:?}");
    assert!(direct.stdout.ends_with(b"--help\0raw-\xff\0"));
    assert_eq!(direct.stderr, b"child stderr\n");
    let unknown = fixture.command().arg("show args").output().unwrap();
    assert_eq!(unknown.status.code(), Some(2));
    assert!(unknown.stdout.is_empty());
    let inline = fixture
        .command()
        .args(["exec", "--", "${vars.tool}", "${vars.dir}", "$${elf}"])
        .output()
        .unwrap();
    assert_eq!(inline.status.code(), Some(37), "{inline:?}");
    assert!(inline.stdout.ends_with(b"work area\0${elf}\0"));
    let preview = fixture
        .command()
        .args(["exec", "show", "--dry-run"])
        .output()
        .unwrap();
    succeeded(&preview);
    assert!(!String::from_utf8_lossy(&preview.stdout).contains("root="));
    assert!(preview.stderr.is_empty());
}

#[test]
fn command_plan_preview_expands_nested_steps_and_respects_local_replacements() {
    let fixture = Fixture::new("plan-preview");
    fixture.commands(
        r#"
[commands.check]
program = "check-tool"
[commands.flash]
alias = "burn"
program = "flash-tool"
args = ["${firmware.id}", "${profile}"]
pre = ["check", "check"]
post = "size"
env.SECRET = "hidden"
[commands.size]
program = "measure"
[commands.deploy]
alias = "dp"
description = "Deploy"
pre = "size"
steps = ["flash", "size"]
post = ["check"]
allow-selection-args = true
"#,
    );
    fs::write(
        fixture.root.join("polyfw.local.toml"),
        "[commands.flash]\npre = []\npost = 'local'\n[commands.local]\nprogram = 'mine'\n\
         [commands.deploy]\nsteps = ['flash']\npost = []",
    )
    .unwrap();
    let list = fixture.command().args(["x", "--list"]).output().unwrap();
    succeeded(&list);
    let list = String::from_utf8(list.stdout).unwrap();
    assert!(
        list.contains("commands (5)") && list.contains("Deploy"),
        "{list}"
    );
    let preview = |prefix: &[&str]| {
        let output = fixture
            .command()
            .args(prefix)
            .args(["firmware", "--select", "-r", "--dry-run"])
            .output()
            .unwrap();
        succeeded(&output);
        assert!(output.stderr.is_empty());
        String::from_utf8(output.stdout).unwrap()
    };
    let local = preview(&["dp"]);
    assert_eq!(local, preview(&["exec", "deploy"]));
    assert_eq!(local, preview(&["x", "dp"]));
    assert!(!local.contains("hidden"));
    assert!(local.contains("  args = [\"firmware\", \"release\"]"));
    let headers = |preview: &str| {
        preview
            .lines()
            .filter(|line| line.starts_with('['))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(headers(&local), "[1/3] size\n[2/3] flash\n[3/3] local");
    assert_eq!(
        headers(&preview(&["--no-local", "dp"])),
        "[1/7] size\n[2/7] check\n[3/7] check\n[4/7] flash\n[5/7] size\n[6/7] size\n[7/7] check"
    );
    assert!(preview(&["--color=always", "dp"]).contains("\x1b["));
    for (args, expected) in [
        (
            &["dp", "--select", "firmware", "--", "unexpected"][..],
            "composite",
        ),
        (&["burn", "firmware", "--dry-run"], "allow-selection-args"),
    ] {
        let output = fixture.command().args(args).output().unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{output:?}"
        );
    }
    assert!(!fixture.root.join(".polyfw-state").exists());
}

#[cfg(unix)]
#[test]
fn command_steps_isolate_environment_and_append_literals_only_to_the_entry_program() {
    let fixture = Fixture::new("plan-args");
    fixture.commands(
        r#"
[commands.setup]
program = "/bin/mkdir"
args = ["generated"]
[commands.use-dir]
program = "/bin/sh"
working-dir = "generated"
args = ["-c", 'printf "%s\n" "$LABEL" "$PWD" "$@"', "sh", "fixed"]
env.LABEL = "main"
alias = "go"
pre = "setup"
post = ["report", "report"]
[commands.report]
program = "/bin/sh"
args = ["-c", 'printf "%s\n" "$LABEL" "$PWD" "$#"', "sh"]
"#,
    );
    let run = |args: &[&str]| {
        fixture
            .command()
            .env("LABEL", "inherited")
            .args(args)
            .output()
            .unwrap()
    };
    let preview = run(&["go", "--dry-run", "--", "two words", "${elf}"]);
    succeeded(&preview);
    let warning = String::from_utf8_lossy(&preview.stderr);
    assert!(
        warning.contains("warning") && warning.contains("generated"),
        "{warning}"
    );
    assert!(!fixture.root.join("generated").exists());
    let output = run(&["go", "--", "two words", "${elf}"]);
    succeeded(&output);
    let root = fixture.root.canonicalize().unwrap();
    let root = root.display();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!(
            "main\n{root}/generated\nfixed\ntwo words\n${{elf}}\ninherited\n{root}\n0\ninherited\n{root}\n0\n"
        )
    );
    assert_eq!(
        output.stderr,
        b"[1/4] setup\n[2/4] use-dir\n[3/4] report\n[4/4] report\n"
    );
}

#[cfg(unix)]
#[test]
fn command_steps_stop_on_the_first_failure_and_validate_later_templates_before_launch() {
    let fixture = Fixture::new("plan-errors");
    fixture.commands(
        r#"
[commands.before]
program = "/bin/sh"
args = ["-c", 'echo before && exit "$PRE"']
[commands.body]
pre = "before"
post = ["after", "last"]
program = "/bin/sh"
args = ["-c", 'echo body && exit "$MAIN"']
allow-selection-args = true
[commands.after]
program = "/bin/sh"
args = ["-c", 'echo after && exit "$POST"']
[commands.last]
program = "missing-tool"
"#,
    );
    let run = |failure: &str| {
        fixture
            .command()
            .args(["body", "firmware", "--select"])
            .env("PRE", "0")
            .env("MAIN", "0")
            .env("POST", "0")
            .env(failure, "37")
            .output()
            .unwrap()
    };
    for (failure, expected, name) in [
        ("PRE", "before\n", "before"),
        ("MAIN", "before\nbody\n", "body"),
        ("POST", "before\nbody\nafter\n", "after"),
    ] {
        let output = run(failure);
        assert_eq!(output.status.code(), Some(37), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(name) && stderr.contains("37") && !stderr.contains("[4/4]"),
            "{stderr}"
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("selected firmware\n{expected}")
        );
        assert!(fixture.root.join(".polyfw-state/selected").is_file());
    }
    let output = run("UNUSED");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr.contains("last") && stderr.contains("missing-tool"),
        "{stderr}"
    );
    fs::write(
        fixture.root.join("polyfw.local.toml"),
        "[commands.last]\nenv.KEY = '${vars.missing}'",
    )
    .unwrap();
    let output = run("PRE");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("last") && stderr.contains("${vars.missing}"),
        "{stderr}"
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("before"));
}

#[test]
fn command_aliases_are_unique_across_all_project_commands() {
    let fixture = Fixture::new("invalid-aliases");
    for (value, expected) in [
        ("''", "invalid alias"),
        ("'Bad'", "invalid alias"),
        ("['ok', 'bad--name']", "invalid alias"),
        ("'with arguments'", "invalid alias"),
        ("'self'", "conflicts with command self"),
        ("'other'", "conflicts with command other"),
        ("['dup', 'dup']", "duplicate alias"),
        ("'taken'", "command other"),
    ] {
        fixture.commands(&format!(
            "[commands.self]\nprogram = 'tool'\nalias = {value}\n\
             [commands.other]\nprogram = 'tool'\nalias = 'taken'"
        ));
        let output = fixture.command().args(["exec", "--list"]).output().unwrap();
        assert!(!output.status.success(), "{value}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("self") && error.contains(expected),
            "{error}"
        );
    }
}

#[test]
fn command_configuration_rejects_invalid_definitions_before_execution() {
    let fixture = Fixture::new("invalid-commands");
    for extra in [
        "[commands.demo]\nargs = ['hello']",
        "[commands.demo]\nprogram = '  '",
        "[commands.demo]\nprogram = 'tool'\nsteps = []",
        "[commands.demo]\nprogram = 'tool'\npre = 1",
        "[commands.demo]\nprogram = 'tool'\npost = ['ok', 2]",
        "[commands.demo]\nsteps = 'other'",
        "[commands.demo]\nprogram = 'tool'\nalias = 1",
        "[commands.demo]\nprogram = 'tool'\nalias = ['ok', 2]",
        "[commands.demo]\nprogram = 'tool'\nenv.'a=b' = 'a'",
        "[commands.Bad]\nprogram = 'tool'",
        "[vars]\nkey = 1",
        "[platforms.model.vars]\nkey = false",
        "[firmwares.firmware.vars]\nkey = []",
    ] {
        fixture.commands(extra);
        let output = fixture.command().args(["exec", "--list"]).output().unwrap();
        assert!(!output.status.success(), "{extra}");
    }
    fixture.commands("[commands.demo]\nprogram = 'tool'\nargs = ['hello']");
    let local = fixture.root.join("polyfw.local.toml");
    fs::write(&local, "[commands.private]\nargs = []").unwrap();
    let output = fixture.command().args(["exec", "--list"]).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("program"));
    fs::write(local, "[commands.demo]\nargs = []").unwrap();
    let output = fixture
        .command()
        .args(["exec", "demo", "--dry-run"])
        .output()
        .unwrap();
    succeeded(&output);
    assert!(String::from_utf8_lossy(&output.stdout).contains("args = []"));
}

#[test]
fn command_steps_require_primary_names_and_acyclic_references_in_both_files() {
    let fixture = Fixture::new("command-graph");
    let base = "[commands.first]\nprogram = 'tool'\nalias = 'fst'\n[commands.next]\n";
    let list = || fixture.command().args(["x", "--list"]).output().unwrap();
    let invalid = |expected: &str| {
        let output = list();
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && error.contains(expected),
            "{expected}: {output:?}"
        );
    };
    for (body, expected) in [
        ("steps = []", "non-empty"),
        ("steps = ['first']\nprogram = 'tool'", "exactly one"),
        ("steps = ['first']\nargs = []", "args"),
        ("steps = ['first']\nenv = {}", "env"),
        ("steps = ['first']\nworking-dir = '.'", "working-dir"),
        ("steps = ['fst']", "fst"),
        ("program = 'tool'\npost = 'build'", "build"),
        ("program = 'tool'\npre = 'next'", "next -> next"),
        (
            "steps = ['third']\n[commands.third]\nprogram = 'tool'\npost = 'fourth'\n\
          [commands.fourth]\nprogram = 'tool'\npre = 'next'",
            "fourth -> next -> third -> fourth",
        ),
    ] {
        fixture.commands(&format!("{base}{body}"));
        invalid(expected);
    }

    let local = fixture.root.join("polyfw.local.toml");
    fixture.commands(&format!("{base}steps = ['private']"));
    fs::write(&local, "[commands.private]\nprogram = 'tool'").unwrap();
    invalid("private");
    fixture.commands(&format!("{base}steps = ['first', 'first']\npre = 'first'"));
    succeeded(&list());
    fs::write(&local, "[commands.first]\npost = 'next'").unwrap();
    invalid("first -> next -> first");
    succeeded(
        &fixture
            .command()
            .args(["--no-local", "x", "--list"])
            .output()
            .unwrap(),
    );
    fs::write(&local, "[commands.next]\nprogram = 'tool'").unwrap();
    invalid("exactly one");
}

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "polyfw-standalone-{label}-{} with spaces",
            std::process::id()
        ));
        fs::create_dir_all(root.join("tools")).unwrap();
        Self { root }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_plfw"));
        command
            .current_dir(&self.root)
            .env("PATH", self.root.join("tools"))
            .env("RUSTUP_TOOLCHAIN", "polyfw-test-unavailable")
            .env("RUSTUP_AUTO_INSTALL", "0")
            .env("CARGO_NET_OFFLINE", "true")
            .env("NO_COLOR", "1");
        command
    }

    fn commands(&self, config: &str) {
        use std::io::Write;
        self.project(false);
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(self.root.join("polyfw.toml"))
            .unwrap();
        writeln!(file, "{config}").unwrap();
    }

    fn project(&self, vscode: bool) {
        fs::write(
            self.root.join("polyfw.toml"),
            format!(
                "config-version = \"0.3.0\"\nmin-polyfw-version = \"0.3.0\"\n[config.vscode]\nenabled = {vscode}\n\
                 [platforms.model]\ntarget = \"thumbv7em-none-eabihf\"\ntarget-dir = \"target/firmware/model\"\nworking-dir = \"missing\"\nchip = \"test-chip\"\n\
                 [firmwares.firmware]\ndescription = \"Fixture\"\nplatform = \"model\"\n\
                 package = \"application\"\n"
            ),
        )
        .unwrap();
    }

    #[cfg(unix)]
    fn probe(&self) {
        use std::os::unix::fs::PermissionsExt;

        let path = self.root.join("tools/probe-rs");
        fs::write(&path, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn succeeded(output: &Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
