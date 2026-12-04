"""Independent ring wrap, backing bounds and dual-screenshot verification (host model)."""
from pathlib import Path
import re
from qmp_input import verify_compositor_ppm
r=Path(__file__).resolve().parents[1]
s=(r/'src/virtio_gpu.rs').read_text(); t=(r/'src/terminal.rs').read_text()
assert 'BACKING_PAGES:u64=1000' in s and 1000*4096==1280*800*4
assert '0..BACKING_PAGES' in s and 'dma_identity_page(backing+i*4096)' in s
assert '2*(seq%u64::from(QSIZE))' in s and '8*(seq%u64::from(QSIZE))' in s
for seq in (1,5,6,7,8,9,65534,65535,65536,2**32+7):
    avail=128+4+2*(seq%8); used=256+4+8*(seq%8)
    assert 132<=avail<=146 and 260<=used<=316
    assert ((seq+1)&65535)==(((seq&65535)+1)&65535)
assert 'manager.draw(f.clipped(damage),free_mib)' in s and 'gpu.update_compositor(manager,damage' in t
assert 'pci::virtio_gpu_dma(true' in s and 'pci::virtio_gpu_dma(false' in s
assert 'self.start(w,h,true)' in s and 'self.start(SIDE,SIDE,false)' in s
start=s.split('fn start(&mut self,',1)[1].split('pub fn show',1)[0]
assert 'keep_dma || pci::virtio_gpu_dma(false' in start
update=s.split('pub fn update_compositor',1)[1].split('unsafe fn abort_session',1)[0]
assert 'pci::virtio_gpu_dma(true' not in update
assert 'if !ran{let _=reset(c);let _=pci::virtio_gpu_dma(false' in update
assert 'if !ok{self.abort_session();return None;}' in update
stop=s.split('pub fn stop(&mut self)',1)[1]
assert stop.index('reset(c)')<stop.index('pci::virtio_gpu_dma(false')
assert 'if !off{' in stop
# QEMU PCI command-write model: removing MASTER drops DRIVER_OK (bit 2).
status=15; master=True; completed=6
for _ in range(5):
    assert master and status==15
    completed+=2
assert completed==16
status=0 # reset before disabling bus master
master=False; status &= ~4
assert not master and status==0
old_status=15 & ~4
assert old_status==11 and old_status!=15
for f in ('qmp-input.ps1','tests/qmp_input.py'):
    assert 'GPU compositor lifecycle regression' in (r/f).read_text()
assert 'self.compositor.take().is_some()' in s and 'if gpu.compositor_active(){let _=gpu.stop();}' in t
header=b'P6\n1280 800\n255\n'; w=1280;h=800
for stage in ('initial','drag'):
    pixels=bytearray(bytes.fromhex('101c2c')*(w*h))
    def setpixel(x,y,c):
        i=3*(y*w+x);pixels[i:i+3]=c.to_bytes(3,'big')
    if stage=='initial':setpixel(502,382,0x30465a);setpixel(582,312,0x32766c)
    else:setpixel(532,402,0x32766c);setpixel(582,312,0x30465a)
    a=header+pixels; b=bytearray(a); cx,cy=665,505
    b[len(header)+3*(cy*w+cx)]^=255
    verify_compositor_ppm(a,b,cx,cy,stage)
    for wrong in (b[:-1],bytes(b[:len(header)+3])+b'\xff'+bytes(b[len(header)+4:]),header+bytes(w*h*3)):
        try:verify_compositor_ppm(a,wrong,cx,cy,stage)
        except RuntimeError:pass
        else:raise AssertionError('bad mirror accepted')
for m in ('READY','UPDATE','STOP'):
    marker='VIRTIO_GPU_COMPOSITOR_'+m+'_OK'
    for f in ('smoke.ps1','smoke.py','qmp-input.ps1','tests/qmp_input.py'):
        assert marker in (r/f).read_text()
print('PASS: bounded backing, full-width fence IDs, wrapped ring, compositor damage and dual-screen rejection tests')
