# ZeroOS — local P3.9c qualification / GitHub synchronization

2026-12-07. The branch starts from P3.7c, commit 419512fe3f6403a27ed74cf533271534aab8e2d1 (55 commits ahead of PR #3 head 6bdca62e5c8bcaf526351c28c27eed67a8712306, zero behind). **This documentation commit does not import the P3.9c source.** Keep main, existing history and master roadmap unchanged.

## Local evidence (not a Git-SHA-bound Direct qualification)

- Candidate ZeroOS-P3.9c-ext2-External-NVMe.zip: SHA-256 d42e8502a36310904ed27c11a837796f0ddde9760036dee086be90036046285a.
- Logs ZeroOS-logs-20261207-212219.zip: SHA-256 e244119ee8017a337b85de52c14ae7bf04436080e42b8ba573f507835d008ec0.
- Both archive CRC checks pass. SMART selected FULL; six TCG profiles passed. Smoke 206.05 s versus 212.11 s in P3.9b.
- P3 remains open. WHPX, endurance and real hardware/laptop qualification remain unverified; offline e2fsck on the original P3.9c fixture reported a warning despite exit 0; no general ext2 write qualification.

## Development workflow

For every accepted local candidate, preserve the tested source snapshot, archive hashes, test evidence, status, test results and architecture documents in GitHub. Verify the branch head and source correspondence; never label a documentation-only commit as the tested source. No force push or merge into main without owner approval.

## Graphify

Owner requested Graphify (https://github.com/Graphify-Labs/graphify) for codebase knowledge and dependency analysis. This is separate from graphical rendering tests. Install the official graphifyy package in an isolated developer environment; do not make Python or Graphify a runtime/build/SMART prerequisite. Prefer local code analysis, without external semantic backends unless explicitly authorized.

Build the graph against the exact candidate source; inspect source paths and edges, then use scoped graphify query, path and explain commands before making cross-subsystem changes. Rebuild/update the graph after source changes; record the analyzed Git commit or snapshot hash and Graphify version. Review inferred edges against real Rust, assembly, scripts and tests. Include relevant architecture and requirements documents; exclude generated binaries, disk images, build directories, captured logs and secrets. Keep graph reports and compact useful graph artifacts separate from Developer import archives so the 100 MiB limit is not affected. Graph evidence supports, but never replaces, source review or runtime tests.

Graphify 0.9.127 ran successfully in GitHub Actions run 47892716103. Its artifact SHA-256 for graph.json is f71978762caa74ca63620a328220c9c500c146908e80e042e88c5d52eb3a19d6, built_at_commit a668ee3e5e969cb3e44d2b0ae32fbe70d0dbb534. Graph reviewed: 2236 nodes, 5857 links; ext2/NVMe/VFS/block relationships cross-checked against source. Graphify itself is not installed locally.

Source import now committed on this branch. Exact original candidate source tree: adb24a84cb99cd503280280594fd6bf32e5f7889. Follow-up changes are documentation only. Graphify workflow runs after push.

## P3.9c-fix1 — independent offline check

Original image: [run 47893435101](https://github.com/xiwanchik/zeroos/actions/runs/47893435101). e2fsck 1.47.2 returned zero but printed "Group descriptor 0 marked uninitialized without feature set. Fix? no". This is not a clean qualification. The fix clears the unused-inode hint when group checksum features are absent. Generator built twice with identical output and independent library readback. Exactly one changed byte at filesystem offset 4124 (21 -> 0).

Corrected filesystem SHA-256: 418c14f2adc6a52aeae5bd37ed8f3231ece1199683a1a8cbee6eb292f0a9b630.
Corrected NVMe SHA-256: 39b98992df46389a93b3658804dc8a72ae36a33c7b0690aa00482784e593f68e.

[Run 47893839203](https://github.com/xiwanchik/zeroos/actions/runs/47893839203), commit b6e52231580d3cd352b781e50f8731d9eb2be174, independently reproduced the exact new fixture and NVMe hashes from the previous snapshot, and checked the corrected filesystem using e2fsck -fn: all five passes, no warnings or repair prompts, unchanged hash. Artifact 16092318234 downloaded and inspected. No new guest FULL result yet. Candidate source snapshot is pending local SMART/FULL and synchronization; this documentation commit is not the fixed source. Main unchanged. P3 remains open, no write admission.


P3.9c-fix1 accepted 2026-12-07: local archive SHA256 d1a5f90edae9e83da426ba4ca1f28def37b22380e567c59a1513c37c0d6f36ed; logs ZeroOS-logs-20261207-215336.zip SHA256 1a981fbaca0017fe0b0da54c123f1f705c3b8a694b35b82e5d80f7659fb8b8b9; CRC valid. SMART effective FULL 6/6 TCG, endurance=false, Rust release 21.29s, smoke 207.94s. Normal 21.51/25.27/27.27s, diagnostic 40.87/45.38/47.61s. All six ext2 5000-byte checksums FNV32=3995708437; six NVMe backing SHA256 39B98992DF46389A93B3658804DC8A72AE36A33C7B0690AA00482784E593F68E unchanged; six empty VM stderr; existing unused_unsafe warning; WHPX skipped prior FAIL_WARNINGS. Clean independent e2fsck -fn evidence run 47893839203. P3 remains open, no general writes or new hardware/endurance claim. Next bounded read-only extension: single indirect blocks; multi-group, nested paths and large file support remain open.
