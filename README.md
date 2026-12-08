<div align="center">

# ZeroOS

**A Rust-based experimental operating system for x86-64 desktops and laptops**

UEFI · SMP · native user processes · NVMe · ext2 · Desktop Alpha

[Roadmap](docs/MASTER_ROADMAP.md) · [Development status](docs/STATUS.md) · [Desktop Alpha](docs/DESKTOP_ALPHA_PLAN.md) · [Actions](https://github.com/xiwanchik/zeroos/actions)

</div>

## About

ZeroOS is an experimental operating system built in Rust, with an emphasis on responsive native applications, efficient resource use and an isolated user environment. The first product milestone is a usable desktop session in QEMU, not a graphics demo.

The project is under active development. It is not ready for installation on physical computers or for general application compatibility.

## Development progress

| Phase | Focus | Status |
| --- | --- | --- |
| P0–P2 | Boot, memory, processes, SMP and interrupts | Qualified in bounded QEMU tests |
| P3 | Storage, VFS and filesystem | In progress |
| P4 | Native userland and SDK | Planned |
| P6 Alpha | Desktop, compositor and native apps | Next product milestone after P4 |
| P5 | Network, USB and sound | After Desktop Alpha |
| P6–P12 | Graphics, hardware and compatibility | Planned |

**Repository snapshot:** P3.9k, qualified read-only ext2 development (FULL 6/6 locally).  
**Latest locally tested candidate:** P3.12c-fix1 (FULL 6/6 and two independent persistence boots passed); source synchronization pending. The source in this branch is not yet P3.12c-fix1. No general writable filesystem or hardware readiness is claimed.

## Build and test

For the supported Windows development workflow, use PowerShell and the project's `setup.ps1`, then `start.ps1 -TestMode FULL`. The FULL harness requires the qualified QEMU/UEFI hashes in `tests/p03-baseline.json`; mismatches must not be silently accepted.

```powershell
powershell -NoProfile -File .\setup.ps1
powershell -NoProfile -File .\start.ps1 -SkipSetup -TestMode FULL
```

On Linux, build the UEFI image with `bash build.sh`. The offline filesystem checks and CI build are separate from the complete Windows qualification matrix.

Use QEMU and disposable virtual disks only. Do not boot or write to physical disks.

## Project structure

- `src/` — kernel, drivers, memory, scheduling and VFS
- `apps/` — native applications and ABI probes
- `tests/` — test harnesses and reproducible fixtures
- `fixtures/` — protected virtual disk test images
- `docs/` — roadmap, qualification evidence and product design

Development follows the accelerated Desktop Alpha route approved on December 8, 2026: P3 → P4 → P6 Alpha → P5 → remaining P6 gates → P7–P12. Existing qualification requirements remain mandatory.

<sub>Pre-alpha · experimental software · virtual-machine testing only</sub>
