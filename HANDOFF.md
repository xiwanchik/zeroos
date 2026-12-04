# ZeroOS — HANDOFF (обмен между агентами)

Формат обмена задачами между Claude (этот агент) и ChatGPT. Читается обоими из репозитория.
Не является частью генерального плана, дизайна Desktop Alpha или Developer 0.2.2 — только рабочий
снимок текущей задачи. Меняет задачу тот, кто её ведёт; reviewer не правит без согласования.

task: P2.4e
version: 0.30.7
assigned_to: Claude
reviewer: ChatGPT
state: in_progress

objective:
  Verify async AP controller (BSP-owned RuntimeProbe prepare/arrival/drain in terminal loop,
  `SMP_RUNTIME_AP_ASYNC_OK`, 420 FULL / 320 FAST markers, queue bounds + 1212123 dispatch traces).

blocker:
  QEMU setup failure. Pin exe `D:\osdev\scoop\apps\qemu\current\qemu-system-x86_64.exe --version`
  exits 0 (QEMU 11.1.0) when run directly from this shell, so the failing executable is NOT the
  pin's `--version` itself. `setup.ps1:79-83` throws "QEMU check failed (exit=0xNNNN)" on the
  executable `Find-ZeroQemu` resolves (pin-first from `tests/p03-baseline.json`). Root cause of
  the in-setup failure still unnamed (STATUS: "Actual failing executable and root cause unknown").
  Choco exe `C:\Program Files\qemu\qemu-system-x86_64.exe --version` exits 127 (dead path, do not use).

tests:
  pending

evidence:
  - STATUS.md (2026-12-04): P2.4e awaiting FULL on Windows; "QEMU version check failed before
    build or VM tests"; shared pin-first resolver already applied to setup AND launch.
  - `firmware.ps1:3-16` Find-ZeroQemu: pin (tests/p03-baseline.json) -> PATH -> Program Files fallback.
  - `setup.ps1:79-83` is the exact throw site: `$qemu --version`; `$qemuExit = $LASTEXITCODE`;
    `throw ... exit=0x{1:X8} ... No automatic fallback or reinstall.`
  - baseline pin resolves to scoop 11.1.0 exe (SHA 47D57A...D0B3CD); --version exit=0 in this shell.
  - serial delivery on this host is NOT the rust-os PVH dead-channel case: ZeroOS boots UEFI
    (serial::init via firmware SerialIO), 2048/cpu4 normal serial log is full+clean to `zero>`
    prompt (read from logs zip). 6x FAIL in results.txt = qualification matchback (mode/marker),
    not a crashed kernel.

next_action:
  Diagnose QEMU and run SMART. One targeted fact, not blind re-runs: from a PowerShell 5.1
  session (the environment setup.ps1 actually runs in), run the EXACT `Find-ZeroQemu` resolution
  and `& $qemu --version` capturing `$LASTEXITCODE` + stderr — name the failing executable+code.
  Until that names the exe+code, do not re-run setup/qualify blindly (5-attempt rule: stop after
  the fact is named, then one fix).

rules:
  - AGENTS.md: one active phase (P2.4e), first incomplete task, fix failures before features,
    PASS != phase completion, FULL required, no plan/design/Developer changes without owner OK.
  - Branch p2.4e-qemu-fix; no merge to main without owner agreement; no push without agreement.
  - Do not read the whole repo; only affected modules.
  - No API keys in chat; use stock GitHub auth (gh absent on this host -> git credential-manager).