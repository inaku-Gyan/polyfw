# NUCLEO-F401RE Embassy blinky

The `embassy-blinky` firmware uses Embassy's executor and timer to toggle the green user LED
(LD2 on PA5) every 500 ms. [Firmware source](src/main.rs) ·
[ST Nucleo-64 user manual](https://www.st.com/resource/en/user_manual/dm00105823.pdf)

The firmware package builds without a `build.rs`. Its target-specific Cargo configuration
passes `-Tlink.x` to the linker. `cortex-m-rt` supplies `link.x`, and the `memory-x` feature of
`embassy-stm32` supplies the STM32F401RE flash and RAM layout through its own build script.
[Cargo configuration](.cargo/config.toml) · [Cargo features](Cargo.toml) ·
[Embassy STM32 feature documentation](https://docs.embassy.dev/embassy-stm32/0.6.0/stm32f401re/index.html#feature-flags)

## Source layout

`main.rs` starts the executor and provides the MCU panic handler. The library's `blink` module
contains the timing function shared by the firmware and the host test. A single
`#[cfg(target_os = "none")]` on the `board` module gates the GPIO setup and LED loop. With
`test = false` on the binary, `plfw test` runs the package's library unit test on the host.
[MCU entry point](src/main.rs) · [Library modules](src/lib.rs) · [Cargo targets](Cargo.toml)

## Edit in VS Code

Open `demos/embassy` as a folder in VS Code. The workspace settings omit `--all-targets` from
rust-analyzer's save-time Cargo check so it checks the library and firmware for the MCU. Use
`plfw test` below to run the library's unit test on the host. [Workspace settings](.vscode/settings.json)

## Verify and build

Run from the repository root using the development CLI.

```sh
just run --project-root demos/embassy test embassy-blinky
just run --project-root demos/embassy verify embassy-blinky
just run --project-root demos/embassy build embassy-blinky --release
just run --project-root demos/embassy info --json
```

The host unit test advances Embassy's mock clock to 499 ms and then to 500 ms. It checks that the
same async blink function used by the firmware waits until the deadline and calls the LED toggle
callback once.
[Blink module](src/blink.rs)

Connect the board's ST-LINK USB port and use probe-rs to flash the resulting image.
[Flash and monitor](../../docs/usage.md#flash-and-monitor)

```sh
just run --project-root demos/embassy flash embassy-blinky --release
```

Run the host test and ELF checks in isolation with `just test-demos embassy --nocapture`.
[Demo project tests](../../docs/development.md#maintain-the-examples)
