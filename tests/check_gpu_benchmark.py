"""Host checks for paired benchmark accounting; no guest execution."""
from pathlib import Path
import re
root=Path(__file__).resolve().parents[1]
s=(root/'src/virtio_gpu.rs').read_text()
b=s.split('pub fn benchmark',1)[1].split('unsafe fn abort_session',1)[0]
assert 'for pair in 0..10usize' in b and 'for step in 0..2usize' in b
assert 'let mode=(pair+step)%2' in b and 'if pair>=2' in b
assert 'self.transfer(region,w,h,false)' in b and 'self.start(w,h,true)' in b
assert b.index('if !self.stop()')<b.index('VIRTIO_GPU_BENCHMARK_OK')
assert 'Region::new(50,100,290,160)' in b and 'f.rect(50,100,290,160,color)' in b
assert 'if verbose||response!=0x1100' in s
orders=[[(pair+step)%2 for step in range(2)] for pair in range(10)]
assert orders[2:].count([0,1])==orders[2:].count([1,0])==4
assert [sum(mode==m for row in orders[2:] for mode in row) for m in (0,1)]==[8,8]
assert 8*1280*800*4==32768000 and 8*290*160*4==1484800
for n in ('smoke.py','smoke.ps1'):
    t=(root/n).read_text()
    assert all(x in t for x in ('32768000','1484800','GPU BENCH SAMPLES PER MODE: 8','GPU BENCH TSC HZ:','VIRTIO_GPU_BENCHMARK_OK'))
for n in ('qmp-input.ps1','tests/qmp_input.py'):
    t=(root/n).read_text();assert 'VIRTIO_GPU_BENCHMARK_OK' in t and "'g','p','u','b','e','n','c','h','ret'" in t
print('PASS: paired warm-up and samples, equal damage, byte totals, quiet transfer, shutdown and QMP contract')
