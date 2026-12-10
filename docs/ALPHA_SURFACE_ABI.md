# Desktop Alpha — native copied surface candidate

The existing terminal `ALPHA` command opens a new GOP session with three independently assembled ELF clients. It requires a free task table and a framebuffer at least 640x480. Each client owns a surface in its task slot; the compositor owns position, focus, damage and lifecycle. The legacy desktop/window demos remain for regression testing. The colors follow the approved graphite/mint tokens; this is a functional foundation, not the finished visual reference.

## Optional syscall 0x5b06

Native INT 0x80, RDX = private stack address, R8 = 32. Four little-endian u64 words `(op, buffer, length, reserved)`; reserved must be zero. No direct framebuffer or other client mapping. Ordinary and AP ELF processes receive -38; no permissions are inherited. Explicit guest/BSP admission only.

- PRESENT (1): exactly 768 bytes, 192 little-endian u32 RGB888 pixels, row-major 16x12. All pixels <= 0xffffff. Request and pixel range must be in the same private stack and disjoint. Kernel validates and copies the entire frame before changing pixels/revision; returns 0. No user pointer retained.
- WAIT (2): buffer and length zero. Blocks with no input. Returns `(1 << 32) | byte` for keyboard, or `(2 << 32) | (column << 16) | row` for a content click. Eight-entry FIFO, no overwrite on full. Focus/geometry and event production are controller-owned. No client can read another task's queue or choose a destination. Bad pointer -14, malformed request -22, revision overflow -75.
- `sdk::gui_present` and `sdk::gui_wait` provide a copied stack buffer and blocking event interface. No ABI version change.

## First interactive session

1/2/3 or task buttons focus/restore a client, X changes a pixel, Q exits it, F intentionally triggers a Ring 3 fault in the qualification clients, Esc closes the session and reaps remaining clients. Mouse title drag, minimize, close and content click are implemented. The first client tile is verified through actual framebuffer readback when exposed; content updates redraw only the damaged body region, full scene redraw for geometry/focus/lifecycle. Decoded-input-to-visible timestamps are latest accepted event samples, not hardware input p95. No claim of qualified performance until FULL and later repeated measurements.

This is not yet a launcher or real Files/Terminal/Settings/Editor. Window sizes fixed; no arbitrary client buffers, GPU mirroring, persistence or default boot into Alpha. Next implement real GUI applications and durable state according to the unchanged product plan. The exact candidate is pending CI.
