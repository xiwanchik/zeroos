<div align="center">

# ZeroOS

**An experimental Rust operating system for x86-64 desktops and laptops**

UEFI · SMP · native user processes · NVMe · ext2 · Desktop Alpha

[![Development CI](https://github.com/xiwanchik/zeroos/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/xiwanchik/zeroos/actions/workflows/ci.yml)

[Latest development source](https://github.com/xiwanchik/zeroos/tree/develop) · [Current status](https://github.com/xiwanchik/zeroos/blob/develop/docs/STATUS.md) · [Roadmap](https://github.com/xiwanchik/zeroos/blob/develop/docs/MASTER_ROADMAP.md) · [Desktop Alpha](https://github.com/xiwanchik/zeroos/blob/develop/docs/DESKTOP_ALPHA_PLAN.md)

</div>

## About

ZeroOS is an experimental operating system written in Rust, designed for responsive native applications, efficient resource use and an isolated user environment. Its first product milestone is a usable desktop session in QEMU, not a graphics demo.

**Pre-alpha.** Use QEMU and disposable virtual disks only. Physical hardware, unrestricted writable mounts, and Windows/Linux application compatibility are not qualified.

## Development progress

| Phase | Focus | Status |
| --- | --- | --- |
| P0–P2 | Boot, memory, processes, SMP and interrupts | Closed in the bounded QEMU qualification scope |
| P3 | Storage, VFS and durable filesystem operations | Closed in the bounded QEMU qualification scope |
| P4 | Native userland and SDK | Closed in the bounded QEMU qualification scope |
| P6 Alpha | Desktop, compositor and native apps | Active — scoped Files recovery qualified; shared Home boot timer correction; FULL pending |
| P5 | Network, USB and sound | After Desktop Alpha |
| Remaining P6–P12 | Graphics, hardware and compatibility | Planned |

### Latest verified development milestone — 2026-12-10

P3 closed: native namespace lifecycle, mixed I/O, atomic ENOSPC and durable endpoint checks passed all seven CI jobs: six QEMU profiles, three persistence reports and 21 crash/recovery reports. [Exact tested source](https://github.com/xiwanchik/zeroos/commit/11b9b390bf771713ffc02c5686990328da7272c6) · [FULL qualification](https://github.com/xiwanchik/zeroos/actions/runs/48410983849).

Implemented in the development branch: NVMe and asynchronous read paths, scoped file descriptors and 64-bit reads, bounded ext2 namespace transactions, repeat durable writes, journal recovery, and user-originated writes across block boundaries. Write admission is restricted to a dedicated diagnostic virtual partition; it is **not** unrestricted application or physical-device support. The original P3 gates are satisfied together within the bounded QEMU scope, including the native writer and concurrent read-only peer; see the [workspace ABI](docs/WORKSPACE_METADATA_ABI.md) and [exit-gate audit](docs/STATUS.md). P4 [native ABI 1.0 and SDK](docs/NATIVE_SDK.md) is qualified at [fdb8f42](https://github.com/xiwanchik/zeroos/commit/fdb8f42c29749742bed8403c9500c7aad64abe8d) ([FULL](https://github.com/xiwanchik/zeroos/actions/runs/48420693065)); explicit IPC is qualified at [a467cf5](https://github.com/xiwanchik/zeroos/commit/a467cf5a3522aa16640e68465e65e02c9aa71ebe) ([FULL](https://github.com/xiwanchik/zeroos/actions/runs/48423649880)). Foreground shell/stdio qualified at [c6ea33d](https://github.com/xiwanchik/zeroos/commit/c6ea33d001bb1f664e1cc1e3c03c3a139293f498) ([FULL](https://github.com/xiwanchik/zeroos/actions/runs/48428105406)). Disk packages and service qualified at [a69deff](https://github.com/xiwanchik/zeroos/actions/runs/48485195747). P4 closed at [0d2af63](https://github.com/xiwanchik/zeroos/commit/0d2af63610a4b2e4d2cff5d2436b52d4757c939b) ([FULL](https://github.com/xiwanchik/zeroos/actions/runs/48489420421)) after immutable UID and service lifecycle qualification. P6-alpha RGB surfaces and compositor qualified at [1650402](https://github.com/xiwanchik/zeroos/actions/runs/48493242072). The `ALPHA` launcher, resize/restore and independent volatile Notepad qualified at [c8126d7](https://github.com/xiwanchik/zeroos/actions/runs/48498553051). Native read-only Files qualified at [670685b](https://github.com/xiwanchik/zeroos/actions/runs/48528368024). `ALPHA DATA` Notepad uses a fixed journaled document on an explicitly marked private QEMU image, qualified at [f1d3811](https://github.com/xiwanchik/zeroos/actions/runs/48547789737) (clean cold pair and all seven FULL jobs). Actual editor-save forced cuts and corruption rejection qualified at [8a70f7e](https://github.com/xiwanchik/zeroos/actions/runs/48555114503). `ALPHA FILES` scoped journaled create/copy/rename/delete/open/list and cold readback qualified at [74abd55](https://github.com/xiwanchik/zeroos/actions/runs/48582745225). Scope-replayed automatic namespace recovery and actual forced-cut/forged-record tests qualified at [2cb2f2f](https://github.com/xiwanchik/zeroos/actions/runs/48588423853). Active `ALPHA HOME` candidate shares one private ext2 volume between Notepad and Files with validated cross-app recovery. [CI 48647586327](https://github.com/xiwanchik/zeroos/actions/runs/48647586327) passed the independent model and Matrix but failed in Windows host routing (automatic HOME collision). Five-task coexistence and the Home cold pair passed at [ff5ef22](https://github.com/xiwanchik/zeroos/actions/runs/48729872879), but a later boot failed its existing LAPIC IRQ gate. The correction synchronizes the reference-window start and requires measured evidence for each boot without reducing IRQ requirements; exact FULL pending. See [surface ABI](docs/ALPHA_SURFACE_ABI.md). General writable desktop data and system apps are not finished.

> **Branch:** `develop` contains active candidates. A milestone listed above refers to the linked tested commit, not automatically to every subsequent change. The default `main` branch is older and has not yet been reconciled; do not treat it as the latest development source.

## Desktop Alpha

The approved route is P3 → P4 → P6 Alpha → P5 → remaining P6 gates → P7–P12. The intended desktop includes independent native applications, a file manager, terminal, editor and settings, with durable data and input/window isolation. See the [product plan](https://github.com/xiwanchik/zeroos/blob/develop/docs/DESKTOP_ALPHA_PLAN.md) and [UI reference](https://github.com/xiwanchik/zeroos/blob/develop/docs/DESKTOP_REFERENCE.webp) (design concept, not a screenshot of a finished OS).

## Build and test

For the latest development tree, use the pinned Windows FULL environment:

```powershell
powershell -NoProfile -File .\setup.ps1
powershell -NoProfile -File .\start.ps1 -SkipSetup -TestMode FULL
```

Linux: `bash build.sh` builds the UEFI image; `sh tests/check_ext2_all_fsck.sh` runs offline filesystem checks (Python 3 and e2fsprogs required). The development CI uses one prepared EFI and isolated Windows runners with a mandatory FULL aggregate; Linux build/offline CI is not a substitute for FULL. Consult the current status for exact evidence, known limitations and the next gate.

## Repository structure

- `src/` — kernel, drivers, memory, scheduling and VFS
- `apps/` — native applications and ABI probes
- `tests/` — test harnesses and reproducible fixtures
- `fixtures/` — protected virtual disk test images
- `docs/` — roadmap, qualification evidence and product design

Development rules: [AGENTS.md](https://github.com/xiwanchik/zeroos/blob/develop/AGENTS.md). Historical documentation: [README history](https://github.com/xiwanchik/zeroos/blob/develop/docs/README_HISTORY.md).

## License

No project license has been declared yet. Public source visibility is not a grant of permission to reuse, modify or redistribute it. A license will be added only after the owner selects the terms and applicable third-party notices have been checked.

<sub>Pre-alpha · experimental software · virtual-machine testing only</sub>
