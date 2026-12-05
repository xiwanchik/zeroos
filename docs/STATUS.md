<!-- zeroos-state-v1:begin -->
# ZeroOS — current verified state

**P2.4e accepted; P2 remains OPEN.** Active task: P2.4 / TaskTable / AP (#2).

Accepted intermediate checkpoints: A1, A2, B. C: source candidate on `chatgpt/p2.4-tasktable-c`; Windows qualification and independent review pending.

Reviewed base B: `3d9a03db19e6d22fd6e3a3b9cf3973a8fc8e2e82`; independent review: https://github.com/xiwanchik/zeroos/pull/3#pullrequestreview-6205568651.

B executes the existing HELLO ELF from one TaskTable entry on a non-BSP AP, validates exact lease identity and reclaims only after successful acknowledgement. Diagnostic-only, finite one-shot lane; no general AP scheduler, preemption, migration or fault isolation claimed.

Host qualification: static/build/native/import, FAST 2/2, FULL 6/6; raw B UART evidence on diagnostic 2/4-vCPU profiles, absent in NORMAL and 1-vCPU. EFI SHA256 `76910415c311949ae9a1e00394d512fbeca642be53817ede8008d99de2c38f67`. Evidence ZIP SHA256 `8ef95a90acc72a3bf1808ac6624741ff56c8a9ab09e17585cd35a56d87b2f8ca`. B was subsequently accepted by independent review. FCC/Claude retired from active development.

C source candidate implements two real single-segment ELF fixtures (BSP PID 43, AP PID 44) using the existing TaskTable loader and 12 disjoint private frames. A bounded diagnostic-only returning syscall coordinates AP progress, BSP progress, overlapping AP progress, real BSP #UD and acknowledgement, then AP survivor progress and exact exit acknowledgement. Reap only after both returned; verify frame count and allocator audit. Preserve B and legacy AP jobs, NORMAL/1-vCPU gating. `tests/check_tasktable_pair.py` independently rebuilds both fixtures, checks code/ownership and tests its separate UART gate. Eleven targeted static/model/assembly checks passed in local reconstructed source, changed blob IDs and key dependencies matched exact Git files. Rust compiler/QEMU not available; no C runtime result yet. C requires fresh FAST 2/2, FULL 6/6, B regression and C UART evidence, and independent review. This is a bounded BSP-fault/AP-survivor diagnostic, not general AP fault handling or P2 closure.

Historical sections below do not override the current reviewed state.

<!-- zeroos-state-v1:end -->

# ZeroOS — STATUS

2026-12-04. Active **P2.4e — asynchronous BSP controller for AP queues, awaiting FULL**. Last FULL accepted: 0.30.6 (`ZeroOS-logs-20261204-221558.zip`). P0 CLOSED 7/7; P1 CLOSED 7/7 (bounded native ELF ABI); P2 3/9. Developer 0.2.2 frozen; import source ZIP -> SMART -> Prepare/check.
- 2026-12-05 setup failure: rustc/cargo versions printed; QEMU version check failed before build or VM tests. Setup previously used first PATH application, whereas launch preferred the qualified pin. Shared pin-first resolver now used by both; logs executable, SHA-256 and nonzero exit code (decimal/hex). Actual failing executable and root cause unknown; no automatic fallback after failure or reinstall. Await FULL on Windows.
- 0.30.6 accepted: 6/6 TCG, 1257/1257 diagnostic markers, 16 exact AP dispatch traces 1212123 across both profiles, 64 AP timer suspensions, 48 CPL3 exits, 16 live enqueues, 57 storage stops, six unchanged NVMe backing hashes, no VM stderr. Rust build 14.27 s, smoke 261.38 s. All 39 screenshots and actual native ELF independently checked.
- Candidate 0.30.7: BSP-owned RuntimeProbe progresses through prepare/arrival/drain in terminal loop. `smp` starts or reports busy, results on COM1. Publish at most one live job per iteration, no BSP spin waiting for AP arrival/completion. Preserve both rounds, queue bounds and dispatch traces. 2-second phase/progress deadlines; fail closed, never free unacknowledged roots. Per-operation frame deltas replace global round delta, since other BSP work can now allocate between polls. Host requires two positive BSP drain-poll counts, second >= live enqueues + 1, plus SMP_RUNTIME_AP_ASYNC_OK; 420 FULL / 320 FAST markers. 73/73 local static/model/assembly/host checks passed; Rust/PowerShell/QEMU execution pending. SMART rebased to 0.30.6, FULL required.
- Limits: bounded AP probe only; not general TaskTable integration or arbitrary ELF on AP. AP still uses bounded publication spin-wait; BSP still performs bounded preparation/reclaim/context operations and IPI delivery synchronously. No proof of keyboard latency or independent application overlap yet. Slow BSP operations can exceed existing AP timeout. Next: integrate task ownership and asynchronous dispatch with real runtime scheduler; P2.4 remains open. P2 gates include real parallel user execution, affinity/migration/TLB, extended context, input IRQ, 30-minute mixed load and FULL.
- Master roadmap SHA-256 f21d8ac2da76570da78b2d6712f8e0f9493bbffd44d58d6bfed13f967ec0634c unchanged. SDL accepted; original QEMU root cause unknown; TCG primary, WHPX experimental. No new graphics or Developer changes.

### P2.4e host evidence follow-up

Rust recovery for source `2c44bc6cff98b1af57160a4a1ee36464874678f0`. Original FAST/FULL/AP ZIP SHA256 `2b0ae358fd2895245a33eb2ea18581ce7b8516b7ec9b1cdfde48bcb97b455374` verified locally; no QEMU rerun. Additional Rust evidence ZIP SHA256 `7f1e01d18bbda6856f0e6efb59bf259c6c45e44e274bb872977f3f9f8645c3d2` (1 chunks).
Actual host default Rust installation: NOT_AVAILABLE. Actual explicit CARGO_HOME and fallback: PASS. Private profile default-layout test with copied real verified proxies and existing RUSTUP_HOME: PASS. This is supplementary functional evidence, NOT a host default-install PASS. Independent reviewer must decide if this satisfies the configuration criterion; no stage acceptance claimed.

No phase is accepted by Bridge. Next: independent review of the evidence; do not advance to TaskTable without acceptance.
