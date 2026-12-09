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
| P3 | Storage, VFS and durable filesystem operations | Active — admitted ELF / mixed I/O qualified; shared metadata and atomic ENOSPC candidate pending |
| P4 | Native userland and SDK | Next, after P3 gates close |
| P6 Alpha | Desktop, compositor and native apps | First desktop product milestone |
| P5 | Network, USB and sound | After Desktop Alpha |
| Remaining P6–P12 | Graphics, hardware and compatibility | Planned |

### Latest verified development milestone — 2026-12-09

Native ELF file admission, concurrent workspace read/write, typed metadata and SMP regression correction passed all seven CI jobs: six QEMU profiles, three persistence reports and 21 crash/recovery reports. [Exact tested source](https://github.com/xiwanchik/zeroos/commit/df18c30ee974f44202ae53aa2df0cd621abb4db9) · [FULL qualification](https://github.com/xiwanchik/zeroos/actions/runs/48396674944).

Implemented in the development branch: NVMe and asynchronous read paths, scoped file descriptors and 64-bit reads, bounded ext2 namespace transactions, repeat durable writes, journal recovery, and user-originated writes across block boundaries. Write admission is restricted to a dedicated diagnostic virtual partition; it is **not** unrestricted application or physical-device support. P3 remains open until the original roadmap gates are satisfied together. Typed stat and nested directory enumeration are qualified in the isolated workspace capability. The active candidate adds explicit ordinary ELF file admission and a concurrently serviced read-only peer; see the [ABI contract](docs/WORKSPACE_METADATA_ABI.md). This admission and overlap extension is pending qualification.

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
