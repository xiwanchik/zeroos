# Typed ext2 workspace metadata (candidate)

Scope: explicitly admitted BSP read-only ELF and the diagnostic task-local writable workspace capability (shared metadata candidate). This does not grant writes to readers or other filesystems. It adds read-only metadata operations to the existing 0x5b02 request. No new raw device access.

## Request

64-byte little-endian request, eight-byte words: operation, index, private-stack pointer, input path length, zero; remaining 24 bytes zero. Operations 23 (stat, index must be zero) and 24 (enumerate by zero-based index). Pointer designates a writable 80-byte region entirely within the task's private stack page. Input begins at that pointer, exactly path length bytes (5–70), UTF-8, no NUL terminator. /ext2 denotes mount root; /ext2/name and nested paths use the existing bounded component validation. Foreign mounts are unsupported. No relative traversal. The entire input is copied before I/O.

## Result

1 means a record was returned, 0 means enumeration end. Errors are negative errno values. EOF and errors do not modify the output region. The record is exactly 80 bytes:

| Offset | Length | Field |
| --- | --- | --- |
| 0 | 8 | Size, unsigned LE (file byte size or directory allocated logical byte size) |
| 8 | 1 | Kind: 1 regular file, 2 directory |
| 9 | 1 | Name length in bytes, 0 for root stat |
| 10 | 6 | Zero |
| 16 | 64 | Name bytes followed by zero padding |

Enumeration excludes dot and dotdot, includes both regular files and directories, and uses the ext2 on-disk order. Each request is a fresh read-only lookup; no stable snapshot across concurrent mutations is promised. Invalid/corrupted directories fail closed. Legacy file-only root enumeration and all previous request operations are unchanged.

## Evidence contract

The native CPL3 client retains all 16 previously qualified calls and adds 13 calls for typed root/directory/file stat, the renamed file, nested enumeration, EOF, missing path, not-a-directory, traversal, foreign mount, invalid pointer, invalid index and invalid length. It validates metadata bytes and zero padding, checks sentinel preservation on failure, and must exit 77. The host checks 29 ordered returns and blocks, both prior durable commits, cleanup, cold reopen and exact independent disk hashes. The independent Python test rebuilds the tracked binary and checks raw expected inode/directory fields. Qualification pending FULL. No physical disk or general application admission claim.

## Explicit native application admission (new candidate)

EXECF path loads a local native ELF through the existing VFS and grants the BSP read-only file request ABI (stat/ranged read/open/read/seek/close). EXECW /apps/name loads a boot ELF, only in diagnostic boot with empty task table and idle storage; audited attach/recovery precedes the single task-local workspace mutation capability. Regular EXEC/EXECB/EXECAP do not grant file access. No capability inheritance. Existing task lifecycle supports normal exit/cancel/reap; the special persistence command alone enforces qualification exit 77 and operation counts.

While a writer is resident, new read-only ext2 pathname descriptors return -16 (EBUSY) rather than risk aliasing a renamed/deleted path. Writer admission requires empty task table so no old pathname descriptor can survive the grant. Read-only direct path reads and stat remain available and controller-serialized; other volumes stay read-only. This is not inode-stable shared write handles or asynchronous concurrent DMA. The reader and writer qualification uses the generic ELF loader, explicit diagnostic UI barrier, five reader calls, 29 writer calls and exact existing disk endpoint hashes. CLI parsing and source contracts are checked; actual new runtime behavior is pending FULL.

## Shared metadata and rollback candidate

New candidate: shared read-only typed ext2 stat/enumeration ABI for EXECF and EXECW, exact private-stack and reserved-field validation, no mutation grant. Reader preserves five calls and adds root metadata, nested enumeration, missing path and invalid pointer checks, and reads actual cross-block bytes after writer durable commit. Writer preserves 29 calls, adds a valid rename followed by impossible nonempty creation on full filesystem, requires ENOSPC, replay rejection, and proves both renamed/original/missing paths; same independent final whole-disk SHA. The stage must be poisoned and empty before reporting the abort, no journal publication; strict host checks for 34 writer + 10 reader requests, exact abort, controller stop and cleanup. Both rebuilt payloads locally with clang/objcopy (3029 and 661 bytes), Git blobs pinned. No additional boots or fixture changes. All 6/3/21 gates remain. Local full Rust/QEMU unavailable, pending CI. P3 remains open until final gate audit including generic bounded successful create/copy/delete/growth and explicit RW admission limits.

## Complete native namespace lifecycle candidate

Candidate: extend existing generic admitted workspace ELF with two successful durable namespace batches (5 and 10 operations) after all existing 34 calls, including allocation reuse on the full volume, nested work/s directory, empty file, rename and deletion, directory removal, create 193 binary bytes, grow to 404, copy nonempty data, delete original and cross-directory move. Intermediate metadata/empty-file enumeration and post-cleanup metadata checked in CPL3; same independent final whole-disk SHA and cold readback. Guest logs actual audited journal endpoint CRCs after exact successful flush/write accounting; host requires four exact commits, each within its own blocked syscall and controller stop. Independent model constructs intermediate raw inode/bitmap/superblock/GDT/directory state, verifies 8 changed sectors and CRC chain 1190436635 -> 3068511927 -> 502446179 -> 229986314 -> 502446179, e2fsck required. Prior 10 peer calls and UI barrier retained, now 40 writer calls and 10 reader calls. Compact assembly helpers keep rebuilt writer 3791 bytes within one page; source/blob 1f314dea620b5bdf21629767bf57ffdd6443b6fe / 476935c969764ca108eb1346861a480c51242b7f; local assembly and batch byte checks pass. No new fixtures, physical hardware authority, ABI escalation or changed endpoint oracle. Runtime and independent model qualification pending CI. This addresses the remaining positive namespace acceptance gap, not an automatic P3 closure. Next gate-by-gate review includes controller ownership/async/cache/flush, explicit bounded RW capability, recovery and all previous FULL evidence; then P4 if gates met.

## Final P3 qualification

P3 CLOSED within bounded QEMU scope on exact source 11b9b390bf771713ffc02c5686990328da7272c6, CI 48410983849. All seven jobs PASS. Aggregate archive 16338921132 independently downloaded, SHA256 f83495a1853f8727b7d250fef6983d94fead1d7597a2d7e7af41c7ce7259216f matches GitHub, ZIP CRC valid, source exact, EFI 32A9391135C6A3865AA88EB2DD8424BB20E72E113DC239EF5A741DB9035759E3. Actual aggregate 6/6 matrix, 3/3 persistence, 21/21 recovery; all 57 stderr empty. Raw workspace serial proves four commits with OPS=1/1/5/10 and records=1/2/8/8, audited endpoint CRC chain 1190436635 -> 3068511927 -> 502446179 -> 229986314 -> 502446179, ENOSPC abort OPS=1 ERRNO=28, PEER_DONE PID=1001 READS=10 WRITES=40, actual UI VERSION acknowledgment, writer PID=1000 FREE=44210, all handles released. Separate cut/recover/read PIDs 6260/1100/8024; host kill -1, clean exits 0/0 and QMP ACK, exact partial SHA256 EB89DA079E581002FF41020E9011A94D79CC55F16A612A691015AF9A8DE5C4BA and both recovered/read endpoint SHA256 98D06FD36AC2D1F4EE68DBA690B0F132421DF5776E75ED68025F90D46C0698FB. Workspace case 43.31s. Workflow 482s vs previous 527s (-45s; runner variance, not controlled speedup); Matrix setup/smoke 42.01/291.78s, Recovery1 54.70/255.91s, Recovery2 52.26/292.34s. Critical path now Recovery2; no timing change.
