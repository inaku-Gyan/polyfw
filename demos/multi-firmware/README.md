# Multiple firmware example

One Cargo workspace with two firmware packages sharing the `common` library for MCU builds.

## Layout

```text
multi-firmware/
├── Cargo.toml
├── polyfw.toml
├── .cargo/config.toml
├── memory.x
├── common/
├── simulator/
└── firmwares/
    ├── led-demo/
    └── buzzer-demo/
```

## Platform and firmwares

[polyfw.toml](polyfw.toml) defines the `dm-mc02` platform for DM-MC02
(`cortex-m7`, `STM32H723VGTx`). Both `led-demo` and `buzzer-demo` use this platform;
their firmware IDs match their package and binary names.

## Build and debug

The two firmwares share `target/build/dm-mc02` for intermediate artifacts. Each keeps its ELF
under `target/firmware/<firmware-id>`. The `release-debug` profile inherits Cargo's release
settings and includes debug information. [Directory settings](../../docs/configuration.md#register-the-firmware-targets)

Run these commands from the repository root.

```sh
project=demos/multi-firmware
just run --project-root "$project" select led-demo --profile release-debug
just run --project-root "$project" build
just run --project-root "$project" build buzzer-demo
just run --project-root "$project" info --json=2
```

Both builds use the saved `release-debug` profile. The one-time `buzzer-demo` build keeps
`led-demo` selected. The JSON report lists both images with `exists: true` under `release-debug`.

Open `demos/multi-firmware` as the VS Code folder. Select `Launch led-demo (release-debug)` or
`Attach led-demo (release-debug)` from the debugger menu. With probe-rs installed and the DM-MC02
connected, `just run --project-root "$project" flash` uses the same selected ELF.
[VS Code debugging](../../docs/usage.md#debug-with-vs-code) · [Flash and monitor](../../docs/usage.md#flash-and-monitor)

## Check target-specific dependencies

The LED firmware uses `common` on `thumbv7em-none-eabihf`. Its host build uses `simulator`, which
reads a sample byte through `std::io::Read`. The buzzer firmware uses `common` in both contexts.

Run these commands from the repository root.

```sh
project=demos/multi-firmware
just run --project-root "$project" info --firmware led-demo --json=2
just run --project-root "$project" lint led-demo
just run --project-root "$project" test led-demo
```

In the LED details, `common` has `target_clippy: true` and `simulator` has `target_clippy: false`.
`lint` checks `common` for the MCU and both libraries on the host. `test` runs the host tests of
both dependencies. [Check scopes](../../docs/configuration.md#select-local-dependencies-for-checks)
