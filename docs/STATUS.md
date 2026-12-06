<!-- zeroos-state-v1:begin -->
# ZeroOS — current verified state

P2 remains OPEN. P2.4e/A1/A2/B/C/P2-RUNTIME-1/2/3 accepted. Last independently accepted source: 6bdca62e5c8bcaf526351c28c27eed67a8712306; review https://github.com/xiwanchik/zeroos/pull/3#pullrequestreview-6206986753; FAST 2/2 FULL 6/6.

Manual P2-RUNTIME-4a evidence: ZeroOS-logs-20261206-063620.zip; Developer workspace identifies ead9977e5cffd91af06eaf50e6c560ff2d55ac0a. FULL 6/6 TCG, diagnostic XSTATE MODE=1 on every CPU in both rounds. QEMU 11.1.0; EFI SHA256 9FA27BC80117FC037117B86D79423C5B1310D0819241E717CE0BEACBCA666AEC. Legacy regression passed, not AVX qualification.

Manual P2-RUNTIME-4b FAIL: ZeroOS-logs-20261206-065527.zip, bf64da107abf19f1d5cb23f5eccf810cf5415f03, Rust build 17.38 s, FULL 3/6. All normal MODE=1 PASS; all AVX diagnostic cases reach kernel ready then time out after smp before first XSTATE row, including 1 CPU. Six NVMe backing hashes unchanged; VM stderr empty. No instruction-level root cause established.

Manual P2-RUNTIME-4b-fix1 FAIL: ZeroOS-logs-20261206-071528.zip, fc10d7198f066f8a9e7414a5661842e9ac1ee747, Rust build 18.20 s, FULL 3/6 TCG, smoke 149.95 s. All normal PASS, all diagnostic FAIL with identical BSP trace abcdA (between entry and completion of CR4.OSXSAVE write), including 1 CPU. Six NVMe hashes unchanged. QEMU 11.1.0 (v11.1.0-12130-ge470268ff4), SHA256 47D57A6072E0BB3BD98F87926EB129EB1736DFE818C67B3B81EF7CE4EDD0B3CD. Closely matches QEMU issue #4750: https://gitlab.com/qemu-project/qemu/-/work_items/4750 and proposed Dec 1 fix https://lore-kernel.gnuweeb.org/qemu-devel/20261201-cr4-xsave-feature-flag-fix-v1-1-0c08005af893%40collabora.com/ . Issue reproducer reports +xgetbv1 permits setting OSXSAVE; causal confirmation pending on pinned executable.

Manual candidate P2-RUNTIME-4b-fix2: only host diagnostic CPU profile changes to qemu64,+xsave,+avx,+xgetbv1,enforce=on; keep guest source, all regressions, normal TCG and optional WHPX unchanged. Preserve exact MODE=2 evidence and BSP trace; no guest use of XGETBV ECX=1 or modified save format. No reinstall, no fallback, no claimed new runtime result. P2-RUNTIME-4 remains open.

Manual workflow: Developer 0.2.2, import full source ZIP, SMART (must select FULL); return actual logs. No Direct/READY publication or automation. Historical sections do not override current state.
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
