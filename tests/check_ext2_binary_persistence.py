"""Independent binary disk oracle and CPL3 source/evidence tests; no VM execution."""
from pathlib import Path
import gzip, hashlib, json, re, struct, subprocess, tempfile
from check_ext2_lifecycle import BASE, model
from check_ext2_persistence import expected, START, WRITE, END
ROOT=Path(__file__).resolve().parents[1]
RESULTS=[-22,-22,-22,-22,-14,-22,0,-22,-22,-22,-22,-14,0,-22,-22,404,-1]
MARK='ZEROOS_P3_EXT2_BINARY_STAGED FROM=193 TO=404 FNV32=4046591636'
def sha(data):return hashlib.sha256(data).hexdigest()
def payload():
    return bytes((7+i*29)&255 for i in range(193))+bytes((203+i*17)&255 for i in range(211))
def model_binary():
    base=BASE.read_bytes();old,legacy=model();final=bytearray(old);data=payload()
    # Independent old metadata oracle; only file size and one data block vary.
    assert struct.unpack_from('<I',old,4*4096+14*128+4)[0]==24
    struct.pack_into('<I',final,4*4096+14*128+4,len(data))
    final[255*4096:256*4096]=data.ljust(4096,b'\0')
    spec=dict(base_sha256=sha(base),result_sha256=sha(final),sectors=[
        dict(lba=i,hex=final[i*512:(i+1)*512].hex()) for i in range(2048)
        if final[i*512:(i+1)*512]!=base[i*512:(i+1)*512]])
    assert [r['lba'] for r in spec['sectors']]==[r['lba'] for r in legacy['sectors']]
    assert json.loads((ROOT/'tests/ext2-binary-lifecycle-expected.json').read_text())==spec
    disk=bytearray(gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes()))
    assert sha(disk)==expected['base_disk_sha256']
    pos=expected['partition_start_lba']*512;assert disk[pos:pos+len(base)]==base
    disk[pos:pos+len(final)]=final
    want=dict(expected,partition_sha256=sha(final),result_disk_sha256=sha(disk))
    assert json.loads((ROOT/'tests/ext2-binary-persistence-expected.json').read_text())==want
    h=2166136261
    for b in data:h=((h^b)*16777619)&0xffffffff
    assert h==4046591636
    with tempfile.TemporaryDirectory() as td:
        img=Path(td)/'binary.img';img.write_bytes(final)
        subprocess.run(['e2fsck','-fn',str(img)],check=True);assert img.read_bytes()==final
    print('PASS: independent binary partition/disk oracle '+want['result_disk_sha256'])
def static():
    u=(ROOT/'src/user.rs').read_text();e=(ROOT/'src/ext2.rs').read_text();l=(ROOT/'src/ext2_lifecycle.rs').read_text();n=(ROOT/'src/nvme.rs').read_text();p=(ROOT/'persistence.ps1').read_text();t=(ROOT/'src/terminal.rs').read_text();s=(ROOT/'smoke.ps1').read_text()
    h=u.split('fn serve_binary_mutation(',1)[1].split('fn serve_mutation_request(',1)[0]
    assert 'if plan.binary{return serve_binary_mutation(space,plan,&raw,storage);}' in u
    assert 'plan.binary=true' in u and 'include_bytes!("../apps/file_mutation_binary.elf")' in u
    assert 'file_stack_alias(space,word(16),count)' in h and 'plan.copy_data[offset..end].iter_mut()' in h
    assert 'if plan.len!=2 || word(16)!=0 || word(24)!=0' in h and 'plan.consumed=true' in h
    assert 'PAYLOAD' not in h and 'plan.copy_data[..plan.copy_len]' in h
    assert 'self.stage_direct_inner(source,initial_len as u64,&data[initial_len..])?' in l
    assert 'self.life_copy("copy-source.bin",2,"copy-target.bin")?' in l and 'self.life_move_file(2,"copy-target.bin",dir,"saved.bin")?!=target' in l
    assert 'write_lifecycle_stage(disk,&stage)' in e and 'verify_lifecycle_disk(disk,part,&stage,payload)' in e
    stage=e.split('fn lifecycle_stage_binary(',1)[1].split('pub(crate) fn commit_fixture_binary',1)[0]
    assert 'Device::new(&mut *stage)' in stage and 'dev.read_blocks(2040,1,&mut actual)' in stage
    assert 'stage.read_raw(' not in stage
    assert 'self.with_session(EXT2_LIFE_WRITE_TARGET,false,false,|disk|crate::ext2::commit_fixture_binary' in n
    assert 'self.with_session(EXT2_LIFE_REOPEN_TARGET,false,false,|disk|crate::ext2::reopen_fixture_binary' in n
    assert 'tasks.spawn_file_mutation_binary(frames)' in t and 'storage.ext2_binary_read_cold()' in t
    assert 'binary_probe_payload' not in e and 'binary_probe_payload' not in t
    cold=e.split('fn reopen_fixture_binary_cold<',1)[1].split('fn verify_lifecycle_disk<',1)[0]
    tokens=('runtime_partition(disk,4)','crate::gpt::volume(disk,part)','dev.read_blocks(35,1,&mut inode)','u32at(&inode,INODE_SIZE_OFFSET)','!(2..=512).contains(&size)','dev.read_blocks(2040,1,&mut data)','data[size..].iter().any','lifecycle_stage_binary(&mut stage,payload,1)?','verify_lifecycle_disk(disk,part,&stage,payload)?','ZEROOS_P3_EXT2_BINARY_COLD_OK BYTES=')
    pos=[cold.index(x) for x in tokens]
    assert pos==sorted(pos) and len(set(pos))==len(pos)
    assert 'INODE_SIZE_OFFSET:usize=260' in cold and 'write_blocks' not in cold and 'WriteBackend' not in cold
    assert 'self.with_session(EXT2_LIFE_REOPEN_TARGET,false,false,|disk|crate::ext2::reopen_fixture_binary_cold' in n
    assert 'ZEROOS_P3_EXT2_BINARY_COLD_OK BYTES=404 FNV32=4046591636' in p
    assert '$cold[0].Index -le $compare.Index' in p and '$cold[0].Index -ge $stop.Index' in p and '$cold.Count -ne 0 -or $rows.Count -ne 20' in p
    assert 'Invoke-ZeroPersistenceTest $pair $pin $efiHash $Timeout -Binary' in s
    assert 'Assert-ZeroBinaryMutationLog $evidence $phase' in p and MARK in p and '$blocks.Count -ne 17' in p
    asm=(ROOT/'apps/file_mutation_binary.S').read_text()
    assert [int(x) for x in re.findall(r'(?m)^\s*ask \d+,\d+,(-?\d+)$',asm)]==RESULTS
    assert 'mov al,7\nfirst:\n    stosb\n    add al,29' in asm and 'mov al,203\nsecond:\n    stosb\n    add al,17' in asm
    with tempfile.TemporaryDirectory() as td:
        obj=Path(td)/'binary.o';elf=Path(td)/'binary.elf'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(ROOT/'apps/file_mutation_binary.S'),'-o',str(obj)],check=True)
        subprocess.run(['ld.lld','-m','elf_x86_64','-z','max-page-size=4096','-T',str(ROOT/'apps/hello.ld'),str(obj),'-o',str(elf)],check=True)
        raw=elf.read_bytes();assert raw==(ROOT/'apps/file_mutation_binary.elf').read_bytes()
        typ,flags,off,va,pa,size,mem,align=struct.unpack_from('<IIQQQQQQ',raw,64)
        assert (typ,flags,off,va,pa,align)==(1,5,4096,0x400000000000,0x400000000000,4096) and 0<size<=mem<=4096
    print('PASS: independent binary ELF rebuild, 17-request source contract')
def cold_model():
    base=BASE.read_bytes();old,legacy=model()
    # Read candidate fields at the same bounded fixture locations, but
    # construct the canonical result independently with struct and slices.
    def canonical(data):
        result=bytearray(old);struct.pack_into('<I',result,4*4096+14*128+4,len(data))
        result[255*4096:256*4096]=data.ljust(4096,b'\0')
        return bytes(result)
    def inspect(image):
        if len(image)!=len(base):return None
        size=struct.unpack_from('<I',image,35*512+260)[0]
        if not 2<=size<=512:return None
        data=image[2040*512:2040*512+size]
        if any(image[2040*512+size:2041*512]):return None
        return data if canonical(data)==image else None
    cases=(b'\0\0',b'\0'*512,bytes(range(256))*2,payload(),b'\xff\x01',b'ZeroOS lifecycle payload')
    rejected=0
    for data in cases:
        final=canonical(data)
        assert inspect(final)==data
        for offset in (0,1024,35*512,35*512+264,2032*512,2041*512,len(base)-1):
            corrupt=bytearray(final);corrupt[offset]^=1
            assert inspect(bytes(corrupt)) is None;rejected+=1
        for size in (0,1,513,0xffffffff):
            corrupt=bytearray(final);struct.pack_into('<I',corrupt,35*512+260,size)
            assert inspect(bytes(corrupt)) is None;rejected+=1
        # A payload-only change may be structurally valid. It must still
        # fail the trusted external digest, never be called corruption repair.
        altered=bytearray(final);altered[2040*512]^=1
        assert inspect(bytes(altered))!=data and sha(altered)!=sha(final)
    for malformed in (base,old[:-1],old+b'\0'):
        assert inspect(malformed) is None;rejected+=1
    print(f'PASS: cold read structural model {len(cases)} payload variants, {rejected} malformed images rejected; external digest required')
if __name__=='__main__':model_binary();static();cold_model()
