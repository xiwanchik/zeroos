# Typed ext2 workspace metadata (candidate)

Scope: the existing diagnostic, task-local writable workspace capability only. This does not admit arbitrary applications or enable writes on other filesystems. It adds read-only metadata operations to the existing 0x5b02 request. No new raw device access.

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
