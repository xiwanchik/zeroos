# Desktop Alpha — native copied surfaces and launcher

The existing terminal `ALPHA` command opens a new GOP session with three independently assembled ELF clients. It requires a free task table and a framebuffer at least 640x480. Each client owns a surface in its task slot; the compositor owns position, focus, damage and lifecycle. The legacy desktop/window demos remain for regression testing. The colors follow the approved graphite/mint tokens; this is a functional foundation, not the finished visual reference.

## Optional syscall 0x5b06

Native INT 0x80, RDX = private stack address, R8 = 32. Four little-endian u64 words `(op, buffer, length, reserved)`; reserved must be zero. No direct framebuffer or other client mapping. Ordinary and AP ELF processes receive -38; no permissions are inherited. Explicit guest/BSP admission only.

- PRESENT (1): exactly 768 bytes, 192 little-endian u32 RGB888 pixels, row-major 16x12. All pixels <= 0xffffff. Request and pixel range must be in the same private stack and disjoint. Kernel validates and copies the entire frame before changing pixels/revision; returns 0. No user pointer retained.
- WAIT (2): buffer and length zero. Blocks with no input. Returns `(1 << 32) | byte` for keyboard, or `(2 << 32) | (column << 16) | row` for a content click. Eight-entry FIFO, no overwrite on full. Focus/geometry and event production are controller-owned. No client can read another task's queue or choose a destination. Bad pointer -14, malformed request -22, revision overflow -75.
- `sdk::gui_present` and `sdk::gui_wait` provide a copied stack buffer and blocking event interface. No ABI version change.

## First interactive session

1/2/3 or task buttons focus/restore a client, X changes a pixel, Q exits it, F intentionally triggers a Ring 3 fault in the qualification clients, Esc closes the session and reaps remaining clients. Mouse title drag, minimize, close and content click are implemented. The first client tile is verified through actual framebuffer readback when exposed; content updates redraw only the damaged body region, full scene redraw for geometry/focus/lifecycle. Decoded-input-to-visible timestamps are latest accepted event samples, not hardware input p95. No claim of qualified performance until FULL and later repeated measurements.

The original RGB-only version is qualified at 1650402 / CI 48493242072. The following text/launcher extension qualified at c8126d7 / CI 48498553051; the original GUI probe and all safety gates remain.

## Text-capable admission and launcher candidate

GUI_TEXT (3) uses the same 32-byte request, exactly 192 bytes (32 columns x 6 rows), all bytes printable ASCII 32..126. A text-capable task cannot use RGB PRESENT, and RGB-only tasks cannot use GUI_TEXT. All existing private-stack, overlap, reserved, UID, BSP and revision checks apply; rejected requests leave the previous surface and revision unchanged. `sdk::gui_text` copies a bounded stack buffer. WAIT is unchanged.

`ALPHA` opens three original qualification clients; Tab or the ZeroOS panel button opens a 400px-wide local launcher. Type a prefix, press Enter only for a unique match, or click a matched entry; Escape/outside click dismisses. Search, resize/minimize actions and confirmation are modal, never sent to client input. The four installed entries are the three explicitly labelled test clients and independent Notepad; no fake system apps. Clicking the panel launches a closed entry or restores the same PID. Drag a title to move; drag the bottom-right corner to resize within the work area (or use RESIZE in the launcher).

Notepad is a native ELF, not kernel-rendered application logic. Its private document is a 160-cell append-only scratch grid with backspace and newline; its 32x6 visible surface has a status row. Printable ASCII only, limited keyboard decoder, no cursor navigation, scrolling, file access or persistence. Escape/close opens explicit discard confirmation; Keep preserves text, Discard cancels/reaps, fresh launch starts empty. Diagnostic serial logs contain noncryptographic surface fingerprints to verify exact test data and glyph readback, not literal document text. There is no general login, save/open or finished desktop claim.

The approved reference remains the visual target; this candidate uses simple integer ribbon bands, graphite/mint palette, panel and responsive left launcher, not a pixel-perfect rendering. No default graphical boot, Cyrillic font, GPU mirroring, persistent settings/data, real Files/Terminal/Settings/Apps clients or performance qualification yet.

## Native Files browser (qualified at 670685b / CI 48528368024)

Search FILES in the launcher. N/P select next/previous directory entry, Enter opens a directory or previews the first eight file bytes in hex, B returns to /ext2, Q exits. The 32x6 text surface displays path, type (F/D), name, preview or error/end. Path <=31 bytes, names <=24 printable ASCII bytes; longer or unsupported entries show error. The process owns the browsing state. Only the Files role additionally receives the existing read-only file ABI (0x5b02); this grant is not the exclusive workspace mutation capability and gives no raw device access. Normal FULL checks the denied mutation request, six actual reads, framebuffer evidence, exit and zero handles; diagnostic FULL checks the identical ELF without the grant. No write operation or saved-document claim.

## Bounded durable document candidate

`ALPHA DATA` selects a distinct native Notepad client; Tab, search NOTEPAD, Enter. F2 saves and F3 reloads the one preallocated ext2 `desktop.txt` document, with 160 printable ASCII cells and a cursor (line breaks are represented by padding). No normal Notepad/Files write grant. Errors are visible and do not replace the current text; closing prompts for confirmation even if the latest edit was saved. No general file opening or namespace mutations yet.

The document-specific file capability uses 0x5b02, ops 25=open and 26=save, RDX points to a 64-byte private request, R8=64; words: op, zero, pointer to 162-byte payload, 162, four zero words. Payload: LE u16 cursor <=160 and 160 printable ASCII bytes with spaces after cursor. No overlap, cross-task pointer, generic file or device access. Successful result 162; -38 no grant/other op, -14 bad pointer, -22 malformed, -95 unsupported data format, -5 transport/corruption failure. Only one admitted document process. Normal unsupported volumes never receive document writes.

QEMU-only derived image is produced with `python tests/check_desktop_document.py --build BASE OUTPUT` from exact pinned ext2 NVMe fixture, output must not exist. Marker is format identity only. Disk file record: magic ZOSDOC01, LE cursor, two reserved zero bytes, 160 cells, CRC32; fixed size 176. Journal restricted to one data sector and three journal sectors, old/new record validation and whole-volume audit before recovery; no arbitrary disk or physical hardware qualification. FULL requires both clean cold boots on the same separate raw image and exact whole-disk SHA. Clean cold pair qualified at f1d3811 / CI 48547789737; actual forced-cut and corrupt-journal qualification candidate described below. The original FULL scenarios and diagnostic journal remain separate.

## Document crash qualification candidate

`ALPHA CUT` is a test-only operator command for separately marked disposable virtual disks. It refuses the normal document image; `ALPHA DATA` refuses the two test image markers. The application cannot select interruption via its syscall. The actual F2 path halts only after durable journal preparation (OLD) or after the written data sector is flushed and verified (NEW). The host kills the VM, checks its entire interrupted image against the independent oracle, restarts on that exact image and checks the recovered screen and clean disk. An additional corrupted-header copy of OLD is booted and must return -5 with DISK ERROR, without changing either the copy or original image. The former clean document pair and all old FULL cases remain mandatory. This does not grant filesystem namespace mutations or prove torn-sector recovery. Qualified at 8a70f7e / CI 48555114503. Both real cut/recovery pairs and corruption rejection passed with exact whole-disk hashes.

## Scoped writable Files (qualified at 74abd55 / CI 48582745225)

`ALPHA FILES` opens a distinct session; select FILES from the launcher. In its native command-based window, type lowercase commands and press Enter; Backspace edits the command, `q` + Enter closes the client. This is a bounded first writable client, not the finished point-and-click file manager.

- `c user-a hello` creates a new file containing the supplied ASCII text; omit text for an empty file. `p user-a user-b` copies actual file bytes, `r user-b user-c` renames, `d user-a` removes a file. No overwrite or general directory modification.
- `o user-c` displays file content (up to 32 printable ASCII bytes), `l 0` lists the first scoped regular file, `l 1` the next. Commands max 32 bytes, names max 16 and prefix `user-`; no path traversal.
- Native file syscall 0x5b02 op27, RDX private stack request, R8=64: LE u64 op, LE u64 command length 1..32, command bytes at offset16, remaining bytes zero. Open/list return byte length 0..32 with output at offset16; mutations return 0 after journal commit. -22 malformed, -38 no grant, -2 missing, -28 full, -95 unsupported or duplicate, -5 I/O/format. Errors leave the command buffer unchanged; no pointer retained.
- The marked Files image is a **separate** QEMU-only derivative of the pinned raw ext2 fixture, produced by `python tests/check_desktop_files.py --build BASE OUTPUT`. No physical disk support or general writable mount. The exact marker and operator admission are both required; a nonempty or foreign journal is refused rather than auto-recovered. Two free data blocks in this small fixture. The existing document mode uses its own separate marker.

The new FULL cold pair checks all four actual mutations, denied scope, duplicate/ENOSPC, actual open/list and missing file after a fresh QEMU process, exact full-image SHA-256, journal CRC/sector inventory and framebuffer evidence. All former modes remain mandatory. Qualified at 74abd55 / CI 48582745225.

## Scoped Files recovery (qualified at 2cb2f2f / CI 48588423853)

The ordinary `ALPHA FILES` marker and op27 request stay unchanged. A pending journal is no longer automatically refused: both reconstructed ext2 endpoints must audit successfully, and their scoped root namespace delta must replay exactly as one legal create/copy/rename/delete command from the old read-only view. The complete staged changed-sector set must match the journal old/new pairs byte-for-byte, before any recovery write. A zero header with nonzero body remains refused. This is scope checking, not cryptographic authentication of the starting image.

`ALPHA FILES CUT` is a separate operator-only test mode requiring one of two dedicated disposable disk markers. It cannot interrupt normal data images; only the exact test create `c user-a hello` can cut. OLD flushes three of nine records; NEW flushes all nine. Host kills QEMU, checks exact partial disk and cold boots the same image. First valid native list request recovers before mounting the live namespace. A separate clone with a valid CRC and additional protected-file mutation must fail scope replay without writes or flushes. Full disk equality, framebuffer/return/reap evidence and original qualification remain mandatory. No change to native ABI version or ordinary app binary. Separate document/namespace images remain; exact new FULL pending.

## Shared Home volume candidate

`ALPHA HOME` admits both existing native clients on one explicitly provisioned private image with exact `ZEROOS DESKTOP HOME V1` marker. Launch Notepad and Files from the same launcher. Each retains only its own file ABI, with the original private-stack validation. No new operations, data pointers, raw device access or cross-app inheritance. The image is derived from the pinned fixture by `python tests/check_desktop_home.py --build BASE OUTPUT home`; existing document and Files test modes and pins are unchanged.

Every Home operation first checks the shared journal. A nonzero journal must reconstruct two fully audited ext2 endpoints and preserve a valid `desktop.txt` mapping/record. A one-sector document record is validated as before; any other journal must exactly replay one scoped namespace mutation, so a mixed document + namespace transaction is refused before writing or flushing. A common BSP storage attach performs recovery; actual document writes retain their prior narrow transport target. Namespace transactions cannot rename/delete or overwrite the protected document. Markers discriminate formats, not authentication. Both applications still have bounded ASCII interfaces. The 1 MiB ext2 fixture leaves one nonempty user-file block after the document is allocated, and ENOSPC is intentional. No new settings persistence yet.

FULL adds a clean mixed-client cold pair, two separately seeded cross-recovery cases and a CRC-valid mixed-journal refusal with unchanged disk and zero writes/flushes. The seeded cases are not forced kills; earlier real forced-cut gates remain mandatory. New exact FULL pending.

### HOME task capacity correction

The first real HOME write boot on `3fae961` saved the Notepad document but could not admit Files because the four-task table was full. The candidate reserves a fifth dedicated 32KiB BSP entry stack and task slot for the empty HOME session controller only, restores the ordinary four-task limit after exact reclaim, and never evicts a RGB client to launch the second native app. The existing diagnostic isolation gate now also executes five live ELF tasks, refuses a sixth, verifies private memory and distinct stacks/roles, and reclaims all five. Actual HOME write/read/recovery remains pending exact FULL; this is not general scheduler capacity expansion.

### HOME coexistence evidence and remaining boot gate

The five-task correction at `ff5ef22` / CI 48729872879 passed the real shared Home write/read pair and document-journal recovery via Files. The next seeded Files recovery boot halted at the LAPIC IRQ gate before HOME ran; corruption rejection was not reached. The corrective candidate synchronizes timer/reference arming and records actual window telemetry without lowering the four-to-seven IRQ requirement. Exact FULL and broader Home capacity remain open.
