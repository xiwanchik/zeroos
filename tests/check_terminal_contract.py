"""Static source/launcher contract check; actual Rust tests execute in QEMU."""
from pathlib import Path
import re
root=Path(__file__).resolve().parents[1]
term=(root/'src/terminal.rs').read_text(); main=(root/'src/main.rs').read_text(); kb=(root/'src/keyboard.rs').read_text(); screen=(root/'src/screen.rs').read_text()
assert 'terminal::run(frame, &mut frames, &disk_app[..disk_app_len], &mut catalog, &mut storage, &mut gpu, diagnostic)' in main
assert main.index('terminal::self_test()') > main.index('disk_app_self_test')
assert term.index('serial::line("TERMINAL_READY")') < term.index('serial::line("ZEROOS_KERNEL_READY")') < term.index('console.write(PROMPT)')
assert 'const MAX_INPUT: usize = 48;' in term and 'self.len < self.limit' in term
assert 'keyboard_command(0xf5) && keyboard_command(0xf0) && keyboard_command(2) && keyboard_command(0xf4)' in kb
assert 'registry.launch(frames,app)' in term and 'events.pump(ps2,mouse_ready)' in term and 'events.next()' in term
input_source=(root/'src/input.rs').read_text()
assert 'serial::try_read' in input_source and 'keyboard::dequeue_byte()' in input_source and 'self.queue.len<CAPACITY' in input_source
assert 'f.terminal_cell(self.row, self.col, b)' in term and 'copy_within(1..self.rows,0)' in term
assert 'if row >= rows || col >= cols' in screen
for m in ('TERMINAL_KEY_DECODE_SELF_TEST_OK','TERMINAL_EDITOR_SELF_TEST_OK','TERMINAL_COMMAND_SELF_TEST_OK','TERMINAL_SELF_TEST_OK','TERMINAL_PS2_READY','TERMINAL_READY'):
    assert m in term
    for n in ('smoke.py','smoke.ps1'): assert m in (root/n).read_text()
assert len(re.findall(r"'([^']+)'", (root/'smoke.ps1').read_text().split('$markers = @(')[1].split(')\n')[0]))==420
print('PASS: terminal source integration, bounds and 420 marker contract (static check, no Rust execution)')
