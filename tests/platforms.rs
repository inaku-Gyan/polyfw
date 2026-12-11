#![cfg(feature = "cli")]
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[cfg(unix)]
#[path = "support/fake_probe.rs"]
mod fake_probe;
mod support;

struct Project {
    root: PathBuf,
    project: PathBuf,
    workspace: PathBuf,
}

#[test]
fn info_requires_a_terminal_to_pick_even_when_a_firmware_is_saved() {
    let fixture = Project::new("info-picker");
    fixture.config("", "target-dir = \"../images/led\"", "");
    let state = fixture.project.join(".polyfw-state/selected");
    let launch = fixture.project.join(".vscode/launch.json");
    for saved in [false, true] {
        if saved {
            succeed(
                fixture
                    .command(&["select", "led-demo", "--release"])
                    .output()
                    .unwrap(),
            );
        }
        let expected_state = fs::read(&state).ok();
        let expected_launch = fs::read(&launch).ok();
        for json in [false, true] {
            let mut args = vec!["info", "--firmware"];
            if json {
                args.push("--json");
            }
            let output = fixture.command(&args).output().unwrap();
            assert!(!output.status.success());
            assert!(output.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&output.stderr).contains("plfw info --firmware <FIRMWARE>")
            );
            assert_eq!(fs::read(&state).ok(), expected_state);
            assert_eq!(fs::read(&launch).ok(), expected_launch);
        }
    }
}

#[cfg(unix)]
#[test]
fn selection_operations_reject_a_state_directory_link_to_another_project() {
    use std::os::unix::fs::symlink;

    let source = Project::new("linked-state");
    let owner = Project::new("state-owner");
    for (fixture, firmware, profile) in [
        (&source, "led-demo", "--dev"),
        (&owner, "buzzer-demo", "--release"),
    ] {
        fixture.config(
            "",
            "target-dir = \"../images/led\"",
            "target-dir = \"../images/buzzer\"",
        );
        succeed(
            fixture
                .command(&["select", firmware, profile])
                .output()
                .unwrap(),
        );
    }

    let state = source.project.join(".polyfw-state");
    let launch = source.project.join(".vscode/launch.json");
    let owner_state = owner.project.join(".polyfw-state");
    let owner_selection = owner_state.join("selected");
    let owner_launch = owner.project.join(".vscode/launch.json");
    let previous_launch = fs::read(&launch).unwrap();
    let previous_owner_selection = fs::read(&owner_selection).unwrap();
    let previous_owner_launch = fs::read(&owner_launch).unwrap();
    fs::remove_dir_all(&state).unwrap();
    symlink(&owner_state, &state).unwrap();

    for args in [
        ["info", "--json"].as_slice(),
        &["select", "led-demo", "--dev"],
        &["select", "--clear"],
    ] {
        let output = source.command(args).output().unwrap();
        assert!(!output.status.success(), "{args:?} accepted a link");
        assert!(output.stdout.is_empty(), "{args:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(&state.display().to_string()), "{error}");
        assert!(error.contains("symbolic link"), "{error}");
        assert_eq!(fs::read(&launch).unwrap(), previous_launch);
        assert_eq!(
            fs::read(&owner_selection).unwrap(),
            previous_owner_selection
        );
        assert_eq!(fs::read(&owner_launch).unwrap(), previous_owner_launch);
    }
    assert_eq!(fs::read_link(state).unwrap(), owner_state);
}

impl Project {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("polyfw-platforms-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let project = root.join("project");
        let workspace = root.join("workspace");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(workspace.join(".cargo")).unwrap();
        for directory in [&root, &workspace] {
            fs::write(
                directory.join("rust-toolchain.toml"),
                include_str!("../rust-toolchain.toml"),
            )
            .unwrap();
        }
        fs::write(
            workspace.join("Cargo.toml"),
            "[workspace]\nmembers = [\"led-demo\", \"buzzer-demo\"]\nresolver = \"3\"\n",
        )
        .unwrap();
        for name in ["led-demo", "buzzer-demo"] {
            let directory = workspace.join(name);
            fs::create_dir_all(directory.join("src")).unwrap();
            fs::write(directory.join("Cargo.toml"), format!("[package]\nname = {name:?}\nversion = \"0.1.0\"\nedition = \"2024\"\n[[bin]]\nname = \"demo-image\"\npath = \"src/main.rs\"\n")).unwrap();
            fs::write(
                directory.join("src/lib.rs"),
                "#![forbid(unsafe_code)]\npub fn value() -> bool { true }\n",
            )
            .unwrap();
            fs::write(
                directory.join("src/main.rs"),
                format!("fn main() {{ println!({name:?}); }}\n"),
            )
            .unwrap();
        }
        succeed(
            support::workspace_cargo(&workspace)
                .args(["generate-lockfile", "--offline"])
                .output()
                .unwrap(),
        );
        let fixture = Self {
            root,
            project,
            workspace,
        };
        fixture.config("", "", "");
        fixture
    }

    fn config(&self, platform: &str, led: &str, buzzer: &str) {
        fs::write(self.project.join("polyfw.toml"), format!(
            "config-version = \"0.3.0\"\nmin-polyfw-version = \"0.3.0\"\n\
             [platforms.demo-board]\ntarget = \"host-tuple\"\nchip = \"test-chip\"\nworking-dir = \"../workspace\"\n{platform}\n\
             [firmwares.led-demo]\ndescription = \"LED\"\nplatform = \"demo-board\"\npackage = \"led-demo\"\n{led}\n\
             [firmwares.buzzer-demo]\ndescription = \"Buzzer\"\nplatform = \"demo-board\"\npackage = \"buzzer-demo\"\n{buzzer}\n"
        )).unwrap();
    }

    fn split_workspaces(&self) {
        let buzzer_workspace = self.root.join("buzzer-workspace");
        fs::rename(self.workspace.join("buzzer-demo"), &buzzer_workspace).unwrap();
        fs::write(
            self.workspace.join("Cargo.toml"),
            "[workspace]\nmembers = [\"led-demo\"]\nresolver = \"3\"\n",
        )
        .unwrap();
        for workspace in [&self.workspace, &buzzer_workspace] {
            succeed(
                support::workspace_cargo(workspace)
                    .args(["generate-lockfile", "--offline"])
                    .output()
                    .unwrap(),
            );
        }
    }

    fn with_broken_buzzer_workspace(label: &str) -> Self {
        let fixture = Self::new(label);
        fixture.split_workspaces();
        fixture.config("", "", "working-dir = \"../buzzer-workspace\"");
        fs::write(
            fixture.root.join("buzzer-workspace/Cargo.toml"),
            "[package\n",
        )
        .unwrap();
        fixture
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = support::plfw();
        command
            .current_dir(&self.project)
            .args(args)
            .env("CARGO_NET_OFFLINE", "true")
            .env("RUSTUP_AUTO_INSTALL", "0")
            .env("NO_COLOR", "1");
        command
    }

    fn info(&self) -> serde_json::Value {
        serde_json::from_slice(&succeed(self.command(&["info", "--json"]).output().unwrap()).stdout)
            .unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn succeed(output: Output) -> Output {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn assert_ambiguous_image(output: Output, firmwares: [&str; 2], image: &str) {
    assert!(
        !output.status.success(),
        "command accepted the shared image"
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    for expected in [
        "ambiguous firmware image",
        firmwares[0],
        firmwares[1],
        image,
        "target-dir",
    ] {
        assert!(stderr.contains(expected), "{stderr}");
    }
}

#[cfg(unix)]
#[test]
fn hardware_commands_use_the_selected_image_and_report_probe_failures() {
    let fixture = Project::new("probe-dispatch");
    fixture.config(
        "[config.vscode]\nenabled = false",
        "target-dir = \"../led images\"",
        "target-dir = \"../buzzer images\"",
    );
    fs::write(
        fixture.workspace.join("led-demo/src/main.rs"),
        "compile_error!(\"hardware commands must not build firmware\");\n",
    )
    .unwrap();
    let host = succeed(
        support::workspace_command(&fixture.workspace, "rustc")
            .args(["--print", "host-tuple"])
            .output()
            .unwrap(),
    );
    let host = std::str::from_utf8(&host.stdout).unwrap().trim();
    let images = fixture.root.join("led images").join(host);
    let dev = images.join("debug/demo-image");
    let release = images.join("release/demo-image");
    for image in [&dev, &release] {
        fs::create_dir_all(image.parent().unwrap()).unwrap();
        fs::write(image, "placeholder image").unwrap();
    }

    let (path, log) = fake_probe::install(&fixture.root);
    let command = |args: &[&str]| {
        let mut command = fixture.command(args);
        command
            .current_dir(&fixture.root)
            .arg("--project-root")
            .arg(&fixture.project)
            .env("PATH", &path)
            .env("POLYFW_TEST_PROBE_LOG", &log)
            .env("POLYFW_TEST_PROBE_STATUS", "0");
        command
    };
    succeed(
        command(&["select", "led-demo", "--profile", "release"])
            .output()
            .unwrap(),
    );

    let serial = "1234:5678:serial with spaces";
    let cases: [(&[&str], &[&str]); 3] = [
        (
            &["run"],
            &[
                "run",
                "--chip",
                "test-chip",
                release.to_str().unwrap(),
                "--verify",
                "--rtt-channel-mode",
                "no-block-skip",
            ],
        ),
        (
            &["flash", "--profile", "dev"],
            &[
                "download",
                "--chip",
                "test-chip",
                dev.to_str().unwrap(),
                "--verify",
                "--reset",
            ],
        ),
        (
            &[
                "attach",
                "--probe",
                serial,
                "--speed",
                "4000",
                "--connect-under-reset",
                "--rtt-channel-mode",
                "no-block-trim",
                "--no-catch-reset",
                "--no-catch-hardfault",
            ],
            &[
                "attach",
                "--chip",
                "test-chip",
                "--probe",
                serial,
                "--speed",
                "4000",
                "--connect-under-reset",
                release.to_str().unwrap(),
                "--rtt-channel-mode",
                "no-block-trim",
                "--no-catch-reset",
                "--no-catch-hardfault",
            ],
        ),
    ];
    for (args, expected) in cases {
        succeed(command(args).output().unwrap());
        let invocation = fs::read_to_string(&log).unwrap();
        let mut fields = invocation.split_terminator('\0');
        assert_eq!(Path::new(fields.next().unwrap()), fixture.project);
        assert_eq!(fields.collect::<Vec<_>>(), expected);
        fs::remove_file(&log).unwrap();
    }

    let output = command(&["attach"])
        .env("POLYFW_TEST_PROBE_STATUS", "23")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("failed with exit status: 23"), "{stderr}");
    fs::remove_file(&log).unwrap();

    fs::remove_file(&release).unwrap();
    let diagnostic = format!(
        "ELF not found: {}; build it with plfw build led-demo --profile release",
        release.display()
    );
    for action in ["run", "flash", "attach"] {
        let output = command(&[action]).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(&diagnostic), "{action}: {stderr}");
        assert!(!log.exists(), "{action} launched probe-rs");
    }
}

#[cfg(unix)]
#[test]
fn probe_actions_reject_shared_images_from_different_workspaces() {
    let fixture = Project::new("ambiguous-probe-image");
    fixture.split_workspaces();
    fixture.config(
        "target-dir = \"../images\"",
        "",
        "working-dir = \"../buzzer-workspace\"",
    );
    succeed(
        fixture
            .command(&["build", "buzzer-demo", "--release"])
            .output()
            .unwrap(),
    );
    let info = fixture.info();
    let led = &info["firmwares"]["led-demo"]["artifacts"]["release"];
    let buzzer = &info["firmwares"]["buzzer-demo"]["artifacts"]["release"];
    let image = led["path"].as_str().unwrap();
    assert_eq!(buzzer["path"], image);
    assert_eq!(led["exists"], true);
    assert_eq!(buzzer["exists"], true);

    let (path, log) = fake_probe::install(&fixture.root);
    for action in ["flash", "run", "attach"] {
        let output = fixture
            .command(&[action, "led-demo", "--release"])
            .env("PATH", &path)
            .env("POLYFW_TEST_PROBE_LOG", &log)
            .output()
            .unwrap();
        assert!(!log.exists(), "{action} launched probe-rs");
        assert_ambiguous_image(output, ["led-demo", "buzzer-demo"], image);
    }
}

#[test]
fn an_ambiguous_debug_image_leaves_the_existing_selection_and_launch_file_intact() {
    let fixture = Project::new("ambiguous-debug-image");
    fixture.config(
        "",
        "target-dir = \"images/led\"",
        "target-dir = \"images/buzzer\"",
    );
    succeed(
        fixture
            .command(&["select", "buzzer-demo", "--dev"])
            .output()
            .unwrap(),
    );
    let state = fixture.project.join(".polyfw-state/selected");
    let launch = fixture.project.join(".vscode/launch.json");
    let previous_state = fs::read(&state).unwrap();
    let previous_launch = fs::read(&launch).unwrap();
    let config = fixture.project.join("polyfw.toml");
    let source = fs::read_to_string(&config).unwrap();
    let conflict = format!(
        "{source}\n[platforms.other-board]\ntarget = \"host-tuple\"\nchip = \"another-chip\"\n\
         working-dir = \"../workspace\"\ntarget-dir = \"images/led\"\n\
         [firmwares.led-other-chip]\nplatform = \"other-board\"\npackage = \"led-demo\"\n"
    );
    fs::write(&config, &conflict).unwrap();
    let info = fixture.info();
    let artifact = &info["firmwares"]["led-other-chip"]["artifacts"]["release"];
    assert_eq!(artifact["exists"], false);
    assert_ambiguous_image(
        fixture
            .command(&["select", "led-other-chip", "--release"])
            .output()
            .unwrap(),
        ["led-demo", "led-other-chip"],
        artifact["path"].as_str().unwrap(),
    );
    assert_eq!(fs::read(&state).unwrap(), previous_state);
    assert_eq!(fs::read(&launch).unwrap(), previous_launch);

    fs::write(
        &config,
        format!("{conflict}\n[config.vscode]\nenabled = false\n"),
    )
    .unwrap();
    succeed(
        fixture
            .command(&["select", "led-other-chip", "--release"])
            .output()
            .unwrap(),
    );
    assert_eq!(
        fixture.info()["saved_selection"]["firmware"],
        "led-other-chip"
    );
    assert_eq!(fs::read(&launch).unwrap(), previous_launch);
}

#[cfg(unix)]
#[test]
fn debug_setup_detects_shared_output_through_a_symlink_before_building() {
    use std::os::unix::fs::symlink;

    let fixture = Project::new("symlinked-image");
    let images = fixture.root.join("images");
    fs::create_dir(&images).unwrap();
    symlink(&images, fixture.root.join("alias")).unwrap();
    fixture.config(
        "",
        "target-dir = \"../images/new\"",
        "target-dir = \"../alias/new\"",
    );
    let info = fixture.info();
    let image = info["firmwares"]["led-demo"]["artifacts"]["dev"]["path"]
        .as_str()
        .unwrap();
    assert!(!images.join("new").exists());
    assert_ambiguous_image(
        fixture.command(&["select", "led-demo"]).output().unwrap(),
        ["led-demo", "buzzer-demo"],
        image,
    );
    assert!(!fixture.project.join(".vscode/launch.json").exists());
    assert!(!fixture.project.join(".polyfw-state/selected").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn debug_setup_distinguishes_custom_targets_with_the_same_filename() {
    let fixture = Project::new("custom-target-image");
    let output = succeed(
        support::workspace_command(&fixture.workspace, "rustc")
            .env("RUSTC_BOOTSTRAP", "1")
            .args(["-Z", "unstable-options", "--print", "target-spec-json"])
            .output()
            .unwrap(),
    );
    let mut spec: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    spec["exe-suffix"] = ".elf".into();
    for (directory, panic_strategy) in [("target-a", "abort"), ("target-b", "unwind")] {
        let directory = fixture.workspace.join(directory);
        fs::create_dir(&directory).unwrap();
        spec["panic-strategy"] = panic_strategy.into();
        fs::write(
            directory.join("board.json"),
            serde_json::to_vec(&spec).unwrap(),
        )
        .unwrap();
    }
    std::os::unix::fs::symlink(
        "../target-a/board.json",
        fixture.workspace.join("target-b/alias.json"),
    )
    .unwrap();
    let cache = fixture.root.join("cache");
    fs::create_dir(&cache).unwrap();
    std::os::unix::fs::symlink(cache, fixture.root.join("cache-alias")).unwrap();

    let config = fixture.project.join("polyfw.toml");
    let mut source = fs::read_to_string(&config).unwrap();
    for (id, target, cache) in [
        ("target-a", "target-a/board.json", "../cache/new"),
        ("target-b", "target-b/alias.json", "../cache-alias/new"),
    ] {
        source.push_str(&format!(
            "\n[platforms.{id}]\ntarget = {target:?}\nchip = \"test-chip\"\n\
             working-dir = \"../workspace\"\ntarget-dir = \"images\"\nbuild-dir = {cache:?}\n\
             [firmwares.{id}]\nplatform = {id:?}\npackage = \"led-demo\"\n"
        ));
    }
    fs::write(&config, &source).unwrap();
    succeed(fixture.command(&["select", "target-a"]).output().unwrap());

    fs::write(
        &config,
        source.replace("target-b/alias.json", "target-b/board.json"),
    )
    .unwrap();
    let info = fixture.info();
    let image = info["firmwares"]["target-a"]["artifacts"]["dev"]["path"]
        .as_str()
        .unwrap();
    assert!(
        image.ends_with("images/board/debug/demo-image.elf"),
        "{image}"
    );
    assert_ambiguous_image(
        fixture.command(&["select", "target-a"]).output().unwrap(),
        ["target-a", "target-b"],
        image,
    );
}

#[test]
fn build_rejects_a_skipped_binary_even_when_an_old_executable_exists() {
    let fixture = Project::new("required-features");
    fixture.config(
        "",
        "target-dir = \"images/led\"",
        "target-dir = \"images/buzzer\"",
    );
    let manifest = fixture.workspace.join("buzzer-demo/Cargo.toml");
    let source = fs::read_to_string(&manifest).unwrap();
    let gated = format!("{source}required-features = [\"device\"]\n[features]\ndevice = []\n");
    let rejected_build = |arguments: &[&str]| {
        let output = fixture.command(arguments).output().unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        for expected in [
            "binary `demo-image` of firmware `buzzer-demo`",
            "required Cargo features (device)",
            "[fail] failed",
        ] {
            assert!(stderr.contains(expected), "{stderr}");
        }
        stderr
    };

    fs::write(&manifest, &gated).unwrap();
    rejected_build(&["build", "buzzer-demo"]);
    assert_eq!(
        fixture.info()["firmwares"]["buzzer-demo"]["artifacts"]["dev"]["exists"],
        false
    );

    fs::write(&manifest, format!("{gated}default = [\"device\"]\n")).unwrap();
    for _ in 0..2 {
        let output = succeed(fixture.command(&["build", "buzzer-demo"]).output().unwrap());
        assert!(output.stdout.is_empty());
    }
    let info = fixture.info();
    let artifact = Path::new(
        info["firmwares"]["buzzer-demo"]["artifacts"]["dev"]["path"]
            .as_str()
            .unwrap(),
    );
    let previous = fs::read(artifact).unwrap();

    fs::write(&manifest, gated).unwrap();
    let stderr = rejected_build(&["build", "--all-firmwares"]);
    assert!(!stderr.contains("[2/2]"), "{stderr}");
    assert_eq!(fs::read(artifact).unwrap(), previous);
}

#[cfg(target_os = "linux")]
#[test]
fn launch_paths_round_trip_literal_backslashes_in_linux_directories() {
    let fixture = Project::new("backslash-output");
    fixture.config("", r#"target-dir = 'out\logs'"#, "");
    let output_dir = fixture.project.join(r"out\logs");
    let output = succeed(
        support::workspace_cargo(&fixture.workspace)
            .args([
                "build",
                "--locked",
                "--offline",
                "--target",
                "host-tuple",
                "-p",
                "led-demo",
                "--message-format=json",
            ])
            .env("CARGO_TARGET_DIR", &output_dir)
            .output()
            .unwrap(),
    );
    let executable = output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
        .find_map(|message| message["executable"].as_str().map(PathBuf::from))
        .expect("Cargo reported a built executable");
    assert!(executable.starts_with(output_dir));
    assert!(executable.is_file());

    succeed(fixture.command(&["select", "led-demo"]).output().unwrap());
    let info = fixture.info();
    let artifact = &info["firmwares"]["led-demo"]["artifacts"]["dev"];
    assert_eq!(artifact["exists"], true);
    assert_eq!(Path::new(artifact["path"].as_str().unwrap()), executable);

    let launch: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.project.join(".vscode/launch.json")).unwrap())
            .unwrap();
    for entry in launch["configurations"].as_array().unwrap() {
        let path = entry["coreConfigs"][0]["programBinary"].as_str().unwrap();
        assert_eq!(Path::new(path), executable, "{}", entry["request"]);
    }
}

#[test]
fn package_clean_requires_a_lockfile_that_lock_can_create_from_a_workspace_member() {
    let fixture = Project::new("missing-lock");
    fixture.config("", "working-dir = \"../workspace/led-demo\"", "");
    let member = fixture.workspace.join("led-demo");
    let lockfile = fixture.workspace.join("Cargo.lock");
    fs::remove_file(&lockfile).unwrap();

    assert!(fixture.info()["firmwares"]["led-demo"].is_object());
    succeed(
        fixture
            .command(&["clean", "--all-firmwares"])
            .output()
            .unwrap(),
    );
    assert!(!lockfile.exists());

    for action in ["clean", "build"] {
        let output = fixture.command(&[action, "led-demo"]).output().unwrap();
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        for expected in [
            format!("Cargo working directory {}", member.display()),
            format!("Cargo workspace {}", fixture.workspace.display()),
            format!("plfw lock --working-dir '{}'", member.display()),
        ] {
            assert!(stderr.contains(&expected), "{stderr}");
        }
        assert!(!lockfile.exists());
    }

    let state = fixture.project.join(".polyfw-state/selected");
    fs::create_dir(state.parent().unwrap()).unwrap();
    fs::write(&state, "invalid saved state").unwrap();
    fs::write(
        member.join("src/main.rs"),
        "compile_error!(\"lock must not compile\");\n",
    )
    .unwrap();
    let output = succeed(fixture.command(&["lock", "led-demo"]).output().unwrap());
    assert!(output.stdout.is_empty());
    assert!(lockfile.is_file());
    assert_eq!(fs::read_to_string(&state).unwrap(), "invalid saved state");
    fs::remove_file(state).unwrap();

    let previous = fs::read(&lockfile).unwrap();
    let manifest = member.join("Cargo.toml");
    let source = fs::read_to_string(&manifest).unwrap();
    fs::write(manifest, source.replace("0.1.0", "0.1.1")).unwrap();

    for action in ["clean", "build"] {
        let output = fixture.command(&[action, "led-demo"]).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success(),
            "{action} accepted a stale lockfile"
        );
        assert!(
            stderr.contains("--locked was passed to prevent this"),
            "{stderr}"
        );
        assert_eq!(
            fs::read(&lockfile).unwrap(),
            previous,
            "{action} changed Cargo.lock"
        );
    }

    succeed(fixture.command(&["lock", "led-demo"]).output().unwrap());
    assert_ne!(fs::read(lockfile).unwrap(), previous);
    succeed(fixture.command(&["clean", "led-demo"]).output().unwrap());
}

#[test]
fn lock_select_retains_the_saved_firmware_when_sync_fails() {
    let fixture = Project::new("lock-select");
    fixture.split_workspaces();
    fixture.config("", "", "working-dir = \"../buzzer-workspace\"");
    let buzzer = fixture.root.join("buzzer-workspace");
    let manifest = buzzer.join("Cargo.toml");
    let source = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        format!("{source}\n[dependencies]\nmissing = {{ path = \"../unavailable\" }}\n"),
    )
    .unwrap();
    let output = fixture
        .command(&["lock", "-s", "buzzer-demo"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unavailable"), "{stderr}");
    assert!(stderr.contains("sync lockfile"), "{stderr}");
    let state = fixture.project.join(".polyfw-state/selected");
    let saved = fs::read_to_string(&state).unwrap();
    assert_eq!(saved, "firmware = \"buzzer-demo\"\n");
    let launch = fs::read_to_string(fixture.project.join(".vscode/launch.json")).unwrap();
    assert!(launch.contains("Launch buzzer-demo"), "{launch}");

    fs::write(manifest, source).unwrap();
    let lockfile = buzzer.join("Cargo.lock");
    fs::remove_file(&lockfile).unwrap();
    succeed(fixture.command(&["lock"]).output().unwrap());
    assert!(lockfile.is_file());
    assert_eq!(fs::read_to_string(state).unwrap(), saved);
}

#[test]
fn lock_all_groups_identical_invocations_and_uses_each_working_directory() {
    let fixture = Project::new("lock-all");
    fixture.config(
        "",
        "working-dir = \"../workspace/led-demo\"",
        "working-dir = \"../workspace/buzzer-demo\"",
    );
    let configuration = fixture.project.join("polyfw.toml");
    let source = fs::read_to_string(&configuration).unwrap();
    fs::write(
        configuration,
        format!(
            "{source}\n[firmwares.buzzer-alias]\nplatform = \"demo-board\"\npackage = \"buzzer-demo\"\n\
             working-dir = \"../workspace/buzzer-demo/../buzzer-demo\"\n"
        ),
    )
    .unwrap();
    let workspace_lockfile = fixture.workspace.join("Cargo.lock");
    fs::remove_file(&workspace_lockfile).unwrap();
    let mut lockfiles = Vec::new();
    for firmware in ["led-demo", "buzzer-demo"] {
        let member = fixture.workspace.join(firmware);
        fs::create_dir(member.join(".cargo")).unwrap();
        fs::create_dir(member.join("locks")).unwrap();
        fs::write(
            member.join(".cargo/config.toml"),
            "[resolver]\nlockfile-path = \"locks/Cargo.lock\"\n",
        )
        .unwrap();
        lockfiles.push(member.join("locks/Cargo.lock"));
    }
    let state = fixture.project.join(".polyfw-state/selected");
    fs::create_dir(state.parent().unwrap()).unwrap();
    fs::write(&state, "invalid saved state").unwrap();

    let output = succeed(
        fixture
            .command(&["lock", "--all-firmwares"])
            .output()
            .unwrap(),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stages: Vec<_> = stderr
        .lines()
        .filter(|line| line.contains("sync lockfile"))
        .collect();
    assert_eq!(stages.len(), 2, "{stderr}");
    assert!(stages[0].contains("buzzer-alias"), "{stderr}");
    assert!(stages[0].contains("buzzer-demo"), "{stderr}");
    assert!(stages[1].contains("led-demo"), "{stderr}");
    assert!(output.stdout.is_empty());
    assert!(lockfiles.iter().all(|lockfile| lockfile.is_file()));
    assert!(!workspace_lockfile.exists());
    assert_eq!(fs::read_to_string(state).unwrap(), "invalid saved state");
}

#[test]
fn lock_all_keeps_earlier_writes_and_stops_at_the_first_failure() {
    let fixture = Project::new("lock-all-failure");
    fixture.split_workspaces();
    fixture.config("", "", "working-dir = \"../buzzer-workspace\"");
    let configuration = fixture.project.join("polyfw.toml");
    let source = fs::read_to_string(&configuration).unwrap();
    fs::write(
        configuration,
        format!(
            "{source}\n[firmwares.skipped-buzzer]\nplatform = \"demo-board\"\npackage = \"buzzer-demo\"\n\
             working-dir = \"../buzzer-workspace\"\ntarget-dir = \"../skipped-target\"\n"
        ),
    )
    .unwrap();
    let working_lockfile = fixture.root.join("buzzer-workspace/Cargo.lock");
    let failing_lockfile = fixture.workspace.join("Cargo.lock");
    fs::remove_file(&working_lockfile).unwrap();
    fs::remove_file(&failing_lockfile).unwrap();
    let manifest = fixture.workspace.join("led-demo/Cargo.toml");
    let source = fs::read_to_string(&manifest).unwrap();
    fs::write(
        manifest,
        format!("{source}\n[dependencies]\nunavailable = {{ path = \"../unavailable\" }}\n"),
    )
    .unwrap();

    let output = fixture.command(&["lock", "-a"]).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("[1/3]"), "{stderr}");
    assert!(stderr.contains("[2/3]"), "{stderr}");
    assert!(stderr.contains("unavailable"), "{stderr}");
    assert!(
        stderr.contains(&format!(
            "Cargo working directory {}",
            fixture.workspace.display()
        )),
        "{stderr}"
    );
    assert!(!stderr.contains("skipped-buzzer"), "{stderr}");
    assert!(working_lockfile.is_file());
    assert!(!failing_lockfile.exists());
}

#[test]
fn platform_condition_metadata_keeps_the_configured_lockfile_unchanged() {
    let fixture = Project::new("configured-lockfile");
    let manifest = fixture.workspace.join("led-demo/Cargo.toml");
    let source = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        format!("{source}\n[target.'cfg(all())'.dependencies]\nbuzzer-demo = {{ path = \"../buzzer-demo\" }}\n"),
    ).unwrap();
    let lock_dir = fixture.workspace.join("locks");
    fs::create_dir(&lock_dir).unwrap();
    let lockfile = lock_dir.join("Cargo.lock");
    fs::write(
        fixture.workspace.join(".cargo/config.toml"),
        "[resolver]\nlockfile-path = \"locks/Cargo.lock\"\n",
    )
    .unwrap();
    succeed(fixture.command(&["lock", "led-demo"]).output().unwrap());
    let locked = fs::read(&lockfile).unwrap();
    succeed(fixture.command(&["fmt", "led-demo"]).output().unwrap());
    assert_eq!(fs::read(lockfile).unwrap(), locked);
}

#[test]
fn omitted_working_directories_use_the_configuration_directory_and_allow_firmware_overrides() {
    let fixture = Project::new("working-defaults");
    let source = fs::read_to_string(fixture.project.join("polyfw.toml")).unwrap();
    let mut config: toml::Value = toml::from_str(&source).unwrap();
    config["platforms"]["demo-board"]
        .as_table_mut()
        .unwrap()
        .remove("working-dir");
    let path = fixture.workspace.join("polyfw.toml");
    let info = || {
        let output = succeed(
            fixture
                .command(&["info", "--json", "--project-root"])
                .arg(&fixture.workspace)
                .output()
                .unwrap(),
        );
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };
    fs::write(&path, toml::to_string(&config).unwrap()).unwrap();
    for firmware in info()["firmwares"].as_object().unwrap().values() {
        assert_eq!(
            Path::new(firmware["working_dir"].as_str().unwrap()),
            fixture.workspace
        );
    }

    config["firmwares"]["led-demo"]
        .as_table_mut()
        .unwrap()
        .insert("working-dir".into(), "led-demo".into());
    fs::write(path, toml::to_string(&config).unwrap()).unwrap();
    let info = info();
    for (id, directory) in [
        ("led-demo", fixture.workspace.join("led-demo")),
        ("buzzer-demo", fixture.workspace.clone()),
    ] {
        assert_eq!(
            Path::new(info["firmwares"][id]["working_dir"].as_str().unwrap()),
            directory
        );
        assert_eq!(
            Path::new(info["firmwares"][id]["workspace"].as_str().unwrap()),
            fixture.workspace
        );
    }
}

#[test]
fn info_displays_platform_descriptions_and_omits_missing_firmware_description_rows() {
    let fixture = Project::new("labels");
    fixture.config("description = \"Shared demo board\"", "", "");
    let path = fixture.project.join("polyfw.toml");
    let source = fs::read_to_string(&path).unwrap();
    let mut config: toml::Value = toml::from_str(&source).unwrap();
    for id in ["led-demo", "buzzer-demo"] {
        config["firmwares"][id]
            .as_table_mut()
            .unwrap()
            .remove("description");
    }
    fs::write(&path, toml::to_string(&config).unwrap()).unwrap();
    let info = fixture.info();
    assert_eq!(
        info["platforms"]["demo-board"]["description"],
        "Shared demo board"
    );
    for firmware in info["firmwares"].as_object().unwrap().values() {
        assert!(firmware.get("description").is_none());
    }
    for args in [vec!["info"], vec!["info", "--firmware", "led-demo"]] {
        let output = succeed(fixture.command(&args).output().unwrap());
        let text = String::from_utf8(output.stdout).unwrap();
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("Shareddemoboard"), "{text}");
        if args.len() > 1 {
            assert!(
                !text
                    .lines()
                    .any(|line| line.split_whitespace().next() == Some("description")),
                "{text}"
            );
        }
    }

    config["platforms"]["demo-board"]
        .as_table_mut()
        .unwrap()
        .remove("description");
    fs::write(path, toml::to_string(&config).unwrap()).unwrap();
    let output = succeed(
        fixture
            .command(&["info", "--firmware", "led-demo"])
            .output()
            .unwrap(),
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains("description"), "{text}");
}

#[test]
fn cargo_fixtures_use_their_own_output_directories() {
    let output = succeed(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "directory_inheritance_and_native_defaults_use_cargos_actual_workspace_and_outputs",
            ])
            .env("CARGO_BUILD_TARGET_DIR", "ambient-target")
            .env("CARGO_BUILD_BUILD_DIR", "ambient-build")
            .output()
            .unwrap(),
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("1 passed"), "{stdout}");
}

#[test]
fn directory_inheritance_and_native_defaults_use_cargos_actual_workspace_and_outputs() {
    let fixture = Project::new("directories");
    let buzzer = fixture.root.join("images/buzzer");
    fixture.config(
        "build-dir = \"../cache\"\ntarget-dir = \"../images/default\"",
        "target-dir = \"../images/led\"",
        &format!(
            "target-dir = {}",
            toml::Value::String(buzzer.display().to_string())
        ),
    );
    for name in ["cache", "images/led", "images/buzzer"] {
        fs::create_dir_all(fixture.root.join(name)).unwrap();
    }
    let info = fixture.info();
    for (id, output) in [
        ("led-demo", fixture.root.join("images/led")),
        ("buzzer-demo", buzzer),
    ] {
        let firmware = &info["firmwares"][id];
        assert_eq!(
            Path::new(firmware["working_dir"].as_str().unwrap()),
            fixture.workspace
        );
        assert_eq!(
            Path::new(firmware["workspace"].as_str().unwrap()),
            fixture.workspace
        );
        assert_eq!(
            Path::new(firmware["build_dir"].as_str().unwrap())
                .canonicalize()
                .unwrap(),
            fixture.root.join("cache")
        );
        assert_eq!(
            Path::new(firmware["target_dir"].as_str().unwrap())
                .canonicalize()
                .unwrap(),
            output
        );
    }
    fixture.config("", "", "");
    fs::write(
        fixture.workspace.join(".cargo/config.toml"),
        "[build]\ntarget-dir = \"../cargo-output\"\nbuild-dir = \"../cargo-cache\"\n",
    )
    .unwrap();
    for name in ["cargo-output", "cargo-cache"] {
        fs::create_dir_all(fixture.root.join(name)).unwrap();
    }
    let info = fixture.info();
    assert_eq!(
        Path::new(
            info["firmwares"]["led-demo"]["target_dir"]
                .as_str()
                .unwrap()
        )
        .canonicalize()
        .unwrap(),
        fixture.root.join("cargo-output")
    );
    assert_eq!(
        Path::new(info["firmwares"]["led-demo"]["build_dir"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        fixture.root.join("cargo-cache")
    );

    let override_dir = fixture.root.join("output-override");
    fs::create_dir_all(&override_dir).unwrap();
    let output = succeed(
        fixture
            .command(&["info", "--json"])
            .env("CARGO_BUILD_TARGET_DIR", &override_dir)
            .output()
            .unwrap(),
    );
    let info: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let target_dir = info["firmwares"]["led-demo"]["target_dir"]
        .as_str()
        .unwrap();
    assert_eq!(Path::new(target_dir).canonicalize().unwrap(), override_dir);
}

#[test]
fn cargo_selects_the_native_flag_source_for_the_platform_target() {
    let fixture = Project::new("flag-precedence");
    let version = succeed(
        support::workspace_cargo(&fixture.workspace)
            .arg("-vV")
            .output()
            .unwrap(),
    );
    let version = String::from_utf8(version.stdout).unwrap();
    let host = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .unwrap();
    fs::write(
        fixture.workspace.join(".cargo/config.toml"),
        format!(
            "[build]\ntarget = \"polyfw-file-target\"\nrustflags = \"--cfg from_build\"\n\
             [target.{host:?}]\nrustflags = [\"--cfg\", \"from_file\"]\n\
             [target.'cfg(all())']\nrustflags = \"--cfg from_cfg\"\n"
        ),
    )
    .unwrap();
    fs::write(
        fixture.workspace.join("led-demo/build.rs"),
        r#"fn main() {
    let flags = std::env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    let expected = std::env::var("POLYFW_EXPECTED_RUSTFLAGS").unwrap();
    assert_eq!(flags, expected);
    println!("cargo::rerun-if-env-changed=POLYFW_EXPECTED_RUSTFLAGS");
}
"#,
    )
    .unwrap();
    let flag_key = format!(
        "CARGO_TARGET_{}_RUSTFLAGS",
        host.replace(['-', '.'], "_").to_uppercase()
    );
    let build = |environment: &[(&str, &str)], expected: &[&str]| {
        succeed(
            fixture
                .command(&["build", "led-demo"])
                .env("CARGO_BUILD_TARGET", "polyfw-env-target")
                .env(&flag_key, "--cfg from_env")
                .envs(environment.iter().copied())
                .env("POLYFW_EXPECTED_RUSTFLAGS", expected.join("\x1f"))
                .output()
                .unwrap(),
        );
    };
    build(
        &[],
        &[
            "--cfg",
            "from_file",
            "--cfg",
            "from_env",
            "--cfg",
            "from_cfg",
        ],
    );
    build(
        &[("RUSTFLAGS", "--cfg global_flags")],
        &["--cfg", "global_flags"],
    );
    build(
        &[
            ("RUSTFLAGS", "--cfg global_flags"),
            ("CARGO_ENCODED_RUSTFLAGS", ""),
        ],
        &[],
    );
}

#[test]
fn cargo_applies_includes_and_conditional_flags_to_builds_and_target_checks() {
    let fixture = Project::new("native-config");
    fs::write(
        fixture.workspace.join(".cargo/config.toml"),
        "include = [\"flags.toml\"]\n",
    )
    .unwrap();
    fs::write(
        fixture.workspace.join(".cargo/flags.toml"),
        "[target.'cfg(all())']\nrustflags = [\"--cfg\", \"conditional_flags\"]\n",
    )
    .unwrap();
    fs::write(fixture.workspace.join("led-demo/src/lib.rs"), "#![allow(unexpected_cfgs)]\n#[cfg(not(conditional_flags))]\ncompile_error!(\"native conditional flags were lost\");\npub fn value() -> bool { true }\n").unwrap();
    for command in ["build", "lint"] {
        succeed(fixture.command(&[command, "led-demo"]).output().unwrap());
    }
}

#[test]
fn cargo_uses_build_flags_when_target_flags_are_absent() {
    let fixture = Project::new("build-flags");
    fs::write(
        fixture.workspace.join(".cargo/config.toml"),
        "[build]\nrustflags = \"--cfg build_flags\"\n",
    )
    .unwrap();
    fs::write(fixture.workspace.join("led-demo/src/lib.rs"), "#![allow(unexpected_cfgs)]\n#[cfg(not(build_flags))]\ncompile_error!(\"native build flags were lost\");\npub fn value() -> bool { true }\n").unwrap();
    succeed(fixture.command(&["build", "led-demo"]).output().unwrap());
    assert_eq!(
        fixture.info()["firmwares"]["led-demo"]["artifacts"]["dev"]["exists"],
        true
    );
}

#[test]
fn removed_compiler_fields_are_rejected_in_configuration() {
    let fixture = Project::new("removed-field");
    for (platform, led, field) in [
        ("cpu = \"native\"", "", "cpu"),
        ("check-platform = true", "", "check-platform"),
        ("", "check-platform = false", "check-platform"),
    ] {
        fixture.config(platform, led, "");
        let output = fixture.command(&["info"]).output().unwrap();
        assert!(!output.status.success());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(
            error.contains(&format!("unknown field `{field}`")),
            "{error}"
        );
    }
}

#[test]
fn a_firmware_with_an_explicit_rlib_can_build() {
    let fixture = Project::new("rlib-firmware");
    let package = fixture.workspace.join("led-demo");
    let manifest = package.join("Cargo.toml");
    let source = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        format!("{source}\n[lib]\ncrate-type = [\"rlib\"]\n"),
    )
    .unwrap();
    fs::write(
        package.join("src/main.rs"),
        "fn main() { assert!(led_demo::value()); }\n",
    )
    .unwrap();

    succeed(fixture.command(&["build", "led-demo"]).output().unwrap());
}

#[test]
fn a_bin_only_firmware_can_lint_and_run_its_host_tests() {
    let fixture = Project::new("rlib-example");
    let package = fixture.workspace.join("led-demo");
    fs::remove_file(package.join("src/lib.rs")).unwrap();
    fs::write(package.join("src/example.rs"), "#![forbid(unsafe_code)]\n").unwrap();
    let manifest = package.join("Cargo.toml");
    let source = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        format!(
            "{source}\n[[example]]\nname = \"helper\"\npath = \"src/example.rs\"\ncrate-type = [\"rlib\"]\n"
        ),
    )
    .unwrap();

    let binary = package.join("src/main.rs");
    let source = "\
fn main() {}

#[cfg(test)]
mod tests {
    #[test]
    fn binary_unit_test() {
        let values: &[u8] = &[];
        assert!(values.is_empty());
    }
}
";
    fs::write(
        &binary,
        source.replace("values.is_empty()", "values.len() == 0"),
    )
    .unwrap();

    let output = fixture.command(&["lint", "led-demo"]).output().unwrap();
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("clippy::len_zero"), "{error}");

    fs::write(binary, source).unwrap();
    let output = succeed(fixture.command(&["verify", "led-demo"]).output().unwrap());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("test tests::binary_unit_test ... ok"),
        "{stdout}"
    );
}

#[test]
fn a_build_or_check_uses_the_requested_firmware_workspace() {
    let fixture = Project::with_broken_buzzer_workspace("build-scope");
    for command in ["build", "test"] {
        succeed(fixture.command(&[command, "led-demo"]).output().unwrap());
        assert_broken_buzzer_workspace(
            &fixture
                .command(&[command, "--all-firmwares"])
                .output()
                .unwrap(),
        );
    }
    assert_broken_buzzer_workspace(&fixture.command(&["build", "buzzer-demo"]).output().unwrap());
}

#[test]
fn saving_during_a_build_validates_the_required_workspaces_first() {
    let fixture = Project::with_broken_buzzer_workspace("build-save-scope");
    let state = fixture.project.join(".polyfw-state/selected");
    let launch = fixture.project.join(".vscode/launch.json");
    for args in [
        ["select", "led-demo"].as_slice(),
        &["build", "--select", "led-demo"],
    ] {
        assert_broken_buzzer_workspace(&fixture.command(args).output().unwrap());
        assert!(!state.exists());
        assert!(!launch.exists());
    }

    let config = fixture.project.join("polyfw.toml");
    let source = fs::read_to_string(&config).unwrap();
    fs::write(
        &config,
        format!("{source}\n[config.vscode]\nenabled = false\n"),
    )
    .unwrap();
    succeed(
        fixture
            .command(&["build", "--select", "led-demo", "--release"])
            .output()
            .unwrap(),
    );
    succeed(fixture.command(&["build"]).output().unwrap());
    let saved = "firmware = \"led-demo\"\nprofile = \"release\"\n";
    assert_eq!(fs::read_to_string(&state).unwrap(), saved);
    assert!(!launch.exists());

    assert_broken_buzzer_workspace(
        &fixture
            .command(&["build", "--select", "buzzer-demo", "--dev"])
            .output()
            .unwrap(),
    );
    assert_eq!(fs::read_to_string(state).unwrap(), saved);
    assert!(!launch.exists());
}

#[test]
fn detailed_info_uses_the_requested_firmware_workspace() {
    let fixture = Project::with_broken_buzzer_workspace("info-scope");
    let output = succeed(
        fixture
            .command(&["info", "--firmware", "led-demo", "--json"])
            .output()
            .unwrap(),
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["firmwares"].as_object().unwrap().len(), 1);
    assert_eq!(report["firmwares"]["led-demo"]["bin"], "demo-image");
    assert_eq!(report["platforms"]["demo-board"]["registered_firmwares"], 2);

    let output = fixture.command(&["info", "--json"]).output().unwrap();
    assert!(output.stdout.is_empty());
    assert_broken_buzzer_workspace(&output);
}

#[test]
fn querying_an_artifact_needs_only_its_firmware_but_hardware_checks_need_the_registry() {
    use polyfw::{ErrorKind, FirmwareChoice, Options};

    let fixture = Project::with_broken_buzzer_workspace("artifact-scope");
    let project = polyfw::Project::open(&fixture.project).unwrap();
    let choice = FirmwareChoice::Explicit("led-demo");

    let artifact = project.artifact(choice, None, Options::default()).unwrap();
    assert_eq!(artifact.firmware, "led-demo");
    assert!(artifact.path.is_absolute());

    let error = project
        .artifact_for_hardware(choice, None, Options::default())
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Cargo);
    assert!(error.to_string().contains("buzzer-workspace"), "{error}");
}

#[test]
fn a_package_clean_resolves_registrations_of_that_package() {
    let fixture = Project::with_broken_buzzer_workspace("clean-scope");
    let config = fixture.project.join("polyfw.toml");
    let source = fs::read_to_string(&config).unwrap();
    let source = format!(
        "{source}\n[firmwares.led-alias]\nplatform = \"demo-board\"\npackage = \"led-demo\"\n"
    );
    fs::write(&config, &source).unwrap();
    succeed(fixture.command(&["build", "led-demo"]).output().unwrap());

    let output = succeed(fixture.command(&["clean", "led-demo"]).output().unwrap());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("firmwares: led-alias, led-demo"),
        "{stdout}"
    );
    assert_broken_buzzer_workspace(
        &fixture
            .command(&["clean", "--all-firmwares"])
            .output()
            .unwrap(),
    );

    fs::write(
        &config,
        source.replace("package = \"buzzer-demo\"", "package = \"led-demo\""),
    )
    .unwrap();
    assert_broken_buzzer_workspace(&fixture.command(&["clean", "led-demo"]).output().unwrap());
}

fn assert_broken_buzzer_workspace(output: &Output) {
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{error}");
    assert!(error.contains("cargo metadata failed"), "{error}");
    assert!(error.contains("buzzer-workspace"), "{error}");
}

#[test]
fn shared_intermediates_keep_same_named_final_images_independent() {
    let fixture = Project::new("split-outputs");
    fixture.split_workspaces();
    let cache = fixture.root.join("shared build cache");
    let destinations = [
        ("led-demo", fixture.root.join("led images")),
        ("buzzer-demo", fixture.root.join("buzzer images")),
    ];
    fs::create_dir(&cache).unwrap();
    for (_, directory) in &destinations {
        fs::create_dir(directory).unwrap();
    }
    let build_script = r#"
fn main() {
    let out_dir = std::fs::canonicalize(std::env::var_os("OUT_DIR").unwrap()).unwrap();
    let cache = std::fs::canonicalize(std::env::var_os("POLYFW_TEST_BUILD_CACHE").unwrap()).unwrap();
    assert!(out_dir.starts_with(&cache), "OUT_DIR {out_dir:?} is outside the shared cache {cache:?}");
}
"#;
    for package in [
        fixture.workspace.join("led-demo"),
        fixture.root.join("buzzer-workspace"),
    ] {
        fs::write(package.join("build.rs"), build_script).unwrap();
    }
    fixture.config(
        "build-dir = \"../shared build cache\"",
        "target-dir = \"../led images\"",
        "target-dir = \"../buzzer images\"\nworking-dir = \"../buzzer-workspace\"",
    );
    for id in ["led-demo", "buzzer-demo", "led-demo"] {
        succeed(
            fixture
                .command(&["build", id])
                .env("POLYFW_TEST_BUILD_CACHE", &cache)
                .output()
                .unwrap(),
        );
    }
    let info = fixture.info();
    for (id, destination) in destinations {
        let artifact = &info["firmwares"][id]["artifacts"]["dev"];
        let image = Path::new(artifact["path"].as_str().unwrap());
        assert_eq!(artifact["exists"], true);
        let name = format!("demo-image{}", std::env::consts::EXE_SUFFIX);
        assert_eq!(image.file_name().unwrap(), name.as_str());
        assert!(
            image
                .canonicalize()
                .unwrap()
                .starts_with(destination.canonicalize().unwrap()),
            "{id} image {image:?} is outside {destination:?}"
        );
        let output = succeed(Command::new(image).output().unwrap());
        assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), id);
    }
}

#[test]
fn external_members_can_supply_the_working_directory_without_changing_workspace_ownership() {
    let fixture = Project::new("external-member");
    let member = fixture.root.join("external/led-demo");
    fs::create_dir_all(member.parent().unwrap()).unwrap();
    fs::rename(fixture.workspace.join("led-demo"), &member).unwrap();
    let manifest = member.join("Cargo.toml");
    fs::write(
        &manifest,
        fs::read_to_string(&manifest)
            .unwrap()
            .replace("[package]", "[package]\nworkspace = \"../../workspace\""),
    )
    .unwrap();
    fs::write(
        fixture.workspace.join("Cargo.toml"),
        "[workspace]\nmembers = [\"../external/led-demo\", \"buzzer-demo\"]\nresolver = \"3\"\n",
    )
    .unwrap();
    succeed(
        support::workspace_cargo(&fixture.workspace)
            .args(["generate-lockfile", "--offline"])
            .output()
            .unwrap(),
    );
    fixture.config(
        "",
        &format!(
            "working-dir = {}",
            toml::Value::String(member.display().to_string())
        ),
        "",
    );
    let info = fixture.info();
    let firmware = &info["firmwares"]["led-demo"];
    assert_eq!(firmware["target"], "host-tuple");
    assert_eq!(firmware["chip"], "test-chip");
    assert_eq!(
        Path::new(firmware["manifest_path"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        manifest
    );
    assert_eq!(
        Path::new(firmware["workspace"].as_str().unwrap()),
        fixture.workspace
    );
    assert_eq!(Path::new(firmware["working_dir"].as_str().unwrap()), member);
    succeed(fixture.command(&["build", "led-demo"]).output().unwrap());
}
