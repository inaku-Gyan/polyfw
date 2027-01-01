# Project configuration

This guide connects an existing embedded Rust project to polyfw. The example project,
`firmware-demos`, has two firmware packages: `led-demo` and `buzzer-demo`. Each has a matching
firmware ID, and both run on the same physical board through the shared `demo-board` platform.
Replace the chip, target, CPU and package names with those of your project.

For everyday commands, see [Usage](usage.md). For package traversal and validation internals,
see [Design](design.md).

## Prepare the Cargo project

polyfw expects working firmware sources, runtime setup and linker scripts. Keep those in
the consuming project. Each firmware package must:

- Be a member of the Cargo workspace discovered from its effective working directory.
- Declare at least one binary. A package with multiple binaries needs an explicit `bin`
  in its firmware registration.

Binary-only firmware packages require polyfw 0.5.0 or newer. If you register one, set both
`config-version` and `min-polyfw-version` to at least `"0.5.0"`.
[Configuration compatibility](#configuration-compatibility)

Put host-testable code in a library or in a binary that supports compilation for the host.

A workspace containing both firmware packages can have this layout:

```text
firmware-demos/
├── .cargo/config.toml
├── .gitignore
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── polyfw.toml
└── firmwares/
    ├── led-demo/
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       └── main.rs
    └── buzzer-demo/
        ├── Cargo.toml
        └── src/
            ├── lib.rs
            └── main.rs
```

The root `Cargo.toml` defines a virtual workspace:

```toml
[workspace]
members = ["firmwares/led-demo", "firmwares/buzzer-demo"]
resolver = "3"
```

Relevant parts of `firmwares/led-demo/Cargo.toml`:

```toml
[package]
name = "led-demo"
version = "0.1.0"
edition = "2024"

[lib]
path = "src/lib.rs"

[[bin]]
name = "led-demo"
path = "src/main.rs"
test = false
bench = false
```

The second package, `firmwares/buzzer-demo/Cargo.toml`, declares its own library and binary:

```toml
[package]
name = "buzzer-demo"
version = "0.1.0"
edition = "2024"

[lib]
path = "src/lib.rs"

[[bin]]
name = "buzzer-demo"
path = "src/main.rs"
test = false
bench = false
```

For a hardware-only binary, `test = false` disables its unit-test target. Host Clippy checks
libraries and enabled test targets. Cargo also builds a package's binaries when running its
integration tests. Use conditional compilation where host and MCU code differ, and run
`cargo test --target host-tuple --locked` to confirm the host build.

From the consuming workspace, install its required components and target:

```sh
rustup component add rustfmt clippy
rustup target add thumbv7em-none-eabihf
```

Use the consuming project's Rust pin. polyfw's own development compiler is independent of it.
Keep a current lockfile for every workspace used by the checks. See
[synchronizing a Cargo lockfile](usage.md#synchronize-a-cargo-lockfile) to generate or update it.

## Configure the firmware target

Declare one `target` per platform in `polyfw.toml`. polyfw passes it as `--target` for builds,
target-side Clippy and package cleanup, overriding `CARGO_BUILD_TARGET` and Cargo's `build.target`.
The resolved target also determines the ELF directory used by `info`, flashing and debugging.

Keep the CPU, target features and shared linker arguments in the consuming project's Cargo
configuration. For example, `firmware-demos` can put this in its `.cargo/config.toml`.

```toml
[target.thumbv7em-none-eabihf]
rustflags = ["-Ctarget-cpu=cortex-m7", "-Clink-arg=-Tlink.x"]
```

Cargo uses the first applicable source of extra compiler flags in this order.

1. `CARGO_ENCODED_RUSTFLAGS`, including an explicitly empty value.
2. `RUSTFLAGS`, including an explicitly empty value.
3. The combined flags for the target triple and matching `cfg(...)` entries, including
   `CARGO_TARGET_<TARGET>_RUSTFLAGS`.
4. `build.rustflags`, including `CARGO_BUILD_RUSTFLAGS`.

For example, `RUSTFLAGS=-Dwarnings` supplies the entire set of extra flags in place of the CPU
and linker flags in the configuration above.
[Cargo compiler flags](https://doc.rust-lang.org/cargo/reference/config.html#buildrustflags)

To give one binary an extra linker argument, emit `cargo::rustc-link-arg-bin=BIN=FLAG` from its
package's `build.rs`. For example, `cargo::rustc-link-arg-bin=buzzer-demo=-Tlink-extra.x`
supplies an extra linker script for `buzzer-demo`. Check Cargo's `TARGET` environment variable
in the build script to scope an argument to a particular target. Both direct Cargo builds and
`plfw build` use the package's build script.
[Cargo build script instructions](https://doc.rust-lang.org/cargo/reference/build-scripts.html#rustc-link-arg-bin)

Cargo discovers configuration and rustup selects a toolchain from the effective `working-dir`.
Platforms using the same Rust target can have separate working directories with different Cargo
settings, including subdirectories of the same workspace.
Discovering a different workspace root does not change this directory. Workspace membership still
owns the lockfile and profiles. Packages outside their workspace directory are supported when
Cargo declares them members; use Cargo's `package.workspace` setting when needed. A separate
workspace registry or manifest field is unnecessary.

`host-tuple` resolves to Cargo's concrete host target. For an explicit custom JSON target,
relative paths start at the effective Cargo `working-dir`. Artifact lookup uses the resolved
file's stem for the target subdirectory and appends the optional `exe-suffix` to the binary name.
Every Cargo child clears inherited `RUSTUP_TOOLCHAIN`, including metadata and toolchain queries.
An outer `cargo +VERSION` therefore does not override the consuming project's toolchain.
polyfw does not generate rust-analyzer settings; configure the editor through its native facilities.

## Initialize a configuration

From your existing Cargo firmware project, create a configuration template:

```sh
plfw init
```

To initialize an existing directory from elsewhere:

```sh
plfw --project-root /path/to/firmware-demos init
```

The destination is exactly the current directory or the explicit `--project-root`, with relative
paths starting at the caller's directory. It must already exist. Initialization does not search
ancestors, so it can create a separate configuration inside an existing project's subdirectory.
Any existing `polyfw.toml` entry, including a directory or dangling symlink, is an error; move or
remove it yourself before generating a replacement. There is no overwrite or merge mode.

The template contains one platform and one firmware, TODO values for target, chip
and firmware package, and the default checking/editor settings. The description examples may be
edited or omitted, and the platform working directory defaults to `.` beside `polyfw.toml`.
Edit the TODO values to match your project; set `bin` when the package has multiple binaries.
The schema link and `config-version` use the running CLI's release version;
`min-polyfw-version` uses its conservative
[authoring minimum](#configuration-compatibility).

Alongside the template, `init` creates `.polyfw-state/.gitignore` with a single `*` pattern.
An existing regular file at that path supplies the project's custom rules. `init` also adds
`/polyfw.local.toml` to the project's root `.gitignore`, creating the file if needed. It
preserves existing rules and recognizes either spelling with or without the leading slash.
Commit the root ignore rule so it applies in every clone. A path conflict, including a symbolic
link at `.polyfw-state` or either ignore file, fails initialization. On failure, `init` reports
the affected path and rolls back the paths it created.

The command is non-interactive and works without Cargo, Rust, Git or network access. After editing
the template, add the [ignore entries below](#register-the-firmware-targets) and run `plfw info`
to validate the configuration and Cargo setup.

## Register the firmware targets

Keep `polyfw.toml` at the `firmware-demos` root, which owns selection state and generated editor
files. Cargo output directories are configured independently. Customize the generated template to register both firmware targets
against the same platform:

```toml
#:schema https://raw.githubusercontent.com/inaku-Gyan/polyfw/v0.8.0/assets/polyfw.schema.json

config-version = "0.8.0"
min-polyfw-version = "0.8.0"

[config]
local-dependencies = ["./**"]

[config.vscode]
enabled = true

[platforms.demo-board]
description = "Shared demo board"
target = "thumbv7em-none-eabihf"
chip = "STM32H723VGTx"
working-dir = "."
build-dir = "target/build/demo-board"

[firmwares.led-demo]
description = "LED demo firmware"
platform = "demo-board"
package = "led-demo"
target-dir = "target/firmware/led-demo"

[firmwares.buzzer-demo]
description = "Buzzer demo firmware"
platform = "demo-board"
package = "buzzer-demo"
target-dir = "target/firmware/buzzer-demo"
```

The firmware IDs select the two firmware packages for the same hardware. Each package has one
binary, so both registrations omit `bin`. Both inherit the same working and intermediate directories, while retaining separate final images.

The `config` tables are optional. Omitting them preserves the defaults shown here.
Unknown fields are errors at every level. Firmware and platform IDs start with a lowercase letter and
contain lowercase letters, digits and single hyphens, for example `demo-board`.
At least one platform and one firmware are required.

| Field | Required | Meaning |
| --- | --- | --- |
| `config-version` | Yes | Full polyfw release version whose configuration contract the file follows |
| `min-polyfw-version` | Yes | Minimum CLI release expected to interpret and execute this configuration correctly |
| `platforms.ID.description` | No | Label shown in platform information; independent of firmware descriptions |
| `platforms.ID.target` | Yes | Explicit compilation target, `host-tuple` or custom JSON target argument |
| `platforms.ID.chip` | Yes | probe-rs chip name used by hardware commands and VS Code |
| `firmwares.ID.description` | No | Label shown in firmware lists and the selector |
| `firmwares.ID.platform` | Yes | ID of a platform in the same registry |
| `firmwares.ID.package` | Yes | Firmware package name in the discovered Cargo workspace |
| `firmwares.ID.bin` | No | Binary target name; omit only if the package declares exactly one binary |
| `platforms.ID.working-dir`, `firmwares.ID.working-dir` | No | Cargo invocation directory; firmware overrides platform, default `"."` beside `polyfw.toml` |
| `platforms.ID.build-dir`, `firmwares.ID.build-dir` | No | Intermediate/cache directory override; requires Cargo 1.91+ when explicitly supplied |
| `platforms.ID.target-dir`, `firmwares.ID.target-dir` | No | Final-output directory override |
| `config.local-dependencies` | No | Directory globs selecting reachable path dependencies for checks; default `["./**"]` |
| `config.vscode.enabled` | No | Manage the entire `.vscode/launch.json` on selection save/clear; default `true` |
| `config.command-overrides` | No | [Map hardware commands](#override-hardware-commands) to project commands |

For an explicit binary, add `bin = "led-demo"` to `[firmwares.led-demo]`. Without `bin`, polyfw
infers the sole binary for ELF lookup but leaves Cargo's default build targets intact.
It counts all declared binaries, including feature-gated targets, independently of `default-run`.

Descriptions are independent: omitting a firmware description does not inherit its platform's.
Omitted descriptions stay absent; supplied strings, including empty or whitespace-only strings,
are preserved.

Directory fields inherit independently. Firmware values override Platform values. Omitting
`working-dir` at both levels uses `"."` beside `polyfw.toml`; an explicit empty or whitespace-only
directory is an error. Omitting `build-dir` and `target-dir` at both levels preserves Cargo's native
directory configuration, environment and defaults. All three relative directory values start
beside `polyfw.toml`, even when inherited; `working-dir` does not rebase either output directory.
Absolute paths and `..` can refer outside the polyfw project. The working directory must exist;
Cargo manages creation of output directories.

A Platform is independent of workspace ownership. Cargo fingerprints account for toolchains, flags,
features and dependencies even when firmwares share a platform. Share `build-dir` to reuse
compatible intermediates and choose distinct `target-dir` values when final images must coexist.
Cargo can replace a shared final filename in a later build. polyfw uses Cargo's public artifact
layout to find the final images. See the [shared image check](usage.md#flash-and-monitor) for
flashing and debugging.

The `#:schema` URL pins the release named by `config-version`, including patch and prerelease
suffixes: for example, `0.2.0-rc.1` uses `v0.2.0-rc.1`. A newer compatible CLI can operate on
the project without changing the declarations or Schema URL. See
[configuration compatibility](#configuration-compatibility) for the runtime check.
Keep the fixed tag instead of `main` or `latest` so later releases cannot change its editor rules.

For offline use or a development build, generate a local schema using the executable
corresponding to the declared configuration contract:

```sh
plfw schema --output polyfw.schema.json
```

Then replace the remote directive in `polyfw.toml` with:

```toml
#:schema ./polyfw.schema.json
```

Regenerate the local file when changing the configuration contract. `schema` emits the running
executable's own model, even if a project declares an older contract; it does not select a
historical schema. The command works without a project,
Rust installation or network access. Its `$id` is the same versioned URL as the released file;
`$schema` identifies the JSON Schema Draft 7 dialect, independently of the software version.

Source builds use the version declared in `Cargo.toml`, without a Git or development suffix.
A future tag's URL is unavailable until the tag is pushed. While developing changes under an
unchanged version, its existing tag still serves the released schema; use the generated local
file to match the development executable.

The schema checks configuration structure. polyfw also validates Cargo workspace membership and
targets for the registrations in the [command's Cargo scope](usage.md#cargo-workspace-resolution).

The consuming project's root `.gitignore` should cover Cargo's default build output and the
generated VS Code launch configuration.

```gitignore
/target/
/.vscode/launch.json
/polyfw.local.toml
```

The `*` pattern also ignores `.polyfw-state/.gitignore` itself. To share the state ignore rule with
every clone, add `/.polyfw-state/` to the project's root `.gitignore` and commit that entry.

Then inspect the registry and run the first checks:

```sh
plfw info
plfw info --firmware led-demo
plfw info --firmware buzzer-demo
plfw select led-demo --release
plfw verify --all-firmwares
plfw build --all-firmwares --release
```

Connect the firmware before running `plfw flash`. See [hardware commands](usage.md#flash-and-monitor)
for probe selection and image freshness.

## Local overrides

Create an optional `polyfw.local.toml` beside `polyfw.toml` for settings specific to your machine.
In existing projects, add `/polyfw.local.toml` to the root `.gitignore` before creating the file.
Only `init` edits ignore rules. Local overrides require polyfw 0.7.0 or newer. Earlier CLIs
ignore this file. To get completion in an editor, run
`plfw schema --local --output polyfw.local.schema.json` and use the directive below.

```toml
#:schema ./polyfw.local.schema.json

[config.vscode]
enabled = false

[firmwares.led-demo]
target-dir = "/tmp/firmware-demos/led-demo"
```

polyfw first validates the shared file independently, then recursively merges tables and
validates the result. Each local scalar or array replaces the entire corresponding value.
Use `[]` to clear an array. Omitted keys retain their values. Local settings can change fields
of registered platforms and firmwares. Only the shared file can declare versions or add or
remove platform and firmware IDs.

Use [`--no-local`](usage.md#choose-a-project) to reproduce the shared configuration, including
when the local file is invalid. Both configurations use the same saved selection.

## Project commands

Define a tool once under `[commands.NAME]` and [run it by name or alias](usage.md#run-a-project-command).
Command names and aliases follow the firmware ID naming rules and belong to the whole project.
Every name and alias must be unique across project commands, including within one command.
An alias refers to the same command with the same arguments and selection policy.
Each command starts a program or runs a [sequence of project commands](#chain-project-commands).
Review commands in both configuration files before running them.

Project commands and variables require polyfw 0.7.0 or newer. Set both
[`config-version` and `min-polyfw-version`](#configuration-compatibility) to at least `"0.7.0"`
and update the [schema URL](#register-the-firmware-targets) to match `config-version`.

For example, append the following tables to the [two-firmware configuration](#register-the-firmware-targets).
The flash commands target an STM32H723 board. Adapt the target and probe settings to your board.

```toml
[vars]
probe-interface = "interface/cmsis-dap.cfg"

[platforms.demo-board.vars]
openocd-target = "target/stm32h7x.cfg"
pyocd-target = "stm32h723xx"

[commands.size]
alias = "sz"
description = "Show the selected image size"
program = "arm-none-eabi-size"
args = ["${elf}"]

[commands.flash-openocd]
alias = ["fo", "ocd"]
description = "Program, verify and reset with OpenOCD"
allow-selection-args = true
program = "openocd"
args = [
    "-f", "${vars.probe-interface}",
    "-c", "transport select swd",
    "-f", "${platform.vars.openocd-target}",
    "-c", "program [env PLFW_ELF] verify reset exit",
]
env.PLFW_ELF = "${elf}"

[commands.flash-pyocd]
alias = "fp"
description = "Program with pyOCD"
allow-selection-args = true
program = "pyocd"
args = [
    "load", "--format", "elf", "--no-wait",
    "--target", "${platform.vars.pyocd-target}", "${elf}",
]
```

The OpenOCD example passes the path through an environment variable so the Tcl command stays
constant even for paths with spaces. The pyOCD example explicitly selects ELF for Cargo binaries
that lack a file extension. These tools control their own erase, verification and reset behavior.
The pyOCD `load` example requests no separate post-write verification. To make one of these
commands the default for `plfw flash`, [configure an explicit override](#override-hardware-commands).

| Field | Meaning |
| --- | --- |
| `program` | Executable, required unless using `steps`. A bare name uses `PATH`. Relative paths such as `./tools/pack` start at the project root. |
| `steps` | Non-empty array of project command names to run in order. Mutually exclusive with `program`, `args`, `env` and `working-dir`. |
| `pre` | One project command name or an array of names to run before the program or steps. |
| `post` | One project command name or an array of names to run after the program or steps succeed. |
| `alias` | Optional string or array of strings. Each alias is a single command name. |
| `args` | Array of argument strings, empty by default. Each entry remains a single argument after expansion. |
| `env` | Additional or replacement environment variables with string values. |
| `working-dir` | Existing directory for the child. Defaults to the project root. Relative values start there, independently of `program`. |
| `description` | Optional text for `plfw exec --list`. |
| `allow-selection-args` | Defaults to `false`. Set to `true` to enable single-firmware overrides, profile options, `--select` and interactive picking. |

`program`, each `args` entry, each `env` value and `working-dir` accept templates. Combine variables
with literal text, for example `${project.root}/out/${firmware.id}-${profile}.bin`. polyfw expands
each template once. Write `$${elf}` for the literal `${elf}`. Missing and unknown variables fail
when preparing that command. Other commands remain usable. Expansion performs no shell quoting,
environment lookup, expression evaluation or recursive substitution.

| Variable | Value |
| --- | --- |
| `${project.root}` | Absolute project root |
| `${firmware.id}`, `${firmware.package}` | Selected firmware ID and declared Cargo package |
| `${firmware.bin}` | Binary name resolved by Cargo, including an inferred name |
| `${platform.id}`, `${platform.chip}`, `${platform.target}` | Selected platform ID, chip and declared target, preserving values such as `host-tuple` |
| `${profile}` | Effective profile name, defaulting to `dev` |
| `${working-dir}` | Absolute Cargo working directory inherited by the firmware |
| `${target-dir}` | Effective absolute Cargo output directory, before target and profile subdirectories |
| `${elf}` | Absolute path to an existing image that passed the [shared image check](usage.md#flash-and-monitor) |
| `${elf-path}` | Expected absolute image path, even when absent. Skips the image conflict check for this lookup. |
| `${vars.KEY}` | String from `[vars]` |
| `${platform.vars.KEY}`, `${firmware.vars.KEY}` | String from `[platforms.ID.vars]` or `[firmwares.ID.vars]` respectively |

Use [local overrides](#local-overrides) to change a tool path, add variables in any of the three
namespaces or define private commands. For example, this `polyfw.local.toml` keeps the shared
OpenOCD arguments, replaces both aliases with `burn` and adds a private image conversion
command. Omit `alias` to inherit all shared aliases or set `alias = []` to clear them.
The primary name `flash-openocd` remains available in all three cases.

```toml
[commands.flash-openocd]
alias = "burn"
program = "/opt/openocd/bin/openocd"

[commands.bin]
program = "arm-none-eabi-objcopy"
args = ["-O", "binary", "${elf}", "${elf}.bin"]
```

A command defined only in the local file must include `program` or `steps`. The local schema allows
partial commands because it cannot know which names already exist. polyfw checks the merged definitions.

### Chain project commands

The `pre`, `post` and `steps` fields require polyfw 0.8.0 or newer. Set both
[version declarations](#configuration-compatibility) to at least `"0.8.0"` and update the
[schema URL](#register-the-firmware-targets) to match `config-version`.

For example, add these commands alongside the [OpenOCD and size commands](#project-commands)
above. Put the desired `plfw` executable on `PATH` for the build step.

```toml
[commands.build-fw]
program = "plfw"
args = ["build", "${firmware.id}", "--profile", "${profile}"]

[commands.deploy]
alias = "dp"
description = "Build, program and report firmware size"
allow-selection-args = true
pre = "build-fw"
steps = ["flash-openocd"]
post = "size"
```

`plfw dp led-demo -r` runs `build-fw`, `flash-openocd` and `size` in order with the same
firmware and profile. You can also set `pre` and `post` directly on a command with a `program`.
Each reference runs the entire named command, including its own `pre` and `post`. Repeated
references run each time. A failure stops the sequence, including any pending `post` commands.
The `plfw` executable in `build-fw` opens the project independently. If the child should ignore
local overrides, include `--no-local` in its arguments.

Use primary names from `[commands]` in all three fields. Aliases, built-in commands, templates
and shell expressions cannot serve as references. Configuration loading rejects missing names
and cycles in the shared file and again after applying [local overrides](#local-overrides).
Define any local-only references in the local file. Each override replaces the entire field.
Use `pre = []` or `post = []` to clear a list. A local override cannot switch a shared command
between `program` and `steps` because the original field would remain in the merged command.

### Override hardware commands

The `config.command-overrides` table requires polyfw 0.8.0 or newer. Set both
[version declarations](#configuration-compatibility) to at least `"0.8.0"` and update the
[schema URL](#register-the-firmware-targets) to match `config-version`.

Map `flash`, `attach`, `run` or `reset` to the primary name of a [project command](#project-commands).
For example, add this table to `polyfw.toml` alongside the OpenOCD and pyOCD definitions above.

```toml
[config.command-overrides]
flash = "flash-openocd"
```

To use pyOCD on one machine, put this table in `polyfw.local.toml`.

```toml
[config.command-overrides]
flash = "flash-pyocd"
```

Set `flash = false` to restore the built-in command. Omitting a local key keeps the shared
setting. Each key is independent. A mapping can point to a program or a [sequence](#chain-project-commands),
including a project command with the same name, such as `flash = "flash"` for `[commands.flash]`.
Only primary names are valid on either side. The shared file must resolve its own references
before [local overrides](#local-overrides) are applied.

The target controls selection arguments and image checks. Use `allow-selection-args = true`
to accept a firmware and profile, and use `${elf}` in the step that needs an existing image.
See [Usage](usage.md#use-a-hardware-command-override) for aliases, arguments and how to
call the built-in command from a wrapper.

## Configuration compatibility

Both top-level version declarations are required, even when the optional `config` tables are
omitted. Use complete SemVer release versions, including any prerelease suffix, rather than
version ranges. `config-version` names the CLI release whose configuration contract the file
follows; it is neither the firmware package version nor the last CLI that ran on the project.
`min-polyfw-version` is the oldest CLI expected to interpret and execute the configuration
correctly. Neither declaration changes merely because the operating CLI is upgraded.

The oldest supported configuration is `0.3.0`. For new projects, `plfw init` recommends a
minimum CLI of `0.8.0` so that command sequences and hardware overrides work as documented.
Existing projects can keep their declarations until they adopt a newer capability.
Each CLI compares version precedence, ignoring build metadata, and requires all three conditions:

```text
min-polyfw-version <= config-version
CLI.oldest-supported-config-version <= config-version
min-polyfw-version <= CLI.version
```

A newer CLI can read an older configuration while that contract remains supported. An older CLI
can also read a newer contract when the file's minimum CLI allows it and the remaining content
passes validation. For example, a file with `config-version = "0.7.0"` and
`min-polyfw-version = "0.3.0"` works with CLI `0.3.0` when it uses only behavior that CLI
understands. A version declaration does not make unknown fields or invalid values acceptable.

Missing declarations, invalid versions, inconsistent declarations and incompatible versions
stop every command that loads project configuration, before Cargo, state writes or hardware
actions. Errors identify the file and relevant versions. Select a compatible CLI or manually
migrate the configuration; changing a version string alone does not migrate its contents.
There is no automatic migration, bypass or inferred version for existing files. Help, version,
`schema` and `probes` keep their [project-free behavior](usage.md#choose-a-project).

When migrating from 0.2.0, remove `check-platform` from each platform and firmware that sets it.
Move each platform's `cpu` to a `-Ctarget-cpu=…` argument in the corresponding Cargo target's
rustflags, or reuse the existing argument when the project's Cargo configuration already declares
it. Remove `cpu` from `polyfw.toml`, set both version declarations to `"0.3.0"` and update the
Schema directive to the matching release. See
[firmware target configuration](#configure-the-firmware-target) for the flag precedence.

For an existing file without declarations, review its fields and their meanings against the
chosen release's guide, then add both declarations at the file's top level and align the editor
Schema URL. Earlier CLI implementations that reject these fields cannot operate on the new
configuration.

Compatibility is maintained according to the change:

| Change | Required action |
| --- | --- |
| No configuration contract change | Keep the compatibility baselines and existing declarations unchanged |
| Adopt a new field or capability | Update the file's contract version and minimum CLI to releases that support it; newer CLIs retain their configuration floor while old files still work |
| Old fields, meanings or default behavior cannot be preserved | The CLI raises its configuration floor; the release also raises the recommended minimum CLI if older CLIs cannot correctly execute the new contract |

Each release provides conservative authoring guidance. polyfw does not infer minimum versions
per field. Older contracts are retained only while the current implementation preserves their
meaning; support is dropped when it would require legacy aliases, old-default branches or
historical parsers. No release promises permanent forward or backward compatibility.

## Select local dependencies for checks

`config.local-dependencies` filters reachable Cargo path packages for `fmt`, `lint`, `test`,
`verify` and detailed `info` output. It matches the canonical directory containing each package's
`Cargo.toml`. Patterns are a union; relative patterns start at the directory holding `polyfw.toml`.

```toml
[config]
local-dependencies = ["./**", "../common/**"]
```

| Pattern | Matching package directories |
| --- | --- |
| `"shared"` | Only `shared` itself |
| `"shared/*"` | Immediate children, such as `shared/control` |
| `"shared/**"` | `shared` and descendants at any depth |
| `"../common/**"` | A sibling directory and its descendants |

`*` and `?` stay within one directory component; `**` spans zero or more complete components.
Character classes such as `[ab]` and `[!ab]` are supported. Matching is case-sensitive and includes
hidden directories. `.` and trailing separators are normalized; `..` must precede the first
wildcard. Existing literal prefixes are canonicalized, so a symlink outside the project is not
covered by the default pattern. Include its physical directory explicitly when needed.

The selected firmware is always checked. An empty array selects no dependency packages; valid
unmatched patterns select nothing, while malformed patterns fail before Cargo runs. Registry and
Git dependencies are excluded. The globs do not scan directories, and traversal continues through
excluded packages. They select polyfw's checks; Cargo still builds whatever dependencies those
packages require. See [check planning](design.md#check-planning) for host and MCU classification.

In this example, `plfw verify led-demo` checks the LED package; sharing a workspace does not
make `buzzer-demo` its dependency. Use `plfw verify --all-firmwares` to check both firmware packages.

## Add firmware and platforms

Add a `firmwares.ID` table for each selectable program/platform binding. Different firmware IDs
may refer to the same package and binary; a firmware always references exactly one Platform.
A Platform can describe a board model or MCU type and serve firmware in different workspaces.
Override `working-dir` on a firmware to select another Cargo configuration/toolchain context.
Cargo supplies workspace ownership; membership does not require physical containment.

Run `plfw info`, `plfw verify --all-firmwares` and `plfw build --all-firmwares --release`
after changing the registry. The polyfw project root need not be a Cargo workspace or Git repository.

Migrating from 0.1 requires replacing `bsps`/`boards` with `platforms`/`firmwares`, moving workspace
selection to `working-dir`, and declaring a target and chip. Review directory defaults and update both
version declarations. Replace saved selection with `plfw select FIRMWARE` or clear it using
`plfw select --clear`. Old configuration, CLI, JSON and saved-state aliases are not retained.

## Choose who manages VS Code configuration

By default, saving a selection replaces the entire `.vscode/launch.json`, and clearing the
selection deletes it. For a project with a manually maintained launch file, opt out before saving:

```toml
[config.vscode]
enabled = false
```

With generation disabled, saving and clearing touch only selection state. Existing editor files
remain as they are, including a launch file generated before the option was disabled.
See [VS Code debugging](usage.md#debug-with-vs-code) for the generated sessions.

## Optional just wrappers

Projects can expose familiar recipes while keeping polyfw installed separately:

```just
[private]
_polyfw *args:
    plfw --project-root "{{justfile_directory()}}" {{args}}

build *args:
    just _polyfw build {{args}}
```

The absolute project root makes the wrapper independent of the caller's working directory.
Forward other recipes in the same way. A later explicit `--project-root` overrides an earlier
value if the caller needs to operate on another project.
