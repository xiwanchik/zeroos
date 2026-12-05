<!-- zeroos-state-v1:begin -->
# ZeroOS — current verified state

P2 remains OPEN. P2.4e/A1/A2/B/C accepted. Last independently accepted source: `00901d64434e97bbf03abb7e568ad670d0365569`; review https://github.com/xiwanchik/zeroos/pull/3#pullrequestreview-6206446492; FAST 2/2 FULL 6/6, evidence https://github.com/xiwanchik/zeroos/pull/3#issuecomment-7446398366. C is a bounded diagnostic pair, not a general AP scheduler.

Active candidate P2-RUNTIME-1: enforce single-CPU affinity on actual TaskTable Ready selection, BSP claim and ACK; default BSP, explicitly pin existing B/C AP jobs before publication, check AP affinity during ACK. Existing C attempts and rejects wrong-CPU claim while Ready, then executes its actual AP ELF and acknowledges/reclaims as before. New separate UART gate ZEROOS_P2_AFFINITY for diagnostic 2/4 vCPU, absent in NORMAL/1 vCPU. No new arbitrary AP ABI, migration, TLB or scheduler capacity claimed. Local source checks only; fresh Windows static/build/native/import, FAST/FULL and independent review required. Next after acceptance: migration/context and TLB per roadmap. Remaining P2 gates also include extended context, IRQ, idle/latency, 30 min mixed load and final FULL.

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
