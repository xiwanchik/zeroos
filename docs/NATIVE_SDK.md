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

## Optional foreground stdio and shell candidate

The operator launches `SHELL` (boot VFS `/apps/shell.elf`) or `EXECS path` (explicitly selected local ELF), one foreground BSP task at a time. ESC cancels it. Shell commands are `help`, `echo TEXT`, `exit`. No forwarding to the privileged kernel command interpreter, no arbitrary command execution, no disk/package-loaded shell claim.

Syscall 0x5b04 uses a 32-byte private-stack record: four little-endian u64 words `(op, fd, buffer, length)`. Operations 1=read stdin (fd 0), 2=write stdout/stderr (fd 1/2), 3=close with zero buffer and length. Length <=128; buffer must lie in the same private stack and not overlap the record. A read of zero bytes returns zero. Invalid direction or closed descriptor returns -9, invalid pointer -14, malformed length/overlap -22, unadmitted -38. A successful read consumes only returned bytes from a 64-byte queue; write completes only once a copied record is accepted, not necessarily displayed. A blocked request is retried only by the ownerless BSP scheduler after input/output readiness. No pointer is retained outside the saved context. `stdin_read`, `fd_write`, and `fd_close` use bounded stack bounce buffers. stdout/stderr are logically distinct but both render to the same foreground terminal. No Linux/POSIX compatibility, no pipes or redirected descriptors yet.

P4 foreground stdio/shell candidate: explicit SHELL or EXECS admission, one BSP-owned foreground console, native syscall 0x5b04 with fixed 32-byte copied request, fd 0 input / 1 output / 2 error, close/reject wrong direction and closed fd; bounded 64-byte input FIFO, 128-byte copied output record, blocked scheduler wait on empty input/full output, no polling user task and no shared pointer. Deny ordinary/AP tasks, no file/device or IPC grant, Esc cancels and reclaims only the foreground task, discard queued decoded input before returning to privileged editor, no forwarding commands into kernel. Two independently assembled position-independent CPL3 payloads (565 and 966 bytes) are wrapped by read-only boot VFS. Shell supports help, echo TEXT, exit, backspace, CR/LF handling, errors on stderr. It is not a general command launcher or disk-loaded package yet. Diagnostic task gate independently exercises FD direction/length/pointer/overlap/close, denied ordinary caller, actual blocked input, stdout/stderr bytes, second task fault with shell continuing, full input FIFO, cancellation and exact page reclaim. New required marker in both host runners (422 FULL / 322 FAST), normal-profile QMP shell launch, echo, exit and kernel prompt readiness; no extra VM boots or changed disk fixtures. SDK wrappers for blocking input, fd write and close. Existing gates remain intact; stale static EXEC assertion corrected to current runtime and scheduled loader routes. Local clang/objcopy builds both binaries with no relocations; check_stdio, check_ipc, check_native_elf (assembly fixture only), check_test_modes, check_user_asm, check_task_elf, check_tasktable_pair PASS. Local e2fsck, Rust and QEMU unavailable, so no local complete model or runtime claim. CI optimization: cache only exact pinned QEMU installer (SHA512 key; private copy rehashed before execution), no mutable installed tool cache or restore-key fallback; normal QEMU/UEFI/fixture pins still enforced. First cache fill may cost time; benefit unmeasured. Next P4: explicit user/permission and service lifecycle, disk-backed independent shell/file utility/service, package metadata and integrity. P4 remains open pending all original gates.
