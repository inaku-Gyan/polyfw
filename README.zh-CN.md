<h1 align="center">polyfw</h1>
<p align="center">构建、检查、烧录嵌入式 Rust 固件并查看日志的命令行工具。</p>
<p align="center">
  <a href="https://crates.io/crates/polyfw"><img alt="crates.io 版本" src="https://img.shields.io/crates/v/polyfw"></a>
  <a href="https://github.com/inaku-Gyan/polyfw/actions/workflows/ci.yml"><img alt="CI 状态" src="https://github.com/inaku-Gyan/polyfw/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://app.codecov.io/gh/inaku-Gyan/polyfw"><img alt="代码覆盖率" src="https://codecov.io/gh/inaku-Gyan/polyfw/branch/main/graph/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT 许可证" src="https://img.shields.io/badge/license-MIT-blue"></a>
</p>

<p align="center"><a href="README.md">English</a> · 简体中文</p>

- [功能](#功能)
- [快速上手](#快速上手)
- [安装](#安装)
- [作为 Rust 依赖使用](#作为-rust-依赖使用)
- [文档](#文档)

## 功能

- 通过**固件注册表**将可选固件关联到平台。平台指定编译目标和调试探针使用的芯片型号，支持配置 Cargo 的工作目录和产物目录。
- **跨工作区检查**覆盖固件及其可达的本地依赖，包括格式检查、面向 MCU 和主机的 Clippy 检查，以及主机测试。
- 可以**保存固件与构建 profile 的选择**，并查看解析后的 ELF 路径。
- 通过名称或别名直接运行[项目命令](docs/usage.md#run-a-project-command)，将选中固件的 ELF 传给 OpenOCD、pyOCD 等工具，并在[本地配置](docs/configuration.md#local-overrides)中覆盖工具路径。
- 通过 probe-rs **烧录并读取日志**，还可以生成 VS Code 调试配置。

Cargo 管理工作区成员、配置合并、编译器参数、依赖和构建 profile。polyfw 协调固件开发流程。

## 快速上手

在现有固件项目中初始化配置。

```sh
plfw init
```

根据项目的工作区、芯片和固件包编辑生成的配置。参见[配置初始化](docs/configuration.md#initialize-a-configuration)。

在项目目录下查看可用的固件目标，选择一个进行构建和运行。

```sh
plfw info                            # 查看固件目标、已保存的选择和 ELF 状态

plfw select                          # 交互选择固件并保存选择
plfw build                           # 构建所选固件的 ELF
plfw flash                           # 烧录所选固件的 ELF 后退出

plfw select led-demo --release       # 或保存指定的固件和 release profile
plfw build                           # 按 release profile 构建
plfw run                             # 烧录所选固件的 ELF 并读取 RTT 日志

plfw build buzzer-demo               # 或临时指定要构建的固件
plfw flash buzzer-demo

plfw fmt                             # 就地格式化所选固件的源码
plfw lint                            # 运行面向 MCU 和主机的 Clippy 检查
```

修改源码后请重新构建。用 `plfw attach` 查看板上正在运行的固件日志，所用的 ELF 须与板上的程序一致。

`plfw verify --all-firmwares` 对所有已注册固件执行格式检查、Clippy 检查和测试。

在项目目录之外运行时，使用 `--project-root` 指定项目根目录。

```sh
plfw --project-root /path/to/your/project info
```

用 `plfw help build` 查看子命令帮助，完整流程见[使用指南](docs/usage.md)。

## 安装

安装**预编译二进制**可使用 [cargo-binstall](https://github.com/cargo-bins/cargo-binstall)。

```sh
cargo binstall polyfw
```

使用 Cargo **从源码安装**。

```sh
cargo install polyfw --locked
```

发布归档适用于 Linux GNU 和 macOS 的 x86_64、aarch64，以及 Windows x86_64 MSVC。[下载发布归档](https://github.com/inaku-Gyan/polyfw/releases)

归档包含可执行文件、README、变更日志、MIT 许可证和文档。对照 `SHA256SUMS` 验证归档，解压后将可执行文件放到 `PATH` 所列的目录中。构建与测试环境见[发布资产与构建目标](docs/releasing.md#assets-and-build-targets)。

运行 `plfw --version` 验证安装。

<details>
<summary>安装预发布版本</summary>

显式指定已发布的预发布版本。

```sh
cargo binstall polyfw --version 0.2.0-rc.1
# 或者从源码安装
cargo install polyfw --locked --version 0.2.0-rc.1
```

</details>

<details>
<summary>从本地开发版本安装</summary>

在 polyfw 仓库根目录运行。

```sh
cargo install --path . --locked
plfw --version
```

</details>

固件操作需要 Cargo、rustup，以及固件项目要求的工具链、编译目标、rustfmt 和 Clippy。内置硬件命令需要在 `PATH` 中提供 [probe-rs](https://probe.rs/docs/getting-started/installation/)。也可以[覆盖硬件命令](docs/configuration.md#override-hardware-commands)，使用 OpenOCD 或 pyOCD 等工具。

## 作为 Rust 依赖使用

主机程序可以查询项目、管理已保存的固件选择，并通过 Cargo 执行构建和检查。在依赖声明中设置 `default-features = false` 来禁用 CLI feature。

```toml
[dependencies]
polyfw = { version = "0.7", default-features = false }
```

以下示例使用 `release` profile 构建名为 `hello` 的固件。

```rust
use polyfw::{Check, Options, OutputMode, Profile, Project};

fn main() -> polyfw::Result<()> {
    let project = match std::env::args_os().nth(1) {
        Some(root) => Project::open(root)?,
        None => Project::discover(".")?,
    };
    println!("Project: {}", project.root().display());

    for (id, platform) in project.platforms() {
        println!("Platform {id}: {}", platform.target);
    }
    for firmware in project.firmwares() {
        println!("Firmware {} on {}", firmware.id, firmware.platform);
    }
    if let Some(saved) = project.saved_selection()? {
        let profile = saved.profile.as_ref().map_or("default", Profile::name);
        println!("Saved selection: {} ({profile})", saved.firmware);
    }

    let firmware = "hello";
    let profile: Profile = "release".parse()?;
    let output = OutputMode::Inherit;
    project.check(Check::Test, firmware.into(), Options::new(output))?;
    let report = project.build(firmware.into(), Some(&profile), Options::new(output))?;
    for artifact in report.artifacts {
        println!("ELF {} (present: {})", artifact.path.display(), artifact.exists);
    }
    Ok(())
}
```

项目加载、固件选择和子进程行为见 [Rust 库接口](docs/design.md#rust-library)。

## 文档

| 任务 | 指南 |
| --- | --- |
| 配置固件、平台、检查范围和编辑器配置生成 | [项目配置](docs/configuration.md) |
| 选择、构建、测试、烧录和调试固件，以及排查问题 | [使用指南](docs/usage.md) |
| 查看用于集成测试的 ARM 示例项目 | [示例](https://github.com/inaku-Gyan/polyfw/tree/main/demos) |
| 了解校验、依赖范围和状态管理 | [设计](docs/design.md) |
| 开发 polyfw 并运行检查 | [开发指南](docs/development.md) |
| 查看各版本的变更 | [变更日志](CHANGELOG.md) |
| 准备并发布新版本 | [发布指南](docs/releasing.md) |

这些指南随 Cargo 源码包和二进制归档分发，相对链接可离线打开对应版本的文档。CLI 的 `--help` 和 `schema` 输出也对应已安装的版本。

本项目采用 [MIT 许可证](LICENSE)。
