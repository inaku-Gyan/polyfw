# Usage

Run `plfw init` to create a `polyfw.toml` template, then follow
[Project configuration](configuration.md#initialize-a-configuration) to edit it for your project.
The commands below use its `led-demo` and `buzzer-demo` firmware targets, which share the
`demo-board` platform. Replace them with firmware IDs listed by your project's `plfw info`.

## Command overview

Run `plfw help COMMAND` for a built-in command's arguments and examples.
Use `plfw exec --list` to discover [project commands and aliases](#run-a-project-command)
and check for [hardware command overrides](#use-a-hardware-command-override).

| Command | Purpose | Aliases |
| --- | --- | --- |
| `init` | Create a configuration template for an existing firmware project | |
| `info` | Inspect firmwares, saved selection and existing firmware images | `i` |
| `select` | Save or clear a firmware and optional profile | `s` |
| `build` | Build firmware | `b` |
| `run` | Flash and verify an existing image, then monitor | |
| `flash` | Flash and verify an existing image, reset and exit | `f`, `download`, `d` |
| `attach` | Monitor an existing image without flashing | |
| `reset` | Reset a board without an image | |
| `probes` | List connected probes | |
| `fmt` | Format selected source files in place | |
| `lint` | Run MCU and host Clippy, denying warnings | |
| `test` | Run host tests and doctests | `t` |
| `verify` | Check formatting, run Clippy, then run host tests | `v` |
| `lock` | Synchronize Cargo lockfiles | |
| `clean` | Remove firmware artifacts | |
| `exec` | Run a project or inline command with template variables | `x` |
| `schema` | Print or write the project or local override JSON Schema | |

Built-in build and check commands do not forward arbitrary Cargo arguments. Define targets, features and profiles in the
consuming project, or invoke Cargo directly when an operation needs different flags.

## Choose a project

By default, `plfw` searches the working directory and its ancestors for the nearest
`polyfw.toml`. To operate elsewhere:

```sh
plfw --project-root /path/to/firmware-demos info
```

`--project-root` is global and can appear before or after the command. Relative values start
at the caller's working directory; the last explicit value wins. An invalid explicit root or
the nearest invalid configuration fails instead of falling back to another project.

Project commands apply [local overrides](configuration.md#local-overrides) from the selected
root by default. Pass the global `--no-local` flag to skip that file, for example
`plfw --no-local build led-demo`. This still reads the same saved selection. Saving and clearing
use the active configuration's VS Code policy, so check it before bypassing an editor override.

`init` uses the exact current directory or explicit root without searching ancestors. See
[configuration initialization](configuration.md#initialize-a-configuration) for its creation rules.

The selected root owns state, editor output and hardware-command working directories. Cargo
working and output directories are resolved from each Firmware/Platform configuration. It need not be a Git repository. Help, version, `schema` and `probes` ignore project
discovery and `--project-root`. Help, version and schema need no external tools; `probes` needs
only probe-rs and runs from the caller's directory.

## Save a firmware and profile

```sh
plfw select led-demo --release
plfw build
plfw flash
```

To switch to the buzzer firmware on the same physical board:

```sh
plfw select buzzer-demo --release
plfw build
plfw flash
```

`select` saves the firmware and any explicit profile in `.polyfw-state/selected`. With editor
generation enabled, it also writes the debug configuration. With generation disabled, saving a
selection needs only the project configuration. Use `plfw select` to choose in a searchable
picker, or `plfw select --clear` to remove the state and managed launch file.

| Invocation | Firmware choice | Saved state |
| --- | --- | --- |
| `plfw build` | Saved firmware, or a picker if no firmware is saved | Unchanged |
| `plfw build buzzer-demo` | Named firmware for this invocation | Unchanged |
| `plfw build --select buzzer-demo` | Named firmware | Saved before building |
| `plfw build --select` | Always open the picker | Saved before building |
| `plfw build --all-firmwares` | Every registered firmware | Unchanged |

The same firmware rules apply to `clean`, `fmt`, `lint`, `test` and `verify`. Hardware commands
accept a firmware and `--select`, and operate on one firmware. `--all-firmwares` conflicts with a firmware
argument and `--select`. Pickers require a terminal; scripts should use a firmware ID or
`--all-firmwares`.

`build`, `run`, `flash` and `attach` inherit the saved profile, including with a one-time firmware
override. Use `--dev`, `-r`/`--release` or `--profile NAME` to override it. These forms are mutually
exclusive. Saving a selection retains only an explicitly supplied profile:
`plfw select led-demo` clears any previously saved profile. With no explicit or saved profile,
`plfw` omits the Cargo profile flag and Cargo's build default applies. An explicit `--dev` is saved.
`--all-firmwares` uses only the profile passed on that invocation. `clean`, `fmt`, `lint`, `test`,
`verify` and `reset` take no profile option.

A stale or malformed saved selection is an error. A one-time firmware override still reads that
state; replace it with `plfw select led-demo` or remove it with `plfw select --clear`.
Reading, saving and clearing selection require a real `.polyfw-state` directory when that path
exists. If the path is a symbolic link, replace it with a directory inside the project root.
Clearing works without Cargo and without parsing the old state. Concurrent saves and clears in the
same project wait for the current [selection write](design.md#selection-and-editor-writes) to finish.
A successful save remains even if the following build or hardware action fails.

## Inspect firmwares and images

```sh
plfw info
plfw info --firmware led-demo
plfw info --firmware buzzer-demo --json=2 > buzzer-demo.json
```

The overview lists all firmwares, their referenced platforms, the saved selection, and dev/release ELF
presence. A different saved profile adds another artifact column. Details show one firmware's
package, binary, workspace, target, chip, absolute ELF paths and check dependencies.
`plfw info --firmware` opens the picker for this query without saving the choice.

Platform descriptions appear in the platform overview and the firmware details. Firmware lists,
details and pickers use the firmware's own description. Missing descriptions leave list cells blank
and omit detail rows and picker description segments. See
[configuration](configuration.md#register-the-firmware-targets) for the optional description fields.

`info` does not build, connect to hardware, change selection or write editor files. A stale firmware
in otherwise valid saved state is reported without blocking the query. Malformed state still
fails. An ELF marked `present` may be older than the source or differ from the running image.

### JSON format versions

Bare `--json` uses format 2, including in releases that add newer formats. Pass `--json=2` to
select format 2 explicitly. A space between `--json` and the version is also accepted.
An unsupported value fails argument parsing before project discovery, and the error lists the
supported versions.

Format versions are independent of polyfw releases. Once released, each numbered version fixes the
JSON fields, types, omission rules and meanings for both views. Contract changes, including new
fields, use a new format version. New formats ship alongside existing numbered versions. Changing
the default format is a breaking change. Release notes announce planned removals and default
changes in advance and provide migration instructions. JSON object key order and whitespace may vary.

Format 2 includes these fields.

| Field | Meaning |
| --- | --- |
| `format_version` | Integer `2` |
| `project_root` | Absolute path to the directory containing `polyfw.toml` |
| `saved_selection` | Saved `firmware` and optional `profile`; omitted if no state exists |
| `platforms` | Map of referenced platforms with optional `description`, declared `target` and `chip`, and `registered_firmwares` counted across the registry |
| `firmwares` | Map of firmwares, limited to the requested firmware when using `--firmware` |
| `firmwares[ID].description`, `.platform`, `.package`, `.bin` | Optional description, registry values and the resolved binary name |
| `firmwares[ID].target`, `.chip` | Values declared by the firmware's platform in `polyfw.toml` |
| `firmwares[ID].manifest_path` | Absolute path to the firmware package's `Cargo.toml` |
| `firmwares[ID].workspace`, `.working_dir` | Discovered Cargo workspace and actual invocation directory |
| `firmwares[ID].target_dir`, `.build_dir` | Effective final/intermediate directories; `build_dir` is omitted if Cargo does not report it and no explicit override supplies it |
| `firmwares[ID].artifacts` | Map from profile name to `{path, exists}` |
| `firmwares[ID].local_dependencies` | Detail entries with `package`, absolute `manifest_path` and boolean `target_clippy` |

Directory and artifact paths are absolute. Artifacts report the expected path and whether a file
was present at that path when queried. Both views report dev, release and any different saved
profile. Only the detail view includes `local_dependencies`, excluding the firmware itself.
Dependencies are sorted by package name and manifest path. Missing saved selection, saved profile
and descriptions are omitted. `false`, empty arrays and explicitly supplied description strings,
including empty strings, are retained.

`target` preserves values such as `host-tuple` and relative custom target arguments. All reported
dependencies participate in host checks. `target_clippy` identifies those included in target-side
Clippy as well.

JSON goes to stdout. Interactive prompts and diagnostics go to stderr. If Cargo cannot start,
`info` exits with status 1 and leaves stdout empty. Name the firmware in scripts so terminal
availability and picker cancellation cannot change the result.

#### Migrate JSON readers from 0.2.0

Use `plfw info --json=2` in scripts that previously called `polyfw info --json`.

| 0.2.0 field | Format 2 migration |
| --- | --- |
| `repository_root` | Read `project_root` |
| `platforms[ID].cpu`, `firmwares[ID].check_platform` | These fields were removed with their [configuration settings](configuration.md#configuration-compatibility) |
| `firmwares[ID].target` | Now the declared target argument. Use the artifact's `path` to locate the compiled binary |
| `firmwares[ID].artifacts` | Look up the profile directly as a key, such as `artifacts.release.path` |
| `firmwares[ID].local_dependencies` | Read absolute manifest paths and use `target_clippy: true` in place of `target: "embedded"` |

## Cargo workspace resolution

Opening a project validates the whole `polyfw.toml`. Cargo validation follows the command's scope.

| Command | Cargo scope |
| --- | --- |
| Single-firmware `build`, `fmt`, `lint`, `test`, `verify`, and `info --firmware` | The selected firmware and the dependencies the command needs |
| Single-firmware `clean` | Registrations with the selected `package` value, to report which share output directories |
| `lock` | The selected firmwares' Cargo contexts, or the explicit `--working-dir` |
| `info` overview and `--all-firmwares` | All registered firmwares |
| Built-in `run`, `flash`, `attach`, and any selection save that generates a debug configuration | All registered firmwares, to check for [shared image paths](#flash-and-monitor) |
| Standalone `select` with editor generation disabled, `select --clear`, and built-in `reset` without a managed editor save | Configuration only |
| `exec` and hardware command overrides | [Depends on the variables used](#run-a-project-command) and whether saving requires editor generation |

Cargo may load other members of the selected workspace. Checks and firmware details also follow
the [configured local dependency scope](configuration.md#select-local-dependencies-for-checks).

## Synchronize a Cargo lockfile

Use `plfw lock` to create or synchronize Cargo lockfiles. Cargo runs `metadata --format-version 1`
from each chosen working directory with its effective toolchain and configuration. This resolves
dependencies without compiling and reuses compatible locked versions. Review the resulting lockfiles
and commit them with the manifest changes that require them.
Use `cargo update` in the owning workspace to change already locked dependency versions.

```sh
plfw lock
plfw lock led-demo
plfw lock -s led-demo
plfw lock --all-firmwares
plfw lock --working-dir ../shared
```

`lock` uses the saved firmware or opens the picker when no firmware is saved. A named firmware
directly selects its working directory and bypasses saved selection. `-s` / `--select` follows the
[selection save rules](#save-a-firmware-and-profile), saving the named firmware or a fresh picker
choice before running Cargo. A successful save is retained if synchronization fails.

`--all-firmwares` (`-a`) uses all registered firmwares and bypasses saved selection. Registrations
with the same canonical working directory, target and Cargo output directory overrides share an
invocation. The first firmware ID in each group determines its order. The batch stops at the first
failure and keeps lockfiles already written. Use `plfw verify --all-firmwares` to validate the result
after synchronization. The batch option conflicts with a firmware ID and `--select`.

`--working-dir` runs independently of `polyfw.toml` and `--project-root`. Relative directories
start at the caller's working directory. The option conflicts with a firmware ID, `--select` and
`--all-firmwares`.

Builds, Clippy, tests and package cleaning pass `--locked`. Formatting and firmware details also
require a current lockfile when they read a complete dependency graph. The `info` overview,
selection, existing-image commands and full `clean --all-firmwares` can run with a missing or stale
lockfile. If Cargo reports that a lockfile is missing or needs updating, use the
`plfw lock --working-dir` command in the error. For multi-workspace checks, that directory can
belong to a local dependency.

## Build, check and clean

```sh
plfw build led-demo --release
plfw build buzzer-demo --release
plfw build --all-firmwares --release
plfw fmt led-demo
plfw lint led-demo
plfw test led-demo
plfw verify --all-firmwares
plfw clean led-demo
```

Builds run from the effective `working-dir` with explicit Platform `--target` and `--locked`. An explicit registry `bin` adds
`--bin`; otherwise Cargo builds the package's default targets. Every firmware is built separately,
including with `--all-firmwares`.

A build succeeds when Cargo exits successfully and reports the registered binary's executable
for that invocation. Cargo can report a cached executable. If Cargo skips the binary because its
required features are inactive, `plfw build` reports the firmware and its feature requirements,
even if an executable from an earlier build still exists.

`build --all-firmwares` checks the batch's final image paths at the build profile before starting
any builds. Registrations may share a path when they describe the same build and chip. See
[shared image paths](#flash-and-monitor) for the diagnostic and directory layout.

Checks cover the firmware package and its configured, reachable local dependencies:

- `fmt` runs `cargo fmt` and **rewrites source files**.
- `lint` checks runtime libraries and binaries for the MCU, then any selected libraries and
  enabled test targets for the host. Both stages deny warnings.
- `test` runs the selected packages' default host test targets and library doctests.
- `verify` checks formatting without rewriting files, then runs all lint stages, then all test
  stages. It stops at the first failure. It does not build a release image.

Checks operate on whole packages, so other binaries can be included. MCU lint is grouped by compilation context; host work and formatting retain distinct working/output
directory contexts even when their packages share a workspace. Host work explicitly uses
`--target host-tuple`. Other-workspace dependencies use
their own workspace-root execution environment and native output directories. Grouped commands use workspace
defaults and unify package features. The scope is not an exact reproduction of one image's
compilation graph. See [configuration](configuration.md#select-local-dependencies-for-checks)
to control dependency selection.

Cargo chooses output directories unless Firmware or Platform overrides them. The configuration
example shares intermediate artifacts through `build-dir` and keeps final images separate:

```text
target/firmware/led-demo/thumbv7em-none-eabihf/release/led-demo
target/firmware/buzzer-demo/thumbv7em-none-eabihf/release/buzzer-demo
```

Builds and target-side Clippy use the [firmware target and Cargo flag precedence](configuration.md#configure-the-firmware-target).

Absent, dev and test profiles use `debug`; release and bench use `release`; custom profiles use
their own names. Define custom profiles in the consuming Cargo workspace.

`clean led-demo` delegates package cleaning in that firmware's context, selecting its Platform
target and the host target. It follows Cargo's default package-clean profile behavior (dev/debug);
release and custom-profile artifacts can remain. `clean --all-firmwares` performs full Cargo
cleaning for each distinct directory context, across targets and profiles. Shared intermediate
and final directories can include other packages, platforms and manual Cargo builds. The command
shows registered firmware sharing the directories; it does not establish an isolated cleanup scope.

## Run a project command

Run a configured tool by name or alias with `plfw NAME`, `plfw exec NAME` or `plfw x NAME`.
All three forms use the same arguments, templates and selection rules. With the
[example commands](configuration.md#project-commands) in `polyfw.toml`, try these commands
from the project root.

```sh
plfw exec --list
plfw select led-demo --release
plfw build
plfw size
plfw sz -- --format=sysv
plfw fo led-demo -r --dry-run
plfw x fp --dry-run
```

Removing `--dry-run` from either flash example lets that tool program the connected board.
Only run commands from trusted projects. With the [chained example](configuration.md#chain-project-commands),
run `plfw dp led-demo -r --dry-run` to preview the build, OpenOCD and size commands in order.
Each process shows its expanded program, arguments and working directory. Environment values
are expanded but omitted from the preview. Arguments appear in full, so keep secrets out of them.

`--dry-run` runs no configured processes and writes no selection or editor files, even with
`--select`. It checks templates, Cargo configuration and image conflicts for the whole sequence.
The first process must have its working directory and any required ELF. A missing directory or
ELF in a later process produces a warning and the preview continues, since earlier processes
may create those paths. A missing executable can still cause a launch error during execution.

`plfw exec --list` (or `plfw x --list`) shows the command count and a table sorted by name.
Each command has one row, with aliases in declaration order. The table hides the aliases or
description column when it would be empty. If no commands are configured, the CLI shows where
to define them and exits successfully.

Built-in names and aliases take priority by default, even when their arguments are invalid.
An asterisk (`*`) marks a spelling that would run a different command if called directly. For example,
if a project defines `flash` with aliases `f` and `burn`, the table shows `flash*` and
`f*, burn`. Use `plfw burn`, `plfw exec flash` or `plfw x f` for the project's command.
`plfw f` runs the built-in flash command unless the project [overrides it](#use-a-hardware-command-override).

Names must match exactly. An unknown name never launches a suggested command or a program
from `PATH`. A direct call with an unknown name exits with status 2. Explicit `exec` or `x`
looks only at project names and aliases and exits with status 1 for an unknown name.
`plfw fo --help` shows generic `exec` help without opening the project. Use
`plfw fo -- --help` to append `--help` to the configured tool's arguments.

Arguments after `--` go verbatim to the named command's own `program`. Its `pre` and `post`
commands receive only their configured arguments. Composite commands with `steps` reject
extra arguments. To run a one-off command, omit the name and supply the program after `--`.
In that form the program and all arguments are templates. Quote them for your calling shell
so polyfw receives the dollar signs.

```sh
plfw exec -- arm-none-eabi-size '${elf}'
plfw x -- arm-none-eabi-objcopy -O binary '${elf}' '${elf}.bin'
```

- `--list` and templates using only `${project.root}` or project variables need no saved
  selection or Cargo. A command uses a single firmware whenever it references firmware,
  platform, profile or artifact values.
- By default, including for inline commands, a required firmware must already be selected.
  Run `plfw select` first. Named commands with `allow-selection-args = true` also accept a
  firmware ID, `--dev`, `--release`, `--profile` and `--select`. They follow the usual
  [picker and inheritance rules](#save-a-firmware-and-profile). Without a saved selection
  or explicit ID, the picker opens only when a choice is needed. Explicit selection arguments
  request a choice even if the templates use only project settings. For a sequence, only
  the command you invoke controls this opt-in. All steps share one firmware and profile.
  The picker opens at most once and `--select` saves once before execution.
- Declared firmware and platform fields, custom variables, `${profile}` and `${working-dir}`
  need no Cargo metadata. `${firmware.bin}`, `${target-dir}` and `${elf-path}` resolve the
  selected registration. `${elf}` requires an existing image when that process starts and
  checks the whole registry for [image conflicts](#flash-and-monitor). A `pre` command can
  build the image for a subsequent process. Saving with managed editor output also checks
  the registry. No template builds the firmware or checks source freshness.

Each child runs directly with inherited standard streams and environment, with inherited
`RUSTUP_TOOLCHAIN` cleared for project toolchain discovery. Each command uses its own
`working-dir` and `env` entries. Shell syntax only has meaning if the selected program
interprets it. Treat code passed to a shell or another interpreter as executable input.

For multiple processes, the CLI prints numbered headings such as `[1/3] build-fw` to stderr.
It stops on the first failure, skips all remaining steps including `post`, and returns the
failing child's exit code. A successful selection save remains in effect.

## Flash and monitor

The built-in hardware commands use [probe-rs](https://probe.rs/docs/getting-started/installation/).
Projects can [override individual commands](#use-a-hardware-command-override). For the built-in
workflow, put probe-rs on `PATH`, configure host probe access and connect the board.

```sh
plfw probes
plfw build led-demo --release
plfw flash led-demo --release
plfw attach led-demo --release
# Or flash and start monitoring in one command:
plfw run led-demo --release
```

To build and run the buzzer firmware instead:

```sh
plfw build buzzer-demo --release
plfw run buzzer-demo --release
```

`run`, `flash` and `attach` use an existing ELF and **never build**. `attach` needs the ELF that
matches the running firmware. `reset` requires no ELF. The registry supplies the chip.

Before starting probe-rs, `run`, `flash` and `attach` compare the selected image with the expected
paths for every registered firmware. They check the effective profile, `dev` and `release`, and
existing profile directories in each firmware's target output. This catches directory aliases
across profiles, including for the same firmware. Cargo's `dev` and `test` share `debug` and its
`release` and `bench` share `release`.

When different Cargo builds or chips share a path, the error names the path, firmware IDs, and
profiles. Set distinct `target-dir` values or restore separate profile directories. Compatible
intermediates can share a `build-dir`.

The four firmware hardware commands accept transient `--probe VID:PID[:SERIAL]`, `--speed KHZ` and
`--connect-under-reset` options. Omitted probe/speed options are delegated to probe-rs. For example:

```sh
plfw run led-demo --release --probe VID:PID:SERIAL --speed 4000
```

`run` delegates to `probe-rs run --verify`; `flash` uses `probe-rs download --verify --reset`.
`run` and `attach` default to RTT `no-block-skip`, which drops whole messages when the buffer
is full. Choose `--rtt-channel-mode no-block-trim` or `block-if-full` if needed. RTT/defmt output
requires matching support in the firmware. `--no-catch-reset` and `--no-catch-hardfault` disable
probe-rs capture for those events.

Ctrl-C ends the probe-rs session; firmware may continue running. Attaching may briefly halt the
core, and connecting under reset drives the reset line. Firmware hardware commands run from the
operating project root, so project-relative probe-rs settings resolve there.

The integration targets the probe-rs 0.32.0 CLI contract. Automated tests check command
construction and subprocess behavior; they do not establish physical flashing or RTT behavior.
Hardware sessions for this standalone tool remain unverified.

### Use a hardware command override

Review `plfw x --list` before using hardware commands in a new project. An
[explicit mapping](configuration.md#override-hardware-commands) runs a project command
whenever you invoke the mapped name or one of its built-in aliases. Only run commands
from trusted projects.

With `flash` mapped to `flash-openocd` and the release image built, these two commands
print the same preview on stdout.

```sh
plfw flash led-demo -r --dry-run
plfw x flash-openocd led-demo -r --dry-run
```

`plfw f`, `plfw download` and `plfw d` follow the same mapping. The CLI reports the active
mapping on stderr. The [project command rules](#run-a-project-command) govern arguments,
selection, image checks, steps and exit status. Built-in options such as `--speed` and
`--probe` cause an error. A failure never retries the action with probe-rs. Overriding
`flash` leaves `run`, `attach`, `reset` and VS Code debugging unchanged.

Use `plfw --builtin flash` or `plfw flash --builtin` to invoke the original command once.
The flag works with `flash`, `attach`, `run`, `reset` and their aliases. It still loads and
validates the project, including local settings unless you also pass `--no-local`.
`plfw flash --help` and `plfw help flash` always describe the built-in command.

When wrapping an existing action, include `--builtin` in the child invocation. For example,
a project command with `program = "plfw"` can use
`args = ["--builtin", "flash", "${firmware.id}", "--profile", "${profile}"]`.
If a child calls back into the same override in the same project, the CLI stops with a
recursion error. Preserve the inherited environment in wrapper scripts for this check.

## Debug with VS Code

Install `probe-rs.probe-rs-debugger` and a matching probe-rs CLI on the editor host. Generated
settings follow the extension's
[0.32.0 schema](https://github.com/probe-rs/vscode/blob/v0.32.0/package.json).
Open the operating project root as the VS Code folder, then:

```sh
plfw select led-demo --release
plfw build
```

The saved selection generates `Launch led-demo (release)` and `Attach led-demo (release)`
in `.vscode/launch.json`. Running `plfw select buzzer-demo --release` replaces them with
`Launch buzzer-demo (release)` and `Attach buzzer-demo (release)`. A selection without an explicit
profile omits the name suffix and uses the debug ELF.

- **Launch** flashes and verifies the existing image, resets and halts before startup. Set a
  breakpoint and continue to reach the application.
- **Attach** uses the existing image without flashing or resetting; connecting may pause the core.

Both use SWD, core 0 and RTT channel 0 with `Defmt`/`NoBlockSkip`. Neither builds the image.
Generating the launch file applies the [shared image check](#flash-and-monitor), including before
the first build. A conflict fails the selection save before either file is written. The generated
entries reflect the registry and paths at the time of the last successful save.

One-time CLI overrides leave the launch file unchanged; every selection save replaces the
entire file, and clearing selection deletes it. CLI probe flags are not saved into debugger
settings. Multiple connected probes need an explicit DAP probe selector; use a manually managed
configuration when that is required.

Set [`config.vscode.enabled = false`](configuration.md#choose-who-manages-vs-code-configuration)
to retain a manually maintained launch file. Physical VS Code sessions and RTT delivery remain
unverified; binary platform smoke tests do not verify these sessions.

## Use plfw in scripts and CI

Install a pinned published polyfw version and the consuming project's toolchains, targets,
rustfmt and Clippy. From the project root, use explicit firmware scope:

```sh
plfw verify --all-firmwares
plfw build --all-firmwares --release
```

Use `plfw info --firmware led-demo --json=2` when a script needs resolved paths. See
[JSON format versions](#json-format-versions) for the compatibility contract.

Build and check output includes numbered stages, status and elapsed time. Redirected output omits
colors and Unicode marks. `--color always` and `--color never` override automatic color selection.
`NO_COLOR=1` disables automatic colors. Cargo may need network access to resolve dependencies.

## Troubleshoot

If `plfw` cannot start Cargo or probe-rs, the error shows the attempted command, its working
directory and the operating system error. Check that the directory exists and the executable
is available on the `PATH` inherited by `plfw`. A desktop app or CI runner can have a different
`PATH` from your terminal. The displayed command quotes arguments for readability and omits
environment variables.

| Symptom | Action |
| --- | --- |
| No `polyfw.toml` found | Run from the consuming project or pass `--project-root DIR` |
| Configuration version missing or incompatible | Follow [configuration compatibility](configuration.md#configuration-compatibility); choose a compatible CLI or manually migrate the file |
| A command fails on an unrelated platform | Check the affected firmware's working directory and Cargo configuration against the [command's Cargo scope](#cargo-workspace-resolution) |
| Unexpected CPU or missing linker flags | Review [Cargo flag precedence](configuration.md#configure-the-firmware-target) for the firmware's working directory |
| Package has no binary targets | Register a package that declares a firmware binary |
| Multiple binary targets | Set the firmware's `bin` to a declared binary; `default-run` does not select it for `plfw` |
| Saved firmware removed or state malformed | Run `plfw select led-demo` to replace it, or `plfw select --clear` |
| Unexpected release/dev image | Inspect saved profile with `info`; use an explicit profile or save a new selection |
| ELF missing | Run the reported build command for that firmware and profile |
| Host lint/test tries to compile hardware code | Configure the package's [test targets and host compilation](configuration.md#prepare-the-cargo-project) |
| A local dependency is missing from checks | Inspect `info --firmware led-demo` and canonical directory-glob matching |
| `--locked` fails | [Synchronize](#synchronize-a-cargo-lockfile) the owning workspace's lockfile using the reported Cargo working directory |
| Probe missing or ambiguous | Check `plfw probes`, host permissions and the explicit `--probe` selector |
| VS Code changes disappear | Disable launch generation before maintaining that file yourself |
