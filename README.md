<div align="center">

# ZeroOS

**An experimental Rust operating system for x86-64 desktops and laptops**

UEFI · SMP · native user processes · NVMe · ext2 · Desktop Alpha

[![CI](https://github.com/xiwanchik/zeroos/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/xiwanchik/zeroos/actions/workflows/ci.yml)

[Roadmap](docs/MASTER_ROADMAP.md) · [Status](docs/STATUS.md) · [Desktop Alpha](docs/DESKTOP_ALPHA_PLAN.md) · [Qualification](docs/evidence/P3.12c-fix1-qualification.md)

</div>

## About

ZeroOS is an experimental operating system written in Rust. The project focuses on responsive native applications, efficient resource use and an isolated user environment. The first product milestone is a usable desktop session in QEMU, not a graphics demo.

This is pre-alpha software. It is not qualified for physical computers, general writable filesystems or Windows/Linux application compatibility.

## Development progress

| Phase | Focus | Status |
| --- | --- | --- |
| P0–P2 | Boot, memory, processes, SMP and interrupts | Qualified in bounded QEMU tests |
| P3 | Storage, VFS and filesystem | In progress — P3.12d candidate |
| P4 | Native userland and SDK | Planned |
| P6 Alpha | Desktop, compositor and native apps | Next product milestone after P4 |
| P5 | Network, USB and sound | After Desktop Alpha |
| P6–P12 | Graphics, hardware and compatibility | Planned |

**Current source snapshot:** P3.12d (candidate, runtime qualification pending). Last accepted: P3.12c-fix1. Local Windows qualification: six QEMU TCG profiles passed, and two independent persistence boots passed with matching full-disk hashes. The user-originated write is limited to one explicitly admitted diagnostic transaction. General user file operations, crash recovery and P3 closure remain open. This is not a hardware or endurance qualification.

## Desktop Alpha

The owner-approved accelerated route is P3 → P4 → P6 Alpha → P5 → remaining P6 gates → P7–P12. The intended desktop includes independent native applications, a file manager, terminal, editor and settings, with durable data and input/window isolation. See the [product plan](docs/DESKTOP_ALPHA_PLAN.md) and [UI reference](docs/DESKTOP_REFERENCE.webp) (design concept, not a screenshot of a finished OS).

## Build and test

Windows (the existing strict FULL qualification environment):

```powershell
powershell -NoProfile -File .\setup.ps1
powershell -NoProfile -File .\start.ps1 -SkipSetup -TestMode FULL
```

Linux: `bash build.sh` builds the UEFI image; `sh tests/check_ext2_all_fsck.sh` runs the ten read-only offline checks (requires Python 3 and e2fsprogs). CI builds the same source and runs independent filesystem gates. The Windows FULL workflow is opt-in and requires the exact pinned QEMU/UEFI hashes; Linux build/offline CI is not a substitute for FULL.

Use QEMU and disposable virtual disks only. Never boot or write to physical disks with this development build.

## Repository structure

- `src/` — kernel, drivers, memory, scheduling and VFS
- `apps/` — native applications and ABI probes
- `tests/` — test harnesses and reproducible fixtures
- `fixtures/` — protected virtual disk test images
- `docs/` — roadmap, qualification evidence and product design

`main` holds qualified source snapshots; `develop` is the candidate branch. Preserve history and qualification evidence. See [AGENTS.md](AGENTS.md) for development rules and [historical README](docs/README_HISTORY.md) for previous milestones.

<sub>Pre-alpha · experimental software · virtual-machine testing only</sub>
