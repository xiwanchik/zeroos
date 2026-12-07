# P3.9c — local FULL result (2026-12-07)

- Source ZIP `ZeroOS-P3.9c-ext2-External-NVMe.zip` SHA256 `d42e8502a36310904ed27c11a837796f0ddde9760036dee086be90036046285a`; exact source Git tree `adb24a84cb99cd503280280594fd6bf32e5f7889` (reconstructed from ZIP; not a runtime-tested Git commit SHA).
- Logs `ZeroOS-logs-20261207-212219.zip` SHA256 `e244119ee8017a337b85de52c14ae7bf04436080e42b8ba573f507835d008ec0`, ZIP CRC valid. SMART selected FULL, 6/6 TCG PASS, endurance=false. All six VM stderr files empty.
- Normal profile durations 20.44/24.57/26.87 s; diagnostic 40.66/45.28/48.21 s for 1/2/4 CPUs respectively. Every serial log contains ordered ext2 NVMe BEGIN, RANGE_OK OFFSET=4000 BYTES=256, FULL_OK BYTES=5000 FNV32=3995708437 and DONE.
- P3 remains open; offline e2fsck, WHPX, relevant endurance and physical hardware qualification are not established by this report. No Direct/READY publication.

---

# P3.9c — external ext2 fixture (candidate)

P3.9b accepted: local source ZeroOS-P3.9b-ext2-NVMe-ImportFix.zip SHA256 68ff8ac389adf2af723d1a4e84c3a1f363a740e08bf1e92e8eb749cfc2973e2c; ZeroOS-logs-20261207-210608.zip SHA256 f2bd2a9a269a067254c1ff777118cc4b24f3ab5f9dbdb977b94bf5ad61b0a9e3, CRC valid. SMART escalated FULL, 6/6 TCG, endurance=false, Rust release 23.58s, smoke 212.11s. Independently replayed exact ext2 gate on all six serial logs (86 DMA rows per profile, four ordered NVMe markers, exact 5000 bytes FNV32 3995708437). Six unchanged NVMe backing SHA256 1C8F221CD5D2E97E8429C28ACD39B0A186D6EF4257AF83063B63F316092CF04B, six empty VM stderr, no self-test failure/panic/discarded completion markers. EFI SHA256 273FB78050BF4DC7587CD29392B066AFFB3E8C5CC4F639643E5E28CACC89B938. Existing unused_unsafe user.rs:646, WHPX skipped prior FAIL_WARNINGS. Import fix confirmed; no physical hardware or endurance claim.

P3.9c candidate — independently generated ext2 read-only NVMe fixture, pending FULL and offline e2fsck. Use e2fsprogs libext2fs (not the mke2fs executable) via host-only tests/make_ext2_external.c: 1 MiB, rev1, 4KiB, one group, 128-byte inodes, FILETYPE + LARGE_FILE, root plus hello.bin on fragmented blocks 6 and 8. Two independent executions byte-identical; library reopen, descriptor check, bitmap read, inode lookup, complete file readback PASS. Independent Python raw audit of allocation counts, directory, direct block layout and payload PASS; SHA256 3a72648edd903ac65b8d951d89a9d355261ac3f10123fa57a0b2c5a0bd829e69. Library refuses 64KiB format, so expand ONLY disposable NVMe namespace from 143905 to 145953 sectors, place fifth partition at 143872..145919 and move backup GPT to end. Preserve all prior four volume bytes, original raw and previous P3.9b compressed images and pins, original scratch/guard sectors; verify unchanged old region outside explicitly updated PMBR/primary GPT fields. New derived image SHA256 C508AEEB17A281529A5A0B6C844530436876242B623FF1C9A3586A173FE56F79, size 74,727,936 bytes; retain bounded gzip expansion and hash validation before VM launch. Kernel changes limited to expected fixture geometry, GPT slot bounds and ext2 probe partition-end check. No change to ext2 parser, write permissions, marker counts, regression gates, Developer, FastTimer or master roadmap. 21 targeted Python checks PASS; C generator compiled with warnings-as-errors and deterministic readback PASS. Rust, PowerShell and QEMU unavailable in packaging environment; mke2fs/e2fsck executables unavailable, tests/check_ext2_fsck.sh returns BLOCKED until installed. This is not a full offline consistency check or qualification for writes. Next: FULL on this candidate plus independent e2fsck -fn evidence before expanding scope. No GitHub publication.

---

# P3.9b packaging correction (runtime pending)

P3.9b packaging correction (pending FULL): Developer rejects the previous 146.66 MiB expanded ZIP (100 MiB import limit). Ship the derived image as tests/nvme-ext2-test.img.gz, materialize with a fixed 73,679,360-byte bound and existing SHA256 pin before any VM launch. Preserve original raw fixture, all kernel files, both fixture hashes, test matrix and gates. Windows uses built-in .NET GZipStream, Linux/Python uses the standard library. No Windows runtime result claimed.

# P3.9b — ext2 NVMe read-only admission (candidate)

P3.9a accepted: local source ZeroOS-P3.9a-ext2-Admission.zip SHA256 25ef2e3a36bfaabe7be68f67ae964d8866c73a7e283f32b3b5b303a8a0e0c9b2; ZeroOS-logs-20261207-204230.zip SHA256 c3087438bae76c66863a7e4369d36dc891d6dc9e26a2132b006e42996085b53a, CRC valid. SMART escalated FULL, 6/6 TCG, endurance=false, Rust release 23.90s, smoke 215.47s. All six serial logs contain one ordered ext2 range marker OFFSET=4000 BYTES=256 and six-case rejection marker, no self-test failure/panic/discarded completion, six empty VM stderr, six unchanged NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E. FastTimer high_resolution in all six; existing unused_unsafe user.rs:646. WHPX skipped prior FAIL_WARNINGS. No physical hardware or endurance claim.

P3.9b candidate: add isolated derived 143905-sector QEMU NVMe backing nvme-ext2-test.img SHA256 1C8F221CD5D2E97E8429C28ACD39B0A186D6EF4257AF83063B63F316092CF04B. Fifth GPT slot Linux data type in previously unused LBAs 110976..111103, both GPT CRCs rebuilt. Original nvme-test.img and read-test.img pins unchanged; old four volume bytes, scratch/guard sectors, namespace size and original entry ordering unchanged. Independent check restores only approved changed regions and compares all bytes to original. New fixture generated reproducibly from accepted memory image; e2fsprogs unavailable locally, independent externally formatted ext2 and offline repair qualification still pending. Windows and Linux smoke use private snapshot backing and pin checks; explicit legacy switch only in historical P0.2/P0.3 scripts. Runtime mounts exact partition via actual NVMe read-only session after memory probe, tests out-of-partition rejection, root/stat/missing/write rejection, range across fragmented blocks, tail/EOF, all 5000 bytes and FNV32 3995708437, close/stale handle. Hosts require four ordered markers plus positive 86th DMA row, keep previous 85 and memory corruption checks. 19 targeted Python static/model/fixture checks PASS; deterministic fixture regeneration and Python syntax PASS. Updated outdated static assertions for stop_controller and diagnostic QEMU arguments with same safety intent. No write permission, general mounting or Ring3 ext2 API yet. FastTimer and master plan unchanged. No Rust compiler, PowerShell or QEMU in local environment; candidate awaits FULL. No GitHub publication.

---

# P3.9a — ext2 admission (candidate)

P3.8d accepted: source ZeroOS-P3.8d-File-Handle-Isolation.zip SHA256 c9507f7b7c345767c3cce56c6f6e1c4fa8c0f7fc8f696de0fb007a2499ab035b; ZeroOS-logs-20261207-203107.zip SHA256 4f857689f022bd374a6037a786ec570e51f9a2ba9cfe29b1e60607710f1b4b21, CRC valid. SMART escalated FULL, six TCG profiles PASS, endurance=false, Rust release 24.41s, smoke 210.67s. Independently replayed exact single/pair host gate on all six serial logs: 132 results each (792 total), 72 real DMA sessions and 6024 commands each (432/36144 total), per-PID result sequences and globally increasing execution tokens, both reach four open slots before close, exact reaps and free counts. Six NVMe backing hashes unchanged 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr, no panic/self-test failure/discarded completion. FastTimer high_resolution in all six. Existing unused_unsafe user.rs:646; WHPX skipped prior FAIL_WARNINGS. No new endurance claim.

P3.9a candidate: select existing ext2 on-disk format as the initial intended primary RW filesystem, subject to future qualification; no ZeroFS, no write support enabled. See docs/P3_RW_FILESYSTEM.md for comparison, recovery policy and gates. Add bounded read-only admission driver (rev1, 4KiB, single group, 128-byte inodes, strict feature mask, flat regular-file root, allocated unique direct blocks, no sparse/indirect files yet). Hand-built 64KiB immutable embedded fixture, separate from unchanged NVMe/ATA fixtures: actual guest block/VFS stat, open read-only, directory, seek, 256 bytes crossing fragmented direct blocks, EOF and 6 malformed cases. No DMA claimed; both host gates require exact ordered range/rejection records after pair clean and no additional cache DMA markers in that interval. Old tests retained; FastTimer unchanged. Correct obsolete note-write static check to include current cache guard. Local 17/17 targeted checks PASS including independent fixture, gate negative cases, ELF and source checks; Python syntax PASS. Rust/QEMU and external e2fsprogs validation not available here. No physical device, real NVMe ext2, nested directories, writes, crash recovery or >4 GiB claim. Master roadmap unchanged. Next after qualification: real isolated ext2 disk and expand supported layout before mutation; preserve old fixtures and hashes.

---

# P3.8d — concurrent file-handle isolation

P3.8c accepted: local source ZIP ZeroOS-P3.8c-User-File-Handles.zip SHA256 baf286a6b7a63baeef0297fbb5fdac131b78bee031eb611e641c3acb923de8df; ZeroOS-logs-20261207-201322.zip SHA256 64f25e7d8878c84845029b022fd79345bf38e807d7f77334b9190a4daec3749b, CRC valid. SMART escalated FULL, six TCG profiles PASS, endurance=false, Rust release 21.55s, smoke 204.98s. Independently checked 264 ordered syscall results (44 per profile), exact PID and increasing generations, 24 actual DMA sessions per profile (2008 commands each, 12048 total), 20 no-DMA results per profile, exit 77, one open handle reclaimed per task and equal free-page counts. Six VM stderr empty, six NVMe backing hashes unchanged 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E. FastTimer active on six profiles, hold7/gap15ms, old unused_unsafe only; WHPX skipped prior FAIL_WARNINGS. No endurance claim.

P3.8d candidate: preserve single 44-call probe, then spawn two simultaneous BSP CPL3 file-probe ELFs in distinct private roots and physical pages, each with independent four-slot table and monotonically increasing IDs. Existing scheduler and service mechanism unchanged; each issues the same 44 calls and must reach all four open descriptors before either closes the first ID. Host checks 88 additional results, exact per-PID expected results, monotonically increasing global execution tokens, per-call DMA requirements, overlap, exit status 77, both automatic handle reaps and exact memory return. Pair uses cooperative BSP scheduling, not simultaneous hardware I/O or general file access from arbitrary processes/APs. FastTimer and master plan unchanged. Endurance host PID calculation now accounts for the single and paired file probes; endurance not rerun. Local targeted checks: 15/16 PASS, check_note_write.py still asserts obsolete write guard (source and check unchanged from accepted baseline). No new Rust/QEMU results.

---

# P3.8c — task-owned read-only file descriptors

P3.8b accepted: local source ZIP ZeroOS-P3.8b-MultiVolume-File-API.zip SHA256 19383c40b176095ce5f8f38f7a4eb05cee704141d4996b7f69782bb487c86688; ZeroOS-logs-20261207-195951.zip SHA256 d25ab424ca3dbc6d02caaad3cbf14b36ecfd5c2dfeb2555d82472e2ff6fef553, CRC valid. SMART escalated FULL, six TCG profiles PASS, endurance=false, Rust release 25.64s, smoke 209.43s. Independently checked 126 ordered syscall returns, identical PID, increasing generation, exactly 14 actual DMA sessions per profile (1228 commands each, 7368 total), seven no-DMA results per profile, actual exit 77 and equal free-page counts. Six VM stderr empty, six unchanged NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E. No self-test failure/panic/discarded completion. FastTimer active on all six, hold7/gap15ms, 5644 keys. Existing unused_unsafe user.rs:646 only; WHPX skipped prior FAIL_WARNINGS. No endurance claim, no GitHub commit identity asserted.

P3.8c candidate: extend existing restricted BSP file-probe syscall with task-owned read-only descriptor table (four entries, copied path, size, offset, monotonic ID per task). Existing op0/stat, op1/read_at and reserved op2 rejection unchanged. New op3/open uses stat; op4/read uses ID in word1 and private stack destination/len in words2/3; op5/absolute seek uses ID and full u64 offset, returns zero; op6/close requires zero unused fields. Descriptor read validates full requested destination before any disk operation, advances only after exact successful copy from bounded bounce, returns EOF locally. No user pointer or disk object persists; path-based lookup on fixed read-only fixtures, not a general inode identity or mutable filesystem API. Table is owned by Task and destroyed on reap; one descriptor deliberately remains open to verify cleanup. Real single RX CPL3 ELF (3877 bytes, 45 INT80 including exit) retains all 21 previous calls and adds 23, checks four slots, independent offsets, bad chain without copying, invalid RX destination without offset advance, stale ID, reopened slot with new ID, u64::MAX EOF, and automatic cleanup. Windows/Linux exact ordered result gate requires 44 results, 24 actual disk sessions, 20 no-DMA results, 37 total cache/fixture DMA sessions, matching PID/token and free pages, exit 77 and one live descriptor reaped. Existing capability still only dedicated BSP fixture, no general process access, AP/concurrent process isolation test, user writes, or >4 GiB actual file claim. FastTimer unchanged, master roadmap unchanged. 15 targeted local checks PASS including independently rebuilt ELF and synthetic parser rejection, Python syntax PASS. Rust compiler, QEMU, PowerShell unavailable locally; FULL required. Prior old static failures not requalified. Local source ZIP only.

---

# P3.8b — multi-volume Ring3 file service

P3.8a accepted with FastTimer: source ZIP ZeroOS-P3.8a-FastTimer.zip SHA256 621d5a4c04978ce50d5b09f8962d6dfb626e3d47de5d654dce98277b30f7f228, report ZeroOS-logs-20261207-195029.zip SHA256 bcd0784b3f522b5c087a87d336dad5694e460a33754dcdb2d2967979d3fdccd0, CRC valid. Workspace identifies local archive name, not a GitHub commit. FULL explicitly requested/effective, six TCG profiles PASS, endurance=false, Rust release 24.96s, smoke 207.59s. Independently checked each ordered ten-result CPL3 sequence, matching PID, increasing generation, exactly five real DMA sessions (353 commands per profile, 2118 total), five rejection results without DMA, actual exit 77 and equal free-page counts. Six empty VM stderr, six identical NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E. No self-test failure/panic/discarded completion. Existing unused_unsafe user.rs:646, WHPX skipped prior FAIL_WARNINGS. High-resolution timer active on all six profiles, 5644 keys, sleep total 87.98635s (15.589ms/key), vs same key count 149.58170s and smoke 264.66s in earlier ZeroOS-logs-20261207-194119.zip SHA256 9a2a1210568cddff4d46c4ebe85f9a76b7abc3bc7f84dce92678b2a84a86d010. Smoke reduced 57.07s (21.56%), 54.92% shorter than historical 460.47s baseline with fewer tests. Keep qualified 7/15ms pacing and FastTimer unchanged. No endurance or real hardware claim.

P3.8b candidate: extend existing bounded BSP-only experimental stat/read_at syscall 0x5b02 to FAT32, NTFS and exFAT, sharing scoped VFS open/seek/read/close across existing read-only partitions. Original 64-byte request remains compatible for paths up to 24 bytes; longer paths up to 40 bytes use variable tail with full private-stack extent checked before reading it (max 80 bytes); 256-byte bounce and no partial copy on errors unchanged. Same original ten calls plus eleven: FAT32 stat and tail, NTFS resident stat/read and fragmented range, exFAT long-name stat/fragmented and contiguous ranges and malformed chain (no user copy), unsupported mount and extended request crossing stack end (no DMA). Actual CPL3 checks exact bytes and untouched tails; expected ordered 21 results, 14 real disk sessions and 7 rejects with no DMA, increasing tokens, exact exit and reclaim. ELF independently rebuilt, single RX segment 2069 bytes, 22 INT80 instructions including exit. Windows and Linux gates require all results and exact total DMA-session count 27. All original regressions retained, unchanged fast timer. No user persistent handles, AP file service, general RW FS or arbitrary process access yet. 14 targeted checks PASS plus check_elf_image PASS, Python syntax PASS; extra check_task_elf stale terminal-source assertion reproduced on accepted FastTimer; six previously documented old failures remain not requalified. Kernel Rust, PowerShell and QEMU unavailable locally; candidate requires FULL. Master plan unchanged; local source ZIP only.

---

# P3.8a — host high-resolution key timer variant (pending)

P3.8a host-timer variant (pending FULL): the accepted P3.7d report measured 261.82 s smoke, 5578 keys and 147.71249 s actual key sleeps versus 83.67 s nominal (15 ms per key), approximately 64.04 s additional host wait. Use Windows high-resolution auto-reset waitable timer (CreateWaitableTimerExW, Windows 10 1803+) scoped to fast15ms key gaps, with monotonic minimum enforcement and finite wait timeout. Keep 7 ms hold/15 ms gap, same QMP requests, same guest sources, all six profiles, all gates and test deadlines. No global timer-resolution change or busy spin. Initialization fallback is explicitly logged, runtime wait failures propagate; handle disposed in finally. ZEROOS_QMP_LEGACY_TIMER=1 restores previous timer; baseline/safe/slow/endurance and benchmark-only/VerifyWhpx stay on legacy sleep. Record requested policy and actual timer per profile. Linux unchanged. Estimated savings up to ~60 s on P3.7d workload, not measured; new Ring3 tests add work. Windows timer compilation/runtime and Rust/QEMU not qualified in this environment. No phase/acceptance advancement.

---

# P3.8a — bounded Ring3 file service

P3.7d accepted: local source ZIP ZeroOS-P3.7d-exFAT.zip SHA256 04f217845a021bc6650081cf2d4bad10c70c62f26e83c91d863ca9e5e2731e8f; ZeroOS-logs-20261207-192519.zip SHA256 a861e049502f8cb488b260e62a0a7fbdadae476ca21b40c0b5dfec9dcf3f0a2b, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust 21.40s, smoke 261.82s. Independently verified nine ordered exFAT API markers and 114 actual NVMe commands per profile (684 total), prior 13 raw/fixture session records, six unchanged NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr, no panic/failure/discarded completion. Workspace name matches local source archive; no GitHub commit identity asserted. Existing unused_unsafe user.rs:645, WHPX skipped prior FAIL_WARNINGS. No endurance claim.

P3.8a candidate: first narrow BSP-only experimental Ring3 file capability, actual separately assembled ELF via INT80 0x5b02. Acknowledged ownerless blocked task, 64-byte copied request, private RW stack only, bounded 256-byte bounce, stat/read_at of FAT16 through actual scoped NVMe/VFS open/seek/read/close. No user VA dereference, no DMA into user pages, no partial user copy on failure, no retained request pointer after service. Other tasks receive ENOSYS; AP path unchanged. Actual CPL3 program checks stat 700, fragmented range 200 + unchanged tail, EOF at u64::MAX, missing and corrupt chain, RX destination and crossing request pointer, oversized len, unsupported op and invalid path, exact 77 exit, six-page reclaim. Host requires ten results in order, same PID, increasing generation, exactly five real DMA sessions and none on five rejected requests, matching pre/post free pages. One fixture process only, synchronous bounded disk service on BSP, no general user fd ABI, no AP file support, no filesystem writes or >4 GiB file claim. All earlier regression gates and fast15ms pacing preserved. Rust/QEMU pending; local source ZIP only.

Local candidate packaging verification: 14 targeted checks PASS (check_user_file, check_test_modes, check_storage_runtime, check_storage_write, check_task_block, check_terminal_contract, check_fat16, check_fat32, check_exfat, check_ntfs, check_vfs, check_user_asm, check_task_lifecycle, check_task_table); Python syntax PASS. Updated the four stale static contracts for current ownership/cache/stop, write guard, resolve_block and input queue, without altering runtime gates. Broader sweep not completed; six observed failures (check_ap_async, check_ap_elf_reuse, check_ap_preempt, check_boot_modes, check_boot_profile, check_context_asm) reproduced on accepted P3.7d sources, not resolved in this candidate. No claim that entire local suite passes. Rust/QEMU qualification pending.

---

# P3.7d — exFAT common file API

P3.7c accepted: 419512fe3f6403a27ed74cf533271534aab8e2d1, ZeroOS-logs-20261207-191117.zip SHA256 c908d3522138031a50fc609c11ca932d90b0c74c463890cb6617fe1e845ff9ad, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 25.33s, smoke 265.59s. All six NTFS ordered API sequences and 286 commands per session, six identical NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe. No new endurance claim.

P3.7d candidate: exFAT bounded read-only stat and range API sharing full allocation-chain validation with whole-file read; preserve ASCII root-only and 32-cluster limits, reject cycles, unallocated and metadata clusters before copying data. Real exFAT scoped session exercises five entries, case-insensitive names, cross-cluster fragmented and contiguous ranges, tail and EOF, independent offsets, bad/free chain rejection without advancing or altering output, capacity and stale handle. Windows/Linux exact ordered markers and real DMA gate, all preceding tests retained. Repair outdated static assertions for QMP key helper and whitespace in spawn_runtime_elf; no test pacing changes. No user ABI, general RW FS or large-file qualification yet. Rust/QEMU pending. Local complete importable source ZIP based on supplied accepted archive; no GitHub commit claimed. Local check_test_modes.py, check_exfat.py, check_vfs.py, check_ntfs.py PASS (static/fixture/model); Python smoke and QMP syntax PASS.

---

# P3.7c — NTFS common file API

P3.7b accepted: 4b8418eb8f75e846f858caa8b6da75d0ad2140d4, ZeroOS-logs-20261207-190148.zip SHA256 28e3fcc4fcfa47551dd2df95f17ed1e8bf9f0f25325234818a334596ccddd8f5, CRC valid. FULL explicitly requested/effective, six TCG profiles PASS, endurance=false, Rust 24.52s, smoke 272.55s. Independently checked all six exact ordered FAT32 API sequences, 109 actual commands per new session (654 total), old FAT16 87 commands/session, 9 prior one-command raw cache sessions/profile. Six VM stderr empty, six NVMe backing hashes unchanged 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E. No self-test failure/panic/CPU_FATAL/discarded completion in serial logs. 5578 keys, actual sleeps 146.63101s, hold7/gap15ms. Existing unused_unsafe user.rs:645 only. WHPX skipped prior FAIL_WARNINGS. No new endurance claim.

P3.7c candidate: extend scoped read-only file API to existing bounded NTFS fixture. Share existing validated name/MFT sequence lookup with whole-file read; stat checks directory/data size agreement, ranged reads use fixed FILE record for resident bytes or validated run mapping for nonresident bytes. Actual NVMe session verifies two-entry root, missing and read-only rejection, four handles/capacity, resident offset6 length12, range offset4080 length256 crossing extent boundary, tail100 bytes, EOF at u64::MAX and unchanged output tail, independent cursors and stale handle rejection. Eight ordered markers and one additional positive DMA session, existing FAT16/FAT32 and all earlier gates preserved. This qualifies only the supported synthetic NTFS profile; no write, compressed/sparse/encrypted or general Windows volume support, no real-volume qualification, no CPL3 file ABI yet. Fast15ms pacing unchanged. Rust/QEMU pending.

---

# P3.7b — FAT32 common file API

P3.7a accepted: f8a29c460661e1e6c737ce4b4049658fe7dd0edb, ZeroOS-logs-20261207-184636.zip SHA256 cbf56eb8677735d1bb1a933b1a76f9531f127c241c05156cbef47b19e1ce861d, CRC valid. FULL explicitly requested/effective, six TCG profiles PASS, endurance=false, Rust 22.46s, smoke 258.41s (17.67% shorter than prior 313.86s, 43.88% shorter than original 460.47s). Independently checked seven exact ordered FILE_API markers in each serial log, 87 actual commands per new session (522 total), no panic/failure/discarded completion. Six VM stderr empty, six NVMe backing hashes unchanged 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E. 5578 keys, actual sleeps 145.73064s, hold7/gap15ms, all old gates pass. Existing unused_unsafe user.rs:645 only. WHPX skipped prior FAIL_WARNINGS. No new endurance claim.

P3.7b candidate: FAT32 implements stat and bounded ranged reads in existing common scoped VFS API, preserves legacy whole-file driver. IOFILE now also opens actual FAT32 partition and verifies root catalog of three entries, 900-byte fragmented file, 256 bytes at offset500 then 144-byte tail with untouched buffer, independent positions, EOF at u64::MAX, read-only and capacity rejection, malformed chain and stale-handle rejection, cleanup. Separate real uncached session with positive DMA evidence and eight exact ordered host markers, all previous FAT16 and NVMe gates retained. FAT32 remains read-only; no >4GiB file claim, no CPL3 file ABI or general RW filesystem yet. Qualified fast15ms pacing unchanged. Rust/QEMU pending.

---

# P3.7a — scoped read-only file API and faster host pacing

P3.6d accepted: 71583b64ff6a3d578c85b54f575b99fa3a1bad59, ZeroOS-logs-20261207-182351.zip SHA256 15c126720b11e5f8ca4d34b94e3d33b0bd9402fcd1dd15164e2ea5245bee9b28, CRC valid. SMART escalated FULL, six TCG profiles PASS, endurance=false, Rust release 17.02s, smoke 313.86s. Independently inspected six exact quiesce marker sequences: busy rejection, drain CID2, Flush CID3, stop, blocked access, fresh CID1 reopen; nine cache DMA rows each, six empty VM stderr, six unchanged NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E. No self-test failure/panic/discarded completion. Existing unused_unsafe and new unused assignment in quiesce probe (fixed in next candidate); WHPX skipped prior FAIL_WARNINGS. No new endurance claim.

P3.7a candidate: first common file API increment, session-local four handle slots, monotonically increasing IDs (no reuse in same mount session), read-only open/stat/absolute u64 seek/read/close, offset updates only on success. FAT16 implements actual ranged data reads with full bounded chain validation; other backends explicitly Unsupported for new API, legacy whole-file APIs unchanged. IOFILE real NVMe FAT16 probe: open 4 slots, reject overflow/missing/path/mount/write, 200 bytes at offset500 across fragmented clusters, independent handle positions, EOF including offset 4 GiB (not proof of >4GiB files), corrupted chain rejected without advancing, stale ID rejection, close all. Separate scoped uncached read session, positive actual DMA and exact markers, preserves old VFS/cache accounting. No CPL3 file ABI, persistent process handles, directory mutations or general RW FS yet. Host pacing default 7/15ms candidate; SAFE_KEYS=1 restores qualified 15/30ms, BASELINE_KEYS=1 30/60ms, SLOW_KEYS=1 50/120ms, endurance baseline unchanged. All six profiles and gates unchanged except new API evidence. Runtime speed unmeasured; Rust/QEMU pending.

---

# P3.6d — clean flush policy and storage quiesce

P3.6c accepted: e5580d5a027d2998d815ea65836245a7e923640b, ZeroOS-logs-20261207-180000.zip SHA256 b0702be8c61d894fb1572fc17668f9cf34b44ea871690965ec7f78e934db857a, CRC valid. SMART escalated FULL, six TCG profiles PASS, endurance=false, Rust 16.54s, smoke 302.86s (34.23% shorter vs 460.47s prior). All six coherence sequences: normal original zero FNV32 1299645893 ->127087045->1299645893; diagnostic 127087045->1810274757->127087045. Twelve real guarded writes/Flush/stop sessions, 74 DMA commands each, fresh CID1 readbacks, restored markers. Six unchanged NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr, existing unused_unsafe. WHPX skipped prior FAIL_WARNINGS. Fast 15/30ms pacing qualified in this FULL: 5476 keys, 194.474s actual key sleeps; no further pacing change this iteration. No endurance claim.

P3.6d candidate: explicit clean-cache durability policy (no deferred dirty writes; existing fixture FUA + flush). BSP quiesce rejects pending I/O without mutation, invalidates clean cache, flushes valid saved queue with exact CID, stops controller, checks BME disable before setting quiesced; failed transports remain poisoned. No saved queue path checks stopped controller. While quiesced all valid reads/writes rejected; resume permits fresh lazy open only, no retained queue. HALT now requires successful storage quiesce. IOQUIESCE after prior coherence: start actual single-sector read CID2, reject busy, drain, flush CID3, stop, idempotent quiesce, verify blocked access and unchanged raw destination, explicit resume, scratch cold miss CID1 then warm hit with original bytes. Separate ordered markers and ninth raw cache DMA miss in both host gates. No ACPI sleep, physical laptop power state, normal SHN notification, general FS durability or crash-recovery claim. All previous regressions and fast test pacing preserved; Rust/QEMU pending.

---

# P3.6c — cache write coherence and host pacing

P3.6b accepted: 7608697103fb6301653c2d48dd5f00b40787573b, ZeroOS-logs-20261207-174327.zip SHA256 7fd39f3920fe5c9b07269a02b8457cad6aedca5a4dc7c58f21860277d1cfb6a5, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 18.91s, smoke 460.47s at baseline 60ms pacing. Independently checked 39 VFS rows, request/hit/DMA accounting and CID/head/phase. Each normal 436 logical/20 hits/416 real commands; each diagnostic 669/28/641. Totals 3315/144/3171 (4.34% fewer commands). Six unchanged NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr, existing unused_unsafe. WHPX skipped prior FAIL_WARNINGS. No endurance claim.

P3.6c candidate based on host-only pacing commit d3228a62687124be2e3377fc2ad9fc60a04197d5 (same accepted P3.6b kernel before this change). Extend IOCACHE with actual authorized scratch LBA8190 write coherence: warm original, hit, verify existing allowed bytes, FUA write distinct known pattern + explicit flush, guard sectors and checked stop/BME disable, require all cache tags invalid and queue absent, read new bytes via fresh CID1 miss then hit; restore exact original by same path and verify. No external disk writes, no new dirty-cache policy, no manual invalidation in coherence loop; test real existing write path. Old raw cache checks preserved, 3 additional DMA misses and two separately logged write sessions, ordered evidence and independent FNV32 for zero/a/b = 1299645893/127087045/1810274757. Full six profiles, original backing/EFI checks, accelerated 15/30ms QMP with baseline override and telemetry, no skipped gates. Runtime/QEMU pending; no measured acceleration claim. Laptop requirement retained; master order unchanged.

---

# P3.6b — host test pacing optimization (pending)

Host test pacing candidate (P3.6b kernel unchanged, still awaiting FULL): user requested shorter test runs. Measured last accepted P3.6a smoke 451.24s: QMP/runtime 410.68s (91.0%), boot 37.48s, remaining 3.08s. Guest marker wait totals 12.60s across six profiles. Reduce default actual QMP send-key hold/interval 30/60ms -> 15/30ms, enable TCP_NODELAY on local QMP, consolidate three duplicate key loops without changing key sequences. Record actual key count, RPC and sleep time per profile in test-timing.txt. ZEROOS_QMP_BASELINE_KEYS=1 restores 30/60ms; ZEROOS_QMP_SLOW_KEYS=1 restores 50/120ms; Windows endurance retains 30/60ms unless slow explicitly selected. Linux diagnostic input uses same default and overrides. No guest injection shortcut, no test count/markers/deadline/snapshot/EFI change, no parallel VMs or silent fallback. Target 4–5 minutes, unmeasured; faster cadence requires FULL and must fail closed on missing markers. If pacing causes regression, qualify baseline or adjust pacing before acceptance. No new runtime results.

---

# P3.6b — VFS clean read cache

P3.6a accepted: f5da704f34d4e504783daad3f52d851733046d4a, ZeroOS-logs-20261207-165422.zip SHA256 46e4797add96bdc0b0fba6a50aa4d64dba5751206c871f6d53a86224aa1b7c8a, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 17.77s, smoke 451.24s. Independently parsed all 60 raw cache reads: 30 hits and 30 one-command DMA misses, exact LBA/index/CID, each profile CID32..37, invalidation at CID36, bounds and eviction checks. Six unchanged NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr, no self-test failure/panic/discarded completion. Existing unused_unsafe user.rs:645; WHPX skipped prior FAIL_WARNINGS. No new endurance claim.

P3.6b candidate: integrate the existing eight-sector clean cache into ordinary persistent VFS read/refresh sessions for FAT16/FAT32/NTFS/exFAT. Cache keys are absolute namespace LBAs. Full one/two-sector hit returns a copy without an NVMe read command; partial hit keeps the original bounded two-sector DMA request. Cache entries are copied only after valid CQ acknowledgement and guard checks; invalidate on reset/write sessions, fresh queue open and detected transport failures. BSP scoped MMIO/BME still spans each synchronous VFS session, including hits, not each read; no dirty data, FUA + flush and independent write readback remain uncached. Ordinary async requests remain uncached. All old file checks, exact logical read-request counts, reuse and CID/head/phase and six write reset sessions retained; separate VFS hit/DMA markers must reconcile and show nonzero hits per tested profile. Raw cache test remains unchanged. This tests reduction in commands, not measured power savings. Runtime write-coherence qualification and suspend/flush policy still pending. No new Rust/QEMU results claimed. Laptop design requirement remains in AGENTS.md; master order unchanged.

---

# P3.6a — clean read-through block cache

P3.5d accepted: 11160927e3632a3e7dcff851fd624a45191ec506, ZeroOS-logs-20261207-090718.zip SHA256 b4267c9d1f3cddf464406574c9847da176496f639c5d11661baa04513c5791f0, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 21.82s, smoke 451.51s. Independently parsed all six ordered SC128 -> exact blocked PID/generation -> -EIO u64 18446744073709551611 -> actual CPL3 exit -> reap -> explicit reset -> CID0..32 -> FNV32 86269381 -> reclaim/empty with exact original free frames. Normal bad CID568/600/600 and diag203/235/235. Six NVMe backing hashes unchanged 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr. No self-test failure, panic or discarded completion in serial logs. Existing unused_unsafe at user.rs:645; WHPX skipped prior FAIL_WARNINGS. No new endurance claim.

P3.6a candidate: bounded namespace-local clean read-through cache, eight direct-mapped 512-byte sectors (4096 bytes data plus tags). Owner/IF/root/busy/failed and LBA checks before lookup. Hits return without MMIO/BME, misses use existing scoped persistent queue and exact one acknowledged real read, publish only after DMA guard/disable/CID validation. Explicit invalidation before reset/write sessions, diagnostic error submission and reset; no dirty data, no delayed write or new flush semantics. Existing VFS and async paths deliberately remain uncached pending integration/coherence qualification. IOCACHE after all old runtime tests: exact ten reads (5 hits, 5 real DMA commands), colliding 7/23 and independent 24, invalidate at CID36, exact byte checks, out-of-range rejection and unchanged output/CID, final CID37. Windows and Linux gate actual command counts and ordering; legacy read/write evidence unchanged. Rust/QEMU pending; no battery or actual laptop performance claim.

Owner requirement 2026-12-07: laptops as well as desktops (issue #2 comment 7467623384). Preserve energy-aware design, eventual storage quiesce/flush/reset for suspend, supported APST/ASPM, ACPI/EC battery/lid/thermal, CPU power policies, laptop input, wireless and integrated/hybrid display qualification at applicable phases. No premature hardware enablement, no change to master phase order.

---

# P3.5d — process I/O error delivery and explicit reset

P3.5c accepted: 9f64275dd74f545f3f2ca33f1ff1ed83457dc220, ZeroOS-logs-20261207-024529.zip SHA256 76561df11cf26eaf65af2a7972a31b5d71a34d704f1714c3c51e71c431d1aee6, CRC valid. FULL requested/effective 6/6 TCG, endurance=false, Rust release 18.86s, smoke 433.13s. Independent ordered cancellation parser verified six old/new PID pairs, exact distinct tokens, two stale-reject attempts per profile, no old wake/exit, CID +32 twice, same free count before/after, replacement CPL3 digest exit and reap. Normal free 46259/111763/504919, diagnostic 46249/111753/504909. Six backing hashes unchanged 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr, existing unused_unsafe user.rs:645, WHPX skipped prior FAIL_WARNINGS. No new endurance claim.

P3.5d candidate: explicit IOERROR disposable fixture, only diagnostic path bypasses range validation for one read of BLOCKS. Actual CQ SC=128 with exact pending CID/SQID/SQHD/phase/deadline and untouched entire DMA page; verify controller stop and PCI DMA disable before marking diagnostic recovery permitted. Deliver -EIO (u64 18446744073709551611) to exact blocked BSP waiter; require actual CPL3 exit with that value. After reap, IORESET permits fresh open only for this verified stopped diagnostic failure; new read starts CID0, completes CID32 with digest, IOCHECK verifies original free count and empty task table. No automatic replay, ordinary range rejection unchanged, other transport failures remain poisoned. No general recovery from physical device failure or AP error qualification. Existing tests retained; endurance PID accounting advanced two. Rust/QEMU pending.

---

# P3.5c — cancel and reject stale completion

P3.5b accepted: 16f6348e750ba38f061bc6a6f6bee425ca1d8ab3, ZeroOS-logs-20261207-022537.zip SHA256 06154cd998fed6a50a7fa7e79547851bf0c3bf64d061b1cebab77044770200e6, CRC valid. FULL requested/effective 6/6 TCG, endurance=false, Rust release 16.86s, smoke 429.26s. Independently parsed all ten I/O waits (six BSP, four AP), exact generation/PID, zero blocked slices, each peer gains exactly 32 slices and increasing data, real CPL3 digest exit and reclaim/empty. AP block/exit APIC1 in both FXSAVE and XSAVE, two 1CPU unavailable markers. Normal CIDs471->503->535 on SMP; diagnostic106->138->170. Six unchanged NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr, existing unused_unsafe, WHPX skipped prior FAIL_WARNINGS. No new endurance claim.

P3.5c candidate: explicit IOCANCEL fixture after all existing BSP/AP tests, empty task table. Submit actual 32-sector read; cancel and reap ownerless blocked BSP task before polling, verify exact six frame return while reserved DMA still active. Spawn replacement in empty slot, allow it to block independently while old request drains. Verify old PID and wrong token for replacement cannot deliver completion; verify replacement remains blocked on distinct generation; submit replacement read on same queue, exact digest exit. IOCHECK requires both requests done, empty task table and exact original free count after reap. Host checks twelve ordered records, no wake/exit of cancelled PID, CID +32 twice, generation and free count. No NVMe abort command or guarantee of immediate hardware cancellation: cancel detaches process, safe drain uses kernel buffer. Actual device error wake and AP cancellation still pending. No new Rust/QEMU results claimed. Optional endurance PID accounting advanced by two. Master plan unchanged.

---

# P3.5b — AP CPL3 I/O wait

P3.5a accepted: b619b617e826af9b179533df6188551ddfd1f304, ZeroOS-logs-20261207-021427.zip SHA256 cfa5547b00b332c1193d8758be6c5dd43e520877454801351d14d4af463f6b53, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 24.43s, smoke 414.27s. All six exact BSP I/O wait sequences: 1/2/4 CPU waiter PIDs 1014/1021/1025, block/wake slices=0, identical PID/generation, normal CID471->503 diagnostic CID106->138, FNV32 and actual CPL3 exit 86269381, each BSP peer gains exactly 32 slices and increasing private data, reap two and empty task table. No discarded completion or self-test failure. Six unchanged NVMe hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe. No new endurance claim.

P3.5b candidate: extend dedicated fixture I/O wait to qualified single-segment AP ELF, preserving BSP path and all prior tests. AP gate saves actual syscall 0x5b01 as reason 7; BSP only blocks after exact validated AP ACK and lease release; capability check and ENOSYS for ordinary ELF. Same PID/generation completion path, no DMA into user pages. Separate IOWAITAP command; 1 CPU explicitly unavailable; SMP test after existing BSP test with new BSP peer, AP blocked/wake slice equality, digest exit, same APIC and FXSAVE/XSAVE mode, exact reclaim, peer progress, CID +32. Endurance PID accounting updated; opt-in unchanged. No general file ABI, concurrent wait queue, cancellation/error qualification yet. Rust/QEMU pending.

---

# P3.5a — BSP CPL3 I/O wait

P3.4b accepted: c70e6bb7a443912835084e68c5478479252cec2b, ZeroOS-logs-20261207-015724.zip SHA256 0db945e19f069480939e499fcd3146212f39e14da7ea491785e9b7572a4e9db0, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 17.19s, smoke 392.55s. All six 32-sector batches FNV32=86269381 and six 3-sector batches FNV32=566966469, normal CID436->468->471, diagnostic CID71->103->106, all six bounds markers, 210 real sectors. Independent replay of all 16 worker pairs shows increasing slices and data. Six unchanged NVMe hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr, EFI SHA256 7D93C6D1A45DCAF71C37DE0EC0060C40956D7D03EE79D091D660DDB23AA2918D. WHPX skipped prior FAIL_WARNINGS, existing unused_unsafe. No new endurance claim.

P3.5a candidate: dedicated BSP CPL3 fixture syscall 0x5b01 (distinct from graphics and pair syscalls) requests a fixed 32-sector read and blocks the exact acknowledged execution generation. Only explicitly spawned fixture ELF has the capability; ordinary BSP ELF returns ENOSYS, AP path unchanged. Controller submits/polls actual async read and copies acknowledged sectors into a digest; exact PID + generation and blocked ownerless context required to write result to saved RAX, then ready; stale/cancelled/reaped waiter discards completion without process-memory DMA, I/O errors return -5. The 21-byte probe payload was assembled/disassembled with GNU as/objdump; full Rust/QEMU execution pending. Host exercises after existing PERF and old regressions, new BSP peer and waiter, verifies order, unchanged blocked slice count, CID +32, peer progress, real CPL3 exit with digest, kill/reap/empty. Optional endurance next PID adjusted; no change to 30-minute gates or master roadmap. No AP waiter, general VFS async ABI, cancellation/error qualification, or cache claim yet.

---

# P3.4b — bounded asynchronous read requests

P3.4a accepted: 7d26071ba67fe7289afceee19dd78557c7907921, ZeroOS-logs-20261207-014714.zip SHA256 104a2b4bf40cc56e827cb60a0627b38108b3fececf5b762624d8e1d894da9bd7, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 18.33s, smoke 395.59s. All six actual 32-sector batches FNV32=86269381; normal CID436->468, diagnostic CID71->103. All 16 worker pairs increase both slice and private data counters; six final empty task tables. Six backing hashes identical (9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E), six empty VM stderr, existing unused_unsafe warning, WHPX skipped prior FAIL_WARNINGS.

P3.4b candidate — generic bounded kernel read list of 1..32 valid LBAs, copy request before starting, reject invalid/empty/oversized and busy admission without mutation. Driver returns actual acknowledged sector copy, index/LBA/CID/last; content and checksums move to terminal fixture consumer. Same reserved DMA buffer, one in-flight command, preserved queue and MMIO scope, no user pointer. Existing 32-sector worker overlap retained; second variable-length list [24,7,23] checks actual bytes and independently calculated FNV32=566966469, CID continuation and busy/invalid range guards in FULL. This is not a user-facing filesystem or task blocking API; those remain pending. No new Rust/QEMU results claimed. Short FULL, endurance opt-in.

---

# P3.4a — cooperative asynchronous read

P3.3-fix1 accepted: eab057813a00f104fe476932ad518263a497b945, ZeroOS-logs-20261207-013537.zip SHA256 4eae0d158da80e28d175404d42efdaf3905cc06eae1a6192d83213380e5e5177, CRC valid. FULL 6/6 TCG, endurance=false, Rust release 17.11s, smoke 390.76s. All 12 extended migration records correctly framed across two SMP diagnostic profiles; all three diagnostic NVMe real SC128, 3000ms intentional deadline, reset/read recovery and split markers, 39 read session rows; all six NVMe backing hashes unchanged and VM stderr empty. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe. No new endurance claim.

P3.4a candidate — cooperative asynchronous raw read fixture: nvread submits 32 alternating LBA7/23 reads one at a time into reserved DMA buffer, each completion observed once per main loop after normal BSP/AP scheduling; each MMIO alias released before any context switch, bus mastering remains enabled during request only. Check all 16384 bytes and DMA guard; independent expected FNV32 86269381, CID continuity, exact worker progress before/after in all six short FULL profiles. Synchronous session entry rejects competing requests; write wrappers refuse while busy without poisoning active read; no automatic replay. Initialization can still be synchronous; uses polling, one outstanding command, fixed fixture, no general VFS async or sleeping process I/O API yet. Failure permanently poisons controller and attempts stop/disable, reserved pages never released. Endurance remains opt-in. New Rust/QEMU pending.

---

# P3.3-fix1 — migration record framing

P3.3 FAIL: 4409c7877fe45e485a7f4b6bd99499d68a29707c, ZeroOS-logs-20261207-012428.zip SHA256 98725ffc3aeec14678b398fe80cd4fe81089f57152dd3b582d9fdfd2b16f0730, CRC valid. FULL explicitly requested/effective 5/6 TCG, endurance=false, Rust release 16.81s. All three diagnostics contain ordered real NVMe error SC=128 CID=1 (raw CQ status 2164326401, SQ 65537), error stop, successful read, expected timeout and deadline=3000ms, deadline stop and fresh split read. All six backing hashes unchanged, all VM stderr empty. Only 2-vCPU diagnostic failed; host storage/recovery/write/profile checks all True. Exact XSAVE migration regex finds five rows rather than six: first line is 'iZEROOS_P2_XSTATE_MIGRATION BSP_YIELD APIC=0 PID=46 GEN=6 ROOT=5607424 VALUE=46'. Remaining five rows and AP timer/migration OK present. Producer event() does not delimit an unfinished terminal echo. This demonstrates at least one failing strict regression gate, not evidence of failed NVMe recovery.

P3.3-fix1 candidate: emit a fresh serial line at the shared migration event producer before each record, preserving exact marker content and all six-row checks. Add host mismatch diagnostics and static producer contract; no changes to NVMe logic, no relaxation of FULL gates, no endurance repetition. Rust/QEMU pending. P3.3 remains unaccepted until FULL.

---

# P3.3 — error and deadline reset qualification

P3.2 accepted: c2020a212e183afc04177c1e2a376c51cb8640c9, ZeroOS-logs-20261207-010652.zip SHA256 a0c3db6e6b7aae3fd6d9a025893387d5be8b41906e7962f951aa8778fa2a8d6a, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 16.49s, smoke 381.34s. Exact real split markers in all 3 diagnostic profiles, seven original read commands and CQ head3, all 39 persistent session rows and 27 reuse rows with exact CID/head/phase and six diagnostic stopped write/readback sessions per profile. Six unchanged NVMe hashes, six empty VM stderr, no timeout/overflow/self-test failure. EFI SHA256 C4C319A4FF865EE8E979C600120E0A563C3A89062B5C095027EBE1D987B7E605. WHPX skipped prior FAIL_WARNINGS, existing unused_unsafe user.rs:644. No new endurance claim.

P3.3 candidate — diagnostic error and deadline reset qualification. Real read-only LBA-out-of-range CQ status SC=128, exact CID/SQID/SQHD and untouched DMA guard; retain pending token, reject any new begin/poll on poisoned queue. Stop controller and verify RDY=0, disable PCI bus master, reinitialize then validate exact fixture bytes. Submit valid read and intentionally defer polling until actual production 3-second deadline; verify token retained and submission rejected, repeat reset/disable and fresh split read plus all existing fixtures. This is deliberate completion-service delay, NOT a real controller hang or proof of recovery from physically failed device. Shared stop_controller used for existing runtime error and reset paths; reject invalid CSTS readback, attempt disabling DMA on failed initial enable. Runtime failures remain permanently fail-closed, no auto replay or async I/O yet. Both host gates require exact ordered recovery evidence. Short FULL, endurance remains opt-in. No new Rust/QEMU results claimed.

---

# P3.2 — split single-command submission/completion

P3.1 accepted: 1a3be7bf7e40f8101294f79e3b73be2b00d1c4b4, ZeroOS-logs-20261207-005328.zip SHA256 a1a58e8ae8a3073f22cd805e3fd8af8b384d2cf4c770d19eb0cc4f8713bf2077, CRC valid. FULL requested/effective 6/6 TCG, endurance=false, Rust release 15.92s, smoke 380.96s. 39 persistent read sessions, 27 reuse rows. Normal profiles 89+73+73+92+109=436 commands in one queue generation each; diagnostic profiles five initial read sessions through CID416, two after reset through CID182, final CID71; exact six stop markers per diagnostic. All six backing hashes identical, six empty VM stderr; prior unused_unsafe warning; WHPX skipped prior FAIL_WARNINGS. No new endurance claim.

P3.2 candidate — split single-command submission and completion. Queue owns one pending token with CID, SQ tail, start and timeout. begin refuses busy/failed queues without new DMA; poll is one bounded observation, validates controller readiness, deadline, CQ phase, CID, SQID, SQHD and status; only successful CQ doorbell acknowledgement clears pending. Faults retain token and poison queue; outer existing reset/disable path remains. Existing synchronous submit calls begin/wait, so no task-level asynchronous I/O yet. Diagnostic first real LBA7 read exercises duplicate begin rejection, poll/wait, exact DMA bytes/guard, idle poll rejection, and one exact host marker, retains original seven commands and wrap evidence. No injected actual timeout/reset yet; next qualify failure path, then nonblocking runtime I/O. Short FULL required; existing optional endurance unchanged. New Rust/QEMU results pending.

---

# P3.1 — separate routine FULL and endurance

P3.1 test-policy adjustment approved by owner: routine FULL retains all six short TCG regression profiles and P3 NVMe checks; 30-minute endurance is now explicitly opt-in via start.ps1/smoke.ps1 -Endurance or FULL-ENDURANCE.cmd. Existing Developer FAST/SMART/FULL choices unchanged. SMART escalation to FULL does not implicitly request endurance. Every test-mode.txt records endurance=true/false; only a FULL report with true and complete three-profile endurance evidence counts for long-load qualification. Prior P2 accepted evidence retained; repeat endurance for relevant runtime changes and phase closure as agreed. No kernel changes from e50af7b, no new Rust/QEMU results; P3.1 still awaiting FULL.

---

# P2 final acceptance / P3.1 candidate

Manual P2-RUNTIME-9 accepted; P2 CLOSED 9/9 within bounded QEMU TCG profile. Qualified source 8cdc173b776f5a32a783781c9298594f3baaf0d6, ZeroOS-logs-20261207-000733.zip SHA256 e0bafb0bf128ddb25f5cb2bb4ecc521c2ce29213e895ae25bdb7dbfc2f25bdbb, CRC valid. FULL requested/effective 6/6, Rust release 16.96s, smoke 5807.09s. Endurance 1/2/4 CPU: 268/251/252 cycles, guest 1803.439/1801.924/1801.517s, GUI 27/26/26 open/close cycles; independent replay verifies all 771 cycle snapshots and all 79 GUI pairs for each worker's increasing slices/private counter, exact loaded free pages, increasing input, stable PID sets, final empty task table and exact free page return 46271/111775/504931. Six equal NVMe backing hashes 9A21AC9496DB61E4D84239925E5FEC2E0A248DFA8EB96C78260406FD553FF96E, six empty VM stderr, no IRQ overflow or self-test failure in serial logs. Six KEY and six MOUSE latency rows: P99 key 9022..11811 us, mouse 10873..12095 us; samples KEY64 each, MOUSE33 normal/51 diagnostic each. 14 CPU scheduler rows each N64; P99 BSP 1 CPU 12099/11998 us, 2 CPU 170/328 us, 4 CPU 262/454 us, AP P99 25..67 us, HLT 665..926 per mille. EFI SHA256 F24BEF7EDB48F422DCCF1D4B96945DA77FFA4B7FE93DFF44A71F0296F0FD0F6E. No claims beyond enabled x87/SSE/AVX, Q35, bounded ELF and qualified TCG; WHPX skipped prior FAIL_WARNINGS, existing unused_unsafe. Master roadmap gates met; no plan modification.

P3.1 candidate — persistent read queue ownership: retain actual acknowledged IO Queue (CID, SQ/CQ indices and phase) between ordinary VFS read/refresh sessions. BSP APIC/root/IF ownership, same reserved DMA pages, scoped MMIO, bus mastering disabled at every boundary, verify CC/CSTS and queue identity on resume. Existing fixture writes and independent readback still perform real reset/stop; transport failure stops if possible, disables bus mastering and permanently poisons Runtime; no reuse of uncertain DMA pages. Host checks exact read-command counts and fresh/reuse patterns 5 normal / 8 diagnostic, CID/head/phase continuity, actual stopped write sessions 0/6 and total DMA transactions 5/14, unchanged prior content and backing checks. Distinct quiescent marker instead of falsely claiming reset. Preserve all P2 FULL and endurance gates. No asynchronous I/O, IRQ, generalized writes, cache or new filesystem yet. New Rust/QEMU results pending.

---

# P2-RUNTIME-9 — final audit supplement

Manual P2-RUNTIME-8b-1 accepted within its qualified workload: 9a8f50c6c0abdb531bc2aa7ce433e882c1dc0b85, ZeroOS-logs-20261206-222136.zip, SHA256 c342a5abc2dc428976a5daf8b9a14cb5bc59f5c5082e04cd87c759a27ddd43ef, CRC valid. FULL explicitly requested, 6/6 TCG, Rust release 15.39 s, smoke 5797.12 s. Three normal endurance profiles: 1/2/4 CPUs respectively 273/254/257 complete cycles, host 1801.925/1800.501/1804.973 s, guest 1802.138/1800.702/1805.323 s. Independent replay of all 784 cycle snapshots confirms identical loaded free count, identical persistent worker PID sets, increasing TSC/input/progress counters, READY/RUNNING states and final zero tasks. Free pages before/after 46271/111775/504931, exact six-page allocation per worker; 784 block/wake/fault/exit sequences. Six unchanged NVMe hashes, six empty VM stderr; EFI SHA256 FF3C7BC54EE5C51C896F1FE13A5D0AA98B8A1D8C4CF6DD11B06D945647D736EC. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe warning. Prior 8a scheduler/HLT evidence retained: 14 rows, each 64 samples. P99 BSP 1 CPU 14988/15389 us, 2 CPU 340/149 us, AP1 49/27 us, 4 CPU BSP 832/194 us and AP1/2/3 48/49/40 vs 42/46/44 us (normal/diagnostic).

Manual P2-RUNTIME-9 candidate (final audit supplement): master roadmap gates have runtime evidence, but extended manual plan also specifies input latency and GUI mixed load. Keep P2 open until these are qualified. Timestamp raw keyboard and mouse byte at IRQ publication; preserve exact FIFO slot and final decoded byte timestamp through input delivery, sample last 64 KEY and nonzero-motion MOUSE events on BSP, report nearest-rank p50/p95/p99 in PERF; exclude serial/reset, not host-to-display latency. Both host gates require >=16 valid samples for each kind and ordered percentiles. Existing 30-minute normal endurance still required, with existing window manager opened every tenth cycle, real relative input while GUI active, worker progress at open/close, then cleanup and unchanged memory checks. No new GUI features, no change to master roadmap, no arbitrary ELF compatibility claims. Source-only candidate; Rust/QEMU pending. P3 not started.

---

# P2-RUNTIME-8b-1 — sustained mixed workload

Manual P2-RUNTIME-8a-1 accepted: 7bf6a83e425bd0cd66231edaaaec3ec157b7482c, ZeroOS-logs-20261206-201147.zip, SHA256 7a8e0abecbfd246d55803a82adb60ab047b973978cfb66b4314dbdcf551cc2fe, CRC valid. SMART FULL 6/6 TCG, Rust release 17.95 s, smoke 371.95 s. All 14 CPU rows contain 64 samples (896 total retained). P99 BSP 1 CPU: 11985/15280 us; BSP 2 CPUs: 240/129 us; AP1 2 CPUs: 23/26 us; 4 CPUs BSP: 224/275 us; AP1:38/57, AP2:60/56, AP3:49/62 us (FXSAVE/XSAVE). Idle per-mille 693..942 across full measurement intervals; not saturation-only or host CPU utilization. Six unchanged NVMe hashes, six empty VM stderr; EFI SHA256 7202A7BDF37711FB247F0BBCC6D88340EE392E8C69737FE20A7592D07607248D; WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe user.rs:644.

Manual P2-RUNTIME-8b-1 candidate: Windows FULL normal 1/2/4-vCPU TCG profiles each require at least 1800 seconds of both host monotonic and guest calibrated TSC time, >=30 complete mixed cycles, bounded 2400-second watchdog per profile. Up to three persistent ordinary ELF workers across distinct CPUs; repeatedly run actual VFS sleep/wake worker, cancel/reap, fault/reap, exit/reap, PS/2 keyboard and relative mouse input. Exact free-frame count after each cycle and after final drain; verify each persistent worker's increasing preemption count and private-stack counter cached only after acknowledged lease. Per-cycle task state, input counters and TSC snapshot checked by QMP runner; independent normal FULL gate checks guest duration and memory counts. Retain all six short FULL regressions, normal endurance in addition, no endurance on FAST or WHPX; Linux diagnostic runner still short (not a full endurance matrix). No new Rust/QEMU results claimed. Frozen external Developer process timeout is unknown; if it interrupts the long run, report BLOCKED rather than shorten the gate. P2 remains open.

---

# P2-RUNTIME-8a-1 — guest scheduler latency and HLT evidence

Manual P2-RUNTIME-7c-3 accepted: 348578ca6635d62102ac561fd04c51cd7ada79dc, ZeroOS-logs-20261206-195900.zip, SHA256 978bed40b80767e2f7530fac96d33ebd9808f9b5c14b7886f9ea56c644bd816e, CRC valid. FULL explicitly requested/effective, FULL 6/6 TCG, Rust release 15.21 s, smoke 367.59 s. Ordinary EXEC workers: PID1011/1012 on BSP in both 1-vCPU profiles; PID1018/1019 on BSP/AP1 in both 2-vCPU profiles; PID1020..1023 on APIC0..3 in both 4-vCPU profiles, actual timer progress, cancellation/reap/empty table. Existing AP migration and wait/fault evidence retained; six unchanged NVMe hashes, all six VM stderr empty. EFI SHA256 892C694E3BF9137D401E5B78D0F5147747EFE1EAC43D13AF3603D73BEE53A58F. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe user.rs:644. 7/9 major runtime steps accepted within qualified bounded profile; no claim that arbitrary BSP/AP migration or multi-segment AP execution is qualified.

Manual P2-RUNTIME-8a-1 candidate: actual guest TSC measurements, last 64 successful timed READY-to-dispatch samples per logical CPU, nearest-rank p50/p95/p99 in microseconds, total sample count. AP publication and BSP claim timestamps use BSP TSC; not true IRQ-to-user-entry latency. BSP HLT fraction since terminal loop start and AP local HLT fraction since runtime worker start through latest completed wake, including interrupt return overhead. Packed atomic AP snapshot avoids torn pairs and cross-CPU TSC subtraction; current unfinished AP HLT excluded. PERF command prints per-lane measurements; FULL host requires one report, each online CPU, >=16 samples, correct rank order and nonzero elapsed/idle. QMP adds 800ms live workload before cleanup; existing regression gates unchanged. No new Rust/QEMU results claimed, no performance target invented, no throughput optimization yet. P2 open; long mixed-load gate remains pending.

---

# P2-RUNTIME-7c-3 — ordinary EXEC scheduling

Manual P2-RUNTIME-7c-2 accepted runtime: ZeroOS-logs-20261206-193501.zip, SHA256 a1c2b0c62146faf2911f98a4c1fdcaadf07e7859103a9f80f3fc18498c73da7b, CRC valid. Workspace identifies f258d03fb7873fc80abc850315efa0189d1a6289 (not static-only 217fcebae0d19c16cfb00265a5acadcb58ccc903; candidate inherits the static assertion fix). SMART FULL 6/6 TCG, Rust release 14.51 s, smoke 333.30 s. All four SMP profiles show exact wait target/blocked state, real #UD vector6 at ELF BASE, cancelled BSP target, wake, exit77, all three tasks reaped and empty table. Four-vCPU fault APIC2 and wait APIC1; two-vCPU same APIC1. Six identical NVMe backing hashes; all VM stderr empty. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe warning.

Manual P2-RUNTIME-7c-3 candidate: ordinary EXEC and EXECAP share allocation and least-live-task placement, BSP included for ordinary EXEC; only compatible acknowledged AP and single RX segment eligible, BSP tie-break and multi-segment fallback retained. EXECB explicitly preserves BSP affinity for the prior regression cases. New FULL scenario submits identical ordinary EXEC commands and requires two actual productive workers on 1/2 vCPU, four on 4 vCPU, admission matched to actual CPU evidence, exact cancellation/reclaim and empty table. No AP-to-BSP migration extension, no arbitrary multi-segment AP execution, no new Rust/QEMU results claimed. P2 open until latency/idle, 30-minute mixed load and final FULL gates.

---

# P2-RUNTIME-7c-2 — static test maintenance

Source archive inspected, CRC valid. AP wait payload byte check and Python syntax checks passed. Fixed stale literal marker assertion in check_test_modes.py to match parameterized PowerShell gate and explicitly preserve QMP PID1012 check. Entire static policy suite passed locally after correction. No runtime report supplied; no Rust/QEMU results claimed.

---

# P2-RUNTIME-7c-2 — cross-CPU wait and fault containment

7c-1 accepted (7288eb6), ZeroOS-logs-20261206-192026.zip: FULL 6/6, build 15.72 s, smoke 311.53 s, four AP sleep/wake/preempt/cancel/reclaim sequences, both rebalance proofs and six unchanged NVMe hashes. Candidate exercises ordinary BSP ELF target, AP waiter with invalid wait/yield checks, independent AP #UD and post-fault wait/exit/reclaim, exact host evidence. Local GNU as and Clang payload assembly matched; new Rust/QEMU qualification pending.

---

# P2-RUNTIME-7c-1 — AP blocking syscall path

7b-2 accepted (202b2f6), ZeroOS-logs-20261206-190754.zip: FULL 6/6, build 17.90 s, smoke 303.77 s, both 4-vCPU profiles migrated PID1012 from APIC1 to APIC2 with preserved root and increasing generation, sixteen reclaim markers, unchanged backing hashes. Candidate shares BSP/AP sleep/wait policy after exact ACK, adds actual worker_b.elf sleep/wake/progress/reclaim scenario in all SMP profiles. Cross-CPU wait/fault/exit qualification and automatic EXEC admission remain pending. New Rust/QEMU results pending.

---

# P2-RUNTIME-7b-2 — acknowledged idle-lane rebalance

7b-1 accepted (e79c305), ZeroOS-logs-20261206-185827.zip: FULL 6/6, build 15.36 s, smoke 298.54 s, 10 productive worker rows and 14 reclaim markers, parallel AP scope overlap in both 4-vCPU profiles, six unchanged NVMe hashes. Candidate moves only acknowledged unleased Ready tasks to empty AP lanes with matching state format. New QMP test deliberately overloads one lane then vacates another; requires productive execution of the same task/root on destination with newer lease. Rust/QEMU pending.

---

# P2-RUNTIME-7b-1 — per-AP ELF lanes and least-loaded admission

7a-fix2 accepted (505e133), ZeroOS-logs-20261206-184031(1).zip: FULL 6/6, build 15.62 s, smoke 286.31 s, four SMP ELF exit/preempt/cancel/reclaim sequences, two single CPU rejection passes, six unchanged NVMe hashes. Candidate per-AP immutable job/ACK/output, BSP least-loaded AP assignment, per-lane round-robin, and multi-worker QMP evidence. New Rust/QEMU qualification pending. No master roadmap changes.

---

# P2-RUNTIME-7a-fix2 — runtime generation admission

7a-fix1 (bc31912), ZeroOS-logs-20261206-182925.zip: FULL 2/6, build 14.11 s, smoke 316.59 s. Both single-CPU profiles pass; all SMP profiles reject EXECAP before publication after the two-round SMP probe. Six unchanged NVMe hashes, no VM stderr. Source inspection identifies boot-only generation checks on BSP/AP as inconsistent with the advanced runtime sequence. Candidate preserves exact command/completion, idle and wake checks using the current generation, with distinct rejection diagnostics. New build and runtime evidence pending.

---

# P2-RUNTIME-7a-fix1 — repair E0502

7a (5ad510d) failed compilation twice in ZeroOS-logs-20261206-182105.zip. No runtime tests ran. Move whole-task validation before mutable context borrow, retaining exact lease/affinity/mode checks. New build and runtime evidence pending.

---

# P2-RUNTIME-7a — ordinary ELF on first runtime AP

6 accepted (09b5d89), ZeroOS-logs-20261206-180655.zip: FULL 6/6 TCG, 19.74 s build, 273.95 s smoke, 24 input markers, six unchanged NVMe hashes, no VM stderr. Candidate adds explicit EXECAP with per-quantum immutable lease and ACK, FXSAVE/XSAVE contexts, AP-local exception gates, and cancellation only after acknowledgement. QMP tests normal VFS admission, exit, CPU-bound preemption and reclaim on SMP. No new Rust/QEMU evidence claimed.

---

# P2-RUNTIME-6 — ordered input event queue

5b-fix1 accepted (5faa55e), ZeroOS-logs-20261206-174330.zip: FULL 6/6, build 17.76 s, smoke 271.29 s, exact keyboard and mouse READY/LIVE/USER in all six profiles, no overflow and empty VM stderr. Candidate combines raw IRQ order, bounded decoded FIFO, decoder reset, serial fallback and real HLT input wake evidence. No new runtime results claimed.

---

# P2-RUNTIME-5b-fix1 — IRQ evidence line framing

5b FAIL (46e65ed), ZeroOS-logs-20261206-171512.zip: FULL 0/6; build 18.77 s, smoke 269.75 s. Both IRQ paths delivered bytes in all six VMs including CPL3, all QMP scenarios completed, no overflow, six unchanged NVMe hashes, no VM stderr. The exact mouse LIVE gate rejected the terminal-prefixed line in every profile. Candidate emits standalone lines for IRQ evidence and explicitly requires exact keyboard/mouse USER and mouse LIVE lines in FULL. No handler changes. New Rust/QEMU results pending.

---

# P2-RUNTIME-5b — hardware mouse IRQ

5a accepted (27e6435), ZeroOS-logs-20261206-170552.zip, FULL 6/6, 14.45 s build, 267.78 s smoke, IRQ1 ready/live/CPL3 in all six profiles, no overflow, unchanged NVMe hashes. Candidate enables IRQ12 with a separate bounded byte queue and removes live data-port polling. QMP exercises actual mouse IRQ while CPU-bound tasks run. Rust/QEMU qualification pending.

---

# P2-RUNTIME-5a — hardware keyboard IRQ candidate

4k-fix1 accepted (a1b65a7), ZeroOS-logs-20261206-165126.zip, FULL 6/6, 14.81 s build, 267.10 s smoke, three XSAVE audit passes, six initial ELF validations and unchanged NVMe hashes. Candidate routes Q35 GSI1 through IOAPIC to BSP, IRQ handler queues raw bytes and acknowledges LAPIC without SIMD, mouse retains polling. QMP requires real IRQ delivery during timed user execution; no overflow allowed. Rust/QEMU qualification pending. P2 remains open.

---

# P2-RUNTIME-4k-fix1 — repair initial XSAVE ELF audit

4k FAIL (6ab90bd), ZeroOS-logs-20261206-163818.zip: FULL 3/6, build 13.89 s, smoke 368.90 s. All normal PASS and six unchanged NVMe hashes; all AVX diagnostic VMs fail after mixed TaskTable success, before runtime ELF marker. Actual failing assertion not known. Candidate uses explicit initial XSAVE state, scalar comparison of all saved YMM qwords and FP control defaults, and actual return/fault tracing. Both assemblers produced identical 328 bytes and no relocations. No new Rust/QEMU results claimed. Retain all original gates.

---

# P2-RUNTIME-4k — bounded XSAVE audit

Manual 4j accepted (4e9facf), ZeroOS-logs-20261206-162355.zip: FULL 6/6, three runtime ELF success markers, 36 mixed slices, 14 ALL_YMM rows, 266.83 s smoke, six unchanged NVMe hashes. Candidate validates local scope ownership and capability before touching workspace, validates incoming standard images, checks zero initial YMM state and negative nested/malformed cases. GNU as and Clang produced identical 246-byte payloads, correct offsets and no relocations. No new Rust/QEMU result claimed.

---

# P2-RUNTIME-4j — runtime ELF XSAVE admission and exit/fault

Manual 4i accepted (613faaf): ZeroOS-logs-20261206-161131.zip, FULL 6/6, 36 productive mixed TaskTable slices, 16.54 s build, 270.91 s smoke, six unchanged NVMe hashes. Candidate connects terminal ELF admission to qualified mask-7 scope and tests actual ELF yield/resume, returning syscall, exit, expected fault and exact reclaim. Local assembly verified; new Rust/QEMU results pending.

---

# P2-RUNTIME-4i — task-owned XSAVE policy and mixed TaskTable dispatch

Manual 4h accepted (cd8ff80): ZeroOS-logs-20261206-155034.zip, FULL 6/6, 14 ALL_YMM rows, 263.77 s smoke, six unchanged NVMe hashes. Candidate selects saved-image format within TaskTable, verifies mixed AVX/legacy round-robin and exact reclaim. Existing probes and strict migration gates retained. New Rust/QEMU qualification pending.

---

# P2-RUNTIME-4h — all YMM registers in real cooperative switch

Manual 4g accepted (7cc6c44), ZeroOS-logs-20261206-145806.zip: FULL 6/6, 8 productive AP timer slices after verified migration, Rust 14.24 s, smoke 264.05 s, six unchanged NVMe hashes. Candidate checks all 64 YMM qwords in the existing real cooperative switch probe and restores original registers. New instruction blocks assembled for COFF and ELF; new Rust/QEMU qualification pending. No broader state or phase closure claimed.

---

# P2-RUNTIME-4g — migrated AP extended timer candidate

Manual 4f accepted (5fc7d4c), ZeroOS-logs-20261206-144831.zip: FULL 6/6, two verified migrations CPU0->CPU1, same root, six frames reclaimed each; Rust 22.70 s, smoke 270.52 s. Candidate extends PID46 with four productive real AP timer IRQ suspensions, verifies saved YMM15 and private progress, preserves exact migration ACK and reclaim. Payload Clang assembled, offsets 34/73/93, no relocations. No new Rust/QEMU results claimed.

---

# P2-RUNTIME-4f — bounded BSP-to-AP extended migration candidate

4e manually accepted (7a984b5): ZeroOS-logs-20261206-143007.zip, FULL 6/6, 24 productive timer slices, Rust 16.51 s, smoke 270.04 s. Candidate retains legacy migration and adds immutable XSAVE transfer through same lease/ACK path. Host checks exact PID 46 sequence and kernel restore before reclaim. Payload assembled with Clang, no relocations; new Rust/QEMU results pending. P2 open.

---

# P2-RUNTIME-4e — scoped BSP timer-driven extended context candidate

4d manually accepted (be75fdf): ZeroOS-logs-20261206-131504.zip, FULL 6/6, three scoped user XSAVE markers, 14 real switch rows, Rust 13.74 s, smoke 262.00 s, six unchanged NVMe hashes. Candidate uses real one-shot LAPIC IRQ to preempt two independent CPU-bound Ring-3 contexts with distinct PID/complement tags, verifies per-slice progress and saved YMM15, and reclaims both only after the scoped ABI is restored. Host requires >=4 productive IRQ slices per task and exact marker presence in diagnostics only. Payload assembled separately; new Rust/QEMU results pending. No general user AVX or AP migration.

---

# P2-RUNTIME-4d — scoped BSP user extended context candidate

4c manually accepted (93510f8): ZeroOS-logs-20261206-073432.zip, FULL 6/6, 14 real switch rows, Rust release 15.29 s, smoke 265.71 s, six unchanged NVMe hashes. Candidate exercises two independent non-timed user address spaces, returning syscall with deliberate YMM clobber, alternate yield/resume and exact exit. Extended state stays scoped; ordinary user ABI and AP paths unchanged. No new Rust or QEMU result claimed.

---

# P2-RUNTIME-4c — real cooperative extended context candidate

Accepted manual 4b (456ca19): ZeroOS-logs-20261206-072352.zip, FULL 6/6, 14 MODE=2 and 14 MODE=1 CPU-round rows, Rust 17.15 s, smoke 283.63 s, six unchanged NVMe hashes. Candidate exercises XSAVE/XRSTOR inside existing kernel stack switch on each CPU under bounded mask 7, with YMM15 lower/upper tag checks and separate host evidence. Normal profile uses original legacy path; previous standalone probe retained. Ring 3, IRQs and user migration unchanged. New runtime evidence pending.

---

# P2-RUNTIME-4b-fix2 — QEMU OSXSAVE compatibility test

Prior fc10d71 report ZeroOS-logs-20261206-071528.zip: Rust build 18.20 s; FULL 3/6 TCG; smoke 149.95 s; normal cases PASS; all three diagnostic cases FAIL at SMP_RUNTIME_PROBE_OK, trace abcdA. Six unchanged NVMe backing hashes. EFI SHA256 22FCC0B98BF4BE70BF00EC9C951A0B003BAB6E3B95EC02D40C8ACDA31EFAD080. QEMU issue #4750 describes erroneous CR4.OSXSAVE reserved mask when FEAT_XSAVE is zero and reports successful OSXSAVE with +xgetbv1. Dec 1 2026 proposed patch addresses pure XSAVE CPU. Hypothesis: pinned TCG has the same defect. Candidate adds only +xgetbv1 to diagnostic profiles, preserving mandatory MODE=2, all previous checks, guest source and SMART baseline. New qualification pending; no kernel phase closed.

---

# P2-RUNTIME-4b-fix1 — repair and instruction-stage diagnostics

4b report ZeroOS-logs-20261206-065527.zip (bf64da1): FULL 3/6, all normal PASS, all AVX diagnostic FAIL at QMP guest marker SMP_RUNTIME_PROBE_OK. Diagnostic UART ends after smp command without XSTATE rows; 1 CPU reproduces. All NVMe backing hashes unchanged. Candidate moves probe workspace off the stack, restores full enabled state before restoring prior XCR0 and CR4, adds BSP-only debugcon trace (a/b/c/d, A..O, e/f; x/y/X indicate rejected state). This is a targeted repair with instrumentation, not a proven root cause. No new VM result yet; previous host validators still require MODE=2 on every diagnostic CPU in both rounds.

---

# P2-RUNTIME-4b — AVX qualification candidate, new runtime result pending

Prior manual archive ead9977: ZeroOS-logs-20261206-063620.zip, FULL 6/6 TCG; default QEMU CPU exposed legacy MODE=1 only on all diagnostic CPUs, QEMU 11.1.0, smoke 264.34 s. Candidate requests explicit XSAVE/AVX in diagnostic profiles and enforces MODE=2; normal TCG retains MODE=1. Host validators modified without removing existing regressions, disk integrity checks or baseline. No new Rust/PowerShell/QEMU execution claimed. P2-RUNTIME-4 remains open; kernel task context conversion not included.

---

# P2-RUNTIME-3 — bounded runtime TLB shootdown candidate, qualification pending

Accepted P2-RUNTIME-2: 2a107720c938f78d50fec2893e8aeaca19b0fc83, review 6206853070, FAST 2/2 FULL 6/6. Candidate reserves a distinct supervisor alias slot 5 (boot aliases 0/1; ECAM 2; device windows 3/4), allocates two RAM frames and runs one AP mailbox transaction on the shared root after the existing ELF migration. Real AP prime/read, PTE replacement plus BSP local flush, generation-2 remote invalidation/read, removal and generation-3 remote ACK before reclaim. Controlled delayed doorbell exercises a missing exact ACK and retention of both frames, not a claim of injected hardware IPI failure. Actual timeout/mismatch is fail-closed. No arbitrary-root or concurrent user-mode invalidation claimed. Old tests, scripts, fixtures and roadmap unchanged. No Rust build or QEMU result available from authoring environment; fresh Direct qualification and independent review required. P2 open.

---

# P2-RUNTIME-2 — bounded BSP-to-AP ELF migration candidate, qualification pending

Accepted P2-RUNTIME-1: 94252861775a3098efd5ff52676c4e07f88df046, review 6206707202, FAST 2/2 FULL 6/6. Candidate reuses the existing resume payload and HELLO program header to construct a sectionless ELF in memory, loads through TaskTable, validates real BSP yield/ACK, transfers immutable GPR/FX context to the AP and verifies actual exit and stack progress before exact ACK/reclaim. No page-table edits in this transfer; old root-switch flush and boot shootdown tests retained. Initial candidate 96c9fef53c8568c90742177f746f7819939c8113 BLOCKED: check_ap_round_robin.py line 5, evidence https://github.com/xiwanchik/zeroos/issues/2#issuecomment-7447493196. Repair restores private SavedFrame and uses a transparent MigrationFrame wrapper; original source assertions and tests retained. No Rust build or QEMU result available in the authoring environment. Fresh Direct qualification and independent review required; P2 stays open.

---

# P2-RUNTIME-1 — single-CPU TaskTable affinity candidate, qualification pending

Accepted C: 00901d64434e97bbf03abb7e568ad670d0365569, review 6206446492, FAST 2/2 FULL 6/6. Candidate changes only TaskTable affinity and actual B/C ownership paths plus status documentation. Static source checks: both constructors pin BSP; auto/manual selection checks affinity; claim and ACK enforce affinity; B and C pin before publication; C wrong-CPU claim is rejected before AP publish; new UART events are after checks and ACK/reclaim. No Rust/QEMU execution in authoring environment. Full original regressions and new gate required. Migration/TLB remain open.

---

Historical records (including older status headers) follow.

# P2.4 C — source candidate, host qualification pending

C source candidate implements two real single-segment ELF fixtures (BSP PID 43, AP PID 44) using the existing TaskTable loader and 12 disjoint private frames. A bounded diagnostic-only returning syscall coordinates AP progress, BSP progress, overlapping AP progress, real BSP #UD and acknowledgement, then AP survivor progress and exact exit acknowledgement. Reap only after both returned; verify frame count and allocator audit. Preserve B and legacy AP jobs, NORMAL/1-vCPU gating. `tests/check_tasktable_pair.py` independently rebuilds both fixtures, checks code/ownership and tests its separate UART gate. Eleven targeted static/model/assembly checks passed in local reconstructed source, changed blob IDs and key dependencies matched exact Git files. Rust compiler/QEMU not available; no C runtime result yet. C requires fresh FAST 2/2, FULL 6/6, B regression and C UART evidence, and independent review. This is a bounded BSP-fault/AP-survivor diagnostic, not general AP fault handling or P2 closure.

---

<!-- zeroos-state-v1:begin -->
# ZeroOS — current verified state



**P2.4e accepted by independent review; P2 remains OPEN.** Active task: P2.4 / TaskTable / AP (#2).

Accepted intermediate checkpoints: A1. Current increment: A2 — CPU-local execution state and entry/return context.

Reviewed base: `a5da7e1d83633c5734358b7ac7357c8f30a273cc`; review: https://github.com/xiwanchik/zeroos/pull/3#pullrequestreview-6201994451.

Original P2.4e source: `2c44bc6cff98b1af57160a4a1ee36464874678f0`; review 6199227152; FAST 2/2 and FULL 6/6 accepted. Rust default-layout verified in isolated profile; no actual default installation on host.

Current increment: static/build/native/import, FAST 2/2 and FULL 6/6 PASS; EFI SHA256 `d3c258ea86347a3162b64abdd69acc541ac52ca3c2fec5e55e7de82c7a67af91`. Independent review pending. This is not acceptance of P2 or the entire TaskTable task.

Historical sections below do not override the current reviewed state.

<!-- zeroos-state-v1:end -->

# ZeroOS 0.30.7 — shared QEMU setup resolver (2026-12-05)

User setup transcript: Rust GNU 1.100.1, Cargo 1.100.1; setup.ps1 line 79 `QEMU check failed`. No kernel build or QEMU guest test occurred. Previous setup selected first PATH executable independently of the pin-first launcher. This mismatch is confirmed by source, not proven to be the cause on the current host. Setup and firmware now share Find-ZeroQemu, preserve explicit launch override, and prefer the existing qualified executable. If the selected executable fails the version check, report path/hash/exit code and stop; do not silently substitute or reinstall. Missing pin is logged; existing PATH discovery/installer policy retained. Kernel, disk fixtures, desktop reference, master plan and all regression markers unchanged. Developer 0.2.2 unchanged. FULL pending; no Windows/PowerShell execution locally.

---

# ZeroOS 0.30.7 — P2.4e asynchronous BSP controller (2026-12-04)

Accepted 0.30.6: `ZeroOS-logs-20261204-221558.zip`, SMART -> FULL, 6/6 TCG, 419 markers per diagnostic VM (1257 total), 16 exact per-AP dispatch traces 1212123, 64 suspensions, 48 CPL3 exits, 16 live enqueues across both profiles, 57 storage stops, six identical NVMe backing hashes, no VM stderr or FAILED marker. Rust build 14.27 s, smoke 261.38 s. Actual native ELF and all 39 screenshots independently checked. P2.4 remains active.

Candidate: replace synchronous BSP runtime_probe with terminal-owned RuntimeProbe state machine. Prepare, await arrival, release, drain and reclaim are separated into terminal loop steps; live publication at most one per iteration. BSP task scheduling, input polling and idle path remain enabled. No spin waiting for AP arrival/publication/completion on BSP; IPI delivery and bounded allocation/reclaim/context checks still synchronous. Preserve old two-round trace and accounting. Check frame deltas during each allocation/reclaim rather than across the whole round, because other BSP operations may allocate between polls. Reclaim only after all APs acknowledge returning to kernel root. Retain roots on timeout/failure and halt BSP fail-closed. Reject second start while active. New COM1 marker SMP_RUNTIME_AP_ASYNC_OK and two per-round BSP drain-poll counts; host requires >=1 first round and >=live enqueues+1 second. 420 FULL / 320 FAST markers. SMART rebased to 0.30.6; FULL required. No extra boot workload outside explicit SMP command.

73/73 local checks passed, including COFF/ELF assembly, existing source contracts, new controller interleaving model and exact marker policy. Python/Bash syntax checks passed (existing Python invalid-escape warning in check_whpx_profile.py). Rust, PowerShell and QEMU unavailable locally: candidate runtime unverified. Only bounded trusted AP jobs; no general task-table ownership, arbitrary ELF or AP fault containment yet. AP publication still uses bounded spin; slow BSP commands can exceed existing AP timeout. Poll counts establish separate controller passes, not measured UI latency or arbitrary user-program overlap. Results are reported on COM1. Master plan, fixtures and Developer unchanged.

---

# ZeroOS 0.30.6 — P2.4d build fix (2026-12-04)

`ZeroOS-logs-20261204-215048.zip`: native ELF built; Cargo failed with two E0133 errors in safe `wait_published` at ap_ring3.rs:176 and 178. No VM tests ran. Last verified version remains 0.30.5. Fixed only the two privileged TSC calls with explicit narrow unsafe blocks and added a source-level guard in check_ap_live_queue.py. No scheduling behavior, timeouts, markers, fixtures or roadmap changes. 72/72 local checks rerun PASS; actual native ELF from failed build passed layout check. Python and Bash syntax checks passed. Rust/PowerShell/QEMU unavailable locally; FULL still required.

---

# ZeroOS 0.30.6 — P2.4d AP retained round-robin contexts (2026-12-04)

Accepted 0.30.5: `ZeroOS-logs-20261204-204246.zip`, SMART -> FULL, 6/6 TCG, 418 markers per diagnostic VM (1254 total), exact AP exit, live enqueue and timer counts in all six logs (48 exits, 16 publications, 32 suspensions), 57 storage stops, six identical NVMe backing hashes, no VM stderr or FAILED marker. Rust build 12.22 s, smoke 260.38 s. Native ELF independently checked. P2.4 remains active.

Candidate: two trusted timed jobs per AP alternate two timer suspensions each and final resumes (dispatch trace 1212123 including finite third job). Copy each validated 672-byte IRQ/FXSAVE frame into an independent 16-byte-aligned supervisor dispatcher-stack buffer before another job can use RSP0. Check distinct address spaces, progress of each private counter, final register/SSE probe and correct kernel CR3/stack restoration for every step. Live round requests job B while A is suspended, C after both jobs exit. Retain all roots until AP acknowledgement; exact per-lane traces, four suspensions per AP per round and unchanged exit/live publication totals enforced by host checks. 419 FULL/319 FAST markers. SMART rebased to verified 0.30.5, FULL required. No extra boot workload outside explicit SMP probe.

72/72 local checks passed (71 in initial sweep, one static assertion updated to match inverted failure condition and passed on rerun); COFF/ELF assembly, Python/Bash syntax checked. Rust, PowerShell and QEMU unavailable locally: candidate runtime unverified. Only bounded trusted jobs, not general runtime task table or arbitrary ELF; BSP waits for batch, no general AP fault containment. Next: integrate asynchronous runtime ownership. Master plan, fixtures and Developer unchanged.

---

# ZeroOS 0.30.5 — P2.4c AP timer suspension/resume (2026-12-04)

Accepted 0.30.4: `ZeroOS-logs-20261204-083845.zip`, SMART -> FULL, 6/6 TCG, 417/417 markers per diagnostic VM (1251 total), exact lane/exit/live enqueue counts in both profiles (48 AP exits, 16 live publications), 57 storage stops, six unchanged NVMe backing hashes, no VM stderr. Rust build 13.20 s, smoke 263.94 s. P2.4 remains active.

Candidate: first job of each AP batch uses the trusted timed payload, remaining jobs preserve the original finite path. Owner AP enables its calibrated one-shot timer and enters CPL3 with IF=1. IRQ saves 15 GPRs and IRET frame and FXSAVE state on the local RSP0 stack, acknowledges LAPIC and restores kernel continuation. AP validates the suspended frame and advancing private counter, resumes on the same stack without intervening IST probe, and after the second timer return sets the private exit flag. The final finite resume exits through the original AP syscall gate. Validate final seed/SSE probe, CR3, stack and entry gate; BSP verifies memory and exact per-lane counts before reclamation. Failure paths stop timer and restore root/gate where possible; no reclaim of unacknowledged jobs. Both Windows profiles and Python diagnostic route require exact per-round preemption counts and new marker (418 FULL/318 FAST). SMART rebased to 0.30.4; FULL required. No extra boot workload outside explicit SMP probe.

71/71 local static/model/assembly/host checks passed, including COFF and ELF assembly and payload byte comparison. Python/Bash syntax checked. Rust/PowerShell/QEMU unavailable locally: candidate runtime unverified. Only trusted fixed jobs, no unrelated user task enters same TSS stack while context suspended; not yet multi-job preemption, runtime task-table integration, fault containment on AP or proof of simultaneous CPL3 execution. Next: per-job retained contexts and actual scheduler ownership. Master plan, fixtures and Developer unchanged.

---

# ZeroOS 0.30.4 — P2.4b live AP FIFO publication (2026-12-04)

Accepted 0.30.3: `ZeroOS-logs-20261204-082003.zip`, SMART -> FULL, six successful TCG VMs, 416/416 markers in each diagnostic VM, exact ordered queue lane records and 48 AP user exits across both boot modes, 57 storage stops, six unchanged NVMe hashes, no VM stderr. Build 16.47 s, smoke 264.19 s. P2.4 remains active.

Candidate: preserve full batch coverage in the first round; in the second, publish only one private root before the IPI. Each AP retires its previous job, returns to its kernel root and publishes the exact waiting slot. BSP checks head/tail/waiting, allocates a new private root and release-publishes the tail; AP acquires tail before reading the job. Two live enqueues per AP, in FIFO order. Bounded TSC timeout (2 s), failure halts the enclosing probe, no live-root reclamation on timeout. All roots remain owned until all mailbox acknowledgements. Existing depth, exit, context, memory, integrity and regression checks retained. Both Windows profiles and Python route require exact per-round live enqueue counts and new marker (417 FULL / 317 FAST). No new boot diagnostic work outside explicit SMP command. SMART baseline rebased to accepted 0.30.3.

70/70 local static/model/assembly/host checks passed. Candidate Rust compilation, PowerShell and VM execution unavailable here. This is a staged live producer/consumer probe, not a fully asynchronous user scheduler; bounded spin only in probe, no AP timer preemption or arbitrary ELF, no proof of concurrent user execution. Next: AP resumable/preemptible jobs. Master plan, fixtures, Developer unchanged.

---

# ZeroOS 0.30.3 — P2.4a bounded AP runtime FIFO (2026-12-03)

Accepted P2.3: `ZeroOS-logs-20261203-235315.zip`, SMART -> FULL, 6/6 TCG, 415/415 diagnostic markers in each diagnostic VM (1245 total), exact AP exit counts 0/1/3 per round in both boot profiles (16 AP exits across six VMs), 57 storage stops, six unchanged NVMe SHA-256 reports, no VM stderr, 39 PPMs independently checked, actual native ELF passed. Rust build 12.56 s, smoke 263.70 s. P2.3 closed for bounded trusted CPL3.

Candidate P2.4a: one fixed-capacity FIFO (depth 3) per AP, BSP single producer, AP single consumer, atomic release/acquire publication of immutable private roots and seed arguments. BSP rejects overflow and premature drain without allocating; owning AP advances head only after verified CPL3 return, CR3/stack/gate restoration. Two batches under existing runtime mailbox IPI and arrival barrier, with distinct seed/private address space for each job. BSP waits for every mailbox acknowledgement before reclaiming, verifies stack results and exact frame accounting, resets each empty queue, and reports actual per-lane drained counts. Host requires ordered lane records (three jobs per lane per round), exact total AP exits (0/3/9 per round for 1/2/4 CPU), one new marker (416 FULL / 316 FAST). Legacy checks and runtime kernel context counts retained. At most 18 private pages per AP per batch (72 KiB; +48 KiB per AP vs previous), returned after batch. No allocation or driver access on AP. SMART rebased to accepted 0.30.2; FULL required.

69/69 local checks passed (static/model/assembly and existing host-native context tests). Rust/PowerShell/QEMU unavailable locally: candidate compilation/runtime unverified. Trusted finite payload, IF=0, batch producer only; BSP waits synchronously; no general AP ELF dispatch, dynamic enqueue, AP timer preemption, migration, or demonstrated overlapping user execution. P2.4 remains active until a runtime user scheduler is qualified. Next after FULL: extend owner-local execution to preemptible resumable user jobs and integrate with runtime task ownership without sharing BSP globals. No new graphics, fixtures, Developer or master-plan changes.

---

# ZeroOS 0.30.2 — P2.3 bounded AP Ring 3 (2026-12-03)

Accepted P2.2: `ZeroOS-logs-20261203-233839.zip`, SMART -> FULL, 6/6 TCG, 414/414 markers on each diagnostic VM (1242 total), exact two-round context CPU/switch counts (168 total), 57 storage stops, six identical NVMe backing hashes, no VM stderr. Build 11.99 s, smoke 263.80 s. P2.2 closed.

Candidate P2.3: retain the existing kernel-context probe and add bounded CPL3 work on each AP. BSP constructs private six-frame roots, publishes immutable jobs before IPI, waits for all acknowledgements before reclaiming. AP switches its own CR3, saves kernel nonvolatile registers and FXSAVE state, enters CPL3 via IRETQ, runs a finite payload using its private user stack, returns via temporary AP-local INT 0x80 DPL3 gate. APIC-ID-specific records avoid BSP user globals. Validate actual CS/SS/RIP/RSP/RFLAGS and RSP0 frame address, result, root/stack restoration, and BSP-observed stack write. Restore the fail-closed gate; no allocation or driver access on AP. Two rounds with exact AP exit counts, 0 on single CPU, 1 per round on 2 CPUs and 3 per round on 4 CPUs. Windows both boot profiles and Python diagnostic route enforce the added marker and counts. All previous markers/checks retained, 415 FULL / 315 FAST. No new boot diagnostic work outside explicit SMP command. SMART baseline rebased to accepted 0.30.1.

68/68 local static/model/assembly checks passed; actual entry/exit assemble for COFF and ELF, fixed payload byte-for-byte verified; Python/Bash syntax checks passed. No Rust/PowerShell/QEMU available locally. Trusted finite payload, interrupts disabled during CPL3; unexpected fault parks AP and BSP fails closed on timeout. No general AP process scheduler, AP syscall ABI, fault recovery, timer preemption or guaranteed concurrent user execution. Master roadmap and disk fixtures unchanged. Developer 0.2.2 frozen. Next after FULL: runtime scheduler queues; P2 remains open.

---

# ZeroOS 0.30.1 — P2.2 CPU-local runtime contexts (2026-12-03)

Accepted P2.1: `ZeroOS-logs-20261203-232442.zip`, SMART -> FULL, 6/6 TCG, 413 diagnostic markers per diagnostic VM (1239 total), normal required/forbidden markers, matching two-round independent SMP checksums on 1/2/4 CPUs in both boot profiles, 57 storage stops, six unchanged NVMe SHA-256 reports, no VM stderr, 39 PPMs independently checked, actual native ELF passed. Build 10.60 s, smoke 269.76 s. P2.1 closed.

P2.2 candidate: reserve separate 32 KiB RSP0 stacks for APs, expose the existing user descriptors through the AP GDTR limit, adopt the same bounded FXSAVE-only CPU ABI on APs, and check loaded GDT/IDT/TSS and RSP0 on the owning CPU. A DPL0 IST3 probe uses the reserved entry stack and verifies real entry/return, before and after each context round. A CPU-local lane holds a dispatcher context, a worker context and its own 32 KiB stack; owner-only access with IF=0, no shared allocator or drivers. Reuse the existing kernel context-switch assembly and register probe, verify local stack data, CPU identity, kernel CR3 and dispatcher RSP across two resumptions and final return. Each CPU performs three dispatch/return pairs per round, two rounds under the existing runtime mailbox barrier. BSP and APs use the same path. Failure poisons the lane and fails the enclosing runtime test. Both Windows profiles and Python diagnostic route require exact per-round CPU and switch counts, one new marker (414 FULL/314 FAST). No new boot diagnostic workload until SMP is invoked. SMART baseline rebased to accepted 0.30.0; critical source changes force FULL.

67/67 local static/model/assembly checks passed; Python and Bash syntax checks passed. Master roadmap and fixtures unchanged, Developer 0.2.2 frozen. Rust/PowerShell/QEMU unavailable locally: candidate compilation and runtime not yet qualified. Additional static stack reserve 992 KiB (AP entry stacks and CPU-local worker stacks), plus about 19 KiB context state. Kernel-only bounded cooperative contexts, not parallel Ring 3, not general runtime queues or XSAVE. Next after FULL: isolate per-CPU user entry/return state and exercise bounded Ring 3 on APs. P2 gates remain open.

---

# ZeroOS 0.30.0 — P2.1 runtime AP mailbox (2026-12-03)

Accepted P1.7: `ZeroOS-logs-20261203-231304.zip`, SMART -> FULL, 6/6 TCG, 411 diagnostic markers per diagnostic VM (1233 total), exact normal boot required/forbidden markers, 3000 lifecycles, 57 storage stops, six unchanged NVMe backing SHA-256 reports, no QEMU stderr, 39 PPMs and actual native ELF independently checked. Rust build 11.06 s, smoke 259.55 s. All three qualification markers present (fault containment, syscall bounds, reclaim). P1 CLOSED 7/7 for the bounded native static ELF ABI; not a general hostile-code sandbox. Four BSP tasks, limited ELF segment sizes and FXSAVE-only policy; no AVX/XSAVE, dynamic loader or generic handles. P2 active.

P2.1 candidate: preserve every legacy SMP test and STOP acknowledgement, but STOP now ends boot workloads and transfers AP ownership to a separate restricted runtime mailbox with interruptible HLT. APs never access dynamic MMIO mappings, allocator, user contexts, or devices (except the pre-existing APIC IRQ handler). Only BSP submits bounded integer work, with monotonic command epochs, one IPI per request, acquire/release publication, arrival barrier, closed-form checksum and bounded timeout; failures halt rather than reuse an uncertain mailbox. `smp` command runs two rounds after terminal readiness; all participating APs arrive before BSP releases work, return verified checksums and re-enter interruptible idle. No artificial runtime probe on ordinary boot until explicitly invoked. Both normal and diagnostic Windows QMP paths exercise it, including FAST; Python diagnostic path exercises it too. Host checks CPU count and both independently calculated checksums. Previous 411 markers preserved plus 2 (413 FULL/313 FAST), same storage tests. SMART rebased to accepted 0.29.6; FULL required. No Developer changes, no master-plan change, fixtures unchanged.

66/66 local static/model/assembly checks passed after updating the boot-profile assertion for the added predicate/input loop. Python and Bash syntax checks passed (existing invalid-escape SyntaxWarning). Rust/PowerShell/QEMU authoring tools unavailable; compilation and runtime not qualified. This is a bounded synchronous kernel probe, not general parallel Ring 3, not proof of speedup or sustained load. Next: per-CPU runtime state and entry/return contexts; then user work ownership, affinity/migration, TLB, expanded registers and input IRQ, 30-minute mixed load and FULL per master P2 gates.

---

# ZeroOS 0.29.6 — P1.7 qualification (2026-12-03)

Accepted P1.6: `ZeroOS-logs-20261203-230133.zip`, SMART -> FULL, 6/6 TCG, 408 markers in each diagnostic VM (1224), exact normal boot required/forbidden markers, 3000 actual process lifecycles (1500 exit, 750 fault, 750 cancel), per-batch reclaim and allocator audit markers, 57 storage stops (5 each normal + 14 each diagnostic), six unchanged NVMe backing SHA-256 reports, no QEMU stderr, 39 PPMs independently matched, actual native ELF passed the layout checker. Rust release build 10.78 s, smoke 260.46 s. P1.6 closed; P1 6/7.

P1.7 candidate: the gate review identified missing synchronous exception handling and an implicit FXSAVE-only CPU ABI. Add CPL3 exception gates for vectors 1,3,4,5,7,10,11,12,16,17,19, with error/no-error frame normalization and fatal kernel-origin fallback; restore prior BSP gates after each slice. Only INT3 and INT 0x80 have user-callable DPL. On BSP CPU init after ExitBootServices, clear CR4.FSGSBASE/OSXSAVE and EFER.SCE, clear SYSENTER_CS if SEP advertised, verify readback. This confines the supported ABI to legacy x87/SSE and INT 0x80; no XSAVE or alternate syscall paths. Diagnostic exercises actual scheduled ELF DE/UD/GP/PF/BP/DB, disabled AVX/SYSCALL (eight fault cases with checked vectors), then a separately linked native ELF validates pointer overflow, supervisor/null address, guard-page crossing, length bound, zero-length write, ENOSYS, invalid sleep, missing PID and getpid, exiting 77 only on success. Reap checks frame audit, CR3, empty slots, default TSS stack. Existing 1000-cycle stress and full regressions retained, three new diagnostic-only markers (411 FULL/311 FAST). SMART rebased to accepted 0.29.5; critical changes force FULL.

65/65 local static/model/assembly checks passed, including COFF/ELF assembly and byte-for-byte ELF probe rebuild. Python and Bash syntax checks passed (existing invalid-escape SyntaxWarning in check_whpx_profile.py). No Rust, PowerShell, QEMU locally: new boot and exception handling not guest-qualified. Not all newly installed exception vectors are directly exercised; NMI/DF/MC and unsupported CPU extensions remain outside P1 process recovery. Four bounded static native ELF slots on BSP, restricted one/three-segment ABI and no general hostile-code sandbox, AVX, dynamic loader or kernel preemption. P1 gate remains open until actual FULL and review of these limits. Master roadmap, disk fixtures and Developer 0.2.2 unchanged. Import ZIP -> SMART -> Prepare/check; send logs.

---

# ZeroOS 0.29.5 — P1.6 process lifecycle stress (2026-12-03)

Accepted P1.5: `ZeroOS-logs-20261203-225038.zip` SMART -> FULL, six TCG profiles PASS, all 405 diagnostic markers in each of three diagnostic VMs (1215 total), all normal required markers and no forbidden ones, live independent ELF preemption/blocking and disk ELF exit in ordinary mode, 54 storage stops, six unchanged NVMe backing SHA reports, no VM stderr, 39 PPMs and actual native ELF independently checked. Cargo release build 12.57 s; smoke 251.12 s. P1.5 closed for bounded trusted static ELF, not arbitrary binaries. P1 5/7.

P1.6 candidate: diagnostic-only stress of 250 batches of four live, independently mapped ELF tasks through the real TaskTable. Each batch exercises one single-RX ELF and one multi-segment ELF exit (existing fixtures deliberately return status 1 for runtime PID), one #UD fault, and one CPU-bound ELF cancelled after real timer preemption and nonzero counter. All resident private pages disjoint; reject fifth task; no premature reap. Each batch checks 28 private frames allocated and returned, four slots reclaimed, empty scheduler, monotonic PID, kernel CR3 and default entry stack. Allocator audit counts occupied bitmap bits before/after and reconciles free count. Actual counters must equal 1000 creations/reaps, 500 exits, 250 faults, 250 cancels. Dedicated stress PID range 10000–10999 isolates live QMP marker checks. Bounded dispatch retries. All prior checks retained; new three diagnostic markers, 408 FULL / 308 FAST, forbidden in normal boot. SMART rebased to accepted 0.29.4 and escalates FULL. No new runtime API or Developer changes; fixtures and master plan unchanged.

64/64 local static/model/assembly checks passed; Python and Bash syntax checks passed (existing Python invalid-escape SyntaxWarning in check_whpx_profile.py, no failure). Rust/PowerShell/QEMU authoring tools unavailable; guest stress not executed yet. Four trusted BSP tasks, fixed preallocated entry stacks, no generic fd/handle subsystem yet (P4); descriptor reclamation here means TaskTable slots, not future file handles. Supported #DE/#UD/#GP/#PF only; no general hostile-code sandbox, AVX/XSAVE or kernel preemption. Next after actual FULL: P1.7 gate review; resolve or explicitly record remaining limitations before P2. Import ZIP -> SMART -> Prepare/check; send logs.

---

# ZeroOS 0.29.4 — P1.5 bounded scheduled ELF (2026-12-03)

Accepted P1.4 evidence: `ZeroOS-logs-20261203-223138.zip`, SMART escalated FULL. Six TCG cases passed, 402 diagnostic markers per diagnostic VM (1206 total), live sleep and older-PID wait completed in both profiles; 54 storage stops, six unchanged NVMe backing hashes, no VM stderr, 39 PPMs and actual native ELF independently checked. Build 10.57 s, smoke 218.76 s. P1.4 closed; P1 4/7.

P1.5 candidate: `exec /apps/a.elf`, `exec /apps/b.elf` load independently linked ELF files through a read-only boot application VFS mount; `exec` also accepts an explicit local VFS file path (24 KiB input bound). The existing narrow static single-RX and three-segment RX/R/RW parsers map separate CR3 roots, NX stack/data, per-task entry stack and a timed resumable context. The same scheduler accepts exit codes, yield/sleep/wait, and the currently supported #DE/#UD/#GP/#PF faults without trusted payload signature checks. Variable-size frame ownership is verified at reap. Diagnostic requires both independent counters to advance under timer preemption, A to progress while B is blocked, B to resume and advance, cancellation/reap, invalid ELF rejection without allocation, runtime-PID exit and #UD fault of disk fixture bytes, and extra-page reclamation of a three-segment ELF. Ordinary and diagnostic QMP tests launch both workers, observe timer preemptions and B block/wake, cancel/reap. Ordinary Windows QMP additionally reads the legacy disk app directly via NVMe and checks exit status 1 (the old probe deliberately requires PID 47), and now requires five storage sessions instead of four; diagnostic still requires fourteen. Three new diagnostic markers, 405 FULL / 305 FAST; previous marker set and normal-mode exclusions preserved. SMART rebased to accepted 0.29.3. Disk fixtures unchanged.

63 local static/model/assembly checks passed after updating stale fixed-frame and CAT-buffer assertions. Python/Bash syntax verified. Two new assembly ELF binaries independently rebuilt byte-for-byte; no Rust/PowerShell/QEMU authoring runtime. Bounded static ZeroOS ABI only, four BSP tasks, one 4 KiB executable page, one 4 KiB stack, optional limited R/RW segments, no dynamic loader, Linux ABI, AVX/XSAVE or general hostile-code sandbox. Other user exception vectors are not yet isolated; run trusted local native files only. Do not mark the entire P1.5 gate complete until real guest results and remaining fault/ABI limitations are assessed. No Developer changes, no master plan changes. Next after acceptance: complete P1.5 fault/loader qualification as needed, then P1.6 1000 lifecycle cycles, final P1 FULL.

---

# ZeroOS 0.29.3 — P1.4 blocking and wakeup (2026-12-03)

Accepted P1.3 evidence: `ZeroOS-logs-20261203-220540.zip`, SMART escalated FULL. Six TCG profiles passed, 399 diagnostic markers each (1197 total), normal exact required/forbidden checks, live timed worker progress and control in all six VMs, 54 storage stops, six unchanged backing hashes, no VM stderr, 39 PPMs and actual native ELF independently verified. Rust build 11.78 s; smoke 197.70 s. P1.3 closed.

P1.4 candidate: add bounded Blocked state, deadline and older-PID dependencies. Existing Ring-3 context gate captures private INT 0x80 sleep (35, 1..1000 ms in RDX) and wait (61, target PID in RDX); zero return on completion, -3 missing older PID, -22 invalid request. Trusted `spawns` sleeps 200 ms; `spawnw PID` waits for older resident task, preventing dependency cycles. Completion includes exit/fault/cancel; this is a completion notification, not POSIX waitpid or exit status. Scheduler excludes blocked tasks, wakes using calibrated TSC or terminal target state, scans before reap to avoid missed completion, permits cancellation while blocked. If no timed runnable work, existing LAPIC HLT idle remains. Diagnostic covers no early dispatch, concurrent worker progress, sleeping wake, wait/cancel/reap, invalid PID, and page reclaim. Live QMP exercises both sleep and wait in normal and diagnostic modes. Three diagnostic markers added (402 FULL / 302 FAST); previous marker set and normal-mode exclusions retained. 62/62 local static/model/assembly tests passed, including COFF/ELF gate assembly and actual payload bytes. No Rust/PowerShell/QEMU available for authoring runtime. BSP only, four trusted slots, deadline polling on scheduler/idle ticks, no general wait queues, arbitrary ELF, AVX/XSAVE or kernel preemption. No measured latency/CPU improvement claimed. Master plan and Developer unchanged. Next after FULL: independently loaded static ELF, then lifecycle stress and P1 qualification.

---

# ZeroOS 0.29.2 — P1.3 user timer preemption (2026-12-03)

Accepted P1.2 evidence: `ZeroOS-logs-20261203-215046.zip`, SMART escalated FULL. Six TCG profiles passed, 390/390 markers in each diagnostic VM (1170 total), normal exact required/forbidden checks, live cooperative A/B/A/B and exit/reap in both modes, separate TSS entry stack and frame reclamation checks, 54 storage stops, six unchanged NVMe backing hashes, no VM stderr, 39 PPMs and actual native ELF independently checked. Build 10.26 s, smoke 177.78 s. P1.2 closed, P1 remains active.

P1.3 candidate: `spawnp` creates a trusted CPU-bound Ring-3 worker with an IF=1 resumable context. It has no syscall or voluntary yield, checks PID-derived GPR/XMM/x87 signatures and increments a private memory word. BSP one-shot LAPIC quantum uses existing 100 Hz calibration (nominal 10 ms). Dedicated IRQ entry saves all 15 GPRs + hardware frame and FXSAVE state before EOI (xAPIC/x2APIC); preserves RAX rather than using syscall return semantics. Returns to suspended kernel caller with IF=0, masks timer/restores normal IRQ gate, restores kernel CR3 and default TSS.RSP0, then dispatches another ready timed task. `TaskTable::auto_slice` schedules one slice per terminal event-loop iteration, not legacy/cooperative tasks. Ready timed work prevents idle HLT; `spawn`, `spawnr`, `dispatch`, `ps`, `kill`, `reap` retain prior semantics, timed dispatch reports PREEMPTED. Boot test verifies eight alternating preemptions, independent page frames, at least two progressing slices per worker, cancellation, reclamation and kernel context restoration. Normal/diagnostic live QMP creates two timed tasks and waits for automatic progress, checks READY, cancels and reaps without manual dispatch. 399 FULL / 299 FAST markers; three new diagnostic and six live markers, old contracts preserved. SMART baseline rebased to accepted 0.29.1; new source and changed core trigger FULL. No new dependencies, no new graphics, no Developer changes.

61/61 local static/model/assembly checks passed (including new handler in COFF and ELF, worker bytes/relocations, revised idle predicates, existing regression checks). Python/Bash syntax verified. No Rust compiler, PowerShell or QEMU available for authoring runtime. Timer-driven user slices only, not preemptible kernel threads or arbitrary ELF; BSP only, APs parked, bounded four-slot table, trusted nonterminating workers require kill/reap; unexpected probe failure fails closed. No general blocked/wait/sleep/wakeup or AVX/XSAVE. No claimed latency improvement. Next after FULL: blocking and wakeup; independent ELF and 1000 lifecycle cycles still mandatory. Master roadmap unchanged. Import ZIP -> SMART -> Prepare/check; send logs.

---

# ZeroOS 0.29.1 — P1.2 runtime cooperative dispatch (2026-12-03)

Accepted P1.1 evidence: `ZeroOS-logs-20261203-213939.zip`, SMART escalated FULL. Six profiles passed, 381 diagnostic markers per diagnostic VM (1143 total), all context save/resume/reclaim markers, ordinary-mode requirements and live input checks, 54 storage sessions, six unchanged NVMe backing SHA-256 reports, no VM stderr, all 39 PPMs and actual native ELF independently checked. Build 10.21 s, smoke 156.20 s. P1.1 closed, P1 remains active.

P1.2 candidate: `TaskTable` now stores optional `ResumeContext` with each trusted resumable process. `spawnr` creates it; `dispatch` runs exactly one slice, reports YIELDED or EXITED. Cyclic PID order avoids immediate redispatch of the lowest PID. `ps` still shows READY after yield; `kill` and `reap` retain existing cancellation and ownership rules. Fixed four-slot 32 KiB entry stacks in supervisor image data reserve 128 KiB, selected in TSS.RSP0 for resumable tasks and restored afterwards; actual hardware entry frame addresses at yield and exit are checked. Stacks are zeroed before reuse. No suspended kernel frames. Diagnostic self-test verifies A/B/A/B, no early reap, cancel after yield, page reclamation and default entry stack restoration. Real terminal QMP tests both normal and diagnostic paths, after existing finite tasks, with count-aware wait for repeated reap/empty markers. Python diagnostic input follows same scenario. Three boot and six live markers added (390 FULL / 296 FAST), old checks retained, normal forbids only new diagnostic boot markers. SMART baseline rebased to accepted 0.29.0, new cpu/user/main/terminal core diff escalates to FULL.

60/60 local static/model/assembly checks passed; Python and Bash syntax checks passed. No Rust compiler, PowerShell or QEMU available for authoring runtime. Manual cooperative dispatch only; trusted bounded probe code, BSP IF=0, APs parked. Dedicated entry stacks, not general preemptible kernel-thread stacks or guarded mappings. Unexpected resumed probe fault fails closed. No general ELF, timer preemption, automatic scheduling, block/wakeup or AVX/XSAVE yet. Next after acceptance: timer-driven preemption and automatic scheduling; all remaining P1 gates still required. Developer 0.2.2 unchanged, master roadmap unchanged. Import ZIP -> SMART -> Prepare/check; send logs.

---

# ZeroOS 0.29.0 — P1.1 resumable user context (2026-12-03)

P0 final gate accepted on existing evidence (no redundant rerun). P0.6 actual `ZeroOS-logs-20261203-212914.zip`: FULL six TCG profiles PASS, 378 markers per diagnostic VM, normal exact required/forbidden checks, all 54 storage stops, six unchanged NVMe backing hashes, zero VM stderr, 39 PPMs and actual native ELF independently verified; compile 10.28 s, smoke 155.63 s vs previous six-case sum 157.48 s (approx 1.2% difference, one run). Mean normal boot 3.21 s and diagnostic 2.96 s (host wall time includes firmware; polling cadence changed). Optional WHPX skipped as previously measured; not qualified. P0.3 ordinary SDL 30/30 and instrumented SDL 30/30 on 0.28.4, owner accepted mitigation on 2026-12-03; initial QEMU root cause remains unknown. P0.2 five pairs recorded host process CPU and separate guest counters; not absolute zero CPU or input-to-visible. P0.4 both modes of 0.28.5 passed; current FULL confirms no regression. Shared build cache considered and deferred to avoid stale artifacts. All P0 tasks complete; no plan modification.

P1.1 candidate: `ResumeContext` is aligned and stores 15 GPRs + 5-qword hardware return frame (160 bytes) and 512-byte FXSAVE image. `resume_enter` saves the kernel caller, restores user FX and complete IRET frame; `yield_finish` captures current user frame and FX, sets yield return RAX=0, returns to kernel caller. Syscall 24 recognized only with active context pointer, preserving legacy syscall path. Context pointer cleared and kernel CR3 restored before returning to other kernel work. Diagnostic uses distinct PIDs 70/90 and private page frames, A yield/B yield/A resume/B resume, checks 14 preserved GPRs plus return RAX, RIP/RSP/RFLAGS, XMM0/XMM15 and x87 in payload, independent state, exits and all 12 pages reclaimed. No broad arbitrary ELF support: probe is trusted, BSP-only with IF=0, APs stopped, existing TSS entry stack (no suspended kernel frames), no AVX/XSAVE support or dedicated per-process kernel stack yet. Ordinary mode excludes this diagnostic; existing task table and old payloads unchanged. Next task after FULL: integrate resumable contexts into runtime task table and kernel stack ownership; subsequently cooperative scheduling and timer preemption. No claim of full multitasking.

Three mandatory diagnostic markers added, 381 FULL / 293 FAST; old 378 retained apart from version label. Both Windows and Python diagnostic contracts updated; ordinary boot forbids new workload markers. SMART baseline remains accepted 0.28.5, changed core escalates to FULL. 59/59 local checks PASS including COFF/ELF assembly and relocation-free payload verification. No Rust compiler, PowerShell or QEMU in authoring environment; runtime acceptance pending. Developer 0.2.2 unchanged. Import ZIP -> SMART -> Prepare/check; send logs.

---

# ZeroOS 0.28.5 — P0.6 bounded readiness waits (2026-12-03)

P0.5 evidence: `ZeroOS-logs-20261203-211723.zip`, FULL requested/effective, TCG normal 3/3 and diagnostic 3/3, 1134/1134 diagnostic markers, 54 TCG storage stops, no TCG VM stderr. WHPX QMP confirmed active and all normal runtime operations passed, four storage stops, but formal FAIL: stderr includes performance monitoring warning hr=80370300 and two unsupported SVM CPUID warnings. All seven NVMe backing SHA reports unchanged; independently checked 39 PPMs and native ELF. Build 10.20 s, smoke 171.20 s including WHPX 13.59 s; sum of six TCG case totals 157.48 s. 2-vCPU boot TCG 3.06 s vs WHPX 2.91 s; no reliable speed advantage from one sample. P0.5 complete as an optional probe, not WHPX qualification. No host changes.

P0.6: no new kernel code. FULL retains both boot modes across 1/2/4 vCPU, original diagnostic markers and pixel checks. SMART retains representative normal/diagnostic pair for unchanged core. Previously measured WHPX is opt-in (`smoke.ps1 -ProbeWhpx` or environment `ZEROOS_PROBE_WHPX=1`); normal report records skipped previous warning failure, strict stderr and integrity checks unchanged for opt-in. Faster bounded readiness polling (boot 50 ms vs 250 ms, guest 20 ms vs 100 ms; `ZEROOS_SLOW_POLL=1` restores previous intervals), guest acknowledgements for first mouse motion/press/release replace three fixed 150 ms sleeps. Existing key pacing and later mouse/render waits preserved. Guest wait calls, polls and time logged. No shared build cache introduced; per-version isolated builds and Cargo cache retained; avoids stale EFI risk. Existing build time about 10 s; focus on the longer smoke workload. Compare the next FULL run to the six TCG cases, not the seven-case total. No claimed acceleration until measured. Developer 0.2.2 unchanged. Import ZIP -> FULL -> Prepare/check; send log ZIP. P0 5/7, P0.6 pending Windows evidence.

---

# ZeroOS 0.28.5 — P0.5 optional WHPX probe (2026-12-03)

Accepted P0.4 evidence `ZeroOS-logs-20261203-210625.zip`: ZIP integrity PASS, cargo release build 12.02 s, normal 3/3 and diagnostic 3/3 FULL, 1134/1134 diagnostic markers, 54 storage stops (4 normal and 14 diagnostic each), six unchanged NVMe backing SHA reports, all six VM stderr files empty. All normal live markers and forbidden boot workload conditions independently checked, native ELF and 39 PPMs validated. Smoke 157.82 s; mean normal boot 3.157 s vs diagnostic 3.163 s, no measurable speedup. P0.4 closed, P0 4/7.

P0.5 host-only change: rebase SMART core inventory to accepted 0.28.5, keep FULL six TCG cases, append one optional normal WHPX 512 MiB/2 vCPU SDL case to SMART/FULL after successful TCG. Check accelerator listing, explicit WHPX only (no fallback), QMP query-accelerators confirms active backend before same normal input test. Separate report, bounded boot wait, mandatory EFI and disk integrity even on optional failure. Do not enable Hyper-V or alter host settings. WHPX optional according to master plan; report actual outcome, not assume availability. QEMU docs: https://www.qemu.org/docs/master/system/whpx.html and https://www.qemu.org/docs/master/interop/qemu-qmp-ref.html . Manual run remains TCG default. FAST omits probe. Kernel and Developer unchanged. No PowerShell or QEMU execution available locally.

---

# ZeroOS 0.28.5 — P0.4 Boot Profiles Fix (2026-12-03)

Actual `ZeroOS-logs-20261203-205733.zip`: ZIP integrity PASS, release Rust compile 10.90 s; SMART -> FULL, six VMs; diagnostic 3/3 PASS with all 378 markers per VM and 14 storage stops each. Ordinary 3/3 reach ZEROOS_KERNEL_READY, but 3/3 normal smoke FAIL before live input: substring matcher interprets AHCI_IDENTIFY_DMA_FRAME_SELF_TEST_OK as forbidden FRAME_SELF_TEST_OK. Replayed all three ordinary serial logs against exact required/forbidden lists: zero missing and zero exact forbidden. All six QEMU stderr files empty, all six backing SHA reports unchanged. Smoke 126.02 s. Ordinary runtime remains untested; no boot speed comparison yet.

Fix: exact case-sensitive serial-line membership for normal required and forbidden markers, both pre-input and post-input; retained lists, fatal checks, numerical checks, input workload, full diagnostic suite and disk protection. Extended check_boot_modes.py with CRLF/LF collision, actual forbidden and missing required marker cases. Kernel and fixtures unchanged, Developer 0.2.2 unchanged. SMART still forces FULL. P0 3/7, P0.4 remains active until normal runtime checks and FULL pass. 56/56 local static/model/assembly checks PASS. No Rust/QEMU/PowerShell execution of this revised harness in the authoring environment.

---

# ZeroOS 0.28.5 — P0.4 Boot Profiles (candidate)

P0.3 closed by explicit owner approval accepting the verified SDL mitigation (60/60 prior visible boots, 30 ordinary and 30 instrumented, plus accepted 0.28.4 FULL). The initial default-display hang root cause is not established; no general QEMU fix is claimed. Master plan unchanged. Developer 0.2.2 stays frozen.

One EFI, normal default; explicit QEMU `-fw_cfg name=opt/zeroos/boot-mode,string=diagnostic` selects the original diagnostic workloads. Bounded read-only PIO directory lookup, based on https://www.qemu.org/docs/master/specs/fw_cfg.html . The actual CPU, paging, timer, PCI, GPU and NVMe setup and DMA checks remain common. Both modes bring up APs, validate shared mappings/IPI/TLB and require STOP acknowledgements before running BSP-only processes. Normal skips diagnostic dispatch/scheduler/preemption, allocator and user/fault/ELF self-tests, AHCI fixture-read test, NVMe synthetic filesystem/workload tests and GUI self-tests. NVMe uses the same validated controller, GPT, FAT16, VFS and catalog/ELF loader; no writes at boot. Necessary bring-up sanity probes (including the existing AP shared-memory handshake) remain; no new graphics features. Runtime features and on-demand explicit test commands remain available. `SMP_SELF_TEST_OK` remains a compatibility readiness marker in both modes; normal additionally reports `SMP_NORMAL_STOP_OK`, not the diagnostic dispatch markers.

Windows FULL validates 3 visible normal SDL boots with loopback QMP input and 3 original diagnostic regressions, all sharing the same hashed EFI and protected fixtures. Normal must not emit diagnostic workload markers before readiness, then must execute app, spawn/dispatch/reap, read four mounts with expected checksums, mouse, file browser, WM and GPU commands. FAST/SMART use representative pairs; SMART escalates to FULL on core changes (accepted 0.28.4 inventory, not this candidate). All 378 diagnostic markers and old numerical predicates remain. Ordinary manual `run.ps1` uses SDL and no mode flag; `-Diagnostic` opts in. Linux run defaults normal, `run.sh -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic` opts in; Python smoke explicitly diagnostic (Windows six-VM gate is primary). Legacy 30-run P0.3 diagnostic suite is now opt-in via `smoke.ps1 -RepeatP03 -TestMode FULL`, not a repeated automatic gate. New normal tests use QMP; they are not a fresh no-QMP 30-boot qualification. No host configuration changes, no physical disks.

56/56 local host static/model/assembly checks PASS, not Rust or VM execution. Actual Windows compile, PowerShell and both boot profiles await verification. No claimed boot speedup yet. Import source ZIP -> SMART -> Prepare/check; send log ZIP. P0 3/7, P0.4 pending runtime evidence, P0.5 blocked until acceptance.

---

# ZeroOS 0.28.4 — ordinary SDL qualification evidence (2026-12-03)

Actual log `ZeroOS-logs-20261203-203848.zip`: ZIP integrity PASS; 30/30 ordinary visible SDL TCG launches (10 each 1/2/4 vCPU), no QMP or CPU-reset trace in arguments, 930/930 SMP markers, zero QEMU stderr. Mean qualification boot 3162.658 ms; qualification 100.40 s. SMART escalated to FULL: 3/3 PASS, 1134/1134 markers, 42 storage stops, unchanged NVMe backing SHA-256, FULL smoke 115.11 s. Cargo release build 8.94 s. Native ELF and 39 PPMs independently verified. Together with instrumented SDL run: 60/60 visible boots. Original failure root cause remains unknown; SDL is a qualified mitigation, not proof of a root-cause fix. Owner exception approval pending per master plan. Documentation-only baseline, no new test run required.

---

# ZeroOS 0.28.4 — P0.3 SDL ordinary qualification

Actual SDL Isolation log `ZeroOS-logs-20261203-202848.zip`: 30/30 visible instrumented SDL TCG boots, 10 each 1/2/4 vCPU, 930/930 SMP markers, FULL 3/3 (1134/1134 markers), 42 storage stops, no QEMU stderr, unchanged NVMe backing SHA. Qualification 101.37 s; FULL smoke 115.55 s. QMP present but not connected on successful qualification boots; CPU reset tracing enabled. The original host hang is not proven fixed, and SDL is a tested mitigation rather than a proven root-cause fix.

New package preserves kernel, fixtures, ordinary SDL arguments and FULL gates. Qualification defaults to no QMP and no reset trace; optional -Trace retains prior diagnostic mode. Failure records serial, args, stderr and process counters; stops without retry. Local static/model/assembly checks: 55/55 PASS. Actual Windows run pending. No Developer changes. Next action after results: document ordinary stability and seek explicit exception if original cause remains unresolved.

---

# ZeroOS 0.28.4 — P0.3 SDL Isolation

Boot Trace: actual build 9.89 s; eight visible 1-vCPU BOOT_PASS, ninth timeout 30.056 s with no serial/stdout/stderr, QEMU alive with window, CPU counter delta zero over 267 ms, QMP greeting but no capabilities response. Reset log identical to successful boots; no live registers or PPM recovered. FULL not reached. QEMU host/display hang is a hypothesis, not proven.

This package explicitly selects SDL with OpenGL disabled for visible qualification and ordinary Windows run. Pinned executable and firmware, kernel, virtual hardware, fixtures, diagnostic QMP and reset logs, 30-second timeout and existing 378-marker FULL regression unchanged. SDL support is checked before qualification; unavailable backend fails explicitly rather than falling back. No retry or weakening. Headless regression unchanged. Instrumented success would not by itself qualify original no-QMP manual launches. Developer 0.2.2 stays unchanged. Import ZIP, SMART, Prepare/check. No standalone scripts to run manually.

Local checks: 55/55 static/model/assembly PASS. No Windows execution.

---

# ZeroOS 0.28.4 — P0.3 Boot Trace (diagnostic package)

Actual 0.28.4 build succeeded (9.42 s). `ZeroOS-logs-20261203-200859.zip`: two BOOT_PASS at 256 MiB/1 vCPU, then TIMEOUT 30.023 s with empty serial, stdout and stderr. SMART escalated to FULL but stopped before regression. Same pinned QEMU/UEFI hashes. This does not locate a failure in GPU or SMP. Previous late GPU trace and current empty serial may have different causes.

This package changes only the host qualification harness and documentation/tests. No kernel version bump; no new dependencies. Add CPU-reset log and an unconnected loopback QMP monitor to visible launches; on failure, sample process counters and attempt bounded QMP capture before terminating. Diagnostic connection failures are recorded without overriding boot result. A successful instrumented matrix alone is not proof of the original no-QMP symptom's resolution. All existing gates, timeout, snapshots and FULL regression are retained. Developer 0.2.2 is unchanged. Use usual SMART import and Prepare/check.

Local checks: 55/55 PASS; actual native ELF from 0.28.4 logs checked. No Windows PowerShell/QEMU runtime validation of trace harness.

---

# ZeroOS 0.28.4 — P0.3 GPU Reset Stabilization Candidate

Use the existing ZeroOS Developer 0.2.2: import this source ZIP, select SMART (escalates to FULL), click Prepare and check, export the usual logs ZIP. No frontend update, no standalone CMD, no physical disks. The old Developer SMP/idle buttons target the old measured 0.28.3 EFI; do not use them for this candidate.

The actual 0.28.3 visible qualification in `ZeroOS-logs-20261203-183650.zip` stopped at run 8 of 1 vCPU: seven complete boots (31 SMP markers each), timeout at `VIRTIO_GPU_DISPLAY_INFO_OK`, 30.056 s, no SMP markers, empty stderr. 2/4 vCPU not attempted. Pinning QEMU alone was insufficient. Failure lies before SMP, in/after GPU boot-probe teardown. Upstream QEMU reset-deadlock discussion https://www.mail-archive.com/qemu-devel%40nongnu.org/msg1224055.html is a plausible explanation, not a confirmed match to this executable.

0.28.4 skips redundant resets only if status already reads zero; disables PCI bus mastering before resetting the completed boot-probe queue, then verifies it again. Existing mandatory reset acknowledgement, 3-second polling deadline, fail-closed boot, DMA reservation and quarantine remain. Explicit serial checkpoints identify PCI quiesce, MMIO status read, reset write begin/return/acknowledgement. A host-side MMIO deadlock cannot be bounded by a guest polling deadline; the external 30-second watchdog still applies. These changes are a candidate mitigation, not proof of repair. Runtime resource session logic is otherwise retained.

Windows FULL now runs `p03-qualify.ps1` before the existing regression: same verified QEMU/firmware, newly built EFI, private snapshots, 10 visible boots each at 1/2/4 vCPU; require all 31 SMP markers, correct CPU counts/version, successful GPU DMA teardown and terminal idle wake. Stop on first failure with full serial/args/stderr/CSV and metadata in logs. Original 378/290 marker sets retained, no skip or automatic retry; separate qualification timing. SMART rebased to accepted 0.28.3 and treats GPU source/firmware changes as core. Python smoke retains original regression without this Windows-specific qualification. Developer and master plan unchanged.

Local validation: 55/55 static/model/assembly checks passed, Python/Bash syntax and source archive integrity checked. Rust, PowerShell and QEMU unavailable in this environment; actual build, Windows script behavior, qualification and regression pending. P0 progress remains 2/7; next P0.4 is blocked until P0.3 acceptance. No new graphics features or dependencies.

---

# 0.28.3 FULL acceptance — 2026-12-03

`ZeroOS-logs-20261203-172327.zip`: 3/3 PASS, 378 markers per VM independently matched, build 9.12 s, smoke 115.29 s, empty QEMU stderr, 14 storage stops per VM, NVMe backing SHA-256 match. Timer wakes 134/178/125 (1/2/4 vCPU), positive wait TSC. Independent native ELF layout, 24 3D pixel hashes, three GPU quadrant patterns and six compositor pairs (cursor masked) verified. P0.1 complete; P0.2 idle CPU measurement pending.

# ZeroOS 0.28.3 — Timer-backed Runtime Idle

0.28.2 FULL accepted from `ZeroOS-logs-20261203-092030.zip`: 3/3 QEMU PASS, 376/376 markers per VM, 9.39 s build, 113.73 s smoke vs 181.69 s in 0.28.1 (37.4% shorter), empty QEMU stderr, 14 storage stops each, unchanged backing SHA-256 reported for all VMs. All 27 static/3D GPU screenshot payloads independently verified, actual native Rust ELF checked, all 5 positive boot timing counters per VM present. WHPX not tested. Boot-to-ready 2.84/3.06/3.07 s, not a normal boot benchmark.

0.28.3 replaces continuous terminal busy-spin on empty input with BSP-only calibrated LAPIC one-shot waits (~2 ms nominal). PS/2 and COM1 polling retained; no input IRQ routing yet. Do not sleep after consuming any raw PS/2 byte, including partial mouse packets and releases; check serial input too. Idle applies to the interactive 3D loop, including pause. Enable IF only across `sti; hlt; cli`, restore the non-preempting timer gate and mask/stop timer before other device, DMA or user-context work. A spurious interrupt can end a wait early; count actual timer ticks only. `idle` prints accumulated wake count and elapsed TSC in counted waits, not CPU utilization or guaranteed input latency. Both QMP paths wait for a timer wake and type `idle` to verify nonzero stats. Two new mandatory markers (378 FULL/SMART, 290 FAST). Previous QMP assertions, safety checks, fixtures and 60 ms pacing retained. SMART rebased to accepted 0.28.2; terminal/timer changes require FULL.

Local validation: 54/54 check scripts passed across batches; static pacing count expectation updated for added Python input sequence and rerun. Initial aggregate invocation timed out after first group; remaining scripts passed separately. Python and shell syntax, original disk bytes, archive integrity checked. Rust, PowerShell and QEMU unavailable here: actual 0.28.3 compile, wakeups, graphics/input regressions, CPU load and latency not yet verified. Manual SMP failure remains open. Timer-backed polling, not fully interrupt-driven input or preemptive runtime scheduler. Next: measure idle host CPU under equal VM conditions, safely separate initialization from diagnostics, then resumable user contexts and scheduling; retain complete regression matrix for critical changes.

---

# ZeroOS 0.28.2 — Performance Baseline & Test Pacing

## Current release

0.28.1 accepted: `ZeroOS-logs-20261203-090732.zip`, 3/3 QEMU PASS, all 376 required markers in each VM, 9.02 s release compilation, 181.69 s full smoke, boot-to-ready 2.82/3.08/3.07 s, QMP 57.31/57.19/57.36 s. Each VM had 14 storage stop acknowledgements and identical NVMe backing SHA-256 `9a21ac9496db61e4d84239925e5fec2e0a248dfa8eb96c78260406fd553ff96e`. Empty QEMU stderr; process table live commands all completed; independently checked 24 3D images, 3 static GPU images, 6 compositor screenshot pairs and actual native Rust ELF layout.

0.28.2 halves the requested QMP keyboard pacing interval from 120 to 60 ms (key hold 50 to 30 ms) in both Windows and Python input drivers. Mouse pacing, marker timeouts, real keyboard input, existing numeric assertions and screenshot checks are retained. The authored FULL path sends approximately 363 keys per VM; nominal sleep budget falls by ~21.8 s per VM, or ~65.3 s across the three profiles. This is a calculation, not measured improvement. If new pacing fails, set `$env:ZEROOS_QMP_SLOW_KEYS = '1'` in the same PowerShell session that invokes the test and rerun from a fresh VM; Linux/Python accepts the same environment variable. There is no automatic conversion of failed fast input into PASS. `test-mode.txt` and stdout record pacing.

The BSP kernel now emits actual post-timer-calibration TSC counters and rate for PCI_GPU, STORAGE, SMP, PROCESSES, TERMINAL. Both smoke suites require exactly one positive reading per stage and rate; Windows logs converted milliseconds in `test-timing.txt`. These are diagnostic-stage elapsed durations including subsystem serial output, not normal boot performance or CPU usage. Early firmware, early CPU/memory initialization and timer calibration are excluded. All 376 previous Windows markers (288 FAST) retained, plus six numeric checks. No initialization, isolation, SMP or storage checks removed. SMART baseline rebased to accepted 0.28.1; the new kernel and launcher changes therefore require FULL on SMART.

Manual Windows launch supports explicit `-Accelerator whpx` when Windows Hypervisor Platform is already enabled. Example: `powershell -NoProfile -ExecutionPolicy Bypass -File .\run.ps1 -SkipBuild -Accelerator whpx -SerialLog logs/manual-whpx.serial.log`. Default remains TCG, no automatic fallback or host feature changes. Official QEMU documentation: https://www.qemu.org/docs/master/system/whpx.html . WHPX compatibility not tested; if unavailable or fails, return to default TCG. Full automated matrix remains TCG; physical disks are never used. The existing manual SMP issue is still open.

53/53 local check scripts passed, including new static/model boot-profile and pacing contract; Python and Bash syntax checks passed. Original disk fixture bytes unchanged, no new dependencies. Rust, QEMU and PowerShell not available in local container: actual 0.28.2 compilation, faster keyboard input, profiling readings, and WHPX remain unverified. Next system-first work: separate initialization from diagnostics safely, then resumable user contexts and cooperative yield, timer preemption, runtime scheduler, event-driven idle and persistent storage queues. Do not equate shorter test times with faster OS runtime or claim Windows performance superiority without equal-condition benchmarks.

---

# ZeroOS 0.28.1 — Runtime Process Table

0.28.0 confirmed by `ZeroOS-logs-20261203-001103.zip`: 3/3 QEMU PASS, 365/365 mandatory Windows markers per VM, 8.57 s release compilation, 165.98 s full smoke, empty QEMU stderr, 14 storage stop acknowledgements per VM, unchanged NVMe backing SHA-256. All three new asset PPM pixel payloads independently match SHA-256 `88a5343eb7c25f44abd4927bbde66d12dec8e542155cd9035b18aa6a9d3b2cc4`; native ELF layout verified.

New system-first direction: stop extending graphics demos; retain their regressions. `user::TaskTable` owns up to four resident processes with six private frames each, monotonic PIDs starting at 1000, FIFO dispatch by oldest ready PID, ready/running/exited/faulted/cancelled states, cancellation before execution, and explicit reclaim. Kernel CR3 and IF=0 are required, after existing SMP STOP; only the fixed trusted finite process payload is exposed to the terminal. The boot self-test additionally runs a controlled #UD payload and checks independent address spaces, capacity, failure containment, PID monotonicity, FIFO after slot reuse, exact frame reclamation and restored kernel CR3. No arbitrary ELF launch, timer preemption, simultaneous user execution, blocking/wait syscalls, or running-process kill. The table is resident during a boot, not persistent on disk. Existing legacy launchers and graphics paths remain unchanged in behavior.

Terminal: `spawn` creates a ready process; `ps` lists PIDs/states; `dispatch` runs the oldest ready process to completion; `kill <pid>` cancels a ready process; `reap` frees finished/cancelled tasks. Both QMP suites exercise spawn twice, list, execute one in Ring 3, cancel the other, reclaim and confirm empty table. 376 Windows markers (+11); FAST requires 288 including new boot checks but skips new live commands. FULL remains mandatory for core changes. SMART manifest is deliberately rebased to fully accepted 0.28.0, not this unverified version, so 0.28.1 escalates to FULL.

52/52 local host scripts passed in two batches (first aggregate run exceeded container timeout); new check is an independent lifecycle model plus source contract, not execution of Rust. Python and Bash syntax passed; actual 0.28.0 native Rust ELF checked. No new dependencies; disk images and 3D rendering source unchanged. Rust, QEMU and PowerShell not available in this container, so new kernel compilation, real Ring 3 task table and QMP behavior await validation. Manual SMP failure is still unresolved. Next: resumable user contexts and cooperative yield, followed by timer preemption, a runtime scheduler and general executable lifecycle; then writable filesystem, drivers and independent applications. Never install on physical hardware before separate qualification.

---

## 0.25.3 — GPU compositor lifecycle fix
0.25.2 failed all three QEMU profiles in ZeroOS-logs-20261202-223629.zip. Release compiled in 11.29 s without compiler warnings. SMP_SELF_TEST_OK and ZEROOS_KERNEL_READY were reached in each VM; initial 1280x800 GOP/GPU screenshots were independently compared successfully outside the cursor. The first compositor update failed before any 2D command completion; QMP timed out waiting for VIRTIO_GPU_COMPOSITOR_UPDATE_OK. QEMU clears DRIVER_OK when the PCI MASTER bit is cleared (https://github.com/qemu/qemu/blob/master/hw/virtio/virtio-pci.c); the previous code disabled bus mastering after initial scanout and rejected the resulting device status at the next update. This source-based diagnosis awaits VM confirmation.
The compositor now keeps DMA enabled only during the exclusive window session; the existing static 64x64 pattern still disables bus mastering after its one flush. All commands remain synchronous, bounded and fenced; ring and backing pages remain permanently reserved, MMIO mappings are temporary, and the window path has no user-CR3 or storage operations. On Esc, reset precedes disabling bus master. Failure paths attempt reset and bus-master disable, quarantine reserved pages and poison the GPU handle; inability to disable DMA halts instead of entering another context. Additional GPU status/sequence diagnostics and SMP failure-stage diagnostics are emitted. SMP test logic, CPU counts and timeouts are unchanged; the reported interactive SMP failure was not reproduced in the supplied headless logs.
All 346 Windows guest markers preserved except the version literal. Both QMP suites now also require at least five successful compositor updates and reject reset/DMA/update failures after focus, drag, minimize, restore and close. Existing screenshot comparison and static pattern verification remain mandatory. 41/41 local host scripts passed (static/model/assembly/fixture checks), actual native ELF from 0.25.2 verified. No new dependencies or disk fixture modifications. Rust compilation, PowerShell execution and QEMU run of 0.25.3 remain unverified locally. Next: verify this correction in all three profiles, then 0.26.0. For interactive SMP debugging: run.ps1 -SkipBuild -Cpu 1 -Ram 512 -SerialLog logs/manual.serial.log; repeat with -Cpu 2 and preserve the failing log.

---

## 0.25.2 — GPU Compositor
0.25.1 confirmed by ZeroOS-logs-20261202-222836.zip: 3/3 QEMU PASS, all 343 Windows markers per VM, 9.18 s release build, no compiler warnings, empty QEMU stderr, 14 storage stop acknowledgements per VM, unchanged NVMe backing SHA-256. All three 64x64 GPU PPM screenshots independently verified (4096 pixels each, identical SHA-256), actual native Rust ELF layout verified.
0.25.2 connects the existing Window Manager to the secondary VirtIO GPU as well as primary GOP. A permanently reserved, contiguous 1000-page (4,096,000 byte) identity-mapped DMA backing supports up to 1280x800 B8G8R8X8 pixels. The same Manager draws into both framebuffers; only damaged CPU regions are redrawn. Full-frame transfer and flush use the existing split ring with wrapped 16-bit indices and monotonic 64-bit fence IDs. DMA is disabled between synchronous operations and reset on escape; failure poisons the GPU handle and leaves the primary GOP interface available. The secondary mirror omits the GOP XOR cursor. The old 64x64 `gpu` / `gpustop` test is preserved. No new dependencies or changes to disk fixtures.
Both QMP suites now capture two pairs of real 1280x800 GOP and VirtIO screenshots (initial window scene and after real mouse drag), independently test known scene pixels, compare all pixel bytes outside the logged 10x16 cursor rectangle, and require the second GPU image to differ from the first. 346 mandatory Windows guest markers (343 previous retained except version), plus mandatory QMP pixel comparisons and old 64x64 validation. 41/41 local checks passed, including new ring/backing/PPM model checks and rejection cases. Python/Bash syntax and actual 0.25.1 native ELF layout verified. Rust compiler, QEMU and PowerShell are unavailable locally: 0.25.2 actual compilation and VM behavior are NOT yet confirmed. This is a bounded secondary GPU output, not accelerated rendering, vsync, a general graphics server or a physical GPU driver. Next after 3/3 PASS: 0.26.0 partial transfers and measured rendering performance.

---

## 0.25.1 — VirtIO GPU 2D Scanout
0.25.0 confirmed by ZeroOS-logs-20261202-222011.zip: 3/3 QEMU PASS, all 336 markers in each serial log, 11.55 s release build, no compiler warnings, empty QEMU stderr, 408-byte display-info reply, one active 1280x800 scanout, 14 storage stop acknowledgements per VM, unchanged NVMe backing SHA-256. Previous native Rust ELF verified independently.
0.25.1 keeps std VGA/GOP primary. An exclusive BSP Runtime owns the previously reserved control-queue page and four additional contiguous identity-mapped DMA pages (16 KiB). `gpu` starts a fresh modern control queue and gets display info, then issues five fenced, synchronous commands (CREATE_2D, ATTACH_BACKING, TRANSFER_TO_HOST_2D, SET_SCANOUT, FLUSH), validating every completion index, ID, exact length, response type, fence ID and canary. The 64x64 B8G8R8X8 resource contains four red/green/blue/white quadrants. Bus mastering is disabled after completion and MMIO is unmapped; the resource remains visible on secondary head zero until `gpustop` resets the device and verifies DMA disabled. Failed sessions poison the handle; reserved pages are not released. Runtime requires original BSP CR3 and IF=0. No user-controlled DMA addresses or physical hardware.
Both QMP input suites capture the explicitly named zero_gpu secondary device via screendump and independently verify all 4096 RGB pixels and exact PPM size; the host logs SHA-256 and requires guest reset after capture. The old GUI remains GOP-based. 343 mandatory Windows guest markers (336 prior retained except version) plus mandatory host pixel verification. 40 local check scripts passed (host assembly, static, fixtures and models); actual previous native ELF and Python/shell syntax checked. Both fixture images byte-identical; no new dependencies. Rust compilation, QEMU scanout, and PowerShell execution of 0.25.1 remain unverified in this environment. Next after 3/3 PASS: 0.25.2 compositor integration, not 3D yet.
References: https://github.com/oasis-tcs/virtio-spec/blob/master/device-types/gpu/description.tex and https://www.qemu.org/docs/master/interop/qemu-qmp-ref.html.

---

## 0.25.0 — modern VirtIO GPU transport (QEMU secondary device)
0.24.0 confirmed by ZeroOS-logs-20261202-220555(1).zip: 3/3 QEMU PASS, all 328 Windows markers in each serial log, 10.01 s release compilation, empty QEMU stderr, graphics execution/rejection/reclaim/framebuffer and live return confirmed. 0.25.0 explicitly keeps std VGA/GOP and attaches a secondary modern virtio-gpu-pci at 00:06.0. New src/virtio_gpu.rs validates the QEMU PCI capability chain and BAR4/5 regions, checks mapped ranges against firmware memory descriptors, reads scanout count, negotiates VERSION_1 only, builds one split control queue in one reserved WB DMA page, submits GET_DISPLAY_INFO (0x0100), verifies one completion with response type 0x1101, exactly 408 bytes, scanout bounds and trailing canary, resets device and disables PCI bus mastering on success or failure. Polling, bounded TSC timeouts; no scanout change, no GPU resource creation, no hardware acceleration, no physical hardware. DMA page permanently reserved; old GOP rendering unchanged in source. Four launch/test scripts changed only to add the GPU and explicit VGA; marker lists extended to 336 Windows mandatory criteria, prior markers preserved except version. All 39 local host assembly/fixture/model/static scripts passed; disk images unchanged. No local Rust compiler/QEMU/PowerShell; new kernel and hardware response not yet validated. Next: if all tests pass, RESOURCE_CREATE_2D, ATTACH_BACKING, TRANSFER_TO_HOST_2D, SET_SCANOUT, RESOURCE_FLUSH, and a QMP screenshot on the secondary output. References: https://docs.oasis-open.org/virtio/virtio/v1.2/virtio-v1.2.html and QEMU hw/virtio/virtio-pci.c.

---

# Confirmed baseline 0.2.3 — 2026-12-02
Source: ZeroOS-logs-20261202-164656.zip, user PC.
Rust 1.100.1, QEMU 11.1.0, TCG, release build 0.52 s.

| RAM / vCPU | Conventional MiB | PMM pages | Result |
|---|---:|---:|---|
| 256 / 1 | 206 | 52626 | PASS |
| 512 / 2 | 462 | 118138 | PASS |
| 2048 / 4 | 1997 | 511306 | PASS |

All: UEFI entry, GOP OK, ExitBootServices OK, PMM_SELF_TEST_OK, ZEROOS_KERNEL_READY.
This does not prove SMP, interrupt handling, or visible screen output.

# 0.3.0 — pending compilation and QEMU validation
Expected extra markers: GDT_SELF_TEST_OK, IDT_SELF_TEST_OK, INT3_SELF_TEST_OK.
INT3 must return twice and update the hit count exactly twice. Maskable IRQs remain disabled.
No TSS/IST, separate stack, own page tables, physical frame reuse, timer or SMP yet.

## 0.3.0 — verified on user's Windows PC, 2026-12-02
Archive: ZeroOS-logs-20261202-164954.zip. Rust 1.100.1, QEMU 11.1.0, TCG. Release build 0.58s. All three cases (256 MiB/1, 512 MiB/2, 2048 MiB/4 vCPU) PASS: PMM, GDT, IDT, INT3, kernel ready. No stderr from QEMU. This is not an SMP or visual framebuffer test.

## 0.4.0 — pending local verification
New CR3 root with shared inherited mappings and one private four-level subtree. Tests cover two-way alias, remap with INVLPG, and software walk after unmap. Six frames reserved permanently. No hardware fault test after unmap, no reclaim, no per-process address spaces, no SMP. No local Rust compiler or QEMU available.

## 0.4.0 — verified on user's Windows PC, 2026-12-02
Archive: ZeroOS-logs-20261202-165307.zip. Rust 1.100.1, QEMU 11.1.0, TCG, release build 0.68s. 256 MiB/1, 512 MiB/2, 2048 MiB/4 vCPU: all PASS, no QEMU stderr. All five VMM markers confirmed along with previous tests. Not SMP, complete isolation, or visual framebuffer proof.

## 0.5.0 — awaiting Windows verification
Boot CPU LAPIC timer periodic interrupt test, xAPIC or inherited x2APIC. Require at least four actual interrupts with EOI and successful return, then mask and stop timer. No frequency calibration or SMP.

## 0.5.0 — verified on user's Windows PC, 2026-12-02
Archive: ZeroOS-logs-20261202-165637.zip. Rust 1.100.1, QEMU 11.1.0, TCG, release build 0.81s. All three cases passed, xAPIC mode, 4 timer IRQs in each, no QEMU stderr. Not an SMP or x2APIC test.

## 0.6.0 — awaiting Windows verification
Bitmap allocator consumes remaining conventional regions after early reservations; reserved 64 KiB explicit heap and bitmap excluded from pool. Test 70 distinct frames, content, invalid frees, reallocation and accounting; heap alignment, distinct writes, reuse, exhaustion and full arena recovery. No global allocator, contiguous frame runs, full frame pool exhaustion test, SMP, new mappings or stack ownership. No Rust/QEMU runtime available during preparation.

## 0.6.0 — verified on user's Windows PC, 2026-12-02
Archive: ZeroOS-logs-20261202-165958.zip. Rust 1.100.1, QEMU 11.1.0, TCG, release build 0.94s. All three cases passed, all frame and heap markers present, no QEMU stderr. Free physical pages: 52591 (256 MiB/1 vCPU), 118101 (512 MiB/2 vCPU), 511257 (2048 MiB/4 vCPU). Not a global allocator or SMP test.

## 0.7.0 — awaiting Windows verification
Boot stack switch and final stack bounds check; TSS loaded, descriptor busy, IST2 software interrupt records hardware frame and restores original RSP. IST1 assigned to double fault, not deliberately triggered; RSP0 configured but Ring 3 not tested. No local Rust compiler/QEMU.

## 0.7.0 — Windows build failed
User archive ZeroOS-logs-20261202-170308.zip: rustc 1.100.1, QEMU 11.1.0; E0308/E0277 in src/cpu.rs:115 (u64 - usize). No VM ran.

## 0.7.1 — pending verification
Explicit u64 conversion in test_ist; all prior tests retained. No local Rust compiler or QEMU available for runtime verification.

## 0.7.1 — verified on user's Windows PC, 2026-12-02
Archive: ZeroOS-logs-20261202-170439.zip. Rust 1.100.1, QEMU 11.1.0, TCG, release build 0.95s. All three cases passed: kernel stack, TSS, IST switch, final stack check and prior markers. QEMU stderr empty. No SMP, double fault injection or user mode tested.

## 0.8.0 — awaiting Windows verification
Two static 32 KiB worker stacks and cooperative BSP context switch. Three rounds of A/B handoff, six ordered worker steps, three register probes (main, A, B) covering all eight Win64 callee-saved GPRs, XMM6 and MXCSR; stack locals survive yields. FXSAVE64/FXRSTOR64 saves legacy FP/SIMD state, not AVX upper lanes or other XSAVE state. Timer stopped, interrupts off. Threads park at the end; no scheduling policy, reclamation, guard pages or preemption. Local LLVM COFF assembly check passed; same instructions exercised with a separate Linux x86-64 C harness using ms_abi: 1000 rounds passed. Reproduce: python tests/check_context_asm.py. This is not a Rust or QEMU boot test.

## 0.8.0 — verified on user's Windows PC, 2026-12-02
Archive: ZeroOS-logs-20261202-170826.zip. Rust 1.100.1, QEMU 11.1.0, TCG, release build 1.11s. All three cases passed (256 MiB/1, 512 MiB/2, 2048 MiB/4 vCPU). THREAD_REGISTER_SELF_TEST_OK, THREAD_STACK_SELF_TEST_OK, THREAD SEQUENCE: 6, THREAD_SWITCH_SELF_TEST_OK and all prior markers present. Empty QEMU stderr. Not SMP or preemption.

## 0.9.0 — awaiting Windows verification
BSP-only cooperative weighted round-robin scheduler using existing ABI switch. Three static 32 KiB worker stacks; weights 2:1:1, eight real dispatches; five yields and three exits. Checks first credit epoch, full dispatch order, per-thread volatile locals, completion and return to dispatcher with no runnable tasks. No timer preemption, runtime task creation, blocking/wakeup, stack reclamation, interrupt-safe scheduling, calibrated time slices, AVX/XSAVE or SMP. Existing assembly host harness rerun successfully (1000 rounds); new Rust scheduler has not been compiled or run here. Windows setup/build/run scripts unchanged. Smoke tests require new markers in all three configurations.

## 0.9.0 — verified on Windows, 2026-12-02
Source: ZeroOS-logs-20261202-171111.zip. Rust 1.100.1, QEMU 11.1.0, q35 TCG. Release build 1.14 s. 256/1, 512/2, 2048/4 all PASS. All prior markers and SCHED_WEIGHT, SCHED_ORDER, SCHED_LIFECYCLE, SCHED_EMPTY, SCHED_SELF_TEST_OK and eight dispatches confirmed. QEMU stderr empty. Cooperative BSP execution only.

## 0.9.1 — pending Windows verification
Three PIT channel-2 20 ms samples estimate divided LAPIC and BSP TSC rates; median with max spread 25%. A separate PIT 50 ms interval checks 4–7 actual APIC interrupts at nominal 100 Hz. Require TIMER_CALIBRATION_SELF_TEST_OK and TIMER_RATE_SELF_TEST_OK plus all earlier markers. No invariant TSC, real hardware, precise latency or preemption claims. Existing host context harness rerun; not a timer hardware test.

## 0.9.1 — verified on user's Windows PC, 2026-12-02
Archive: ZeroOS-logs-20261202-171329.zip. Rust 1.100.1, QEMU 11.1.0, q35 TCG, release build 1.20 s. 256/1, 512/2, 2048/4 all PASS, empty QEMU stderr. Median divided APIC Hz: 62499357, 62506557, 62503407 respectively; reloads 624994, 625066, 625034. All three measured 4 IRQs in the independent reference window. All prior markers passed. Not an SMP or physical hardware test.

## 0.9.2 — awaiting Windows verification
Two CPU-bound static-stack workers; nine timer IRQs alternate between them and return to main. Check four slices per worker with increasing work counter, all GPR signatures, XMM0/XMM15, MXCSR and stack slot. All previous smoke markers plus PREEMPT_PROGRESS_SELF_TEST_OK, PREEMPT_REGISTER_SELF_TEST_OK, PREEMPT_RETURN_SELF_TEST_OK, PREEMPT_SELF_TEST_OK and PREEMPT IRQ COUNT: 9. Separate interrupt context from cooperative scheduler. Local clang COFF and ELF syntax checks, balanced GPR push/pop and dispatch model pass (`python tests/check_preempt_asm.py`). Previous cooperative host test 1000 rounds passes. No local Rust compiler/QEMU; interrupt runtime unverified. No AVX/XSAVE, SMP, general task scheduler, physical hardware or benchmark claims.

## 0.9.2 — verified on user's Windows PC, 2026-12-02
Archive ZeroOS-logs-20261202-171816.zip. Rust 1.100.1, QEMU 11.1.0, q35 TCG, release build 1.25s. All three cases passed, QEMU stderr empty. Nine preemption IRQs each; work A/B: 1687643/1804041 (1 CPU), 1340307/1162459 (2 CPU), 1278544/1217771 (4 CPU). Previous markers and PREEMPT_PROGRESS/REGISTER/RETURN/SELF_TEST_OK present. Not a multicore benchmark: only BSP ran the test.

## 0.10.0 — pending Windows verification
ACPI 2 RSDP/XSDT/MADT validated before UEFI exit; copy enabled APIC IDs (up to 16, xAPIC IDs <255). Reserve low SIPI page via EFI AllocatePages when >1 CPU. BSP initializes a dedicated six-page AP 4-GiB identity root, starts each AP via INIT/SIPI and checks AP ID and unique stack top. Each AP waits for a shared release, performs 4096 atomic increments, reports completion and parks IF=0. BSP also contributes 4096. Smoke tests require discovered/online CPU counts exactly matching 1/2/4, one unique online record per AP and total 4096/8192/16384. No AP scheduler, interrupts, TSS, general SMP synchronization, production hardware support or benchmark. APs execute assembly only with separate page tables; no AVX or Rust AP context. Local trampoline rebuild/relocation/offset checks, old host context test and preemption assembly checks pass. No local Rust compiler or QEMU boot test.


## 0.10.1 — Windows smoke runner fix (kernel remains 0.10.0)
User log ZeroOS-logs-20261202-172328.zip confirms successful release compilation in 1.49 s and EFI creation. Windows PowerShell smoke.ps1 line 28 threw MethodCountCouldNotFindBest because String.Contains received five arguments. QEMU stopped before any kernel serial markers were observed. Wait only for ZEROOS_KERNEL_READY, then check every existing mandatory marker, CPU counts, unique AP IDs, shared work and IRQ range. No kernel changes and no relaxed pass criteria. PowerShell execution and SMP boot still require Windows verification.

## 0.10.1 — verified baseline (kernel 0.10.0)
Source: ZeroOS-logs-20261202-172447.zip, results.txt, three serial logs and developer stderr/stdout. Windows release compiled in 1.39 s. All prior markers and SMP markers passed; QEMU stderr files empty. 1/2/4 discovered and online CPUs, shared work 4096/8192/16384 respectively. AP IDs 1 (2 CPUs) and 1,2,3 (4 CPUs). This confirms AP startup and the bounded atomic workload, not a general SMP scheduler.

## 0.10.2 — pending Windows verification
Three rounds of one mailbox job per CPU (BSP plus APs), using independently checked sum-of-squares workloads. Expected (jobs, checksum, AP stop acknowledgments): 1 CPU (3, 4443614265, 0), 2 CPUs (6, 31360324170, 1), 4 CPUs (12, 270428378970, 3). The Windows smoke runner requires all previous markers plus three dispatch markers and exact numeric results. Host LLVM rebuild of AP blob (399 bytes, relocation free), 3000 actual mailbox jobs on three Linux threads, 1000 context switches and COFF/ELF preemption assembly syntax checks passed. Rust build, privileged startup and PowerShell execution not tested locally. APs still use temporary identity mappings, IF=0 and no local IDT/TSS; park after receiving stop. No performance claim.

## 0.10.2 — verified on user's Windows PC, 2026-12-02
Source ZeroOS-logs-20261202-172806.zip. Rust 1.100.1, QEMU 11.1.0, q35 TCG, release build 1.51 s. 256/1, 512/2, 2048/4 all PASS, empty QEMU stderr. Jobs/checksum/stop acknowledgements: 3/4443614265/0, 6/31360324170/1, 12/270428378970/3. All earlier tests passed.

## 0.10.3 — pending Windows verification
After the existing shared-work barrier, each AP enters a Rust EFI ABI callback with legacy FPU/SSE enabled. It verifies its APIC ID and stack range, constructs its private GDT, IDT and TSS, checks GDTR/IDTR/TR and the busy TSS bit, and invokes a software INT 0x42 using IST2. The probe returns the interrupt stack pointer in RAX, checks the expected five-slot frame and restored original stack. Separate emergency IST1 is configured but not fault-injected. Atomic results published per AP; the BSP and Windows smoke runner require the exact number and IDs of validated APs before preserving the previous mailbox tests. Single CPU case requires zero APs (not an AP runtime test). APs still have IF=0, temporary low-4-GiB identity page tables and no general scheduling or hardware IRQs. Rebuilt 574-byte SIPI blob relocation-free, checked callback slot and relative calls, assembled IST stub for COFF, reran 3000 mailbox jobs, 1000 context switches and preemption assembly checks successfully. Rust compilation, Windows PowerShell and privileged QEMU execution not tested locally. No new dependencies.

## 0.10.3 — confirmed by Windows logs 20261202-173311
Release build 1.47 s. PASS 256 MiB/1 vCPU, 512 MiB/2 vCPU and 2048 MiB/4 vCPU. AP tables ready counts 0,1,3; all previous dispatch checksums retained. QEMU stderr empty for every VM.

## 0.10.4 — pending Windows verification
After AP local table validation, switch CR3 to BSP root and check NX/WP plus PAT compatibility. AP reads BSP marker through high VA and writes a per-AP token; BSP verifies via identity mapping and checks exact CR3. Rust mailbox runs under shared root, with the original 3-round job oracle. Require new root/alias markers, CPU counts 1/2/4, AP IDs matching startup, and all previous checks. Four existing host assembly regression scripts passed; they do not exercise privileged CR3 or the new Rust worker. No Rust or QEMU executable in this environment. No concurrent mapping mutations or reclaim yet.

## 0.10.4 — verified by Windows logs 20261202-173658
Release build 1.54 s, rustc 1.100.1, QEMU 11.1.0, q35 TCG. All three cases PASS; QEMU stderr files empty. Common-root CPUs 1/2/4, AP root IDs none/1/1,2,3. Shared alias marker in each log; job totals 3/6/12 and original checksums 4443614265/31360324170/270428378970. Previous tests and kernel-ready marker passed. This is a bounded test, not an SMP thread scheduler.

## 0.10.5 — pending Windows verification
Fixed xAPIC vector 0x52, per-ID atomic receive counters, EOI, IRETQ. AP-local IRQ initialization after common CR3; reply from AP worker after IRQ returns, exact ACK and receive counts, ISR cleared. Three BSP self sends and three directed round trips per AP, expected total 3/9/21; prior dispatch checks unchanged. Five host regression scripts pass, new assembly assembled as COFF and ELF, Python syntax verified, previous build/setup/run scripts byte-identical. No local Rust, QEMU or Windows runtime verification. APs poll until STOP; no general SMP scheduling, AP timer, TLB shootdown or idle wake support.

## 0.10.5 — verified Windows logs 20261202-174047
All 3 configurations PASS, release build 1.77 s, QEMU stderr empty. IPI total 3/9/21, BSP RX 3/6/12, round trips 0/3/9. Previous markers, checksums and kernel-ready present.

## 0.10.6 — pending Windows verification
Separate wake IPI 0x53, interrupt-protected counter recheck and STI/HLT, bounded controlled remap with local INVLPG on every CPU and old/new frame checks. New counts TLB ACK CPUs 1/2/4, idle APs 0/1/3, wake IRQs 0/6/18. All six host scripts passed (assembly/model and legacy host execution); no new Rust/QEMU runtime test locally. No reclaim, arbitrary page-table changes or production SMP scheduler.

## 0.10.6 — verified Windows logs 20261202-174459
All three configurations PASS, release build 1.64 s, QEMU stderr empty. TLB ACK CPUs 1/2/4, idle APs 0/1/3, wake IRQs 0/6/18, prior markers/checksums and kernel-ready present.

## 0.10.7 — pending Windows verification
Shared weighted policy with independent CPU-local dispatcher/context/stacks, initial worker barrier, register probe on all 5 yields per CPU, pinned CPU identity and exit lifecycle. Expected 3/6/12 threads, 8/16/32 dispatches, 5/10/20 probes, 0/7/21 AP wake IRQs. Existing TLB, IPI and dispatch criteria preserved. Six prior host checks and independent scheduler model pass. No local Rust compilation or QEMU execution; test only, not production SMP scheduling. No AP preemption/migration.

## 0.10.7 — verified Windows logs 20261202-174910
All three configurations PASS, release build 2.13 s, QEMU stderr empty. Scheduler CPUs 1/2/4, threads 3/6/12, dispatches 8/16/32, register probes 5/10/20. AP wake IRQs 0/7/21. All earlier markers and kernel-ready confirmed.

## 0.10.8 — pending Windows verification
Per-CPU xAPIC local timer preemption test: independent IRQ frames, FXSAVE areas, worker stacks and APIC-ID lookup. Barrier before timers start. Each CPU must produce exactly nine timer IRQs and four advancing slices per worker, preserve GPR/SSE/MXCSR/stack state and return to the original dispatcher. BSP checks lane IDs and positive work counts. Expected total timer IRQs 9/18/36 and AP wake IRQs 0/8/24. Eight local tests passed; new handler/worker assembly assembled as COFF and ELF, not executed with privileged interrupts. Rust build, PowerShell and QEMU pending. Fixed QEMU timer reload assumption; no generalized scheduling, migration or AVX. Existing weighted scheduler and BSP preemption preserved.

## 0.10.8 — verified Windows logs 20261202-175444
All three configurations PASS, release build 1.96 s, QEMU stderr empty. SMP preemption CPUs 1/2/4, IRQs 9/18/36, each worker positive progress; context and return markers present. Wake counts 0/8/24. All previous tests and kernel-ready confirmed.

## 0.10.9 — pending Windows verification
Bounded cooperative migration using existing ABI context switch/probe. Independent host regression test transferred a suspended stack 1000 times between two live Linux threads, checking distinct Linux thread IDs, stack local and GPR/XMM6/MXCSR. Model covers 1..16 CPUs. Expect threads/probes 2/4/8, moved 0/2/6, AP wake IRQs 0/9/27. Not a general scheduler. No new Rust compilation or QEMU execution locally.

## 0.10.9 — verified Windows logs 20261202-180011
All three configurations PASS, release build 1.91 s, QEMU stderr empty. All 70 required Windows markers present. Threads 2/4/8, moved 0/2/6, probes 2/4/8, wake IRQs 0/9/27. Prior tests and kernel-ready confirmed.

## 0.10.10 — pending Windows verification
New finite combined test: prime all pairs on BSP using 3 real timer IRQs each, then transfer suspended IRQ contexts to destination CPU and resume with 7 IRQs, high/normal quanta 4/2. Expected threads 2/4/8, moved 0/2/6, prime IRQs 3/6/12, resume IRQs 7/14/28, high slices 4/8/16, normal slices 2/4/8, wake IRQs 0/10/30. Preserve previous 70 markers, add three, exact counts and CPU IDs. All nine local host regression scripts passed; actual assembly selector exercised for all three modes in userspace. Rust compiler, QEMU and Windows PowerShell unavailable locally. No general scheduler or arbitrary live migration; test uses static pairs with no AVX/TLS.

## 0.10.10 — verified Windows logs 20261202-180654
All three configurations PASS, build 1.93 s, QEMU stderr empty. Threads 2/4/8, migrated 0/2/6, prime IRQs 3/6/12, resume IRQs 7/14/28, high slices 4/8/16 and normal 2/4/8. All 73 mandatory markers present.

## 0.11.0 — pending Windows verification
New private user address-space test on BSP. Seven mandatory user markers (80 total), hardware protection faults 5 and 7, DPL3 gate return via RSP0, stack magic, CR3 restoration. Ten local host scripts passed; new gate assembly built in COFF and ELF and exact payload bytes verified against clang assembly. Python smoke syntax checked. Rust and QEMU not available locally. Trusted fixed payload only; no arbitrary process isolation claim.


## 0.11.1 — Ring 3 compile fix
User log 20261202-181149: Rust E0133 at cpu.rs:300 (mutable static field address outside unsafe block). Build stopped before QEMU. Form only the raw address in an explicit unsafe block; no memory read/write or reference. All previous checks unchanged except the release banner. No syscall features added. QEMU verification pending.

## 0.11.1 — verified Windows logs 20261202-181336
All three configurations PASS, release build 2.07 s, all 80 required markers, stack NX=1, QEMU stderr empty.

## 0.11.2 — pending Windows verification
Ten host regression scripts passed, including COFF/ELF assembly of new syscall gate, checked payload encoding/offset and ABI alignment. Python smoke syntax passed. Require eight returning calls, six new syscall test markers, payload text and all prior markers. No Rust compilation or QEMU execution available locally. Trusted fixed payload only.

## 0.11.2 — verified Windows logs 20261202-181759
All three configurations PASS, release build 2.14 s, all 88 mandatory markers, eight returning calls per VM, payload output, NX=1 and empty QEMU stderr.

## 0.11.3 — pending Windows verification
Eleven host regression scripts passed. New relocation-free process payload assembled and compared to checked-in binary; exit offset 40. Require seven added lifecycle markers including three completed processes, same user virtual addresses with disjoint physical pages, distinct PID, private stack writes, actual frame reuse and return to original free count. Rust compilation and QEMU execution unavailable locally. Sequential trusted payloads only.

## 0.11.3 — confirmed
ZeroOS-logs-20261202-182128.zip: release build 2.34 s; 256 MiB/1, 512 MiB/2, 2048 MiB/4 all PASS. All 95 required markers present in each serial log, three completed processes each, QEMU stderr empty.

## 0.11.4 — pending QEMU
All 12 host check scripts passed; new exception stubs compiled to COFF and ELF, four payload byte sequences match assembled instructions, frame size normalization verified. All 95 previous Windows criteria retained except updated version banner; eight new mandatory markers (103 total). Eight setup/build/run scripts byte-identical. Rust compilation and QEMU hardware exception delivery not tested locally. No new dependencies.

## 0.11.4 — confirmed
ZeroOS-logs-20261202-182502.zip: all three PASS, 2.34 s release build, four process faults per VM, six fault/recovery checks and final ready marker, empty QEMU stderr.

## 0.12.0 — pending QEMU
All 13 host scripts passed. Independently assembled and linked ELF rebuilt byte-for-byte; validated ELF metadata, RX segment, nonzero entry and zero-fill size. Rust parser has 17 in-kernel negative cases. Eight new mandatory Windows markers; prior 103 retained with updated version. Rust compile and hardware execution unavailable locally. No new dependencies.

## 0.12.0 — confirmed
ZeroOS-logs-20261202-183712.zip: all three PASS, 2.23 s release build, ELF rejection/header/segment/entry/execution/reclaim checks and Hello from ELF64! in each VM, empty QEMU stderr.

## 0.12.1 — pending QEMU
All 14 host scripts passed. New standalone ELF reproduced byte-for-byte; three PT_LOAD segments RX/R/RW, RW spans three pages with BSS, expected fault and exit symbol offsets, no relocations. Kernel tests 17 malformed images and three sequential process instances with full memory reclamation. 120 mandatory Windows markers. Python smoke syntax checked; eight setup/build/run scripts byte-identical. Rust compiler and QEMU unavailable locally.

## 0.12.1 — confirmed
ZeroOS-logs-20261202-185038.zip: all three PASS, 2.50 s release build, all 120 mandatory markers present in each serial log, multi ELF output, BSS/data/RO/NX/reclaim checks, empty QEMU stderr.

## 0.12.2 — pending Windows verification
All 14 previous host regression scripts passed, plus new layout test using clang/LLD assembly fixture (not the Rust app). The native Rust ELF is generated on user's PC before kernel build. Python smoke syntax and bash build syntax passed; all old markers retained with release banner changed. New 126 markers total. No Rust compilation or QEMU execution locally.


## 0.12.3 — native ELF layout/diagnostic fix
0.12.2 compiled on Windows but all 3 VMs failed before native MAP marker. Exact predicate unknown because compiled ELF absent. Explicit large-model sections; accept GNU OSABI v0 in strict multi profile; diagnostic native ELF in logs and detailed serial stages. All 126 existing markers retained (version updated). New build/runtime pending.

## 0.12.3 — confirmed
ZeroOS-logs-20261202-190519.zip: all 3 PASS, 2.57 s kernel compilation, all 126 markers in each serial log, empty QEMU stderr. Actual native Rust ELF independently validated; 13,304 bytes, GNU OSABI v0, three load segments, SHA256 matches build output.

## 0.13.0 — pending QEMU
All 15 previous host check scripts pass; actual native ELF check and digest pass. Previous 126 markers retained, four added (130 total). Python smoke syntax checked; eight setup/build/run scripts byte-identical. New PCI module is not compiled or hardware-tested locally. Q35 inventory validation in Windows smoke requires host bridge, AHCI, correct counts, unique BDFs and multifunction discovery.

## 0.13.0 Windows / QEMU confirmation
20261202-190924: 3/3 PASS (256/1, 512/2, 2048/4), 2.62 s optimized build, all 130 required markers in each serial log, empty QEMU stderr; 5 devices, 1 populated bus, 2 secondary functions each. Actual native ELF digest 073190e13b3d8da6f4d0b3840ed4fb59d6d0bca25338dce51a3d4b259683db30, validated headers.

## 0.13.1 local verification
All 15 previous Python test scripts passed, actual native ELF independently validated; Python smoke syntax checked. New MCFG parser includes a fixture checked at boot, not executed locally. New Rust code, ECAM and Windows smoke execution pending. No new dependencies or changes to setup/build/run scripts.

## 0.13.1 — confirmed
ZeroOS-logs-20261202-191826.zip: 3/3 PASS, 3.01 s optimized build; all 134 required markers in each serial log, empty QEMU stderr. ECAM base 0xe0000000, buses 0-255, five matched devices and 29 empty slots per VM. AHCI extended offsets 0x100 and 0xffc read as ffffffff (not evidence of extended capabilities).

## 0.13.2 — pending QEMU
All 15 previous local Python check scripts passed, actual native ELF layout checked, Python smoke syntax valid. New seven markers (141 total) require Q35 AHCI BAR5, bounded private RO/NX mapping, real CAP/GHC/PI/VS and per-port reads, unmap and repeat mapping. Smoke compares BAR address and actual port inventory with PI bitmask. No local Rust compiler, QEMU or Windows PowerShell execution. No device writes, DMA, or disk access.

## 0.13.2 confirmed / 0.14.0 pending

User logs `ZeroOS-logs-20261202-192303.zip`: 256 MiB/1 CPU, 512 MiB/2 CPU, 2048 MiB/4 CPU all PASS; all 141 old smoke markers checked in each serial log, zero QEMU stderr bytes, optimized build 2.94 s. AHCI BAR5 0x81010000, 6 implemented ports, 2 linked (ATA port 0, ATAPI port 2). 0.14.0 adds 8 markers; 15 earlier host test scripts and static AHCI descriptor checks passed. Actual Rust build, DMA, hardware cleanup and Windows smoke pending. No performance claims.

## 0.14.1 — read-only sector fixture
0.14.0 confirmed by user log 20261202-192731: all 3 VM PASS; 149 required Windows markers each, empty QEMU stderr, 3.52 s optimized compilation. ATA IDENTIFY returned QEMU HARDDISK, 1032192 sectors of 512 bytes (528482304 bytes = 504 MiB), LBA48=1, PRDBC=512, guard and DMA stop passed.

0.14.1 adds a dedicated 4 MiB raw nonbootable test fixture on Q35 SATA port 1 (ide.1), copied into private VM directories on Windows and attached with snapshot=on. Preserve port 0 IDENTIFY regression. Confirm fixture IDENTIFY capacity 8192 sectors, DMA/LBA48 and 512-byte logical sectors before issuing read-only ATA READ DMA EXT (0x25) for LBA 7 count 1, LBA 23 count 2, LBA 7 count 1. Check each byte, PRDBC, FNV-1a 32-bit, untouched tail guard, bounded waits and stopped engines before descriptor reuse or restoring old DMA addresses. 2048 bytes total in three read commands. One additional reserved DMA page; never reclaim on error. No disk-write command, NCQ, IOMMU, general block device API or physical hardware support. All 17 local test scripts passed (includes static new fixture/FIS/launcher check); Python syntax and shell syntax checked. Rust, Windows scripts and QEMU execution still unverified in authoring environment. 156 Windows markers; retain all 149 earlier criteria except banner version update. Next: block device abstraction, then NVMe and filesystem.

## 0.14.1 — verified on user's Windows PC
Source: ZeroOS-logs-20261202-193151.zip. All three VMs PASS; 156/156 markers each, 3.56 s release build, empty QEMU stderr. In each VM LBA 7 x1 / 23 x2 / 7 x1 returned 512/1024/512 bytes, FNV32 3265553861/3274928325/3265553861, total 2048 bytes.

## 0.14.2 — pending Windows and QEMU
18 local check scripts passed, including fixture data/command-plan verification. New Rust code has not been compiled. Require all 166 markers, nine rejected requests, six adapter read commands, 2616 delivered bytes and unchanged previous read rows in each VM.

## 0.14.2 user run, 2026-12-02 19:36
Source ZeroOS-logs-20261202-193641.zip. All three VMs PASS (256 MiB/1, 512 MiB/2, 2048 MiB/4), 166/166 required markers each, empty QEMU stderr, release build 3.69 s. BLOCK REJECTED REQUESTS: 9, BLOCK BACKEND READ COMMANDS: 6, BLOCK DELIVERED BYTES: 2616 in all three.

## 0.14.3 local checks
19 Python test scripts passed (static and host assembly/model checks only). New NVMe kernel Rust compilation and QEMU execution not performed locally. All 166 older Windows markers retained, with version banner updated, plus 15 new required markers (181 total).

## 0.14.3 — user verification
Source: ZeroOS-logs-20261202-194236.zip. 3/3 PASS, 181/181 required markers in each log, 3.86 s build, empty QEMU stderr. NVMe 8192 sectors of 512 bytes, 7 reads, CQ head 3, stop marker. All earlier tests passed.

## 0.15.0 — pending user verification
20 local check scripts passed (assembly, models and fixture checks, not Rust execution). Require 187 Windows markers including FAT16 mount, lookup, fragmented read, bounds/chain, 700 bytes and overall success. New Rust compilation and QEMU execution pending.

## 0.15.1 — confirmed
ZeroOS-logs-20261202-195057.zip: all 194 Windows markers present in each of 3 serial logs, all 3 PASS, empty QEMU stderr, release build 4.05 s. Disk app 4784 bytes, ELF validation, actual output Hello from NVMe FAT16!, exit/reclaim markers.

## 0.16.0 — local verification only
All 22 Python check scripts passed, including 1000 context switches, 1000 cross-thread stack transfers and previous assembly/fixture checks. New terminal test script checks source integration, bounds and marker agreement; does not execute Rust. Python syntax and shell syntax checked. 200 Windows markers, 194 retained except version banner. Rust compilation, PS/2 hardware acknowledgments, framebuffer and interactive input not yet tested on target.


## 0.17.0 — PS/2 input
0.16.0 confirmed 3/3 QEMU PASS, 200/200 required markers per VM, 4.13s build, empty QEMU stderr. New release adds shared PS/2 input routing, mouse packets and cursor, and loopback QMP live input verification (207 markers). Actual new Rust compilation and QEMU run pending; no physical hardware or media writes.


## 0.18.0 — graphical workspace
0.17.0 verified by ZeroOS-logs-20261202-200251.zip: 3/3 PASS, 207/207 markers each, 5.44 s release build, empty QEMU stderr, real keyboard and mouse QMP input. 0.18.0 adds a bounded 640x480+ framebuffer desktop with SYSTEM INFO and TERMINAL hit targets; `desktop` enters, clicking TERMINAL or Esc restores the console. Cursor XOR is removed before redraw and restored afterwards. Actual framebuffer pixel readback, geometry self-test and QMP click/return/HELP regression required (213 markers total). All 24 local scripts passed; new desktop checks static/model only. No local Rust compiler, QEMU or PowerShell runtime validation. QEMU Q35 only, no disk writes, no physical hardware, no new dependencies. Next: window management and damage-limited drawing.


## 0.19.0 — bounded window manager
0.18.0 verified from ZeroOS-logs-20261202-200721.zip: 3/3 QEMU PASS, 213/213 Windows markers per VM, 5.08 s build, empty QEMU stderr, real desktop click and return. New `windows` console command (or W from desktop) opens two built-in overlapping windows with focus/z-order, title drag, minimize, task-button restore/reopen, close and Esc return. BSP-only, direct GOP drawing on state changes, no arbitrary application surfaces, GPU acceleration or hardware testing. 222 mandatory Windows markers; preserve all previous checks. New Rust and QMP execution pending.

Local regression: all 25 check_*.py scripts passed, including new window geometry/QMP trajectory model; Python syntax and shell syntax verified. No local Rust compiler, QEMU or PowerShell.


## 0.20.0 — damage-limited CPU compositor
0.19.0 verified from ZeroOS-logs-20261202-201201.zip: 3/3 QEMU PASS, all 222 mandatory Windows markers per VM, 5.54 s release build, empty QEMU stderr. Real QMP focus, drag, minimize, restore, close and terminal return/resume verified.
0.20.0 adds half-open rectangular framebuffer clipping and a bounded damage union for old/new windows, focus and task-button state changes. The scene is recomposed only inside that rectangle; unchanged visual state does not repaint. Cursor is removed before rendering and reapplied afterward. Full redraw remains for entry/exit and the existing desktop; no GPU acceleration, buffering, vsync, benchmark or general client surfaces. New RAM guard/format/clip test and live exposed-background pixel check with damage/screen area diagnostics. 225 mandatory Windows markers (all old markers retained except version banner). Area is not the number of pixel writes or a measured speedup. Local checks: 26 scripts passed, including independent 250-scene raster model. New Rust/PowerShell/QEMU execution pending. QEMU Q35 only, no physical hardware or media writes. Next: application management and file browsing.


## 0.21.0 — application launcher
0.20.0 verified from ZeroOS-logs-20261202-201806.zip: all 3 VM PASS, 225/225 markers each, 5.23 s optimized build, empty QEMU stderr. Each automated drag damages 46400 of 1024000 screen pixels (95.46875% smaller area, not FPS). Manual VM log also records window activity.
0.21.0 adds a BSP-owned application registry and launcher via `apps` or A from desktop. Run DISKAPP.ELF by clicking its tile, Enter, or the existing `run` terminal command. Both routes use the checked existing disk app execution path and verify free frame accounting; successful launches are counted and the verified exit status 73 displayed. Esc or TERMINAL returns to console. QMP performs two distinct real launches, checks two reclaim markers and three unique-in-time payload messages (boot + two live runs), and returns to HELP. 233 mandatory Windows markers. Only the single trusted, cached file from NVMe is available; PID 47 and synchronous execution are inherited limitations. No general ELF launch, concurrent apps, live filesystem reopening, writable media or physical hardware. Local Rust/QEMU and PowerShell execution pending.

Local regression: all 27 check_*.py scripts passed, including application geometry, launcher routing and QMP accounting contract (static/model); Python syntax and shell syntax verified. Eight setup/build/run scripts byte-identical to 0.20.0. No local Rust compiler, QEMU or PowerShell.


## 0.22.0 — read-only file browser
0.21.0 verified from ZeroOS-logs-20261202-202329.zip: 3/3 QEMU PASS, 233/233 mandatory markers in each serial log, empty QEMU stderr, 4.98 s release build, two live app launches and two memory-reclaim markers per VM.
0.22.0 captures a bounded catalog of the actual FAT16 root on NVMe during boot, before controller shutdown. Up to eight root 8.3 file entries; each readable file up to 8192 bytes is chain-validated and its first 16 bytes cached. Corrupt or oversized files expose no preview. The current fixture has HELLO.TXT (700), EMPTY.TXT (0), BAD.BIN (512, corrupt), DISKAPP.ELF (4784). `files` opens the framebuffer browser, F from desktop opens it too, click a row or press 1-8 to view status and hexadecimal preview, Esc returns to console; `ls` prints the cached root listing. This is a boot snapshot, not live disk access, no subdirectories, file editing, writing, or physical hardware. The full file is not kept except for the existing application cache. Ten new mandatory markers, 243 total; QMP clicks three actual rows and returns to HELP. All 28 local check scripts passed (host assembly, fixture/model/static checks), all eight setup/build/run scripts byte-identical; Python and shell syntax verified. Rust compilation, PowerShell and QEMU runtime are pending. Next: settings, persistent filesystem service and graphics API.


## 0.22.1 — read-only VFS
0.22.0 verified from ZeroOS-logs-20261202-202919.zip: 3/3 QEMU PASS, 243/243 Windows markers per VM, 6.23 s release build, empty QEMU stderr; four-file catalog, valid/empty/corrupt preview and return to terminal verified.
0.22.1 adds a bounded four-slot VFS mount table, generic Filesystem trait, root file paths (/nvme/HELLO.TXT), separate mount and path errors, driver-based root enumeration and file reads. The existing FAT16 adapter is the only disk filesystem; a tiny in-memory probe exercises routing with the same filename on a second mount. Boot catalog and ELF reads use VFS; legacy 8.3 GUI conversion stays in its compatibility adapter. Seven new mandatory markers (250 Windows total, 291 Python). All 29 local check scripts passed (host assembly, fixture/model/static checks); Python and shell syntax verified. Eight setup/build/run scripts and the test disk image are byte-identical. New Rust compilation, PowerShell and QEMU execution pending. No persistent mount after NVMe shutdown, nested directories, user-mode file syscalls or disk writes. Directory metadata names are limited to 64 bytes; the current FAT16 adapter and GUI support a restricted 8.3 character set. Next: FAT32, partition discovery (GPT), read-only NTFS, exFAT, and persistent storage service before writes. No physical hardware tests.

## 0.22.2 — FAT32 read-only
0.22.1 confirmed by ZeroOS-logs-20261202-203608.zip: all 3 PASS, 250/250 markers each, 5.40 s build and empty QEMU stderr. Add a separate FAT32 volume at LBA 8192 on a private 78192-sector (40034304 byte) NVMe fixture, preserving the original 4 MiB prefix and byte-identical SATA fixture. BPB checks include the FAT32 cluster-count threshold, FAT capacity, active FAT selection, version, root cluster and volume bounds. Read-only short names in a bounded root directory chain, 28-bit FAT links, 32-bit file cluster number, fragmented 900-byte HELLO.TXT at clusters 65537 and 9, empty file, invalid cyclic file and missing/short-buffer tests through VFS mount /fat32. Old FAT16 catalog and ELF boot behavior remain unchanged; FAT32 mount is boot-test only, not a second GUI catalog or persistent mount. No GPT, LFN, subdirectories, writes, or physical media. Windows firmware helper and Linux launch/smoke scripts select the expanded NVMe image. 257 mandatory Windows markers, with only the version and NVMe capacity values changed from previous criteria. 30 local check scripts passed (host assembly, fixture/model/static), Python and shell syntax verified; Rust build, PowerShell and actual QEMU execution are pending. Next: GPT partition discovery and explicit volume bounds, then NTFS read-only.


## 0.22.3 — read-only GPT and bounded partition devices
0.22.2 verified from ZeroOS-logs-20261202-204524.zip: 3/3 QEMU PASS, all 257 Windows markers per VM, 5.67 s release build, empty QEMU stderr, 900-byte FAT32 file read. 0.22.3 adds a protective MBR, GPT 1.0 primary and backup headers/entry arrays, CRC32 validation, range and overlap checks, bounded partition-backed block devices and VFS reads through discovered partitions. Test NVMe now has 78225 sectors (40051200 bytes); FAT16 LBA 128–8127, FAT32 LBA 8192–78191, primary array LBA 64–95 to preserve old raw read-test sectors, backup array LBA 78192–78223, backup header LBA 78224. Original SATA fixture and both FAT volumes are byte-identical. Both GPT copies must be valid; no repair/fallback, partition writes or arbitrary physical disks. Parser supports 512-byte sectors, 128 entries of 128 bytes and up to 16 populated partitions, no hybrid MBR. Boot catalog and ELF now use a bounded GPT FAT16 volume; FAT32 also tested via its GPT partition. Still a fixed QEMU fixture profile, no persistent mounting, NTFS or exFAT. 267 Windows markers (308 Python); prior criteria retained except version and NVMe capacity. All 31 local check scripts passed (host assembly, fixture/model/static), Python and shell syntax verified. Eight setup/build/run scripts unchanged. No local Rust compiler, QEMU or PowerShell; runtime validation pending. Next: read-only NTFS on a private GPT test image.


## 0.22.4 — read-only NTFS structure prototype
0.22.3 confirmed by ZeroOS-logs-20261202-205137.zip: 3/3 QEMU PASS, 267/267 Windows markers in each serial log, 5.90 s release build, empty QEMU stderr. New private NVMe fixture: 111009 sectors (56836608 bytes), third GPT basic data partition LBA 78208–110975, 16 MiB. Existing FAT16 and FAT32 volumes and SATA image unchanged. NTFS prototype reads the boot sector, contiguous unnamed $MFT data run, checks record-0 mirror and FILE multi-sector update sequence fixups, enumerates resident root $I30 file-name index, reads unnamed resident and fragmented nonresident $DATA using bounded signed mapping pairs, rejects invalid LCN and short output buffers, exposes /ntfs via VFS during boot. The synthetic fixture has SMALL.TXT (18 bytes) and FRAG.BIN (5000 bytes, clusters 100 and 60); generated by tests/make_ntfs_fixture.py from the previous image. It is intentionally not a complete or mountable Windows-created volume (missing full system metadata). This is a structure-level prototype, not proven interoperability with NTFS disks. Limited to 512-byte sectors, 1024-byte FILE records, contiguous MFT, resident root index, ASCII names, ordinary uncompressed/unencrypted nonsparse data, at most 16 extents; no attribute lists, index allocation, nested directories, journal replay, persistent mounts, GUI integration, writes or physical hardware. 275 Windows markers; old expectations changed only for version, NVMe capacity and GPT partition count. All 32 local check scripts passed (host assembly, fixture/model/static), no local Rust compiler, QEMU or PowerShell. Next validate on a real formatted read-only NTFS image before claiming Windows disk compatibility; then exFAT.


## 0.22.4.1 — extended NTFS structure prototype
0.22.4 confirmed from ZeroOS-logs-20261202-205838.zip: 3/3 QEMU PASS, all 275 Windows markers in each serial log, 6.12 s release build, empty QEMU stderr. This update adds logical MFT byte reads across up to 16 extents, a single external index level with resident $BITMAP, 4096-byte INDX blocks and all eight sector fixups, VCN bounds and repeated-child rejection. The synthetic fixture now has two MFT extents (LCN 4 and 32), the same two files in an external root leaf at LCN 120, and a 32-byte boundary probe. The previous resident-index profile is retained in the independent Python model. 279 mandatory Windows markers; all previous criteria preserved except version. All 32 local check scripts passed (host assembly, fixture/model/static), setup/build/run scripts unchanged, GPT and FAT volumes and SATA image byte-identical. Rust/QEMU execution pending. Cargo SemVer uses 0.22.4-1; displayed version 0.22.4.1. No mkntfs installed and package host DNS unavailable; real formatted NTFS interoperability remains unverified. Only one external index level, 4 KiB cluster/index geometry for external nodes, resident bitmap, 64 index blocks/visible root files, ASCII names, no attribute lists, compressed/sparse/encrypted files, nested directories, journal replay, disk writes, live mounts or physical hardware.

## 0.22.5 — exFAT read-only prototype
0.22.4.1 confirmed by ZeroOS-logs-20261202-210438.zip: all 279 Windows smoke markers in each of 3 QEMU profiles, 6.86 s release build, empty QEMU stderr. NTFS remains a synthetic-structure test, not verified on a Windows-created filesystem.

Added a fourth GPT basic-data partition (LBA 111104–143871, 16 MiB) to the private NVMe fixture, now 143905 sectors / 73679360 bytes. The old FAT16/FAT32/NTFS partitions and SATA fixture are byte-identical. New `exfat.rs` implements a deliberately narrow read-only exFAT 1.00 profile: 512-byte sectors, 4096-byte clusters, one FAT, single-cluster root/bitmap/upcase, ASCII names up to 64 bytes, fully initialized files up to 32 clusters, no subdirectories or writes. Main and backup boot checksums, directory entry-set checksums, ASCII name hashes, bitmap and upcase checksum, contiguous and FAT-chain reads, bounds and cycle rejection are checked. Synthetic fixture includes two long ASCII names with multiple name entries (5000 and 4200 bytes), an empty file, a cyclic chain and an unallocated-cluster reference. The latter two are deliberately corrupt. The upcase map is generated, not the canonical Microsoft table. VFS exercises `/exfat/` during boot; GUI still uses cached FAT16 root.

33 local fixture/model/static/assembly scripts passed; 287 Windows smoke markers (328 for Python profile). The three changed literal expectations are version, GPT partition count and NVMe capacity; no previous behavior checks removed. Rust compilation/QEMU execution of 0.22.5 is pending on the Developer PC. No physical drives or media writes. Reference: https://learn.microsoft.com/en-us/windows/win32/fileio/exfat-specification . Next: persistent read-only disk access (0.22.6), then safe writes on a separate disposable fixture.


## 0.22.6 — on-demand runtime storage (read-only)
0.22.5 verified from ZeroOS-logs-20261202-211100.zip: 3/3 QEMU PASS, all 287 Windows markers in each serial log, 6.33 s release build, no compiler warnings, empty QEMU stderr. Both test disk images are byte-identical in 0.22.6.

The terminal now owns an exclusive NVMe Runtime handle created by the boot test. It retains five allocator-reserved DMA pages and the BSP kernel root. After the SMP STOP handshake, each synchronous request validates IF=0 and the original CR3, maps the two private MMIO pages, enables bus mastering, resets and identifies the private QEMU fixture, builds fresh admin and I/O queues, validates both GPT copies and selects the bounded fixture partition. It dispatches reads through the existing VFS and filesystem drivers. Controller disable, RDY clear, MMIO unmap and PCI bus-master disable precede successful return; transport failure poisons the handle and reserved pages are never reclaimed. No mappings survive a request or span a user context. Boot stack increased from 64 to 128 KiB to allow deeper filesystem calls while the terminal retains its console and I/O buffers.

`cat /nvme/hello.txt`, `cat /fat32/hello.txt`, `cat /ntfs/small.txt`, `cat /exfat/contiguous file.bin` read fresh bytes after kernel-ready; output includes byte count, FNV-1a 32-bit checksum and first 16 bytes in hex. `refresh` rereads the FAT16 root and its previews and replaces the previous GUI catalog only after a successful session. `ls` and `files` still show the last snapshot; `run` still launches the cached ELF. Missing and malformed paths return errors. Root-only, ASCII names, 48-character input limit, maximum read 8192 bytes. No persistent always-enabled controller, asynchronous I/O, arbitrary partition discovery beyond the fixture profile, physical drives, media writes or user file syscalls. NTFS/exFAT remain synthetic-format prototypes.

34 local check scripts passed (host assembly, fixture/model/static), including four independently extracted runtime file checksums and test input/cleanup contract. All prior markers retained except version; 294 Windows and 335 Python mandatory markers. QMP tests append four successful file reads (5818 total bytes), one missing lookup and one catalog refresh, requiring exactly six live stop acknowledgements and positive DMA command counts. Eight setup/build/run scripts unchanged. Python and shell syntax verified. No local Rust compiler, QEMU or PowerShell, so the new runtime path and Windows scripts require Developer PC validation. Next: isolated disposable-fixture write tests, not NTFS/exFAT writes or real disk writes.


## 0.22.7 — guarded NVMe write and flush (QEMU snapshot only)
0.22.6 verified from ZeroOS-logs-20261202-213206.zip: 3/3 QEMU PASS, all 294 Windows markers in each serial log, 7.10 s release build, no compiler warnings, empty QEMU stderr. All four runtime file checksums and six stop acknowledgements matched.
0.22.7 adds an explicitly writable block backend for the private NVMe fixture, strictly restricted to one sector at LBA 8190 in the unallocated gap between FAT16 and FAT32. Existing GPT and all partition bytes are unchanged; only guard sectors 8189 and 8191 were initialized in the new fixture. The command `writecheck` validates both GPT copies and exact partition ranges, checks both guards and the initial/previous test pattern, rejects five malformed or out-of-range write requests, issues one NVMe Write with FUA and one Flush, disables bus mastering and unmaps MMIO, then reopens the controller in a separate session, reads back and compares all 512 bytes, verifies both guards, and reports FNV32 127087045 on the first run. A second manual invocation toggles the test pattern. A failure poisons runtime storage. QMP performs the write before the six previous runtime read operations, so all four files and catalog are checked again after the write; eight runtime stop acknowledgements are required, with 72 and 70 commands in the first two sessions. Host smoke verifies the SHA-256 of the backing image after QEMU exits (Windows private copy compared with source, Python source compared with initial hash). Existing launchers use snapshot=on. The original host disk image must remain unchanged. No writes inside partitions, no user-selected LBA/data, no filesystem writes or persistence across VM termination, no physical hardware; this is only the first block-write milestone. 302 mandatory Windows markers (294 previous criteria retained except version). All 35 local host assembly/fixture/model/static scripts passed; Python/shell syntax and actual previous native ELF verified. Eight setup/build/run scripts byte-identical. Rust compilation, actual QEMU write/flush and PowerShell execution pending. Next: bounded writes to a file on a disposable volume, then system settings. Reference: https://learn.microsoft.com/en-us/windows/win32/api/nvme/ns-nvme-nvme_cdw12_read_write .


### 0.22.8 — Preallocated FAT16 note write
0.22.7 passed 3/3 QEMU profiles, 302/302 markers, 7.11 s build, and all three backing SHA-256 checks.
New `save <text>` overwrites only preallocated SAVE.TXT (64 ASCII bytes padded with spaces). Validates exact fixture GPT/BPB/root, both FAT copies and absence of inbound cluster links, limits DMA writes to LBA 293 only in the file-write session, flushes, then reopens read-only and compares full sector and VFS bytes. `cat /nvme/save.txt` shows note; `refresh` updates GUI preview. No allocation, metadata changes, arbitrary writes or persistence across VM exit (snapshot=on). No physical disk testing. New Rust/QEMU execution pending.

Local verification: 36/36 check scripts passed (assembly, fixture/model/static), previous actual native ELF passed. Both fixture images differ from 0.22.7 only in LBAs 129, 161, 193, 293. Eight launch/build/setup scripts unchanged. New smoke suite: 310 markers, 11 storage sessions, note FNV32 1510907785.

### 0.23.0 — System settings
0.22.8 verified on Windows: all 3 QEMU profiles passed, 310/310 markers per profile, 7.87 s release build, 11 storage sessions, SAVE.TXT FNV32 1510907785 and unchanged backing SHA-256 for all three VMs.
New `settings` command (or S on desktop) opens a BSP graphical panel. Click or press 1 to switch the terminal and settings-panel theme, 2 to change the relative pointer multiplier (1x/2x), S to save, R to reset in-memory values, L to reload saved values, Esc to return. The default is dark/1x. Other GUI views keep their existing palettes. The strict 64-byte versioned CONFIG.TXT file is preallocated at cluster 101 (LBA 294). Write is scoped to one sector after validating the exact fixture GPT, BPB, root and both FAT copies; rejects cross-links to clusters 100/101 and out-of-range writes. Flush followed by independent NVMe reopen compares full sector and VFS decode. Reset never overwrites disk; load is explicit, not automatic at startup. SAVE.TXT remains independent. QEMU snapshot=on means settings persist within the running VM only. No physical hardware, no arbitrary file creation, no actual host settings changes.
Local verification: 37/37 host check scripts passed (assembly/fixture/model/static), prior real native ELF verified. Both fixture images differ from 0.22.8 only in LBAs 129, 161, 193, 294. Eight launch/build/setup scripts byte-identical. Smoke requires 322 Windows markers (previous 310 preserved except version and catalog count now six), 14 runtime storage sessions, mouse theme click, keyboard speed change, config save/reset/load and actual terminal framebuffer readback. Rust compile, PowerShell execution and QEMU runtime tests still pending. Next: graphics API for isolated applications.


## Update 0.24.0 — User Graphics API
0.23.0 verified from ZeroOS-logs-20261202-215840.zip: 3/3 QEMU PASS, all 322 Windows markers in each serial log, 8.33 s release build, no compiler warnings, empty QEMU stderr, 14 storage stop acknowledgements per VM, settings save/reset/load and backing SHA-256 confirmed.
0.24.0 introduces a capability-scoped native graphics syscall 0x100 (RAX=0x100, RDX=user pointer, R8=20; five little-endian u32 values x,y,w,h,RGB24). The independently assembled and linked graphics.elf is embedded as a trusted demo, run with PID 48 in its own Ring 3 address space. The kernel copies the request through validated supervisor identity aliases; no user mapping of the framebuffer. Four commands maximum, logical surface 320x200, rejects invalid pointers (-14), invalid lengths/coordinates/colors (-22), and full queue (-28). Other processes get ENOSYS. The demo checks four successful and four rejected requests, exits with status 74, and its six private pages are reclaimed before the kernel renders the verified batch. Actual framebuffer readback checks four interior and two exterior pixels. Type `gfx` to open, Esc returns to terminal; QMP exercises both. Only rectangle commands, CPU rendering after process exit, trusted static ELF, no general GUI process sandbox, interactive app event API, GPU acceleration or hardware testing. Disk images and all eight setup/build/run scripts unchanged. 328 Windows mandatory markers (322 prior except version), 38/38 local host assembly/fixture/model/static checks passed. Actual previous native ELF verified. No local Rust compiler/QEMU/PowerShell; new kernel compile and QEMU execution pending. Next: virtual GPU transport and rendering.


## 0.25.3 — Windows QEMU discovery hotfix
The 20261202-224825 developer log confirms Rust 1.100.1 / Cargo 1.100.1, a successful 10.62 s release build, and QEMU 11.1.0 detection. Smoke did not launch: two QEMU installations were returned by Get-Command and coerced to one space-separated path in firmware.ps1. The setup and shared firmware discovery now select the first application in command search order; explicit -QemuPath remains supported. No Rust code, VM arguments, marker expectations or disk fixtures changed. 42 local host/model/static checks passed, including a new static QEMU discovery check; the exported native ELF passed. Windows PowerShell execution and QEMU acceptance (346 mandatory markers in each profile) remain pending. The separate manual SMP failure is not diagnosed by this log.


## 0.26.0 — Bounded GPU damage transfers
0.25.3 confirmed by ZeroOS-logs-20261202-225406.zip: three QEMU profiles PASS, 346/346 markers each, 9.62 s release build, no compiler warnings, empty QEMU stderr, five GPU compositor updates and fourteen storage stop acknowledgements per VM, six GOP/GPU screenshots independently checked, unchanged NVMe backing SHA-256. Manual GUI launch SMP failure remains unverified.
0.26.0 clips the window manager damage to the framebuffer, validates the last DMA byte, and issues TRANSFER_TO_HOST_2D with the dirty rectangle and its byte offset, then RESOURCE_FLUSH for that rectangle. Explicit full-frame fallback for QEMU's full-width zero-offset fast path. GPU UPDATE BYTES reports the acknowledged transfer payload size, not measured bus bandwidth; GPU UPDATE TSC reports elapsed TSC ticks including MMIO and serial/polling overhead, not FPS. Expected 185600 bytes for the prior 46400-pixel drag versus 4096000 bytes full frame (95.46875% reduction); new live test must verify this. CPU rendering, GOP primary, synchronous queue and full initial scanout remain. No 3D acceleration.
43/43 local host checks passed (mailbox timed out during parallel run, passed isolated; new damage model passes), prior native Rust ELF verified, Python/Bash syntax checked, original fixture bytes and launch scripts unchanged. 347 mandatory Windows markers; no local Rust compiler, QEMU or PowerShell, so new kernel compilation and runtime are pending. QMP pixel and lifecycle tests preserved.


## 0.26.1 — Graphics Benchmark

0.26.0 confirmed by Windows/QEMU 11.1.0 logs 20261202-230238: 3/3 PASS, 347/347 markers per VM, 8.41 s build, 5 successful partial updates per VM, 1,730,560 bytes total vs 20,480,000 full-frame baseline bytes (91.55% less). Drag: 185,600 bytes. All six compositor screenshot pairs and three 64x64 patterns independently rechecked; 14 storage sessions per VM; NVMe backing SHA-256 unchanged in reported results.

0.26.1 adds `gpubench`: exclusive 1280x800 secondary scanout, same 290x160 changed rectangle, two warm-up pairs then eight measured full/partial pairs with alternating order. Uses the same checked synchronous transfer/flush path as the compositor; excludes CPU drawing and successful serial output from measured TSC interval, includes MMIO mapping and completion. Logs every sample, sums, byte totals (32,768,000 full vs 1,484,800 partial), calibrated TSC rate; stops DMA before reporting VIRTIO_GPU_BENCHMARK_OK. Console shows mean TSC ticks. Does not assert a speedup or measure FPS, display latency, physical GPU acceleration, or CPU rendering speed. QMP runs the command after the existing scanout and stop checks; Windows/Python acceptance checks sample count, positive durations and accounting. All 347 old Windows markers retained except the version literal; 348 required now. Both fixtures unchanged.

Local validation: 44/44 check_*.py scripts passed, including assembly host harnesses and new benchmark static/model checks. Python/Bash syntax and native Rust ELF from 0.26.0 logs checked. Rust, QEMU and PowerShell not installed in the current environment; 0.26.1 Rust build and actual QEMU execution are NOT yet verified. Manual SMP startup issue not reproduced by headless logs; no SMP changes in this version. Next: use benchmark logs to choose further graphics optimization, then 3D foundations.


## 0.26.2 — Adaptive Windows Test Modes

Windows developer testing now defaults to SMART. Run `FAST.cmd`, `SMART.cmd`, `FULL.cmd`, or `powershell -NoProfile -ExecutionPolicy Bypass -File .\start.ps1 -TestMode FAST|SMART|FULL` (select one value). The existing Developer application can import this source ZIP; its own GUI executable has not been modified. If it invokes start.ps1 or smoke.ps1 without explicit mode, SMART is used. Linux smoke.py remains the existing single-profile full regression, with updated version literal.

- FAST: one 512 MiB/2-vCPU VM, 267 boot markers plus the actual gpubench QMP command and its numeric sample/byte/tick checks (268 markers total). It intentionally does not exercise all interactive GUI/storage regressions and is not release acceptance. New markers are required by default, not skipped automatically.
- SMART: one 512 MiB/2-vCPU VM with all 348 markers, numerical checks, interactive QMP and screenshot checks. The SHA-256 core source inventory checks 62 files against tests/smart-baseline.json; unexpected core, ABI, storage, fixture, build/launch changes, new or missing files, or unreadable baseline escalate to FULL. Only five existing graphics files may differ and the Cargo version literal is normalized. This is conservative file-based selection, not a dependency-graph analysis. Baseline is based on 0.26.1/0.26.2 source and does not certify VM behavior. Do not silently regenerate it after a core change; require a fresh full acceptance run and update the policy consciously.
- FULL: original 1/2/4-vCPU, 256/512/2048 MiB matrix, 348 markers each, all numeric and QMP regressions. Required for stable releases, core changes and milestones; also run after first successful 0.26.2 SMART to confirm the unverified benchmark.

`logs/test-mode.txt` states requested/effective mode and profile count; `logs/test-timing.txt` records boot, QMP groups and VM durations; `logs/stage-timing.txt` records setup/build/smoke durations. The FAST result has a distinct `-fast` suffix. Old harness logs are cleared before smoke. Both existing private snapshot fixtures and NVMe backing SHA-256 verification remain active in all modes. Setup only calls rustup target add for missing targets; ShowWindow now reuses the already built EFI. No reduced keyboard pacing, parallel QEMU, or cross-import compiler cache introduced, to avoid timing regressions or stale artifacts. Repeated build caching remains Cargo's normal per-workspace behavior.

0.26.0 supplied logs show approximately 149 seconds from the Developer all start at 22:59:55 to final stdout ZIP timestamp 23:02:24, of which release compilation was 8.41 seconds. Reducing the full interactive matrix from three VMs to one is the primary expected gain; new elapsed times are not measured yet. 45/45 host check scripts passed (static/model/assembly/fixture), Python/Bash syntax passed. Original full marker list unchanged except version, Rust source logic unchanged except version strings, both fixture hashes identical. Rust/QEMU/PowerShell are unavailable in this container; Windows script execution, actual new benchmark and mode speed are not verified. Prior 0.26.1 has no new VM logs supplied. Manual SMP failure remains open. Next: use the new modes, verify benchmark results, then resume graphics development.



### 0.27.0 — software 3D foundations (FULL accepted)

0.26.2 SMART: verified 348/348 markers on 512 MiB/2 vCPU; build 9.22 s, QEMU 48.35 s, 14 storage stops, empty QEMU stderr, unchanged NVMe hash. GPU benchmark 8 samples/mode: full 8,575,166 ticks, partial 3,006,958 ticks, TSC 2,687,334,460 Hz; 2.85x measured transfer-time ratio (not FPS). FULL not run for 0.26.2.

New `gpu3d` renders a fixed cube using integer orthographic projection, 12 triangles and exact per-pixel rational depth selection. Reversed triangle order must yield identical colors; coverage 1154 pixels of 4096. CPU writes only the existing 64x64 reserved GPU backing. QMP independently checks all RGB pixels by SHA-256 `d33f146bb4d55737af3a59783c6083ce0e65f408f10a83ce60f3537ca460defc`; `gpustop` confirms dedicated stop marker. GOP console stays primary; no hardware acceleration, dynamic models, animation, textures, perspective, user-facing 3D API, Vulkan or DirectX. 351 full/SMART markers, 271 FAST markers. All old markers retained except version banner. SMART baseline deliberately unchanged; new module and terminal integration trigger FULL, required before baseline can be consciously refreshed. FAST also runs 3D screenshot and stop tests. No fixture changes. Rust/PowerShell/QEMU execution not available in local environment.

Local verification: 46/46 check_*.py scripts passed; Python AST and Bash syntax checks passed; both fixtures byte-identical to 0.26.2. These checks do not execute the Rust renderer or PowerShell.


### 0.27.0 acceptance — 2026-12-02

`ZeroOS-logs-20261202-232239.zip`: FULL, 3/3 QEMU profiles PASS; all 351 required markers present per profile, 9.15 s Rust build, 148.95 s smoke total. All three 64x64 3D screenshots independently matched the expected RGB payload SHA256 `d33f146bb4d55737af3a59783c6083ce0e65f408f10a83ce60f3537ca460defc`; 14 storage stop markers per profile, empty QEMU stderr, unchanged NVMe backing SHA256 reported by Windows smoke.

### 0.27.1 — perspective spin benchmark (FULL accepted)

`gpu3dspin` uses a bounded 64x64 cube with eight fixed-point yaw phases, tilt, perspective division and interpolated reciprocal depth. After one warm-up frame, eight measured frames run through the existing synchronous CPU raster + VirtIO transfer/flush path. Per-frame RGB FNV32, individual TSC samples, total, calibrated TSC rate and integer milli-FPS are checked by the smoke scripts. The final image stays visible on the secondary output until `gpustop`; QMP verifies its 4096 pixels by SHA256. The original `gpu3d` static test is retained. The demo is a throughput benchmark, not continuous interactive animation or physical display FPS; no GPU 3D acceleration.

47 local check scripts passed (model/static/host harness); Python syntax and shell syntax checked. New Rust code and PowerShell/QEMU execution not tested in this environment. Full markers 353, FAST 273; SMART baseline refreshed to verified 0.27.0, so changes to terminal and render3d trigger FULL for this release. All previous marker requirements retained (version banner updated); disk fixtures unchanged.

### 0.27.1 acceptance — 2026-12-02

`ZeroOS-logs-20261202-233121.zip`: FULL, 3/3 QEMU profiles PASS; all 353 required markers per profile, 12.80 s Rust build, 156.39 s smoke total. All 24 measured frame FNV32 values, TSC accounting, and all six static/spin 64x64 screenshot RGB SHA256 values independently checked. Throughput 765.983, 720.215 and 731.967 FPS (64x64 CPU rendering and synchronous VirtIO transfers; not display FPS). Empty QEMU stderr, 14 storage stop markers per profile and unchanged NVMe backing SHA256 reported.

### 0.27.2 — interactive software 3D and bounded raster (pending VM acceptance)

`gpu3dlive` opens a continuous, paced rotating cube on the secondary VirtIO GPU output (8 fixed poses/second target, not a measured frame rate). R resets to phase zero and pauses, N advances one phase while paused, Space toggles pause/resume, Esc stops the device and returns to terminal. Existing PS/2 input loop remains active; no new interrupt or DMA ownership model. The same perspective renderer precomputes each triangle's signed area and bounding rectangle once per frame, rejecting outside pixels before computing edge functions; all eight existing benchmark RGB hashes must remain identical. Model checks reject 365044/393216 triangle candidates (92.84%); this is not measured performance. Existing static and spin tests unchanged in meaning. New QMP checks require automatic completion of one rotation, reset, step, resume, stop and terminal return, and compare reset/step scanouts against independent RGB SHA256 references. All seven new markers required in FAST as well as SMART/FULL (360 full, 280 FAST per VM). SMART baseline refreshed to verified 0.27.1; terminal and renderer changes require FULL.

Local checks: 48/48 check_*.py scripts passed; Python AST and Bash syntax checks, archive integrity and fixture hashes checked. Rust, PowerShell and QEMU are unavailable in this container; new code has not been compiled or run inside a VM. No hardware acceleration, no generic user-space 3D API; 64x64 output and eight discrete poses, no interpolation or v-sync. Manual SMP failure remains open.

### 0.27.2 acceptance — 2026-12-02

`ZeroOS-logs-20261202-234719.zip`: 3/3 FULL PASS, 360/360 serial markers per VM, 8.21 s Rust build, 163.90 s smoke total. Four 64x64 3D RGB screenshot payloads per VM independently matched reference SHA256 (static, spin, reset, step); empty QEMU stderr, 14 storage stops per VM and reported unchanged NVMe hash. 1562.082 / 1652.973 / 1544.377 FPS in the original 64x64 throughput benchmark (not display FPS).

### 0.27.3 — higher-resolution live 3D (pending VM acceptance)

`gpu3dlive` uses 256x256 (16x pixels), 32 fixed-point poses and a 32 updates/s target, not a measured frame rate. Same exclusive DMA resource and bounded projection/rasterization, no new allocation or external dependencies. R/N/Space/Esc preserved. Old static and spin 64x64 tests unchanged. Live reset/step QMP verifies 65536 RGB pixels per capture against independent SHA256 references 4e25984e0ad38a98a4485950e566a086e0e5edcb9d5d80a69750eeb758bcbefd / e099ceefee6165e52e6bc6c5dc24db98413cbf4798087a1faaa35393e0310bf3. All prior required markers retained except version literal, plus GPU3D_LIVE_HD_OK (361 FULL/SMART, 281 FAST). SMART baseline refreshed to accepted 0.27.2; terminal and renderer changes require FULL. No hardware acceleration or real gaming benchmark.

Local verification: 49/49 check_*.py scripts passed; Python AST and Bash syntax checks passed, previous native ELF verified and both disk fixtures byte-identical. Rust, QEMU and PowerShell not available in this container; new code execution pending.


### 0.27.3 — FULL acceptance, 20261202-235558
User-supplied log archive: all 3 QEMU profiles PASS; 361/361 Windows markers in each serial log, release build 8.09 s, smoke total 164.23 s, empty QEMU stderr, 14 storage stop acknowledgements per VM, unchanged NVMe backing SHA-256 per host logs. Independently verified all six 256x256 reset/step RGB payload hashes (393216 pixels), three static GPU patterns, and native Rust ELF layout. Live 32 FPS remains a target, not a measured rate.

### 0.27.4 — procedural materials and lighting (pending VM acceptance)
`gpu3dlive` still starts with the unchanged flat-shaded 256x256 scene. Press M to pause and toggle textured material rendering at the current pose; R resets pose, N steps when paused, Space resumes, Esc stops DMA and returns. New material path uses the same visibility/depth comparison, perspective-correct face UVs via reciprocal depth, an 8x8 procedural checker texture and bounded ambient plus directional diffuse illumination in yaw space (no physically based lighting). No image loading, general mesh API, GPU acceleration or new dependencies. Existing static/spin/live references remain unchanged. Both QMP clients capture and independently check the textured phase-1 image and the restored flat image (65536 pixels each); new textured RGB SHA-256 e85c1451ba9fadc1ee8c4c8f08ebbe4b9da118060c02f143b9bb74c40243aa37. Guest markers GPU3D_MATERIAL_ON_OK and GPU3D_MATERIAL_OFF_OK added: 363 FULL/SMART, 283 FAST. Baseline refreshed to FULL-accepted 0.27.3; renderer/terminal changes still trigger FULL. Both raw disk fixtures unchanged. Local 50/50 check_*.py scripts passed (model/static/fixture/host assembly), Python AST and Bash syntax passed; previous native ELF verified. Rust compiler, QEMU, and PowerShell not available here, so new Rust compilation and Windows VM acceptance remain pending. Next: verify all profiles; consider more general mesh/material input and asset loading rather than adding arbitrary demo-only features.


## 0.28.0 — Bounded 3D assets (pending VM validation)
- 0.27.4 verified: FULL 3/3, 363/363 markers per VM, compile 11.18 s, smoke 165.71 s. All 42 storage stops, empty QEMU stderr, unchanged NVMe backing SHA-256. Independently verified all six flat/material snapshots and exported native ELF.
- `apps/assets/pyramid.zm` and `pyramid.zt` are separate binary resources embedded with `include_bytes!`. Runtime decoder checks magic, exact length, counts, coordinates, triangle indices and nondegeneracy, texture dimensions. ZM01: 4-byte magic, vertex/triangle counts (u8), vertices as xyz biased by 1, each face three u8 indices and RGB tint; 3..16 vertices, 1..24 triangles, xyz -1..1. ZT01: 4-byte magic, u8 width/height (1..32), RGB24 row-major bytes. Demo uses 5 vertices, 6 triangles, 4x4 texture. No disk fixture modifications. No arbitrary file loading yet.
- `gpu3dlive`: O toggles asset pyramid / flat cube and pauses, N steps, R resets, Space resumes, M selects cube material mode, Esc stops. Uses existing depth and perspective projection and per-triangle UV (0,0),(1,0),(0,1) with perspective-correct interpolation. Texture samples tinted per triangle. Existing material lighting remains in cube mode, not the asset mode.
- Runtime negative tests on embedded demo resource: truncation, invalid index, duplicate index, zero texture width. New host model validates malformed headers/lengths/coordinates/counts and independently computes 256x256 reference SHA256 88a5343eb7c25f44abd4927bbde66d12dec8e542155cd9035b18aa6a9d3b2cc4. QMP captures asset and return-to-flat snapshots. 365 FULL / 285 FAST markers per VM; SMART escalates to FULL because source/asset inventory changed.
- 51/51 host scripts passed (model/static/host harness); Rust, QEMU and Windows PowerShell unavailable in this environment, so actual runtime remains unverified. Next: bounded loading from disposable filesystem fixture, then broader mesh coordinates/UV and scene objects. No hardware 3D, OBJ/glTF/PNG support or arbitrary files yet.

### P2.4e host evidence follow-up

Rust recovery for source `2c44bc6cff98b1af57160a4a1ee36464874678f0`. Original FAST/FULL/AP ZIP SHA256 `2b0ae358fd2895245a33eb2ea18581ce7b8516b7ec9b1cdfde48bcb97b455374` verified locally; no QEMU rerun. Additional Rust evidence ZIP SHA256 `7f1e01d18bbda6856f0e6efb59bf259c6c45e44e274bb872977f3f9f8645c3d2` (1 chunks).
Actual host default Rust installation: NOT_AVAILABLE. Actual explicit CARGO_HOME and fallback: PASS. Private profile default-layout test with copied real verified proxies and existing RUSTUP_HOME: PASS. This is supplementary functional evidence, NOT a host default-install PASS. Independent reviewer must decide if this satisfies the configuration criterion; no stage acceptance claimed.

No phase is accepted by Bridge. Next: independent review of the evidence; do not advance to TaskTable without acceptance.

### 2026-12-05 — P2.4 TaskTable B direct candidate (review pending)

- Base `16bf1037b721095ca213e9e06544298a728ce092`, independent A2 review 6203654161. A1/A2 preserved; B not independently accepted.
- Host evidence ZIP SHA256 `8ef95a90acc72a3bf1808ac6624741ff56c8a9ab09e17585cd35a56d87b2f8ca`; static/build/native/import PASS; FAST 2/2 and FULL 6/6. B markers in diagnostic 2/4-vCPU runs show APIC 1, BSP 0, PID/progress/exit 42, exact ACK and reclaim. NORMAL and 1-vCPU exclude B.
- Qualified EFI SHA256 `76910415c311949ae9a1e00394d512fbeca642be53817ede8008d99de2c38f67`; native ELF SHA256 `073190e13b3d8da6f4d0b3840ed4fb59d6d0bca25338dce51a3d4b259683db30`. Only documentation differs from the qualified code tree.
- B is a bounded one-shot HELLO execution; C overlap and fault containment and remaining P2 gates are open. No AI executor, no merge or automatic acceptance.


### P2-RUNTIME-4a candidate — manual

Base 6bdca62e5c8bcaf526351c28c27eed67a8712306. Local GNU assembler accepted the naked probe instruction sequence; no Rust compilation, QEMU, guest XSAVE or fresh FAST/FULL results claimed. MODE=1 is fallback, not proof of AVX. Required: real guest logs for 1/2/4 CPUs and both existing profiles; then continue actual user-context conversion and migration verification.


P3.9c-fix1 accepted 2026-12-07: local archive SHA256 d1a5f90edae9e83da426ba4ca1f28def37b22380e567c59a1513c37c0d6f36ed; logs ZeroOS-logs-20261207-215336.zip SHA256 1a981fbaca0017fe0b0da54c123f1f705c3b8a694b35b82e5d80f7659fb8b8b9; CRC valid. SMART effective FULL 6/6 TCG, endurance=false, Rust release 21.29s, smoke 207.94s. Normal 21.51/25.27/27.27s, diagnostic 40.87/45.38/47.61s. All six ext2 5000-byte checksums FNV32=3995708437; six NVMe backing SHA256 39B98992DF46389A93B3658804DC8A72AE36A33C7B0690AA00482784E593F68E unchanged; six empty VM stderr; existing unused_unsafe warning; WHPX skipped prior FAIL_WARNINGS. Clean independent e2fsck -fn evidence run 47893839203. P3 remains open, no general writes or new hardware/endurance claim. Next bounded read-only extension: single indirect blocks; multi-group, nested paths and large file support remain open.


P3.9d local FULL accepted 2026-12-07 for bounded memory-backed single-indirect reads (max 64 KiB, one group, no sparse, nested paths or writes). Candidate SHA256 8426c1b9ca2687976ec2021d5bece65f9660fbb7a40e1b431c7cee50b6c04105; logs ZeroOS-logs-20261207-221242.zip SHA256 e876370afb8509ff382a89ca9952737d47fa683f4f62009755e2ef7a61c3ebbc, CRC valid. SMART effective FULL 6/6 TCG, endurance=false, Rust release 21.90s, smoke 213.00s. Normal 20.31/25.23/29.88s; diagnostic 41.15/46.35/50.06s. All six serial logs contain EXT2_INDIRECT_OK BYTES=53265 CASES=8 FNV32=3103856341; older NVMe 5000-byte FNV32=3995708437 retained. Six unchanged NVMe backing SHA256 39B98992DF46389A93B3658804DC8A72AE36A33C7B0690AA00482784E593F68E; six empty VM stderr. Existing unused_unsafe warning; WHPX skipped prior FAIL_WARNINGS. New independent fixture SHA256 908ca4d2f52ca5bee485f471d2b1738b639c41bcc91e080189232b5c22c33e80. Exact 11 changed/new non-documentation file blob hashes match the tested local ZIP. Offline strict e2fsck of the new fixture is pending CI; full P3.9d acceptance requires it. No large-file NVMe qualification yet. Next bounded step after clean check: actual NVMe single-indirect read coverage, preserving previous tests. Main and MASTER_ROADMAP unchanged.


P3.9d local FULL 6/6 accepted for read-only development. Owner explicitly approved deferring independent e2fsck during strictly read-only ext2 development; clean independent offline checks remain mandatory before write admission. Graphify run 47900110118 startup_failure, zero jobs; optional analysis tool, not a phase gate. P3.9e local candidate prepared for actual NVMe single-indirect reads, preserving the original 5000-byte regression, all four other partitions, GPT, and memory-backed tests. Both payloads audited; new Rust/QEMU FULL and independent offline checks pending. Candidate source not yet published; synchronize on acceptance. No main or MASTER_ROADMAP change.


P3.9d independent offline gate closed: owner supplied FSCK-RESULT.txt, tied to source ff222afce51af55ffa0b7a64e9083750f7f77b14 and fixture blob 71f35ee581a470f6e2b77df99aa34ae828bf80fd. e2fsck 1.47.2 five clean passes, 11/32 files, 21/256 blocks, unchanged fixture SHA256 908ca4d2f52ca5bee485f471d2b1738b639c41bcc91e080189232b5c22c33e80; OFFLINE_CHECK=PASS and WSL_EXIT=0.

P3.9e local FULL accepted for read-only development on 2026-12-07: candidate ZIP SHA256 3b6da3e8d07e204fb2f05e85407626ffc81132a86f951ca91400cef3c4994472, logs ZeroOS-logs-20261207-224053.zip SHA256 c9119e8980a4169fb0a4f834a7ff86d9411441d04e46ece69d0a5e1fd1b9ced3, CRC valid. SMART effective FULL 6/6 TCG, endurance=false, Rust release 22.01s, smoke 205.60s; normal 20.44/24.93/27.21s, diagnostic 40.67/45.12/47.21s. All six exact ordered NVMe markers: 5000 bytes FNV32 3995708437, range offset 49133 length 256, 53265 bytes FNV32 3103856341; memory-backed eight fault cases retained. Six NVMe backing SHA256 B9FAF73597113B11BC48B7CEBC62165532BD66CABCA88AB8249C6A54CEC7527F, six empty VM stderr. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe. All 14 changed/new technical blobs compared exactly against tested ZIP before publication, including both compressed images. New fifth partition SHA256 dc6bcd2faae49408e1201800cb656dce5b485c37566d81d99b0ea97e09299bdc; independent e2fsck for this two-file partition remains mandatory before write admission. Graphify 47901053798 startup_failure (previous usable graph 11517fa); optional, no new graph claim. P3 remains open, no writes, endurance or real hardware qualification. No main or MASTER_ROADMAP changes.


P3.9f local FULL accepted for read-only development: source ZIP SHA256 deeaa324632e95ccc4d2e63d4b6ab624afca171521d39e12dc6ba71d52550b9d; logs ZeroOS-logs-20261207-225820.zip SHA256 651a76c7f3337cee8bc44e016c4df893083c92bdb992699c86efc68eb1c3aef6, CRC valid. SMART effective FULL 6/6 TCG, endurance=false, Rust release 22.69s, smoke 206.64s; normal 20.86/24.91/26.86s, diagnostic 40.72/45.41/47.87s. All six exact GROUPS_OK GROUPS=2 INODE=33 BYTES=53265 CASES=9 FNV32=3103856341; older memory/NVMe markers retained, six backing SHA256 B9FAF73597113B11BC48B7CEBC62165532BD66CABCA88AB8249C6A54CEC7527F, six empty VM stderr. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe. Exact eleven changed/new technical blobs matched local source ZIP before publication. Two-group memory-only qualification; P3.9e/P3.9f offline checks required before write admission. P3 open.

P3.9f-speed1 local candidate pending FULL: 5644 QMP key calls and 88.27646s key waits measured in P3.9f. Default gap 15 to 12ms with 7ms hold; previous 15ms via ZEROOS_QMP_PREVIOUS_KEYS=1; safe/baseline/slow/endurance policies retained. Theoretical nominal saving 16.932s, not measured. Seven targeted static/model/raw scripts passed; two-group offline checker filename corrected, mock clean output accepted and warning rejected; no actual e2fsck claim. Kernel, fixtures, all FULL gates and master roadmap unchanged. ZIP SHA256 0900fbe298bf4535bb01c462893de8c2dc0445abf9919a12a24d285dda3e98eb. Owner requested test-speed improvement with each patch. Speed1 source not yet published; synchronize on acceptance. Fresh Graphify unavailable, prior CI startup_failure.


P3.9f-speed1 accepted: source archive SHA256 0900fbe298bf4535bb01c462893de8c2dc0445abf9919a12a24d285dda3e98eb; logs ZeroOS-logs-20261207-231029.zip SHA256 6c9bf82d50de4af6cb1c98b80a65340a1a4a73688dec2647914e9361c7f18082, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 22.50s, smoke 197.31s vs 206.64s (-9.33s, -4.52%); normal 19.62/23.28/25.59s, diagnostic 39.14/43.58/46.07s. All six profiles high-resolution timer, 7ms hold and 12ms gap, total 5644 calls, 70.98545s key sleep vs 88.27646s; guest marker waits 30.8248s vs 21.37241s. All six ext2 marker sequences and unchanged NVMe backing SHA256 B9FAF73597113B11BC48B7CEBC62165532BD66CABCA88AB8249C6A54CEC7527F, six empty VM stderr. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe. Seven changed technical blob hashes exactly matched the tested ZIP. Kernel and fixtures unchanged.

P3.9f-speed2 local candidate pending FULL: 12->10ms gap, same 7ms hold. Nominal saving 11.288s, not measured. ZEROOS_QMP_SPEED1_KEYS=1 selects qualified 12ms; previous 15ms, safe, baseline, slow and endurance modes retained with identical priority in smoke and QMP. Seven targeted host scripts PASS, exact Send-Keys/Wait-Guest call lines and kernel, fixtures, MASTER_ROADMAP unchanged. ZIP SHA256 45beca687cb562d9d9777a7e2da73f1884608b8c93cba8c3d95456c2c397e2d2. Candidate not published as accepted. Return to functional P3 read-only progression after timing trial. Pending P3.9e/P3.9f offline checks before write admission; Graphify optional, previous CI startup_failure.


P3.9f-speed2 timing evidence (2026-12-07): archive SHA256 45beca687cb562d9d9777a7e2da73f1884608b8c93cba8c3d95456c2c397e2d2; logs ZeroOS-logs-20261207-232016.zip SHA256 6c08c1b9855f222669f863c963e111392ff1b28828878ea355e820a2c259e7ee, CRC valid. Developer workspace explicitly zeroos-P3.9f-speed2. FULL requested/effective 6/6 TCG, endurance=false, Rust 20.62s, smoke 198.23s vs speed1 197.31s (+0.92s, +0.47%); normal 19.51/23.52/25.82s, diagnostic 39.57/43.74/46.05s. 5644 calls, 7ms hold and 10ms gap, key sleeps 59.54015s vs 70.98545s, guest marker waits 43.73009s vs 30.82480s. Six unchanged old NVMe backing SHA256 B9FAF73597113B11BC48B7CEBC62165532BD66CABCA88AB8249C6A54CEC7527F; six empty VM stderr; old ext2 markers only. No demonstrated total smoke gain at 10ms. This is a timing trial, not qualification of P3.9g. Owner requires functional progress and timing experiments in the same candidate, no separate speed-only iteration. P3.9g local archive SHA256 c1b1c11ab347a0f5cbf248408c3b45c92504a8b3b7b113c45ccc3f2b29d8abcd remains pending FULL; expected new NVMe backing SHA256 4FD448828F8ADF51B5A2EF11ABE46204907CBFB9444018E847D35B528C4608E6 and exact ZEROOS_P3_EXT2_NVME_GROUPS_OK GROUPS=2 INODE=33 OFFSET=4077 BYTES=256 FNV32=3103856341 in all six profiles. Do not publish P3.9g as accepted. Previous offline checks remain mandatory before write admission.


P3.9g local FULL accepted for read-only development: source ZIP SHA256 c1b1c11ab347a0f5cbf248408c3b45c92504a8b3b7b113c45ccc3f2b29d8abcd; logs ZeroOS-logs-20261207-232618.zip SHA256 28c7a75449fec65e44a6730c808f377c95892fa6cdf98bce568bbded8141f11d, CRC valid. FULL requested/effective 6/6 TCG, endurance=false, Rust release 20.01s, smoke 201.79s; normal 22.56/23.68/25.88s, diagnostic 39.57/43.70/46.37s. All six exact ordered NVMe two-group markers, inode 33, offset 4077, 256 bytes, FNV32 3103856341; older 5000 and 53265-byte reads retained. Six unchanged NVMe backing SHA256 4FD448828F8ADF51B5A2EF11ABE46204907CBFB9444018E847D35B528C4608E6, six empty VM stderr. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe. Key sleeps 59.27308s, guest marker waits 45.02070s; FULL 4.85s shorter than P3.9f, 3.56s longer than speed2, additional functionality prevents attributing difference to pacing alone. All 17 changed/new technical file blob hashes match the tested P3.9g archive. Independent e2fsck of newer fixtures remains mandatory before write admission.

P3.9h local candidate (ZIP SHA256 d2a65fd987ec2586ab6d47ddac0d84a3efc9a51eaf64b474f29ae72a336d1325): nested paths via opted-in internal ext2 VFS, max four components / 255 path bytes, one direct 4KiB block per directory, parent/dot/dotdot checks, duplicate selected name and ancestor alias refusal. Existing flat user ABI retained, no writes. Independent 1MiB libext2fs nested fixture SHA256 37225a0a55cbbf8f05113ebc9b66575ec85baefde8fd7ba3e565eb98f602a7f9; two identical builds and full 53265-byte readback. Six injected corruptions and exact marker ZEROOS_P3_EXT2_NESTED_OK DEPTH=3 BYTES=53265 CASES=6 FNV32=3103856341. Memory-backed only; nested NVMe coverage pending. Integrated marker polling optimization 20->10ms; old poll selectable by ZEROOS_QMP_PREVIOUS_POLL=1, unchanged 10-second deadlines. Twelve targeted host static/model/raw scripts passed, shell and Python syntax passed. New Rust/QEMU and independent e2fsck pending. No new measured speed gain, fresh Graphify, endurance or hardware claim. MASTER_ROADMAP unchanged; candidate source pending FULL, not yet published as accepted.


P3.9h local FULL accepted for read-only development: source ZIP SHA256 d2a65fd987ec2586ab6d47ddac0d84a3efc9a51eaf64b474f29ae72a336d1325; logs ZeroOS-logs-20261207-234610.zip SHA256 2fddad5bf3bf154e00695a7803701b6255f6a1250f878279eb881f4fa131176b, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 23.31s, smoke 198.26s vs 201.79s (-3.53s, -1.75%); normal 19.08/23.02/25.40s, diagnostic 41.26/44.08/45.40s. All six exact nested memory and previous NVMe two-group markers; six unchanged NVMe backing SHA256 4FD448828F8ADF51B5A2EF11ABE46204907CBFB9444018E847D35B528C4608E6, six empty VM stderr. Guest waits 38.50586s, 3273 polls, key sleeps 59.93907s. Exact 13 changed/new technical blobs matched tested ZIP. No new hardware/endurance claim.

CI recovered: ext2 offline run 47913256829 artifact 16101463724 verified CRC and source SHA 3c69a4c2314c5c8bf41dc9b408f3940aa20e0458; strict e2fsck 1.47.2 clean five passes each, no warnings, unchanged SHA for five fixtures: external 418c14f2adc6a52aeae5bd37ed8f3231ece1199683a1a8cbee6eb292f0a9b630, indirect 908ca4d2f52ca5bee485f471d2b1738b639c41bcc91e080189232b5c22c33e80, groups 19a47f4c3b527d79c18207941b46db6f8b34ad92f28768bcce2d28514855a85d, P3.9e NVMe dc6bcd2faae49408e1201800cb656dce5b485c37566d81d99b0ea97e09299bdc, P3.9g NVMe 8ff5cb1cf1ad82ae45359755a416eb123ce508cbab7bfe4b80ec8bc1db053af1. These offline checks closed. New nested images remain pending. Graphify run 47913256915 artifact 16100783281, graph built_at_commit matches same SHA; graph SHA256 85472438d7199e7eab5777fdac52d9afe8d175400985f8ceb552b406f871193d, 2334 nodes/6030 links, 37 ext2 nodes, scoped ext2 dependencies include block.rs, serial.rs, vfs.rs, nvme.rs and terminal.rs. Graph reviewed as navigation and checked against actual source; latest P3.9h graph pending.

P3.9i local candidate ZIP SHA256 2fc4c9de15f8a9dcdefdaf685b89425eec279a259abd1a6659c943bc2e26b634: combined nested NVMe, multi-block directory support up to four direct blocks, and independent VFS handle offsets/close. Preserves prior files, partitions and GPT. New fifth partition SHA256 0f688c3a28d85ff20a02164e1e98c3750f3e985cce2d06b81747c079f8b2f452; NVMe SHA256 d603d943bb0504605e197a6d36cd00f293c3c5c59230f9e21a18ca7e9b430215. Four corruptions, new exact MULTIDIR and NVME_NESTED markers, prior regressions retained. Sixteen targeted host static/model/raw scripts PASS plus independent libext2fs readback of all three files, unchanged partition hash. Integrated log polling optimization suppresses rereads of unchanged append-only log per wait, previous policy fallback ZEROOS_QMP_PREVIOUS_LOG_READ=1, adds guest_log_reads metric, deadlines unchanged. Rust/QEMU and PowerShell pending. New independent e2fsck pending. Owner approved larger cohesive functional iterations with speed optimization integrated. No changes to MASTER_ROADMAP or main; P3.9i technical source not published as accepted.


P3.9i accepted for read-only development: source ZIP SHA256 2fc4c9de15f8a9dcdefdaf685b89425eec279a259abd1a6659c943bc2e26b634, logs ZeroOS-logs-20261208-000619.zip SHA256 eb44417284437420f25597b3001b251410ebdba16d42fb9299e1eee0ccc85812, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 28.67s, smoke 199.57s; normal 20.00/23.91/25.74s, diagnostic 39.79/44.24/45.88s. All six exact MULTIDIR and NVME_NESTED markers, prior markers retained, six unchanged NVMe backing SHA256 D603D943BB0504605E197A6D36CD00F293C3C5C59230F9E21A18CA7E9B430215, six empty VM stderr. WHPX skipped prior FAIL_WARNINGS; existing unused_unsafe. 2852 serial-log reads / 3272 polls, 420 skipped reads (12.84%); smoke +1.31s (+0.66%) versus P3.9h, not a measured total speed gain. All 21 changed/new non-documentation file blob hashes match the tested archive. No hardware/endurance claim.

P3.9h independent offline gate closed: GitHub Actions run 47918875397 artifact 16103606916 CRC valid, source 0ca0f8b09f089e8307061c7f2387d269b165ce86; all six fixture checks clean, including nested SHA256 37225a0a55cbbf8f05113ebc9b66575ec85baefde8fd7ba3e565eb98f602a7f9. Graphify run 47918875299 artifact 16105080340, 2355 nodes/6087 links, graph SHA256 33c9493d8fdf5399e44f4da32622fd53df579c33b6e1d7658a230895f4006eaa, exact source SHA. New P3.9i/P3.9j independent offline checks remain mandatory before write admission.

P3.9j local candidate ZIP SHA256 5439840169f4bc87e69b521ce4cf49ed009109a7007430e30a6b16209ab52c91: read-only regular file size up to 768 KiB (192 blocks, 12 direct + 180 single-indirect); actual 782353-byte nested file inode 35 on disposable two-group NVMe, full byte verification, FNV32 2950281591, cross-sector indirect pointers at logical block 140 and old direct/indirect boundary, EOF, stale handle and read-only refusal. Six new immutable fault cases; old probes retained. Per-group 512-byte block bitmap cache within exclusive read-only Ext2 instance, invalidate before refill; no cache across sessions or for inode bitmap. Independent raw audit and libext2fs full readback of all four files; original GPT, other partitions and old file bytes unchanged. New NVMe SHA256 cf25f836df8c8fc25ef5b15ebf3950132a9f5abb6ffb119a5dd168fbfff515f4, fifth partition SHA256 1f9bee2c204972cc8e8f2e488fc31e3edf87e3c8fcd40ce454183c3df3c61843. Exact old P3.9i image retained compressed. Integrated test optimization: shared serial-log snapshot across marker waits, size and timestamp invalidation, reset on error; ZEROOS_QMP_PER_WAIT_LOG_CACHE=1 reverts per-wait caching and ZEROOS_QMP_PREVIOUS_LOG_READ=1 reverts always-read; old 10ms poll and 10s deadlines preserved. Sixteen targeted static/model/raw scripts PASS, independent C library check PASS, shell/Python syntax checked. Actual Rust/QEMU and PowerShell pending. No double/triple indirect, sparse files, >4 GiB, writes, hardware, endurance, or measured speed gain. P3.9j source not published as accepted. MASTER_ROADMAP and main unchanged.


P3.9j FAIL (build before QEMU): ZeroOS-logs-20261208-001749.zip and ZeroOS-logs-20261208-002225.zip (latest SHA256 3576e5b993932cba0770a922cb69bfdfc1c2a1df5b8dbe1798bacd342f1597b0), both CRC valid, same rustc expected expression at src/ext2.rs:359: local source path accidentally inserted in BulkFixture inode offset. No FULL results. P3.9j-fix1 restores inode 35 offset 132*4096+2*128 (540928), verifies six fault locations against actual image and source in existing raw audit. 17 targeted host scripts PASS, independent libext2fs readback of all four files PASS, Python and shell syntax checked; actual Rust compiler/QEMU not available locally, FULL required. No functional scope, marker, fixture, pacing, or MASTER_ROADMAP changes. Corrected ZIP SHA256 47bb6909a70161e9f054b90e7e63e07fe6f4151712450e4c757b81ca1040e7dc; 268 files, CRC valid, 87172495 expanded bytes. Candidate source not published as accepted. P3.9i independent offline qualification run 47921738856 artifact 16104917506, source 4c9568f54fe5e57ba9eb190b7392797966565b85: all seven checks clean, including nested NVMe SHA256 0f688c3a28d85ff20a02164e1e98c3750f3e985cce2d06b81747c079f8b2f452 unchanged. Graphify 47921738823 artifact 16105472209 source same, graph SHA256 c3e6379fb062016519451c7f59da730fae7ba97222f3fcc18dfe7bc8bbc9714e, 2389 nodes/6160 links. Bulk e2fsck still pending before write admission.


P3.9j-fix1 local FULL accepted for bounded read-only development, exact source ZIP SHA256 47bb6909a70161e9f054b90e7e63e07fe6f4151712450e4c757b81ca1040e7dc; logs ZeroOS-logs-20261208-003631.zip SHA256 f3f6369ba4c3b49ace4417c82dac28df0fb1efd61e2fb43b6eac9d2cff844a12, CRC valid. FULL explicitly requested/effective 6/6 TCG, endurance=false, Rust release 24.78s, smoke 198.10s vs P3.9i 199.57s (-1.47s). Normal 19.60/23.81/25.55s, diagnostic 39.26/43.88/45.97s; six ordered exact bulk markers, six empty VM stderr, six identical NVMe backing SHA256 CF25F836DF8C8FC25EF5B15EBF3950132A9F5ABB6FFB119A5DD168FBFFF515F4. Guest waits 40.07983s, 2502 actual log reads/3370 polls, key sleeps 60.03339s. Existing unused_unsafe warning; WHPX skipped prior FAIL_WARNINGS. No physical hardware/endurance qualification. P3.9j accepted locally, not source-synchronized: compressed image reconstruction length mismatch during API transfer; no partial technical snapshot published. Latest GitHub-qualified technical snapshot remains P3.9i, 4c9568f54fe5e57ba9eb190b7392797966565b85. Bulk offline e2fsck remains pending. 

P3.9k local candidate SHA256 2c4a1202573e8ff3ff107ef073deacddc66fe956738171d65eaaa29ba3b0fba9: full single-indirect logical range (12 direct +1024 indirect, max 4243456 bytes), sparse regular files zero-filled, exact physical i_blocks, no sparse directories. NVMe adds sparse.bin inode 36 (4239377 logical bytes, five data blocks and one pointer block), zero.bin inode 37 (70001 logical bytes, no allocation). New NVMe SHA256 e0eca5b2a54aed9daa29c1c298ba52605cf11389073297dfd406ba073da44a3a and partition SHA256 2832c0a5828528a3353152a96a719c8c6d14341698e4fa30e3609b458b97617f. All old file bytes and non-ext2 bytes preserved. Nineteen targeted host checks passed, independent libext2fs full logical readback of all six files passed, CRC valid, 274 files, expanded 88332258 bytes. Six additional immutable fault cases; guest probes cover every allocated data byte and representative hole/boundary ranges, EOF/stale handle, read-only refusal. Windows log metadata uses reusable FileInfo.Refresh; ZEROOS_QMP_PREVIOUS_LOG_STAT=1 restores Get-Item; timeouts/pacing unchanged. Rust/QEMU and PowerShell not tested; FULL required. No double/triple indirect, >4GiB or ext2 writes. Bulk/sparse independent e2fsck pending mandatory before write admission. Main and MASTER_ROADMAP unchanged. P3.9k source not published as accepted.


P3.9k local FULL accepted: source archive SHA256 2c4a1202573e8ff3ff107ef073deacddc66fe956738171d65eaaa29ba3b0fba9; logs ZeroOS-logs-20261208-004914.zip SHA256 cd60ee5359bb9e3541ecc37395de5ce024c86eb5c7a87b57e2c886f2cd20aed3, CRC valid. SMART effective FULL 6/6 TCG, endurance=false, Rust release 23.55s, smoke 197.42s vs P3.9j-fix1 198.10s (-0.68s, -0.34%); normal 19.30/23.47/25.57s, diagnostic 39.07/44.09/45.90s. All six exact sparse memory and NVMe markers, all earlier ext2 markers, six empty VM stderr, six identical NVMe backing SHA256 E0ECA5B2A54AED9DAA29C1C298BA52605CF11389073297DFD406BA073DA44A3A. 2513 serial-log reads/3460 polls, guest waits 40.91341s; existing unused_unsafe, WHPX skipped prior FAIL_WARNINGS. No physical hardware/endurance qualification. P3.9j-fix1 and P3.9k technical source synchronized cumulatively: all 27 changed/new non-documentation blobs verified against exact P3.9k archive relative to accepted P3.9i, including both compressed NVMe images and raw partitions. Bulk/sparse independent e2fsck CI pending, no PASS claim.

P3.9l candidate ZIP SHA256 33ed87ff0ec1ea155d869cc7baa68a0e6212b43457a75cefd564e42005486ecc: bounded double-indirect sparse files with 64-bit offsets up to (12+1024+1024*1024)*4096 bytes; up to eight populated leaf pointer tables and 64 allocated double-indirect data blocks, dense single-indirect limit unchanged. Reject triple indirection, duplicate data/table aliases (including ancestors), out-of-range/unallocated blocks and inconsistent i_blocks. New immutable memory and actual NVMe test file games/data/double.bin inode 38 logical size 4294967313, five data blocks and four pointer blocks. Validate all allocated bytes plus representative holes, single-to-double and child-table transitions, 4 GiB crossing and EOF with u64 offsets; not a full sequential 4GiB read and not game-ready qualification. Eight new negative mutations; preserve prior tests, adjust former over-limit corruption to 8GiB high size word under new limit. New fifth partition SHA256 16c1e704b0443b34cd18225e2aa700185cf0eba960bccf03cf952f5136968941; NVMe SHA256 3963e92764ada02a02ba4e1a0a29ee1d145253d652632f2e0e49e54bb014a31a. Old images and payloads preserved, GPT and non-ext2 bytes unchanged. 21 selected static/model/raw host scripts passed, independent libext2fs full readback of six previous files and 64-bit range/EOF verification of seventh file passed. Integrated host experiment: shared .NET FileStream/StreamReader replaces PowerShell Get-Content on changed serial snapshot, same timestamp/length cache and 10ms poll, 10s deadlines, old path via ZEROOS_QMP_PREVIOUS_LOG_STREAM=1 or ZEROOS_QMP_PREVIOUS_LOG_READ=1. Rust/QEMU and PowerShell not available locally, actual FULL and measured speed pending. All new independent e2fsck gates mandatory before write admission. No ext2 write, triple-indirect, general dense double-indirect, hardware/endurance claim. MASTER_ROADMAP unchanged. Candidate not published as accepted.
