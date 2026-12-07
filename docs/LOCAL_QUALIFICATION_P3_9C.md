# ZeroOS — local P3.9c qualification / GitHub synchronization

2026-12-07. The branch starts from P3.7c, commit 419512fe3f6403a27ed74cf533271534aab8e2d1 (55 commits ahead of PR #3 head 6bdca62e5c8bcaf526351c28c27eed67a8712306, zero behind). **This documentation commit does not import the P3.9c source.** Keep main, existing history and master roadmap unchanged.

## Local evidence (not a Git-SHA-bound Direct qualification)

- Candidate ZeroOS-P3.9c-ext2-External-NVMe.zip: SHA-256 d42e8502a36310904ed27c11a837796f0ddde9760036dee086be90036046285a.
- Logs ZeroOS-logs-20261207-212219.zip: SHA-256 e244119ee8017a337b85de52c14ae7bf04436080e42b8ba573f507835d008ec0.
- Both archive CRC checks pass. SMART selected FULL; six TCG profiles passed. Smoke 206.05 s versus 212.11 s in P3.9b.
- P3 remains open. WHPX, endurance, real hardware/laptop qualification and independent e2fsck remain unverified; no general ext2 write qualification.

## Development workflow

For every accepted local candidate, preserve the tested source snapshot, archive hashes, test evidence, status, test results and architecture documents in GitHub. Verify the branch head and source correspondence; never label a documentation-only commit as the tested source. No force push or merge into main without owner approval.

## Graphify

Owner requested Graphify (https://github.com/Graphify-Labs/graphify) for codebase knowledge and dependency analysis. This is separate from graphical rendering tests. Install the official graphifyy package in an isolated developer environment; do not make Python or Graphify a runtime/build/SMART prerequisite. Prefer local code analysis, without external semantic backends unless explicitly authorized.

Build the graph against the exact candidate source; inspect source paths and edges, then use scoped graphify query, path and explain commands before making cross-subsystem changes. Rebuild/update the graph after source changes; record the analyzed Git commit or snapshot hash and Graphify version. Review inferred edges against real Rust, assembly, scripts and tests. Include relevant architecture and requirements documents; exclude generated binaries, disk images, build directories, captured logs and secrets. Keep graph reports and compact useful graph artifacts separate from Developer import archives so the 100 MiB limit is not affected. Graph evidence supports, but never replaces, source review or runtime tests.

Graphify is not installed in the current assistant environment; no actual graph has yet been generated or validated.

Source import now committed on this branch. Exact original candidate source tree: adb24a84cb99cd503280280594fd6bf32e5f7889. Follow-up changes are documentation only. Graphify workflow runs after push.
