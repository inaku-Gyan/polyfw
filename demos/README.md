# Demos

| Project | Characteristics |
| --- | --- |
| [minimal](minimal/README.md) | NUCLEO-F401RE LED blink with one `main.rs` for the MCU binary and its host unit test. |
| [embassy](embassy/README.md) | Async LED blink on NUCLEO-F401RE with an MCU-only `main.rs`, host-tested library modules and no firmware `build.rs`. |
| [multi-firmware](multi-firmware/README.md) | Two firmwares with a shared build directory, separate ELFs and a debugger profile in one workspace. |
| [multi-workspace](multi-workspace/README.md) | Buzzer, screen and two LED firmwares across three workspaces, with shared libraries and a two-bin LED package. |

## Common commands

Run from the repository root. Set `project` to one of the directories listed above.

```sh
project=demos/minimal
just run --project-root "$project" info
just run --project-root "$project" test --all-firmwares
just run --project-root "$project" verify --all-firmwares
just run --project-root "$project" build --all-firmwares --release
```

## Guides

- [Usage](../docs/usage.md)
- [Project configuration](../docs/configuration.md)
- [Development and demo project tests](../docs/development.md#maintain-the-examples)
