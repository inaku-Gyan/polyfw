# STM32H7 flashing speed with probe-rs and OpenOCD

Investigated 2026-12-31 with [probe-rs 0.32.0](https://github.com/probe-rs/probe-rs/releases/tag/v0.32.0),
upstream commit [`9d56e412`](https://github.com/probe-rs/probe-rs/commit/9d56e412e3e4ff44118a7ef2da6842cdcb7e8d64)
and OpenOCD 0.12.0. All board timings come from upstream reports. Local checks covered
source, loader binaries, CLI configuration and the demo ELF without flashing hardware.

For a changed STM32H743 image, the strongest evidence points to two costs. The loader
selects low flash parallelism, and the host restarts it for each 1 KiB page. The H723
loader has both properties too. For polyfw, keep verification enabled and choose the
first experiment based on how much of the firmware changes.

| Workload | First experiment |
| --- | --- |
| Known image, only want logs or a restart | Use [`plfw attach` with the matching ELF or `plfw reset`](../usage.md#flash-and-monitor). |
| Frequent identical downloads | [Enable preverification](#using-the-existing-polyfw-cli) with the installed CLI. |
| Only a few of many sectors change | [Test upstream incremental flashing](#upstream-changes) separately from the installed CLI. |
| Most sectors change | [Time OpenOCD](#reproduction-plan) with CMSIS-DAP or STM32CubeProgrammer with ST-LINK. For integrated RTT, [test a board-specific loader](#testing-a-different-loader). |

## What the reports measured

[Issue #2299](https://github.com/probe-rs/probe-rs/issues/2299) remains open. The author used
[probe-rs 0.23.0](https://github.com/probe-rs/probe-rs/issues/2299#issuecomment-2024864383)
with [double buffering](https://github.com/probe-rs/probe-rs/issues/2299#issuecomment-2024586138)
on an STM32H743VG. They reported 16.922 s for a HEX download without verification, including
512 KB erased at 71.35 KB/s and 507 KB programmed at 65.46 KB/s. Removing a 1 ms sleep raised
the reported programming rate to 81 KB/s. The sleep in
[0.23.0](https://github.com/probe-rs/probe-rs/blob/v0.23.0/probe-rs/src/flashing/flasher.rs#L745-L778)
is already absent from the [0.32.0 completion loop](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/src/flashing/flasher.rs#L1040-L1102).

The [attached OpenOCD log](https://github.com/probe-rs/probe-rs/files/14630013/OpenOCD.Test.log)
records an xPack 0.12.0 development build using CMSIS-DAPv2. Its clock starts at 10000 kHz
and the [reset-init handler](https://github.com/openocd-org/openocd/blob/v0.12.0/tcl/target/stm32h7x.cfg#L201-L204)
requests 4000 kHz before writing (lines 161 and 572). The author estimated 3.413 s for erase
and 4.406 s for programming. The log's internal timestamps put erase plus programming at
7.824 s and verification at another 0.624 s (lines 581, 10431 and 10479). These figures
do not establish an end-to-end speed ratio at a matched SWD clock.

[Issue #4861](https://github.com/probe-rs/probe-rs/issues/4861) isolates two variables on
a 3.3 V NUCLEO-H743ZI2 with ST-LINK V3E, SWD at 24 MHz and a changed 1.9 MB image.
The reporter states that readback succeeded. The reproduction command omitted `--verify`.

| probe-rs revision | Flash parallelism | Algorithm page | Reported download |
| --- | --- | --- | --- |
| 0.32.0 | ×8 | 1 KiB | 80.8 s |
| `774c6127c` | ×8 | 1 KiB | 61.2–62.5 s |
| `774c6127c` with modified algorithm | ×64 | 1 KiB | 33.8 s |
| Same modification | ×64 | 16 KiB | 21.0–21.3 s |
| Same modification | ×64 | 64 KiB | 19.9–20.0 s |

The reporter measured 19.6 s with STM32CubeProgrammer. GitHub records
[a duplicate closure](https://api.github.com/repos/probe-rs/probe-rs/issues/4861).
[The maintainer](https://github.com/probe-rs/probe-rs/issues/4861#issuecomment-7907912607)
highlighted the difficulty of maintaining and testing third-party algorithms across STM32 parts.
The table separates the host revision from the loader changes. It gives no measurement of
larger pages alone at ×8, or of an H723 board.

## Where the time goes

The [H743VG](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/targets/STM32H7_Series.yaml#L3564-L3645)
and [H743ZI](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/targets/STM32H7_Series.yaml#L4036-L4116)
use `stm32h7x_2048` for internal flash. Decoding its base64 `instructions` and comparing
the bytes with `cmp` gave the same 992-byte program in
[0.23.0](https://github.com/probe-rs/probe-rs/blob/v0.23.0/probe-rs/targets/STM32H7_Series.yaml#L11088-L11108),
[0.32.0](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/targets/STM32H7_Series.yaml#L11199-L11220)
and [upstream `9d56e412`](https://github.com/probe-rs/probe-rs/blob/9d56e412e3e4ff44118a7ef2da6842cdcb7e8d64/probe-rs/targets/STM32H7_Series.yaml#L11046-L11067).
All three specify 128 KiB sectors and 1 KiB pages.

### Sector erase

Thumb disassembly with `arm-none-eabi-objdump -D -b binary -m arm -M force-thumb`
shows bank 1 `EraseSector` clearing mask `0x7f30` in `FLASH_CR1` and leaving
[`PSIZE[5:4]`](https://github.com/STMicroelectronics/cmsis-device-h7/blob/693f8f0a37e7396b234e177f7570b818de0f45bd/Include/stm32h743xx.h#L10715-L10719)
at zero (offsets `0x184–0x1aa`). [ST defines this as ×8](https://github.com/STMicroelectronics/stm32h7xx-hal-driver/blob/1fb39da432f9f7fa0b055198c99bad4a64f65d67/Inc/stm32h7xx_hal_flash.h#L320-L328).
[OpenOCD 0.12.0](https://github.com/openocd-org/openocd/blob/v0.12.0/src/flash/nor/stm32h7x.c#L488-L506)
sets ×64 for sector erase, consistent with writes of `0x34` and `0xb4` in log lines 602–603.
[ST DS12110 Rev 11, tables 139–140](https://www.st.com/resource/en/datasheet/stm32h743vg.pdf#page=236)
lists typical 128 KiB erase times of 2 s at ×8 and 1 s at ×64. The higher setting also
increases typical current from 6.5 to 35 mA and requires 1.8–3.6 V on this part.

### Programming

Both the probe-rs loader (offsets `0x2c4`, `0x2dc`) and OpenOCD's
[fast STM32H7 loader](https://github.com/openocd-org/openocd/blob/v0.12.0/contrib/loaders/flash/stm32/stm32h7x.S#L42-L93)
write `PG` alone (`0x02`, ×8). The ×64 write in the
[C driver](https://github.com/openocd-org/openocd/blob/v0.12.0/src/flash/nor/stm32h7x.c#L684-L719)
is a fallback. OpenOCD starts a [target routine](https://github.com/openocd-org/openocd/blob/v0.12.0/src/flash/nor/stm32h7x.c#L554-L631)
and [refills a circular buffer](https://github.com/openocd-org/openocd/blob/v0.12.0/src/target/target.c#L1015-L1137)
while it runs (16 KiB plus two pointers in log line 849). probe-rs
[overlaps uploads with writes](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/src/flashing/flasher.rs#L708-L768)
but still waits for completion and [sets registers and restarts the core](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/src/flashing/flasher.rs#L956-L1019)
per page. Debug logging adds register reads to that loop.

### Verification

This probe-rs algorithm lacks `pc_verify` and `pc_read`, so 0.32.0
[reads pages back over the probe](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/src/flashing/flasher.rs#L560-L624).
OpenOCD's [`verify_image`](https://github.com/openocd-org/openocd/blob/v0.12.0/src/target/target.c#L3868-L3905)
first compares checksums, using a [target-side CRC routine](https://github.com/openocd-org/openocd/blob/v0.12.0/src/target/armv7m.c#L879-L924)
when possible. A checksum mismatch triggers a byte comparison.

## Relevance to the H723 demo

The [DM-MC02 example](../../demos/multi-firmware/polyfw.toml) selects
[`STM32H723VGTx`](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/targets/STM32H7_Series.yaml#L86-L149).
Its [`stm32h72x-73x_1024` loader](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/targets/STM32H7_Series.yaml#L10948-L10969)
uses 128 KiB sectors and 1 KiB pages. Thumb disassembly shows ×8 on sector erase
(`0xc4–0xe6`) and programming (`0x162–0x16e`), consistent with the
[H723 loader source](https://github.com/Open-CMSIS-Pack/STM32H7xx_DFP/blob/v4.1.3/CMSIS/Flash/STM32H723x/FlashPrg.c#L217-L291)
and [ST RM0468](https://www.st.com/resource/en/reference_manual/dm00603761.pdf#page=165).
The two loaders have different instruction layouts. H743 patch offsets do not apply to H723.

For each part, the decoded 0.32.0 instructions matched the
[upstream H7 definitions](https://github.com/probe-rs/probe-rs/blob/9d56e412e3e4ff44118a7ef2da6842cdcb7e8d64/probe-rs/targets/STM32H7_Series.yaml#L10795-L10816)
and the corresponding Keil 4.1.3 [H723](https://github.com/Open-CMSIS-Pack/STM32H7xx_DFP/blob/v4.1.3/CMSIS/Flash/STM32H72x-73x_1024.FLM)
or [H743](https://github.com/Open-CMSIS-Pack/STM32H7xx_DFP/blob/v4.1.3/CMSIS/Flash/STM32H7x_2048.FLM)
binary byte for byte. We compared the `PrgCode` and `PrgData` sections extracted with
`arm-none-eabi-objcopy -j PrgCode -j PrgData -O binary`. Updating just the pack to 4.1.3
would keep the same code.

On a local `plfw build led-demo --release` in a copy of the example, `arm-none-eabi-readelf -l`
showed two contiguous flash segments at `0x08000000` and `0x08000400` totaling 1,172 bytes.
That covers [two loader pages in one sector](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/src/flashing/builder.rs#L269-L353).
A larger page saves only one call here. Any change requiring that sector still incurs an
erase. Use a representative multi-sector firmware for throughput tests.

## Using the existing polyfw CLI

[polyfw](../../src/cli/probe.rs#L102-L141) runs `probe-rs download --verify --reset` for
`flash` and `probe-rs run --verify` for `run`. [0.32.0 `--preverify`](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs-tools/src/bin/probe-rs/util/cli.rs#L418-L509)
skips a matching image. A mismatch incurs the usual download plus the preliminary check.
To try this only on selected invocations, add a [named preset](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs-tools/src/bin/probe-rs/main.rs#L660-L703)
in [`.probe-rs.toml`](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs-tools/src/bin/probe-rs/main.rs#L761-L790)
beside the consuming project's `polyfw.toml`.

```toml
[presets.reuse]
preverify = true
```

Select it through [`PROBE_RS_CONFIG_PRESET`](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs-tools/src/bin/probe-rs/main.rs#L100-L108).
For example, the following command may flash and reset a connected DM-MC02.

```sh
PROBE_RS_CONFIG_PRESET=reuse plfw flash led-demo --release
```

The same preset applies to `plfw run`. We checked preset loading in both subprocesses
by adding a deliberately missing chip description to a test preset. Both reported that
path before probe selection. [Generated VS Code launches](../../src/project/vscode.rs#L19-L49)
have their own flashing settings.

For a verified external download, use the [OpenOCD command example](../configuration.md#project-commands)
with [`plfw exec`](../usage.md#run-a-project-command), or obtain the matching ELF from
[`plfw info --firmware led-demo --json=2`](../usage.md#use-plfw-in-scripts-and-ci).
Once the external tool releases the probe, `plfw attach led-demo --release` can
[monitor a running release image](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs-tools/src/bin/probe-rs/cmd/attach.rs#L22-L56)
if that firmware supports RTT. The gap between reset and attach can lose early logs.
Keep `plfw run` for tests that need startup events. When automating external flashing,
preserve the [existing ELF checks](../usage.md#flash-and-monitor).

## Upstream changes

Test the development binary separately. [PR #4204](https://github.com/probe-rs/probe-rs/pull/4204)
removed `download --reset`, which this version of `plfw flash` passes. Upstream
[`download --start`](https://github.com/probe-rs/probe-rs/blob/9d56e412e3e4ff44118a7ef2da6842cdcb7e8d64/probe-rs-tools/src/bin/probe-rs/cmd/download.rs#L24-L50)
starts the firmware and resets only when needed.

- [PRs #4558](https://github.com/probe-rs/probe-rs/pull/4558) and
  [#4559](https://github.com/probe-rs/probe-rs/pull/4559) let `--preverify` skip matching
  erase sectors during ordinary downloads. The two loaders above lack a fast compare routine.
  With default settings, [readback](https://github.com/probe-rs/probe-rs/blob/9d56e412e3e4ff44118a7ef2da6842cdcb7e8d64/probe-rs/src/flashing/compare/mod.rs#L114-L142)
  can cover a whole 128 KiB sector even for a short image. Measure this overhead.
- [PR #4407](https://github.com/probe-rs/probe-rs/pull/4407) batches Cortex-M register writes
  and avoids an unnecessary step after writing the program counter. [PR #4331](https://github.com/probe-rs/probe-rs/pull/4331)
  overlaps CMSIS-DAP block requests on probes with enough packet buffers. Compare
  [0.32.0](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/src/probe/cmsisdap/mod.rs#L1132-L1193)
  with [upstream](https://github.com/probe-rs/probe-rs/blob/9d56e412e3e4ff44118a7ef2da6842cdcb7e8d64/probe-rs/src/probe/cmsisdap/cmsis_swd.rs#L432-L477).
  These changes can also help when every sector changes.
- For ST-LINK V2, [0.32.0](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/src/probe/stlink/constants.rs#L160-L187)
  maps `--speed 4000` to 1800 kHz. The top setting requires a request of at least 4600 kHz.
  [Upstream](https://github.com/probe-rs/probe-rs/blob/9d56e412e3e4ff44118a7ef2da6842cdcb7e8d64/probe-rs/src/probe/stlink/constants.rs#L171-L198)
  corrects the threshold to 4000 kHz.

## Testing a different loader

Keep experiments local to a specific board. [`PROBE_RS_CHIP_DESCRIPTION_PATH`](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs-tools/src/bin/probe-rs/util/common_options.rs#L93-L104)
lets `plfw flash` and `plfw run` load a trusted, version-matched target YAML. Use an absolute
path for one invocation. A same-name family [replaces the built-in family](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/src/config/registry.rs#L400-L421)
in that process. The YAML contains executable target code.

1. For large images, try changing only the relevant algorithm's `page_size` from `0x400`
   to `0x1000` (4 KiB). This cuts the page count for a contiguous aligned 512 KiB image
   from 512 to 128. The 0.32.0 CLI accepted that H723 description up to probe selection.
   Programming and readback still need hardware validation. Keep the sector size unchanged.
2. To change `PSIZE`, use a reviewed loader built for the actual MCU. The code writes the
   field during both operations, so changing SWD speed or pre-setting the register cannot
   select ×64. Check board supply voltage and current against the part's datasheet.
   [ST DS13313 Rev 5, tables 43–44](https://www.st.com/resource/en/datasheet/stm32h723vg.pdf#page=122)
   gives 1.8–3.6 V and 35 mA typical flash current for ×64 on H723.
3. Check [buffer RAM](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/src/flashing/flash_algorithm.rs#L352-L427)
   for both buffers and the stack. Set the [page timeout](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs/src/flashing/flasher.rs#L1463-L1468)
   for worst-case flash timing plus overhead. At ×8, 16 KiB needs 512 flash words at a
   typical 290 µs each, about 148 ms, already over the stock 100 ms wait on the final page.
   Check sparse images, partial pages, sector and bank boundaries, and independent readback.

## Reproduction plan

Use the same board, probe, native USB port and known-good ELF. Record tool revisions,
probe firmware, actual SWD rate after reset, supply and flash ranges. For a bank 1
image on the #2299 CMSIS-DAP setup, start at 4000 kHz. Both commands write and
reset the board. Check [OpenOCD's bank configuration](https://github.com/openocd-org/openocd/blob/v0.12.0/tcl/target/stm32h7x.cfg#L90-L94)
before using an image that spans banks.

```sh
time probe-rs download --chip STM32H743VGTx --protocol swd --speed 4000 --verify --reset firmware.elf
time openocd -f interface/cmsis-dap.cfg -c "transport select swd" -f target/stm32h7x.cfg \
  -c "adapter speed 4000" -c "program firmware.elf verify reset exit"
```

Alternate two full images, then two images differing in one sector, then repeat an identical
image. Compare medians across multiple runs with and without preliminary comparison
(`--preverify` or [OpenOCD `preverify`](https://github.com/openocd-org/openocd/blob/v0.12.0/src/flash/startup.tcl#L21-L99)).
Record total wall time, erase, program, verification, reset, failures and readback results.
Collect verbose diagnostics separately. Measure `plfw flash` against the direct command to
isolate [project loading and image validation](../design.md#load-only-the-context-a-command-needs).

A [separate STM32F205 report](https://github.com/probe-rs/probe-rs/issues/2299#issuecomment-2642373897)
saw 12.59 s on native Windows and 26.39 s over WSL USB/IP. If memory transfer is also
slow, test the host connection separately. The [0.32.0 benchmark](https://github.com/probe-rs/probe-rs/blob/v0.32.0/probe-rs-tools/src/bin/probe-rs/cmd/benchmark.rs#L306-L345)
writes to the given address, so use only disposable RAM on an idle test target.
It can undercount buffered write time. [PR #4707](https://github.com/probe-rs/probe-rs/pull/4707)
moved the flush inside the measurement.
