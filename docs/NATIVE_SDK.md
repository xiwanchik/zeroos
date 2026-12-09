# Native ZeroOS ABI 1.0 — P4 candidate

This is the first versioned native contract, **not Linux or POSIX compatibility**. ABI discovery is scalar and cannot grant privileges. The base is deliberately small: PID, bounded console output, exit and version negotiation. File, graphics, raw I/O, scheduling extensions and future IPC remain capability-specific; no permission may be inferred from this version.

## Calling convention

x86-64 native ELF, INT 0x80. RAX = syscall number / result, RDX = first argument, R8 = second argument. Returning calls preserve other GPRs. Negative signed 64-bit results are errno values; nonnegative values are success. Exit does not return. User pointers are validated by the kernel for the operation; do not assume arbitrary buffers, cross-page pointers or AP output capacity.

| Number | RDX | R8 | Result |
| --- | --- | --- | --- |
| 0x5b00 | selector 0 | 0 | packed ABI major/minor, 0x00010000 |
| 0x5b00 | selector 1 | 0 | feature bitmap: 1 console, 2 PID, 4 exit |
| 0x5b00 | selector 2 | 0 | maximum bytes per console write (128) |
| 1 | readable buffer | byte count 0..128 | bytes written or negative errno |
| 39 | 0 | 0 | PID |
| 60 | exit status | 0 | no return |

Other query selectors or nonzero reserved R8 return -22; older kernels without the query return -38. Unknown syscall -38. Invalid pointers -14. Unsupported ABI/version -95 in SDK. Major mismatch is refused; 1.x may add features without changing the existing base. AP output is buffered with a 128-byte total budget in the existing AP job, not a full stdout stream. The SDK does not retry or hide errors.

## Compile independently

Copy apps/native.rs, apps/sdk.rs, apps/abi.rs and apps/native.ld to an application directory (native.rs is an example, not a required library). With the Rust x86_64-unknown-none target installed, run from that directory:

```sh
rustc --edition=2021 --crate-name zeroos_app --target x86_64-unknown-none -C panic=abort -C opt-level=s -C relocation-model=static -C code-model=large -C no-redzone=yes -C link-arg=-Tnative.ld -C link-arg=-no-pie -C link-arg=-static -C link-arg=--build-id=none -C link-arg=-z -C link-arg=max-page-size=4096 native.rs -o native.elf
```

The example uses the standalone SDK to discover the ABI, read the PID, write a message, validate initialized data/BSS and exit. It retains the bounded loader's RX/R/RW mapping and uses no kernel Rust symbols. The compiled example is exposed by the read-only boot VFS at /apps/native.elf; existing EXEC accepts native ELF from admitted disk paths as well. Loading a separate SDK-built utility from a writable package volume, shell and background service is a later P4 gate, not established by this candidate.

## Evidence contract

The native Rust test must exit with its actual PID (46 in the prior direct probe), verify old syscall counters, data/BSS, segment permissions and page reclaim. The independent ordinary scheduled ABI ELF and BSP/AP paired ELF test must succeed on three discovery selectors and reject two malformed queries before their existing exit/fault/cleanup evidence. Source and binary hashes, exact exit/fault offsets, ELF mapping, old FULL markers and persistence regressions remain mandatory. New code is pending exact-source CI. SDK file/IPC/service, stdio descriptors and user permissions are not yet qualified.

Additional qualification in the existing diagnostic task-table gate loads the separately compiled Rust example via /apps/native.elf, admits it through the same scheduler loader as EXEC, checks PID 20009, 9 owned pages, data/BSS, successful exit and exact page/table reclaim before the existing TASK_QUAL_RECLAIM_OK marker. CI explicitly runs both independent ABI probe rebuilds and validates the real Linux-built native ELF layout. No additional boots or fixture changes.

## Optional BSP IPC candidate

P4 candidate: opt-in native BSP IPC via EXECI and syscall 0x5b03, per-task two-message FIFO carrying kernel-authenticated sender PID and scalar u64 payload. Explicit grants only, no AP/user-memory sharing, no file/device authority, nonblocking send/receive with EAGAIN for full/empty, ESRCH for missing/finished target, EACCES for unadmitted target, ENOSYS for unadmitted caller. 32-byte copied stack record, reserved/length/pointer validation, no dequeue or user write on rejection, serviced by BSP only after acknowledged execution lease; queue lifetime tied to task slot, cancel revokes immediately, monotonic PID. SDK safe wrappers retain base ABI 1.0. Independently assembled sender/receiver CPL3 probes exercise FIFO, overflow, invalid pointer, unknown operation/target, cross-task send/reply, ordinary caller and unadmitted destination denial, exit with unread message, fresh slot and cancel cleanup. Local clang/objcopy builds 975 and 376 bytes, exact Git blob hashes checked. Existing diagnostic task qualification includes actual IPC before old reclaim marker; independent assembly gate added to CI. New required IPC marker in both host runners (421 FULL / 321 FAST); existing normal-profile forbidden marker contract extended. Linux build job also emits and verifies a tracked-source ZIP and SHA256 as a fallback. No extra boots, no fixture changes. All FULL gates retained. This is bounded explicit trust domain, not per-user identity, service supervision or blocking IPC; remaining P4 tasks include stdio fd, permission model, separately built disk-loaded shell/utilities/service, package integrity. Runtime pending exact FULL.

`EXECI path` is an explicit operator grant, not automatic inheritance. `send(peer,value)` and `receive()` use the optional syscall; receiver gets `(sender_pid,value)`. `EXEC` cannot use it, AP execution returns ENOSYS, and only two pending messages are allowed per mailbox. All EXECI tasks share one explicit trust domain. A successful send means queued, not processed; retry/backoff is the caller's responsibility. The two boot-VFS IPC fixtures are diagnostic programs with fixed test PIDs, not general shell/service programs.
