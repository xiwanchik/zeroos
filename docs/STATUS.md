<!-- zeroos-state-v1:begin -->
# ZeroOS — current verified state

P2 remains OPEN. P2.4e/A1/A2/B/C/P2-RUNTIME-1/P2-RUNTIME-2 accepted. Last independently accepted source: `2a107720c938f78d50fec2893e8aeaca19b0fc83`; review https://github.com/xiwanchik/zeroos/pull/3#pullrequestreview-6206853070; FAST 2/2 FULL 6/6, evidence https://github.com/xiwanchik/zeroos/pull/3#issuecomment-7447611722. Accepted migration is a bounded real ELF transfer, not a general AP scheduler.

Active candidate P2-RUNTIME-3: bounded runtime supervisor-alias shootdown after the migration on diagnostic 2/4 vCPU. BSP and one AP access a dedicated shared-kernel VA backed by two runtime-allocated RAM frames. AP primes old value, BSP remaps and publishes generation 2, deliberately withholds the doorbell through a short ACK deadline to demonstrate stale generation 1 is insufficient and both frames remain owned, then delivers the request. AP invalidates locally and reads new value before release ACK; BSP unmaps, requests generation 3 and frees both frames only after exact unmap ACK and allocator audit. Unacknowledged frames retained on real error/timeout; terminal fails closed. Existing boot shootdown, B/C/affinity/migration, and runtime mailbox tests unchanged. No general arbitrary-root or running CPL3 shootdown claimed. New UART gate ZEROOS_P2_TLB only in diagnostic 2/4 vCPU. Fresh build, static/native/import, FAST/FULL and independent review required; no new guest PASS claimed. Extended context, IRQ input, idle/latency, 30 min mixed load and final FULL remain open.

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
