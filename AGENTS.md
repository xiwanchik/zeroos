# ZeroOS — AGENTS

Read `STATUS.md` (or `docs/STATUS.md` inside source ZIP) first. Use `ZeroOS_MASTER_ROADMAP.md` (or `docs/MASTER_ROADMAP.md`) as the controlling plan; read its rules and relevant phase on a fresh context, not its entire history every turn. Historical AGENTS/README/ROADMAP entries are evidence, not current priorities.

- Work on exactly one active phase and its first incomplete task. Fix failures before extending features. PASS is not phase completion. Close phases only after documented gates and FULL; scope/order changes require explicit owner approval.
- Freeze new 3D demos and unrelated features. Keep existing regressions, isolation, memory/DMA bounds, timeouts and disk integrity. QEMU/disposable disks only until separately authorized qualification.
- Search relevant source symbols and tests; read only affected files and dependencies. Summarize logs programmatically, open errors and required evidence, not entire successful histories. Never assume a cached result applies to changed code.
- FAST/SMART for supported development scenarios; critical changes and phase gates require FULL. Compare to last FULL-accepted baseline. Never fabricate results or treat models/static checks as VM execution.
- Measure actual OS performance separately from build/test time; compare like-for-like. Prefer simple changes and vetted open components.
- Product target includes desktops and laptops (owner clarification, issue #2 comment 7467623384). Preserve energy-aware storage quiesce/flush/reset, CPU idle/performance policies and thermal safety; qualify representative laptop hardware with ACPI/EC, battery/lid, supported suspend/resume, laptop input, wireless and graphics at the relevant phases. Do not equate FPS with permanently disabling power saving, enable unqualified physical hardware features, or change the master phase order.
- Use Graphify for scoped code dependency review when available. Verify the graph source SHA, inspect affected code and tests, and regenerate after accepted changes. Keep Graphify optional and code-only by default (no external semantic backend); document review remains separate. Update GitHub source snapshots and qualification evidence without force-pushing or modifying main.
- With each candidate, review measured test/build bottlenecks and attempt a bounded, independently reviewable speed improvement where safe. Compare identical FULL coverage and environment; keep all six profiles, exact markers, timeouts, failure propagation, and evidence. Record actual measured gains or regressions, never present projections as measurements. Retain the previous pacing as a diagnostic option. Do not trade guest safety or product performance for test speed.
- Update compact STATUS after each iteration. Record evidence, blockers, next permitted task, and deviations. Deliver complete importable source ZIP; preserve exact master plan unless owner approves revision. Keep user report short: phase/task, evidence, changes, limitations, next step.

Historical details: `docs/AGENTS_HISTORY.md`, `docs/TEST_RESULTS.md`, `docs/ROADMAP.md`. Read only needed sections. No mandatory external coding agent.

Desktop Alpha product target: `docs/DESKTOP_ALPHA_PLAN.md`, `docs/DESKTOP_UI_SPEC.md`, `docs/DESKTOP_REFERENCE.webp`. Read only for desktop work or route changes. MASTER_ROADMAP phase order remains binding pending explicit approval.
