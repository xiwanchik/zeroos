# P3.9 — selection of the primary RW filesystem

Decision: ext2 as the initial intended native RW format, gated by qualification. This does not change MASTER_ROADMAP or promise a production-ready ext2 driver. Keep FAT32 for boot, retain existing qualified read-only FAT16/FAT32/NTFS/exFAT interfaces. Existing restricted fixture writes are not general filesystem writes.

| Format | Relative implementation cost in current ZeroOS | Decision |
| --- | --- | --- |
| FAT32 | Existing driver, but 32-bit file size; no journal and unsuitable as sole game-data filesystem | Boot only; retain existing tests |
| exFAT | Existing reader, large sizes; general writing must coordinate allocation bitmap, file sets, FAT and checksums | Read-only until separately qualified |
| NTFS | Existing limited reader; general metadata, allocation and log/recovery are substantially more complicated | Read-only until separately qualified |
| ext2 | New driver, documented inode and indirect block format, no required journal, mature external tooling; crash recovery is a significant limitation | Initial primary RW target |
| ext4 | Extents, feature negotiation, metadata checksums and journaling/replay would substantially enlarge the first RW implementation | Defer; not assumed compatible with ext2 subset |
| New custom filesystem | Full format, recovery and tooling would have to be designed and independently validated | Do not start automatically |

References for the format and comparison:
- https://www.kernel.org/doc/html/latest/filesystems/ext2.html
- https://docs.kernel.org/filesystems/ext4/super.html
- https://learn.microsoft.com/en-us/windows/win32/fileio/filesystem-functionality-comparison/
- https://learn.microsoft.com/en-us/windows/win32/fileio/exfat-specification

Initial supported subset: revision 1, 4096-byte blocks, one block group, 128-byte inodes, FILETYPE incompat feature, optional LARGE_FILE ro-compatible feature; all other features explicitly refused. Clean state only. Flat regular-file root with direct blocks only. Admission is not a full ext2 consistency checker, and the fixture is hand-built rather than externally formatted. No write trait or user-visible mount routing yet. Initial test is immutable memory-backed, not an actual NVMe partition, so prior NVMe fixtures remain exactly unchanged. No general ext2 compatibility or large-file qualification yet.

Ordered follow-on work within P3:
1. Qualify initial admission in FULL. Independently format/check a real isolated ext2 image with e2fsprogs and qualify its NVMe discovery and read-only mount. Add multi-group, indirect blocks, nested paths and large file support in bounded increments.
2. Implement exclusive bounded writable volume ownership, allocation and metadata validation. Use explicit write ordering, durable flush, and a dirty/clean lifecycle; refuse unsafe or dirty mounts. No journal emulation or pretend atomic multi-block transactions.
3. Qualify fixed-size overwrite, growth, create/mkdir/rename/unlink, ENOSPC, exact user ABI error returns and stale handle behavior. Check allocation and counts independently; preserve old fixtures.
4. Exercise deliberate interruption at each metadata-write boundary and verify defined recovery, including refusal of dirty RW mounts and offline repair by independently qualified tooling. If recovery cannot be made acceptable for the product, revisit the format decision with owner rather than claim durability.
5. Reboot with persistent data and checksums, simultaneous UI/I/O, fault and recovery, separate >4 GiB game-data test and phase-closure FULL/endurance as appropriate. Physical hardware and laptop qualification remain later gated tasks.

P3.9a and P3.9b are FULL-accepted for the hand-built in-memory and NVMe fixtures, respectively. P3.9c introduces a separately generated one-group image using the e2fsprogs libext2fs library, validated by readback and independent raw audit. Local NVMe FULL passed all six TCG profiles on 2026-12-07; every profile recorded the 5000-byte ext2 checksum FNV32=3995708437. The original image had an offline group descriptor warning; corrected P3.9c-fix1 passed strict e2fsck -fn and local FULL; no ext2 write work is admitted on this evidence alone. No existing phase gate has been waived.


P3.9c-fix1 accepted 2026-12-07: local archive SHA256 d1a5f90edae9e83da426ba4ca1f28def37b22380e567c59a1513c37c0d6f36ed; logs ZeroOS-logs-20261207-215336.zip SHA256 1a981fbaca0017fe0b0da54c123f1f705c3b8a694b35b82e5d80f7659fb8b8b9; CRC valid. SMART effective FULL 6/6 TCG, endurance=false, Rust release 21.29s, smoke 207.94s. Normal 21.51/25.27/27.27s, diagnostic 40.87/45.38/47.61s. All six ext2 5000-byte checksums FNV32=3995708437; six NVMe backing SHA256 39B98992DF46389A93B3658804DC8A72AE36A33C7B0690AA00482784E593F68E unchanged; six empty VM stderr; existing unused_unsafe warning; WHPX skipped prior FAIL_WARNINGS. Clean independent e2fsck -fn evidence run 47893839203. P3 remains open, no general writes or new hardware/endurance claim. Next bounded read-only extension: single indirect blocks; multi-group, nested paths and large file support remain open.


P3.9d local FULL accepted 2026-12-07 for bounded memory-backed single-indirect reads (max 64 KiB, one group, no sparse, nested paths or writes). Candidate SHA256 8426c1b9ca2687976ec2021d5bece65f9660fbb7a40e1b431c7cee50b6c04105; logs ZeroOS-logs-20261207-221242.zip SHA256 e876370afb8509ff382a89ca9952737d47fa683f4f62009755e2ef7a61c3ebbc, CRC valid. SMART effective FULL 6/6 TCG, endurance=false, Rust release 21.90s, smoke 213.00s. Normal 20.31/25.23/29.88s; diagnostic 41.15/46.35/50.06s. All six serial logs contain EXT2_INDIRECT_OK BYTES=53265 CASES=8 FNV32=3103856341; older NVMe 5000-byte FNV32=3995708437 retained. Six unchanged NVMe backing SHA256 39B98992DF46389A93B3658804DC8A72AE36A33C7B0690AA00482784E593F68E; six empty VM stderr. Existing unused_unsafe warning; WHPX skipped prior FAIL_WARNINGS. New independent fixture SHA256 908ca4d2f52ca5bee485f471d2b1738b639c41bcc91e080189232b5c22c33e80. Exact 11 changed/new non-documentation file blob hashes match the tested local ZIP. Offline strict e2fsck of the new fixture is pending CI; full P3.9d acceptance requires it. No large-file NVMe qualification yet. Next bounded step after clean check: actual NVMe single-indirect read coverage, preserving previous tests. Main and MASTER_ROADMAP unchanged.


P3.9d local FULL 6/6 accepted for read-only development. Owner explicitly approved deferring independent e2fsck during strictly read-only ext2 development; clean independent offline checks remain mandatory before write admission. Graphify run 47900110118 startup_failure, zero jobs; optional analysis tool, not a phase gate. P3.9e local candidate prepared for actual NVMe single-indirect reads, preserving the original 5000-byte regression, all four other partitions, GPT, and memory-backed tests. Both payloads audited; new Rust/QEMU FULL and independent offline checks pending. Candidate source not yet published; synchronize on acceptance. No main or MASTER_ROADMAP change.
