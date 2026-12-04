"""Independent fixture and NVMe descriptor/ring model, not hardware execution."""
from pathlib import Path
import struct,re,zipfile
root=Path(__file__).resolve().parents[1]
raw=(root/'fixtures/nvme-test.img').read_bytes()
assert len(raw)==143905*512
# Encode read command per NVMe layout: 64 bytes, NSID, PRP1, SLBA, NLB (0 based).
for lba,count in [(7,1),(23,2),(7,1),(24,1),(7,1),(23,1),(24,1)]:
    dw=[0]*16; dw[0]=2|(1<<16);dw[1]=1;dw[6]=0x12345000;dw[10]=lba;dw[12]=count-1
    cmd=struct.pack('<16I',*dw)
    assert len(cmd)==64 and struct.unpack_from('<Q',cmd,40)[0]==lba and cmd[48]==count-1
    exp=bytes(((lba+i//512)*31+(i%512)*17+((i%512)>>8)*13)&255 for i in range(count*512))
    assert raw[lba*512:(lba+count)*512]==exp
for commands,expected in [(5,(1,0)),(7,(3,0))]:
    head,phase=0,1
    for _ in range(commands):
        head=(head+1)%4
        if head==0: phase^=1
    assert (head,phase)==expected
s=(root/'src/nvme.rs').read_text()
assert '0x0046_0001' in s and 'command(2,1,self.data' in s and 'count-1' in s
assert 'nvme_enable_dma(false)' in s and 'regs.write32(0x14,0)' in s
assert 'command(5,0,iocq' in s and 'command(1,0,iosq' in s
for n in ('run.sh','run.ps1','smoke.py','smoke.ps1'):
    assert 'nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0' in (root/n).read_text()
for marker in re.findall(r'"(NVME_[A-Z_]+_SELF_TEST_OK)"',s):
    for n in ('smoke.py','smoke.ps1'): assert marker in (root/n).read_text(),(n,marker)
print('PASS: NVMe command layout model, fixture bytes, queue phase wrap and launch/marker agreement (static only)')
