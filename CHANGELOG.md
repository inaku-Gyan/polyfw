# Changelog

## [0.8.0]

### Added

- [Chain project commands](docs/configuration.md#chain-project-commands) with `pre` and `post`,
  or define a sequence with `steps`. All steps share one firmware and profile. The first
  failure stops the sequence. Use `--dry-run` to preview each process in order.
- [Override hardware commands](docs/configuration.md#override-hardware-commands) by mapping
  `flash`, `attach`, `run` or `reset` to a project command. Built-in aliases follow the mapping.
  Use `plfw x --list` to see active overrides and `plfw --builtin flash` to bypass one.
  A local setting such as `flash = false` restores the built-in command.
- Rust callers can look up a project command with `Project::command`, inspect active mappings
  with `Project::command_overrides` and iterate over processes with `Project::prepare_command_plan`.

### Upgrade

- Existing configurations from 0.3.0 onward remain supported. To adopt the new fields, set
  both [version declarations](docs/configuration.md#configuration-compatibility) to `"0.8.0"`
  and update the schema URL. New `plfw init` templates use these versions.
- Overrides use [project command arguments](docs/usage.md#use-a-hardware-command-override).
  Enable `allow-selection-args` on the entry command to accept a firmware and profile.
  Use `--builtin` for probe-rs options such as `--speed`.
- Rust callers that accept multi-process commands should use `prepare_command_plan`.
  `prepare_command` continues to return one process and rejects multi-process plans.

## [0.7.1]

### Changed

- [`plfw x --list` and `plfw exec --list`](docs/usage.md#run-a-project-command) now show a
  table of command names, aliases and descriptions that wraps to fit the terminal. Empty
  columns are hidden. An asterisk (`*`) marks each name or alias that requires `plfw x NAME`
  or `plfw exec NAME` because a built-in takes priority.
- Projects with no commands get a hint about where to define one. The command still exits
  successfully.

### Upgrade

- Existing configuration files need no changes. Scripts that parse `--list` output should
  account for the new table, conflict markers and empty project message.

## [0.7.0]

### Added

- Define [project commands](docs/configuration.md#project-commands) in `polyfw.toml` and run
  them by name or alias with `plfw NAME`. Built-ins keep priority. Use `plfw exec NAME` or
  `plfw x NAME` for a conflicting name, and `plfw exec --list` to see all commands.
- Use the selected firmware, platform, profile, ELF path and custom variables in commands.
  [Preview a command](docs/usage.md#run-a-project-command) with `--dry-run` or run a one-off
  program with `plfw exec -- PROGRAM ...`. Set `allow-selection-args = true` on a command to
  accept firmware and profile arguments.
- Keep machine-specific settings and private commands in
  [`polyfw.local.toml`](docs/configuration.md#local-overrides). Use `--no-local` to skip
  overrides and `plfw schema --local` to export their schema.
- Rust callers can list and prepare commands with `Project::commands`, `prepare_command`
  and `prepare_inline_command`. Use `LocalConfig::Ignore` with `Project::open_with` or
  `Project::discover_with` to load only the shared configuration.

### Upgrade

- Existing configurations from 0.3.0 onward remain supported. When adopting project commands
  or variables, set both [version declarations](docs/configuration.md#configuration-compatibility)
  to `"0.7.0"` and update the schema URL. New `plfw init` templates use these versions.
- polyfw reads an adjacent `polyfw.local.toml` by default. Review any existing file and add
  `/polyfw.local.toml` to the project's root `.gitignore`. `plfw init` adds this rule for new projects.

## [0.6.1]

### Fixed

- When Cargo or probe-rs cannot start, `plfw` reports the command, working directory and
  original OS error on stderr. For `NotFound`, it suggests checking the executable on `PATH`
  and the working directory. [Troubleshooting](docs/usage.md#troubleshoot)
- Rust callers now receive `ErrorKind::ProcessLaunch` for Cargo query launch failures as well
  as stage launch failures. The direct error source is the original `std::io::Error`.

### Changed

- Displayed commands quote empty arguments and arguments containing spaces, quotes or control
  characters. This also applies to `Stage.command` and `StageOutput.command`.

## [0.6.0]

### Breaking changes

- Package-scoped `plfw clean` requires a current Cargo lockfile. If Cargo reports a missing or
  stale lockfile, run `plfw lock --working-dir <DIR>` with the directory shown in the error.

### Added

- `plfw lock` creates or synchronizes Cargo lockfiles for one firmware, all registered firmwares
  (`--all-firmwares`), or an explicit Cargo working directory. It resolves dependencies without
  compiling and reuses compatible locked versions.
  [Lockfile synchronization](docs/usage.md#synchronize-a-cargo-lockfile)
- Rust callers can use `Project::sync_lockfile`, `Project::sync_all_lockfiles`, and
  `polyfw::sync_lockfile` to synchronize lockfiles.

### Changed

- Cargo failures report the working directory and the owning workspace when known. The CLI
  includes a lockfile repair command when a locked Cargo invocation fails.
- Refreshed locked dependencies, including `ctrlc` 3.5.4, `dialoguer` 0.12.1, and `serde_json` 1.0.157.

### Fixed

- Platform-condition metadata probes use a temporary lockfile when the consuming workspace
  configures a custom Cargo lockfile path.

## [0.5.1]

### Changed

- `plfw --help` lists subcommands in firmware workflow order.
  [Command overview](docs/usage.md#command-overview)
- Updated the locked versions of `clap` to `4.6.10` and `toml` to `1.2.3`.
- Updated the locked Serde packages to `1.0.230` after `1.0.229` was yanked.

## [0.5.0]

### Breaking changes

- `build --all-firmwares` rejects batches where different builds or chips share an ELF path
  before building any firmware. Give the affected firmwares distinct `target-dir` values.
  [Batch builds](docs/usage.md#build-check-and-clean)
- `run`, `flash`, `attach` and managed VS Code launch generation detect shared image paths
  across profiles. Set distinct `target-dir` values or restore separate profile directories.
  [Shared image check](docs/usage.md#flash-and-monitor)

### Added

- Support for binary-only firmware packages, including host unit tests in the binary target.
  [Cargo project setup](docs/configuration.md#prepare-the-cargo-project)
- NUCLEO-F401RE blinky and Embassy examples with host tests.
- A Simplified Chinese README in the crate and prebuilt archives. [简体中文](README.zh-CN.md)

### Fixed

- Resolve Cargo workspaces according to the command's scope, so a single-firmware build or
  check can run when an unrelated firmware's Cargo context is broken.
  [Cargo resolution scope](docs/usage.md#cargo-workspace-resolution)
- Honor Cargo target conditions when planning checks for local dependencies, and locate
  external dependency workspaces from the Cargo context that resolved them.
- Save selections when Cargo is unavailable if managed VS Code launch generation is disabled.
- Accept firmware library targets that explicitly declare `rlib`.

## [0.4.0]

### Breaking changes

- `run`, `flash`, `attach` and managed VS Code launch generation reject image paths shared by
  different builds or chips. Set distinct `target-dir` values for the affected firmwares.
  [Shared image check](docs/usage.md#flash-and-monitor)
- Selection operations require `.polyfw-state` to be a directory inside the project. Replace an
  existing symlink with a local directory and copy the saved `selected` file into it to keep your
  selection. [Saved selection](docs/usage.md#save-a-firmware-and-profile)

### Added

- Exposed `Project::artifact_for_hardware` for Rust callers that need to check whether an image
  path is shared by different builds or chips before using it with hardware.

### Fixed

- `plfw build` verifies that Cargo reported the registered executable, including cached builds.
  If Cargo skips the binary because its required features are inactive, the build reports the
  required features even when an older executable exists.
- Resolved relative custom JSON target files from the effective Cargo working directory and
  honored the target's `exe-suffix` when locating executables.
- Preserved literal backslashes in generated VS Code debug paths on Unix.

## [0.3.0]

### Breaking changes

- Renamed the installed command from `polyfw` to `plfw` (`plfw.exe` on Windows). Update scripts
  and CI to invoke `plfw`. For a Cargo or Binstall installation, run `cargo uninstall polyfw`
  before reinstalling the `polyfw` package. For an archive installation, remove the old executable
  from `PATH` when adding `plfw`. Check the installed version with `plfw --version`.
- `info --json` uses format 2. It reports `project_root`, declared platform targets, absolute
  manifest paths and artifacts keyed by profile. In scripts, use `plfw info --json=2` and update
  readers of the 0.2.0 layout. See the [JSON migration](docs/usage.md#migrate-json-readers-from-020).
- Projects using a 0.2.0 configuration must migrate it to use `plfw` 0.3.0. The new contract
  removes `check-platform` and `cpu` and retires polyfw's pre-compilation target and CPU checks.
  Cargo supplies all compiler flags. See the
  [configuration migration](docs/configuration.md#configuration-compatibility) for setting
  `target-cpu` in Cargo and updating the version declarations.

### Added

- Exposed the Rust library for project discovery, inspection, saved selection, builds and checks.
  Depend on `polyfw` with default features disabled for library-only use.

### Fixed

- Serialized concurrent selection saves and clears within a project.
- `init` creates the state directory's ignore file and rolls back newly created files if
  initialization fails.
- Passed compatible output paths to Cargo on Windows while preserving paths that require
  extended path syntax.

## [0.2.0]

### Changed

- Replaced boards and BSPs with firmwares and platforms throughout the configuration,
  CLI, JSON output and saved selection. Use `--all-firmwares` and `info --firmware`.
  Projects upgrading from 0.1 must replace the old registry tables, update both version
  declarations and replace or clear their saved selection. [Configuration migration](https://github.com/inaku-Gyan/polyfw/blob/v0.2.0/docs/configuration.md#add-firmware-and-platforms)
- Platforms declare a target, CPU and probe chip. Each firmware resolves its owning workspace
  through Cargo from its effective `working-dir`. Firmware settings can override a platform's
  `working-dir`, `target-dir` and `build-dir`, so firmwares can share intermediate artifacts
  and keep final images in separate directories.
- Aligned builds and checks with each firmware's resolved Cargo context. Platform consistency
  checks compare the effective Cargo target and CPU with the platform declaration.
- Bundled the user guides in the crate and release archives for offline use.

### Added

- Support for external Cargo workspace members.
- Optional firmware and platform descriptions and resolved Cargo directories in `info`.
- Three runnable Cortex-M example projects covering a single firmware, a shared workspace
  and multiple workspaces.

## [0.1.0]

- First standalone release. Register boards and BSPs in `polyfw.toml`, save a board and
  profile, and inspect firmware images with `info`.
- Build, clean, format, lint and test firmware and configured local dependencies through Cargo.
  Flash or monitor existing images through probe-rs and optionally generate VS Code debug
  configuration.
- Create a versioned configuration template with `init` and export its release-linked JSON
  Schema with `schema`.
- Install from crates.io or use prebuilt Linux, macOS and Windows archives from GitHub Releases.

[0.8.0]: https://github.com/inaku-Gyan/polyfw/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/inaku-Gyan/polyfw/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/inaku-Gyan/polyfw/compare/v0.6.1...v0.7.0
[0.6.1]: https://github.com/inaku-Gyan/polyfw/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/inaku-Gyan/polyfw/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/inaku-Gyan/polyfw/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/inaku-Gyan/polyfw/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/inaku-Gyan/polyfw/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/inaku-Gyan/polyfw/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/inaku-Gyan/polyfw/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/inaku-Gyan/polyfw/releases/tag/v0.1.0
