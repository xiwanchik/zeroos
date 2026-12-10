"""Independent binary disk oracle and CPL3 source/evidence tests; no VM execution."""
from pathlib import Path
import gzip, hashlib, json, re, struct, subprocess, tempfile, zlib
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
    binary=l.split('fn life_binary_sequence(',1)[1].split('fn life_sequence(',1)[0]
    assert 'self.apply_mutation(Mutation::Write("copy-source.bin",initial_len as u64,&data[initial_len..]))?!=source' in binary
    assert 'self.apply_mutation(Mutation::Copy("copy-source.bin","copy-target.bin"))?' in binary and 'self.apply_mutation(Mutation::Rename("copy-target.bin","work/saved.bin"))?!=target' in binary
    common=l.split('fn apply_mutation_inner(',1)[1].split('pub(super) fn life_transaction(',1)[0]
    assert 'self.stage_direct_inner(ino,offset,data)?' in common and 'self.life_copy(src,p,n)' in common and 'self.life_move_file(p,a,q,b)' in common
    assert 'self.mutation_inode(path)?' in common and 'self.mutation_parent(dst)?' in common
    assert 'write_lifecycle_stage(disk,&stage)' in e and 'verify_lifecycle_disk(disk,part,&stage,payload)' in e
    stage=e.split('fn lifecycle_stage_binary(',1)[1].split('pub(crate) fn commit_fixture_binary',1)[0]
    assert 'Device::new(&mut *stage)' in stage and 'dev.read_blocks(2040,1,&mut actual)' in stage
    assert 'stage.read_raw(' not in stage
    assert 'self.with_session(EXT2_INTENT_COMMIT_TARGET,false,false,|disk|crate::ext2::commit_fixture_binary' in n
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
def intent_model():
    base=BASE.read_bytes();old,legacy=model();order=(2032,2040,24,32,35,1040,8,1032,2,1024,40)
    def record(data):
        assert 2<=len(data)<=512
        padded=data.ljust(512,b'\0')
        prefix=struct.pack('<8sHHI',b'ZOSBINJ1',len(data),0,zlib.crc32(padded))
        return (prefix+struct.pack('<I',zlib.crc32(prefix))).ljust(512,b'\0'),padded
    def parse(header,data):
        if header==bytes(512):return None
        magic,length,reserved,crc,headcrc=struct.unpack_from('<8sHHII',header)
        if magic!=b'ZOSBINJ1' or reserved or not 2<=length<=512 or any(header[20:]) or headcrc!=zlib.crc32(header[:16]) or crc!=zlib.crc32(data) or any(data[length:]):raise ValueError
        return data[:length]
    def canonical(data):
        final=bytearray(old);struct.pack_into('<I',final,4*4096+14*128+4,len(data))
        final[255*4096:256*4096]=data.ljust(4096,b'\0')
        return bytes(final)
    def classify(image,final):
        mask=changed=0;start=0
        for bit,lba in sorted(enumerate(order),key=lambda p:p[1]):
            off=lba*512;end=off+512
            if image[start:off]!=base[start:off]:raise ValueError
            a,b,g=base[off:end],final[off:end],image[off:end]
            if a!=b:changed|=1<<bit
            if g==b and a!=b:mask|=1<<bit
            elif g!=a:raise ValueError
            start=end
        if image[start:]!=base[start:]:raise ValueError
        return mask,changed
    cases=(b'\0\0',b'\0'*512,bytes(range(256))*2,payload(),b'\xff\x01',b'ZeroOS lifecycle payload')
    distinct=0;invalid=0
    for data in cases:
        header,body=record(data);assert parse(header,body)==data and parse(bytes(512),body) is None
        final=canonical(data);changed=sum(1<<i for i,lba in enumerate(order) if base[lba*512:(lba+1)*512]!=final[lba*512:(lba+1)*512])
        assert changed==(2045 if not any(data) else 2047)
        for mask in range(2048):
            if mask&~changed:continue
            image=bytearray(base)
            for bit,lba in enumerate(order):
                if mask&(1<<bit):image[lba*512:(lba+1)*512]=final[lba*512:(lba+1)*512]
            assert classify(image,final)==(mask,changed)
            result=bytearray(image)
            if mask not in (0,changed):
                for bit,lba in enumerate(order):
                    if mask&(1<<bit):result[lba*512:(lba+1)*512]=base[lba*512:(lba+1)*512]
            assert result==(final if mask==changed else base)
            distinct+=1
        for sector in (0,1):
            for i in range(512):
                pair=[bytearray(header),bytearray(body)];pair[sector][i]^=1
                try:parse(*pair)
                except ValueError:invalid+=1
                else:raise AssertionError((sector,i))
    assert distinct==10240 and invalid==6144
    e=(ROOT/'src/ext2.rs').read_text()
    prep=e.split('fn binary_intent_prepare<',1)[1].split('fn binary_intent_recover<',1)[0]
    rec=e.split('fn binary_intent_recover<',1)[1].split('struct BinaryIntentDisk',1)[0]
    def ordered(src,tokens):
        at=0
        for token in tokens:at=src.index(token,at)+len(token)
    ordered(prep,('binary_intent_read(disk,&mut existing)?','life_recovery_state(disk,&stage,BINARY_INTENT_BLOCKS)?','disk.write_blocks(BINARY_INTENT_DATA','disk.flush()','disk.write_blocks(BINARY_INTENT_HEADER','disk.flush()','binary_intent_read(disk,&mut existing)?'))
    ordered(rec,('binary_intent_read(disk,&mut payload)?','lifecycle_stage_binary','life_recovery_state','life_restore_sectors','disk.flush()','life_recovery_state','disk.write_blocks(BINARY_INTENT_HEADER','disk.flush()','disk.write_blocks(BINARY_INTENT_DATA','disk.flush()','disk.read_blocks(BINARY_INTENT_HEADER,2'))
    assert 'if before==changed{changed}else{0}' in rec
    n=(ROOT/'src/nvme.rs').read_text()
    assert 'self.write_target==EXT2_INTENT_TARGET{crate::ext2::fixture_intent_write_allowed(lba)}' in n
    assert 'EXT2_LIFE_WRITE_TARGET|EXT2_LIFE_CUT_TARGET|EXT2_LIFE_ROLLBACK_TARGET' in n
    assert 'const INTENT_NVME_HEADER:u64=8128;' in e and 'const INTENT_NVME_DATA:u64=8129;' in e
    adapter=e.split('struct IntentNvmeVolume',1)[1].split('fn intent_nvme_admit',1)[0]
    assert 'LIFE_WRITE_ORDER.contains(&lba)' in adapter and 'if !self.cut && src!=&raw[at..at+512]' in adapter
    assert 'if !self.cut && lba>=2048 && src!=[0;512]' in adapter
    assert 'if self.reject_only || count!=1 || src.len()!=512' in adapter
    assert 'if self.reject_only{return Err(BlockError::Range);}self.disk.flush()?' in adapter
    assert 'IntentNvmeVolume{disk,cut:false,reject_only:reject_probe,writes:0,flushes:0}' in e
    cut=e.split('fn fixture_binary_intent_cut',1)[1].split('fn fixture_binary_intent_rollback',1)[0]
    ordered(cut,('intent_nvme_admit(disk)?','empty!=[0;1024]','binary_intent_prepare(&mut volume,&data)?','LIFE_WRITE_ORDER[..count]','volume.write_blocks(lba,1,&p.bytes)'))
    assert 'usize::from(adapter.writes)!=count+2 || adapter.flushes!=2' in cut
    recover=e.split('fn fixture_binary_intent_rollback',1)[1].split('struct BinaryIntentDisk',1)[0]
    assert 'binary_intent_recover(&mut volume)' in recover and 'adapter.writes!=0 || adapter.flushes!=0' in recover
    disk=bytearray(gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes()))
    assert sha(disk)==expected['base_disk_sha256'] and disk[8128*512:8130*512]==bytes(1024)
    # Independently check both GPT tables as well as each live partition.
    for here in (1,len(disk)//512-1):
        gpt=disk[here*512:(here+1)*512]
        assert gpt[:8]==b'EFI PART'
        table=struct.unpack_from('<Q',gpt,72)[0]
        count,size=struct.unpack_from('<II',gpt,80)
        assert count==128 and size==128
        for journal in (8128,8129):
            assert journal!=here and not table<=journal<table+count*size//512
        for i in range(count):
            entry=disk[table*512+i*size:table*512+(i+1)*size]
            if any(entry[:16]):
                first,last=struct.unpack_from('<QQ',entry,32)
                assert not first<=8128<=last and not first<=8129<=last
    header,body=record(payload())
    assert header[:20].hex()=='5a4f5342494e4a31940100006c74ebf517a2570e'
    disk[8128*512:8130*512]=header+body
    final=canonical(payload());start=expected['partition_start_lba']*512
    for lba in order[:5]:disk[start+lba*512:start+(lba+1)*512]=final[lba*512:(lba+1)*512]
    assert sha(disk)=='ffb58cb63bd8f08ea52241ecec936e41f33cfddefb1f71b87caf71d9beda6be4'
    disk[start+2047*512]^=1
    assert sha(disk)=='416b660df1ffada0c292b8049112f1b1fc2d8675beee69bbf05f74f5cc41973f'
    ps=(ROOT/'persistence.ps1').read_text();smoke=(ROOT/'smoke.ps1').read_text()
    assert 'Assert-ZeroIntentRecoveryLog' in ps and sha(disk) in ps
    assert 'Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -BinaryIntent' in smoke and 'Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -BinaryIntent -RejectCorruption' in smoke
    # The actual CPL3 transaction publishes and clears a durable journal.
    user=e.split('fn commit_fixture_binary<',1)[1].split('fn commit_fixture_binary_stage<',1)[0]
    ordered(user,('compare_disk(disk,None)?','commit_fixture_binary_stage(disk,payload,initial_len)'))
    stage=e.split('fn commit_fixture_binary_stage<',1)[1].split('fn reopen_fixture_binary<',1)[0]
    ordered(stage,('lifecycle_stage_binary(&mut stage,payload,initial_len)?','sector_journal::commit(disk,&stage)'))
    j=(ROOT/'src/ext2_journal.rs').read_text()
    commit=j.split('fn commit<',1)[1].split('struct Ram',1)[0]
    ordered(commit,('prepare(&mut volume,&stage.pages[..stage.len])?','ZEROOS_P3_EXT2_BINARY_JOURNAL_PREPARED','apply_prefix(&mut volume,&h,count(&h))?','flush(&mut volume)?','ZEROOS_P3_EXT2_LIFE_COMMIT_FLUSH','recover(&mut volume)?!=Some((mask,mask,count(&h)))','ZEROOS_P3_EXT2_BINARY_JOURNAL_CLEARED'))
    prepare=j.split('fn prepare<',1)[1].split('fn apply_prefix<',1)[0]
    ordered(prepare,('put_sector(disk,PART+1+2*i as u64,old)?','put_sector(disk,PART+2+2*i as u64,&p.bytes)?','flush(disk)?;put_sector(disk,PART,&h)?;flush(disk)?','inspect(disk)?!=Some((h,0))'))
    recovery=j.split('fn recover<',1)[1].split('const GAP:',1)[0]
    ordered(recovery,('inspect(disk)?','put_sector(disk,entry(&h,i).0,&row[..512])?','flush(disk)?','inspect(disk)?!=Some((h,after))','put_sector(disk,PART,&zero)?;flush(disk)?'))
    assert 'self.write_target==EXT2_INTENT_COMMIT_TARGET{crate::ext2::fixture_sector_journal_write_allowed(lba)}' in n
    assert 'ZEROOS_P3_EXT2_BINARY_JOURNAL_PREPARED' in ps and 'ZEROOS_P3_EXT2_BINARY_JOURNAL_CLEARED' in ps
    # Independent byte-record format, full volume checksums, and reserved GPT gap.
    assert original_gap_is_zero()
    sector_record_model()
    # Compute independent endpoint and journal-only corruption image oracles.
    original=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes())
    binary_expected=json.loads((ROOT/'tests/ext2-binary-persistence-expected.json').read_text())
    complete=bytearray(original);complete[start:start+len(final)]=final
    assert sha(complete)==binary_expected['result_disk_sha256']
    assert sha(original)==binary_expected['base_disk_sha256']
    for count in (0,5,11):
        image=bytearray(original)
        image[8128*512:8130*512]=header+body
        for lba in order[:count]:
            image[start+lba*512:start+(lba+1)*512]=final[lba*512:(lba+1)*512]
        assert sha(image) not in (binary_expected['base_disk_sha256'],binary_expected['result_disk_sha256'])
        if count in (0,11):
            image[8128*512:8130*512]=bytes(1024)
            assert image==(original if count==0 else complete)
            assert sha(image)==(binary_expected['base_disk_sha256'] if count==0 else binary_expected['result_disk_sha256'])
        else:
            for sector in (8128,8129):
                corrupt=bytearray(image);corrupt[sector*512]^=1
                try:parse(corrupt[8128*512:8129*512],corrupt[8129*512:8130*512])
                except ValueError:pass
                else:raise AssertionError('journal corruption accepted')
                assert sha(corrupt)!=sha(image)
    for count in (0,11):
        assert f'Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout {count} -BinaryIntent' in smoke
    for part,commands in (('header',68),('data',69)):
        assert f'Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -BinaryIntent -RejectCorruption -IntentCorruption {part}' in smoke
        assert f"$IntentCorruption -eq '{part}'){{'{commands}'}}" in ps
    # 3 GPT sectors and 2 tables of 128 entries (32 sectors each).
    # Bad header is rejected after one additional read, bad payload after two.
    assert 3+2*(128//4)+1==68 and 3+2*(128//4)+2==69
    # The binary persistence write now uses the same durable writer plus
    # an independent ordinary file-probe task, without adding a VM pair.
    u=(ROOT/'src/user.rs').read_text();t=(ROOT/'src/terminal.rs').read_text();q=(ROOT/'qmp-input.ps1').read_text()
    spawn=u.split('fn spawn_mixed_file_reader',1)[1].split('fn spawn_file_pair',1)[0]
    assert 'include_bytes!("../apps/file_probe.elf")' in spawn and 'w.process.space.root==r.process.space.root' in spawn
    assert '?.file_probe=true' in spawn and 'file_mutation=Some' not in spawn
    assert 'pid.is_none_or(|id|t.process.pid==id)' in u
    ordered(t,('tasks.service_file_probe_for(storage,Some(*reader))','tasks.service_file_probe_for(storage,Some(writer))','storage.resume_storage()','ZEROOS_P3_MIX_READER_RESUMED','storage.quiesce_mixed_reader()','ZEROOS_P3_MIX_DONE'))
    ordered(q,("Wait-Guest 'ZEROOS_P3_MIX_WAIT_UI'","Send-Keys @('v','e','r','s','i','o','n','ret')","Wait-Guest 'ZEROOS_P3_MIX_UI_VERSION_OK'"))
    assert 'Assert-ZeroMixedFileLog $Data $pidText' in ps and '$returns.Count -ne 55' in ps and '$returns[16].Index -le $indexes[3]' in ps
    assert 'self.quiesce_inner(true)' in n and 'self.quiesced || self.read_queue.is_none()' in n
    print('PASS: independent full disk binary intent cut, endpoint, user commit, corruption and mixed workload source contracts')
    mark='ZEROOS_P3_EXT2_BINARY_INTENT_OK CASES=9 REJECTS=3 RETRY=2 ORPHAN=1'
    for path in ('src/ext2.rs','smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py'):
        assert (ROOT/path).read_text().count(mark)==1,path
    print(f'PASS: binary intent model {distinct} distinct old/new images, {invalid} single-byte journal corruptions; no NVMe execution')
def original_gap_is_zero():
    raw=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes())
    first,last=110976,111040
    assert raw[first*512:(last+1)*512]==bytes(65*512)
    for at in (512,len(raw)-512):
        table,count,size=struct.unpack_from('<QII',raw,at+72)
        for i in range(count):
            entry=raw[table*512+i*size:table*512+(i+1)*size]
            if any(entry[:16]):
                a,b=struct.unpack_from('<QQ',entry,32)
                assert last<a or first>b
    return True
def sector_record_model():
    base=BASE.read_bytes();old,_=model();result=bytearray(old);data=payload()
    struct.pack_into('<I',result,4*4096+14*128+4,len(data))
    result[255*4096:256*4096]=data.ljust(4096,b'\0')
    final=bytes(result)
    changes=[(i,base[i*512:(i+1)*512],final[i*512:(i+1)*512]) for i in range(2048) if base[i*512:(i+1)*512]!=final[i*512:(i+1)*512]]
    assert len(changes)==11
    crc=zlib.crc32;header=bytearray(512);header[:8]=b'ZOSSECJ1'
    struct.pack_into('<H2xII',header,8,len(changes),crc(base),crc(final))
    for k,(i,a,b) in enumerate(changes):struct.pack_into('<III',header,20+k*12,i,crc(a),crc(b))
    struct.pack_into('<I',header,508,crc(header[:508]))
    body=b''.join(a+b for _,a,b in changes)
    def recover_record(volume,h,data):
        if h[:8]!=b'ZOSSECJ1' or crc(h[:508])!=struct.unpack_from('<I',h,508)[0]:return None
        n=struct.unpack_from('<H',h,8)[0]
        if not 1<=n<=32 or h[10:12]!=bytes(2) or any(h[20+12*n:508]) or len(data)!=1024*n:return None
        old=bytearray(volume);new=bytearray(volume);previous=-1;mask=0
        for k in range(n):
            i,ac,bc=struct.unpack_from('<III',h,20+12*k);a,b=data[k*1024:k*1024+512],data[k*1024+512:(k+1)*1024]
            if not previous<i<2048 or a==b or (crc(a),crc(b))!=(ac,bc):return None
            previous=i;cur=volume[i*512:(i+1)*512]
            if cur==b:mask|=1<<k
            elif cur!=a:return None
            old[i*512:(i+1)*512]=a;new[i*512:(i+1)*512]=b
        if (crc(old),crc(new))!=struct.unpack_from('<II',h,12):return None
        return bytes(new if mask==(1<<n)-1 else old)
    for mask in (0,1,31,1023,2047):
        image=bytearray(base)
        for k,(i,a,b) in enumerate(changes):
            if mask&(1<<k):image[i*512:(i+1)*512]=b
        assert recover_record(image,header,body)==(final if mask==2047 else base)
    for at in (0,8,20,508):
        damaged=bytearray(header);damaged[at]^=1;assert recover_record(base,damaged,body) is None
    damaged=bytearray(body);damaged[512]^=1;assert recover_record(base,header,damaged) is None
    damaged=bytearray(base);damaged[2047*512]^=1;assert recover_record(damaged,header,body) is None
    # DMA commands for exact 11-sector physical normal commit:
    # GPT+base, virgin gap, prepare/readback, apply, recover/clear.
    inspect=1+1024+11
    prepare=1+1024+22+3+inspect
    recover=inspect+1+inspect+1+1+22+1+1+11
    assert 67+1024+33+prepare+23+recover==5343
    assert 'ZEROOS_P3_EXT2_LIFE_COMMIT_DMA: 5343' in (ROOT/'persistence.ps1').read_text()
    for path in ('src/ext2_journal.rs','smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py'):
        assert (ROOT/path).read_text().count('ZEROOS_P3_EXT2_SECTOR_JOURNAL_OK CUTS=3 REJECTS=3')==1,path
    # Cold cut now uses the same records with no payload regeneration on recovery.
    raw=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes());start=143872*512;gap=110976*512
    for n in (0,5,11):
        image=bytearray(raw);image[gap:gap+512]=header;image[gap+512:gap+512+len(body)]=body
        for i,a,b in changes[:n]:image[start+i*512:start+(i+1)*512]=b
        assert image[:gap]==raw[:gap] and image[gap+65*512:start]==raw[gap+65*512:start]
        endpoint=recover_record(image[start:start+len(base)],header,body)
        assert endpoint==(final if n==11 else base)
        if n==5:
            bad=bytearray(image);bad[start+2047*512]^=1
            assert recover_record(bad[start:start+len(base)],header,body) is None
            print('PASS: independent sector journal corrupt disk SHA256='+sha(bad))
        print(f'PASS: independent sector journal cold cut {n} SHA256={sha(image)}')
        image[start:start+len(base)]=endpoint;image[gap:gap+65*512]=bytes(65*512)
        assert sha(image)==(json.loads((ROOT/'tests/ext2-binary-persistence-expected.json').read_text())['result_disk_sha256'] if n==11 else sha(raw))
    j=(ROOT/'src/ext2_journal.rs').read_text();ps=(ROOT/'persistence.ps1').read_text();q=(ROOT/'qmp-input.ps1').read_text();s=(ROOT/'smoke.ps1').read_text()
    cut=j.split('fn cold_cut<',1)[1].split('fn cold_recover<',1)[0]
    assert 'apply_prefix(&mut volume,&h,n)?' in cut and 'adapter.flushes!=2' in cut and 'flush(&mut volume)' not in cut
    recovery=j.split('fn cold_recover<',1)[1].split('struct Ram',1)[0]
    assert 'physical_record(&mut volume).and_then(|_|recover(&mut volume))' in recovery and 'reject_only:reject' in recovery
    assert 'adapter.writes!=0 || adapter.flushes!=0' in recovery and 'lifecycle_stage_binary' not in recovery
    admission=j.split('fn physical_record<',1)[1].split('fn cold_cut<',1)[0]
    assert 'fixture_life_write_allowed(NVME_EXT2_FIRST+entry(&h,i).0)' in admission and 'row[..512]!=*old' in admission and 'else if current!=old' in admission
    assert 'New-ZeroSectorJournalOracle $bytes $spec' in ps and 'Assert-ZeroSectorColdLog' in ps
    assert '3210+2*$CutWrites' in ps and '3223}else{3213}' in ps and 'ZEROOS_P3_SECTOR_COLD_DMA: 1103' in ps
    assert 67+1024+33+prepare==3210 and 67+3*inspect+37+1==3213
    assert 67+inspect==1103
    for n in (0,5,11):assert f'Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout {n} -SectorJournal' in s
    assert 'Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -SectorJournal -RejectCorruption' in s
    assert 'Wait-Guest \'ZEROOS_P3_SECTOR_COLD_CUT_READY\'' in q
    print('PASS: independent generic sector journal endpoint, corruption, physical gap and DMA oracle')
def batch_contract():
    def ordered(src,tokens):
        pos=0
        for token in tokens:pos=src.index(token,pos)+len(token)
    source=ROOT/'apps/file_mutation_batch.S';code=(ROOT/'apps/file_mutation_batch.bin').read_bytes()
    with tempfile.TemporaryDirectory() as td:
        obj=Path(td)/'batch.o';out=Path(td)/'batch.bin'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(source),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(out)],check=True)
        assert out.read_bytes()==code and len(code)==869
    assert [int(x) for x in re.findall(r'(?m)^ ask (-?\d+)$',source.read_text())]==[-14,-22,-22,-22,8,-1]
    at=code.index(bytes((8,0,0,0,1,9,0,0)))
    raw=code[at:];n,res=struct.unpack_from('<HH',raw);assert n==8 and res==0
    at=4;rows=[]
    for _ in range(n):
        op,a,b,r1,size,r2,offset=struct.unpack_from('<BBBBHHQ',raw,at);at+=16
        assert r1==r2==0 and 1<=a<=64 and b<=64 and size<=512
        src=raw[at:at+a].decode();dst=raw[at+a:at+a+b].decode();data=raw[at+a+b:at+a+b+size];at+=a+b+size
        rows.append((op,src,dst,offset,data))
    assert at==len(raw) and rows==[
        (1,'empty-dir','',0,b''),(7,'empty-dir','',0,b''),
        (2,'draft-7.bin','',0,payload()[:193]),(3,'draft-7.bin','',193,payload()[193:]),
        (4,'draft-7.bin','other-9.bin',0,b''),(6,'draft-7.bin','',0,b''),
        (1,'work','',0,b''),(5,'other-9.bin','work/saved.bin',0,b'')]
    u=(ROOT/'src/user.rs').read_text();v=(ROOT/'src/vfs.rs').read_text();e=(ROOT/'src/ext2.rs').read_text()
    h=u.split('fn serve_batch_mutation(',1)[1].split('fn serve_repeat_mutation(',1)[0]
    ordered(h,('file_stack_alias(space,word(16),len)','read_volatile','MutationBatch::parse(&bytes[..len as usize])','plan.consumed=true','storage.ext2_batch_mutation(&batch)','plan.committed=true'))
    assert 'if plan.consumed {return -1;}' in u and 'if plan.batch{return serve_batch_mutation' in u
    assert 'if at!=raw.len()' in v and 'valid_relative(a)' in v and 'offset.checked_add(data as u64)' in v
    h=e.split('fn commit_fixture_batch<',1)[1].split('fn commit_fixture_repeat',1)[0]
    ordered(h,('intent_nvme_admit(disk)?;compare_disk(disk,None)?','for op in batch.operations(){stage.apply_mutation(op)?;}','if stage.aborted','fixture_life_write_allowed(NVME_EXT2_FIRST+p.lba)','sector_journal::commit(disk,&stage)?'))
    assert 'write_blocks' not in h
    ps=(ROOT/'persistence.ps1').read_text();q=(ROOT/'qmp-input.ps1').read_text();s=(ROOT/'smoke.ps1').read_text()
    assert 'Assert-ZeroBatchMutationLog $evidence $phase' in ps and 'Invoke-ZeroPersistenceTest $pair $pin $efiHash $Timeout -Batch' in s and '-BatchPersistence' in ps
    assert 'ZEROOS_P3_BATCH_STAGED OPS=8' in ps and 'ZEROOS_SERIAL_RECOVERY' in s and 'Start-Job -ArgumentList' in s
    assert 'recovery_lanes=2' in s and 'recovery_lanes=1' in s and 'recovery_wall=' in s
    assert "$env:ZEROOS_EXPERIMENTAL_PARALLEL_RECOVERY -eq '1'" in s
    assert "if ($QualificationShard -in @('Recovery1','Recovery2'))" in s and "if ($QualificationShard -eq 'Matrix')" in s
    assert "'recovery=DEFERRED_SHARD'" in s and "'shard_status=PASS'" in s
    ci=(ROOT/'.github/workflows/ci.yml').read_text()
    assert 'shard: [Matrix, Recovery1, Recovery2]' in ci and 'fail-fast: false' in ci
    aggregate=ci.split('  windows-full:\n',1)[1]
    assert 'needs: [build, offline, windows-prepare, windows-shards]' in aggregate and 'ZEROOS_SERIAL_RECOVERY:' in ci
    assert 'Prepared artifact digest mismatch' in ci and 'Different prepared binary across FULL shards' in aggregate
    assert "@('BUILD_RESULT','OFFLINE_RESULT','PREPARE_RESULT','SHARDS_RESULT')" in aggregate
    assert aggregate.index("GetEnvironmentVariable($name) -cne 'success'") < aggregate.index('actions/download-artifact@v4')
    assert 'recovery=21/21' in aggregate
    assert 'Duplicate recovery evidence' in ci and 'Recovery report count mismatch' in ci
    # Distinct exact case lists, matching the complete old recovery gate.
    groups=[re.findall(r"'(recovery[^']*)'",s.split('$recoveryCases'+str(i)+'=@(',1)[1].split(')',1)[0]) for i in (1,2)]
    assert len(groups[0])==10 and len(groups[1])==11 and len(set(groups[0]+groups[1]))==21
    assert '30000+1000*[int]$lane' in ps and 'Get-ZeroRecoveryPort' in ps
    assert '[switch]$BatchPersistence' in q and 'persistbatchwrite' in (ROOT/'src/terminal.rs').read_text()
    print('PASS: independently rebuilt CPL3 batch client, actual request payload, full preflight and host coverage contracts (static)')
def repeat_contract():
    source=ROOT/'apps/file_mutation_repeat.S';code=(ROOT/'apps/file_mutation_repeat.bin').read_bytes()
    with tempfile.TemporaryDirectory() as td:
        obj=Path(td)/'repeat.o';out=Path(td)/'repeat.bin'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(source),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(out)],check=True)
        assert out.read_bytes()==code and len(code)==1572
    requests=[tuple(map(int,row)) for row in re.findall(r'(?m)^ send (\d+),(\d+),(\d+),(-?\d+)$',source.read_text())]
    assert len(requests)==23 and [r[3] for r in requests]==[-28,1,0,-1,1,-2,2,-16,-9,-14,-22,4,0,4,0,4,0,4,0,-9,1,3,0]
    assert [(r[0],r[1]) for r in requests if r[0]==17]==[(17,1),(17,1),(17,2),(17,3),(17,3)]
    def ordered(src,tokens):
        pos=0
        for token in tokens:pos=src.index(token,pos)+len(token)
    u=(ROOT/'src/user.rs').read_text();e=(ROOT/'src/ext2.rs').read_text()
    h=u.split('fn serve_repeat_mutation(',1)[1].split('fn serve_mutation_request(',1)[0]
    ordered(h,('if plan.repeat_fd.is_some(){return -16;}','if id<plan.repeat_seq{return -1;}','MutationBatch::parse','plan.repeat_seq=next','storage.ext2_repeat_mutation(batch.operations())'))
    ordered(h,('file_stack_alias(space,ptr,len)','Mutation::Write(relative,fd.offset','f.offset=end'))
    assert 'ptr>fd.size' in h and 'plan.repeat_fd=None' in h and 'if mount!="ext2"' in h
    h=e.split('fn commit_fixture_repeat',1)[1].split('fn commit_fixture_binary<',1)[0]
    ordered(h,('intent_nvme_admit(disk)?','current!=&raw[at..at+512]','Scratch::with_source','fs.audit_ownership()?','stage.apply_mutation(op)?','fs.audit_ownership()?','stage.source.read_raw','if page.bytes==old','fixture_life_write_allowed(NVME_EXT2_FIRST+page.lba)','sector_journal::commit(disk,&stage)?'))
    assert 'write_blocks' not in h
    # Independent endpoint model: rename and overwrite affect exactly one
    # directory/data sector each. Reversing both restores the pinned image.
    base=BASE.read_bytes();old,_=model();result=bytearray(old);data=payload()
    struct.pack_into('<I',result,4*4096+14*128+4,len(data))
    result[255*4096:256*4096]=data.ljust(4096,b'\0')
    original=bytes(result);at=254*4096+24
    assert result[at+8:at+17]==b'saved.bin'
    result[at+8:at+17]=b'other.bin'
    assert [i for i in range(2048) if result[i*512:(i+1)*512]!=original[i*512:(i+1)*512]]==[2032]
    renamed=bytes(result);result[255*4096:255*4096+4]=bytes.fromhex('11223344')
    assert [i for i in range(2048) if result[i*512:(i+1)*512]!=renamed[i*512:(i+1)*512]]==[2040]
    result[255*4096:255*4096+4]=data[:4];assert result==renamed
    result[at+8:at+17]=b'saved.bin';assert result==original
    ps=(ROOT/'persistence.ps1').read_text();q=(ROOT/'qmp-input.ps1').read_text();ci=(ROOT/'.github/workflows/ci.yml').read_text()
    assert "Assert-Report $matrix 'persistence-batch' @('write','update','read')" in ci
    assert "Assert-ZeroRepeatMutationLog $evidence $spec" in ps and "if ($phase -ne 'write')" in ps
    assert "mode=three_separate_qemu_processes" in ps and "mode=two_separate_qemu_processes" in ps
    assert "('source='+$manifest.source)" in ci and "('efi_sha256='+$manifest.efi)" in ci
    assert 'Repeat exact sector readback' in ps and 'Repeat failed transaction stop evidence' in ps
    assert "($PersistencePhase -eq 'update')" in q
    assert '-RuntimeOnly:$PreparedEfi' in (ROOT/'start.ps1').read_text()
    assert 'if (-not $RuntimeOnly)' in (ROOT/'setup.ps1').read_text()
    print('PASS: independent repeat client, exact intermediate sector deltas, sequence/handle rules and three-boot integration (static)')
def workspace_contract():
    # Build the prior endpoint independently, then derive the new bytes
    # from actual ext2 direct block pointers, not guest output.
    base=BASE.read_bytes();old,_=model();prior=bytearray(old);data=payload()
    struct.pack_into('<I',prior,4*4096+14*128+4,len(data))
    prior[255*4096:256*4096]=data.ljust(4096,b'\0')
    new=bytearray(prior);ino=4*4096+10*128
    assert struct.unpack_from('<I',prior,ino+4)[0]==5000
    for pos in range(4090,4102):
        block=struct.unpack_from('<I',prior,ino+40+4*(pos//4096))[0]
        assert 0<block<256
        new[block*4096+pos%4096]=0x5a
    at=254*4096+32;assert prior[at:at+9]==b'saved.bin';new[at:at+9]=b'other.bin'
    # Independent raw ext2 metadata oracle for the additional CPL3 reads.
    for number,mode,length in ((2,0x4000,4096),(11,0x8000,5000),(14,0x4000,4096),(15,0x8000,404)):
        at=4*4096+(number-1)*128
        assert struct.unpack_from('<H',new,at)[0]&0xf000==mode
        assert struct.unpack_from('<I',new,at+4)[0]==length
    assert struct.unpack_from('<IHBB',new,254*4096+24)==(15,4072,9,1)
    assert new[254*4096+32:254*4096+41]==b'other.bin'
    changes=[i for i in range(2048) if prior[i*512:(i+1)*512]!=new[i*512:(i+1)*512]]
    legacy={i for i in range(2048) if base[i*512:(i+1)*512]!=prior[i*512:(i+1)*512]}
    assert len(changes)==3 and len(set(changes)-legacy)==2 and 2032 in changes
    # Construct the independently expected *intermediate* namespace, not
    # a replay of Rust's mutation routines. The two allocated blocks remain
    # occupied; inode 15 becomes a directory, inode 16 an empty file.
    mid=bytearray(new);B=4096
    def p16(o,v):struct.pack_into('<H',mid,o,v)
    def p32(o,v):struct.pack_into('<I',mid,o,v)
    def inode(n):return 4*B+(n-1)*128
    assert struct.unpack_from('<I',new,1024+8)[0]==0
    assert struct.unpack_from('<I',new,1024+16)[0]==43
    assert not any(mid[inode(16):inode(16)+128])
    for sb in (1024,128*B):p32(sb+16,42)
    for gd in (B,129*B):
        p16(gd+14,struct.unpack_from('<H',new,gd+14)[0]-1)
        p16(gd+16,struct.unpack_from('<H',new,gd+16)[0]+1)
    assert not mid[3*B+1]&128
    mid[3*B+1]|=128
    p16(inode(14)+26,3)
    for n,mode,size,links,block in ((15,0x41ed,B,2,255),(16,0x81a4,0,1,0)):
        at=inode(n);mid[at:at+128]=bytes(128)
        p16(at,mode);p32(at+4,size)
        for off in (8,12,16):p32(at+off,1700000000)
        p16(at+26,links);p32(at+28,8 if block else 0);p32(at+40,block)
    def ent(at,n,length,kind,name):
        mid[at:at+length]=bytes(length)
        struct.pack_into('<IHBB',mid,at,n,length,len(name),kind)
        mid[at+8:at+8+len(name)]=name
    ent(254*B+24,15,4072,2,b's')
    ent(255*B,15,12,2,b'.')
    ent(255*B+12,14,12,2,b'..')
    ent(255*B+24,16,4072,1,b'x')
    delta=[i for i in range(2048) if mid[i*512:(i+1)*512]!=new[i*512:(i+1)*512]]
    assert delta==[2,8,24,35,1024,1032,2032,2040]
    renamed=bytearray(prior);renamed[254*B+32:254*B+41]=b'other.bin'
    assert [zlib.crc32(x) for x in (prior,renamed,new,mid,new)]==[1190436635,3068511927,502446179,229986314,502446179]
    for endpoint in (prior,new,mid):
        # Independent ext2 superblock oracle: nonempty create must fail ENOSPC.
        assert struct.unpack_from('<I',endpoint,1024+12)[0]==0
        with tempfile.TemporaryDirectory() as td:
            img=Path(td)/'workspace.img';img.write_bytes(endpoint)
            subprocess.run(['e2fsck','-fn',str(img)],check=True);assert img.read_bytes()==endpoint
    raw=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes());start=143872*512;gap=110976*512
    seeded=bytearray(raw);seeded[start:start+len(prior)]=prior
    assert sha(seeded)==json.loads((ROOT/'tests/ext2-binary-persistence-expected.json').read_text())['result_disk_sha256']
    h=bytearray(512);h[:8]=b'ZOSSECJ1';struct.pack_into('<H2xII',h,8,3,zlib.crc32(prior),zlib.crc32(new));body=bytearray()
    for i,lba in enumerate(changes):
        at=lba*512;a=prior[at:at+512];b=new[at:at+512]
        struct.pack_into('<III',h,20+12*i,lba,zlib.crc32(a),zlib.crc32(b));body+=a+b
    struct.pack_into('<I',h,508,zlib.crc32(h[:508]))
    for n in (0,1,3):
        cut=bytearray(seeded);cut[gap:gap+512]=h;cut[gap+512:gap+512+len(body)]=body
        for lba in changes[:n]:at=start+lba*512;cut[at:at+512]=new[lba*512:(lba+1)*512]
        assert cut[:gap]==raw[:gap] and cut[gap+65*512:start]==raw[gap+65*512:start] and cut[start+len(prior):]==raw[start+len(prior):]
        print(f'PASS: workspace repeat cut {n} SHA256={sha(cut)}')
        if n==1:
            # Forge a structurally invalid new endpoint with valid CRCs.
            corrupt=bytearray(cut);invalid=bytearray(new)
            off=2032*512;assert struct.unpack_from('<H',invalid,off+28)[0]!=0
            invalid[off+28:off+30]=bytes(2)
            k=changes.index(2032);bad_header=bytearray(h);bad_body=bytearray(body)
            bad_body[1024*k+512:1024*(k+1)]=invalid[off:off+512]
            struct.pack_into('<I',bad_header,16,zlib.crc32(invalid))
            struct.pack_into('<I',bad_header,28+12*k,zlib.crc32(invalid[off:off+512]))
            struct.pack_into('<I',bad_header,508,zlib.crc32(bad_header[:508]))
            corrupt[gap:gap+512]=bad_header;corrupt[gap+512:gap+512+len(bad_body)]=bad_body
            old_rebuild=bytearray(corrupt[start:start+len(prior)]);new_rebuild=bytearray(old_rebuild)
            for i,lba in enumerate(changes):
                o=lba*512;a,b=bad_body[1024*i:1024*i+512],bad_body[1024*i+512:1024*i+1024]
                assert (zlib.crc32(a),zlib.crc32(b))==struct.unpack_from('<II',bad_header,24+12*i)
                assert old_rebuild[o:o+512] in (a,b)
                old_rebuild[o:o+512]=a;new_rebuild[o:o+512]=b
            assert old_rebuild==prior and new_rebuild==invalid
            assert struct.unpack_from('<II',bad_header,12)==(zlib.crc32(prior),zlib.crc32(invalid))
            assert struct.unpack_from('<I',bad_header,508)[0]==zlib.crc32(bad_header[:508])
            with tempfile.TemporaryDirectory() as td:
                img=Path(td)/'invalid.img';img.write_bytes(invalid)
                assert subprocess.run(['e2fsck','-fn',str(img)]).returncode!=0 and img.read_bytes()==invalid
            print('PASS: workspace CRC-valid invalid endpoint SHA256='+sha(corrupt))
        cut[gap:gap+65*512]=bytes(65*512);cut[start:start+len(prior)]=new if n==3 else prior
        assert cut==seeded if n!=3 else cut[start:start+len(prior)]==new
    j=(ROOT/'src/ext2_journal.rs').read_text();p=(ROOT/'persistence.ps1').read_text();s=(ROOT/'smoke.ps1').read_text();nvme_source=(ROOT/'src/nvme.rs').read_text()
    assert 'audit_endpoint(volume,&h,false)?' in j and 'audit_endpoint(volume,&h,true)?' in j
    assert 'for lba in PART+1+2*count(&h) as u64..END' in j and 'if tail!=[0;512]' in j
    assert 'let expected_after=if before==full(n){before}else{0}' in j
    assert 'before.count_ones()' in j and 'after!=expected_after || v.writes!=writes || v.flushes!=3' in j
    for record_count in range(1,33):
        all_bits=(1<<record_count)-1
        for mask in {0,1,all_bits>>1,all_bits}:
            after=mask if mask==all_bits else 0
            restored=(mask^after).bit_count()
            assert 1+2*record_count+restored==1+2*record_count+(mask.bit_count() if mask!=all_bits else 0)
    assert 'workspace_inspect(&mut volume).and_then(|_|recover(&mut volume))' in j and 'workspace:true,reject_only:reject' in j
    assert '(NVME_EXT2_FIRST..NVME_EXT2_FIRST+PART).contains(&lba)' in j and 'self.write_target==EXT2_WORKSPACE_TARGET{crate::ext2::fixture_workspace_write_allowed(lba)}' in nvme_source
    assert 'New-ZeroWorkspaceSpec $bytes $start $spec' in p and 'New-ZeroSectorJournalOracle $bytes $spec $start 3' in p
    assert 'New-ZeroWorkspaceRejection $bytes $spec' in p and 'host_journal_corruption=crc_valid_invalid_directory' in p
    assert 'ZEROOS_P3_WORKSPACE_CLASSIFIED' in j and 'ZEROOS_P3_WORKSPACE_OLD_AUDIT_OK' in j and 'ZEROOS_P3_WORKSPACE_NEW_AUDIT_OK' in j
    for i in (0,1,3):assert f'Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout {i} -WorkspaceJournal' in s
    assert 'Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 1 -WorkspaceJournal -RejectCorruption' in s
    print('PASS: independent expanded partition scope and prior-endpoint recovery model')
def workspace_user_contract():
    source=ROOT/'apps/file_mutation_workspace.S';code=(ROOT/'apps/file_mutation_workspace.bin').read_bytes()
    with tempfile.TemporaryDirectory() as td:
        obj=Path(td)/'workspace.o';out=Path(td)/'workspace.bin'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(source),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(out)],check=True)
        assert out.read_bytes()==code and len(code)==3791
    requests=[tuple(map(int,row)) for row in re.findall(r'(?m)^ send (\d+),(\d+),(\d+),(-?\d+)$',source.read_text())]
    expected_returns=[1,0,1,-1,-2,2,0,12,0,12,0,12,0,-9,3,0,1,1,1,1,1,0,-2,-95,-22,-95,-14,-22,-22,-28,-1,1,-2,-2,5,1,1,10,-2,1]
    assert len(requests)==40 and [r[3] for r in requests]==expected_returns
    assert requests[16:29]==[(23,0,5,1),(23,0,10,1),(23,0,15,1),(23,0,20,1),(24,0,10,1),(24,1,10,0),(23,0,20,-2),(24,0,15,-95),(23,0,13,-22),(23,0,10,-95),(23,0,5,-14),(23,1,5,-22),(23,0,71,-22)]
    assert 'check_meta 4096,2,0,empty_name' in source.read_text()
    assert 'check_meta 4096,2,4,dir_name' in source.read_text()
    assert 'check_meta 5000,1,9,file_name' in source.read_text()
    assert source.read_text().count('check_meta 404,1,9,new_name')==4
    assert 'repe cmpsb' in source.read_text() and 'repe scasb' in source.read_text()
    assert bytes((k*37+19)&255 for k in range(4090,4102)).hex()=='355a7fa4c9ee13385d82a7cc'
    j=(ROOT/'src/ext2_journal.rs').read_text();u=(ROOT/'src/user.rs').read_text();t=(ROOT/'src/terminal.rs').read_text()
    attach=j.split('fn workspace_attach<',1)[1].split('fn workspace_audit_clean<',1)[0]
    assert attach.index('intent_nvme_admit(disk)?')<attach.index('workspace_recover(disk,false)?')<attach.index('workspace_audit_clean(disk)?')
    assert 'if legacy!=[0;1024]' in attach and 'virgin(&mut volume)?' in attach
    assert 'if adapter.writes!=0 || adapter.flushes!=0' in attach
    commit=j.split('fn workspace_commit<',1)[1].split('fn workspace_readback<',1)[0]
    tokens=('intent_nvme_admit(disk)?','if legacy!=[0;1024]','reject_only:true','virgin(&mut volume)?','workspace_audit_clean(disk)?','stage.apply_mutation(op)','fs.audit_ownership()?','stage.source.read_raw','virgin(&mut volume)?','prepare(&mut volume','workspace_inspect(&mut volume)?','apply_prefix','flush(&mut volume)?','recover(&mut volume)?')
    pos=0
    for token in tokens:pos=commit.index(token,pos)+len(token)
    assert 'storage.ext2_workspace_mutation(batch.operations())' in u and 'plan.workspace=true' in u
    assert 'usize::from(t.file_mutation.as_ref().is_some_and(|p|p.repeat_fd.is_some()))' in u
    assert t.index('if !storage.ext2_workspace_attach(){')<t.index('tasks.spawn_workspace_elf(frames,&read_buffer[..n])')
    assert 'crate::vfs::read_boot_app("/apps/workspace.elf",&mut read_buffer)' in t
    assert 'crate::vfs::read_boot_app("/apps/workspace-reader.elf",&mut read_buffer)' in t
    admit=u.split('fn spawn_workspace_elf(',1)[1].split('fn spawn_readonly_file_elf(',1)[0]
    assert admit.index('self.slots.iter().any(Option::is_some)')<admit.index('self.spawn_runtime_elf(frames,raw)')
    assert 'plan.workspace=true' in admit
    ro=u.split('fn spawn_readonly_file_elf(',1)[1].split('// Add a distinct',1)[0]
    assert 'self.spawn_runtime_elf(frames,raw)' in ro and 'file_probe=true' in ro and 'file_mutation=' not in ro
    assert 'if workspace_writer && mount=="ext2"{return -16;}' in u
    assert 'Command::ExecFile | Command::ExecWorkspace' in t and 'tasks.spawn_readonly_file_elf(frames,&read_buffer[..n])' in t
    assert 'tasks.service_file_probe(storage)' in t
    peer_source=ROOT/'apps/workspace_reader.S';peer_code=(ROOT/'apps/workspace_reader.bin').read_bytes()
    with tempfile.TemporaryDirectory() as td:
        obj=Path(td)/'peer.o';out=Path(td)/'peer.bin'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(peer_source),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(out)],check=True)
        assert out.read_bytes()==peer_code and len(peer_code)==661
    assert 'imul eax,ecx,37' in peer_source.read_text() and 'add eax,19' in peer_source.read_text()
    assert [int(x) for x in re.findall(r'(?m)^    mov r13d?,(-?\d+)$',peer_source.read_text())]==[5000,-16,16,-38,5000,1,1,-2,-14,12]
    assert 'lifecycle_elf(include_bytes!("../apps/workspace_reader.bin"))' in (ROOT/'src/vfs.rs').read_text()
    ps=(ROOT/'persistence.ps1').read_text();q=(ROOT/'qmp-input.ps1').read_text();ci=(ROOT/'.github/workflows/ci.yml').read_text()
    assert "if ($WorkspaceUser){@('cut','recover','read')}" in ps
    assert "Assert-Report $second 'recovery-workspace-user' @('cut','recover','read')" in ci
    assert 'WorkspaceUser:$WorkspaceUser' in ps and 'Assert-ZeroWorkspaceUserLog' in ps
    # PowerShell variable type constraints persist for the entire function.
    # An unsigned syscall token counter must never become a signed index.
    parser=ps.split('function Assert-ZeroWorkspaceUserLog(',1)[1].split('function Invoke-ZeroRecoveryTest(',1)[0]
    assert '[UInt64]$lastToken=0' in parser and '$token -le $lastToken ' in parser and '$lastToken=$token' in parser
    assert '[int]$lastMarkerIndex=-1' in parser and '$_.Index -gt $lastMarkerIndex}' in parser and '$lastMarkerIndex=$hits[0].Index' in parser
    assert not re.search(r'\$last\b',parser,re.I)
    assert 'Workspace user durable ordering' in parser and 'Workspace user cleanup/readback ordering' in parser and 'Unexpected workspace commits' in parser
    assert 'Workspace peer UI/durable overlap/cleanup ordering' in parser
    assert '$peerRows.Count -ne 10' in parser and '$peerBlocks.Count -ne 10' in parser
    assert "Wait-Guest 'ZEROOS_P3_WORKSPACE_WAIT_UI'" in q and "Wait-Guest 'ZEROOS_P3_WORKSPACE_UI_VERSION_OK'" in q
    assert 'Clean reopen unexpectedly mutated disk' in parser
    host_returns=re.search(r"\$want=@\(([^\n]+)\)",parser)
    assert host_returns and [int(x) for x in re.findall(r"'(-?\d+)'",host_returns.group(1))]==expected_returns
    assert '$rows.Count -ne ($requests+3)' in parser and '$blocks.Count -ne $requests' in parser
    assert '$i -lt $requests' in parser and '$rows[($requests+2)]' in parser
    metadata=u.split('fn serve_ext2_metadata(',1)[1].split('fn serve_file_request(',1)[0]
    assert 'if !plan.workspace{return -38;}' in u
    assert 'return serve_ext2_metadata(space,&raw[..64],storage)' in u and 'return serve_ext2_metadata(space,raw,storage)' in u
    assert requests[29:34]==[(17,2,80,-28),(17,2,80,-1),(23,0,20,1),(23,0,20,-2),(23,0,21,-2)]
    rejected=struct.pack('<HH',2,0)+struct.pack('<BBBBHHQ',5,14,14,0,0,0,0)+b'work/other.binwork/saved.bin'+struct.pack('<BBBBHHQ',2,15,0,0,1,0,0)+b'work/denied.bin\x7f'
    assert len(rejected)==80 and code.count(rejected)==1
    assert requests[34:]==[(17,3,120,5),(23,0,12,1),(24,0,12,1),(17,4,626,10),(23,0,12,-2),(23,0,20,1)]
    def batch(ops):
        return struct.pack('<HH',len(ops),0)+b''.join(struct.pack('<BBBBHHQ',op,len(a),len(b),0,len(data),0,off)+a+b+data for op,a,b,off,data in ops)
    def row(op,a,b=b'',off=0,data=b''):
        return op,a,b,off,data
    nested=batch([row(6,b'work/other.bin'),row(7,b'work'),row(1,b'work'),row(1,b'work/s'),row(2,b'work/s/x')])
    rebuilt=batch([row(5,b'work/s/x',b'work/s/y'),row(6,b'work/s/y'),row(7,b'work/s'),row(7,b'work'),row(2,b'a',data=payload()[:193]),row(3,b'a',off=193,data=payload()[193:]),row(4,b'a',b'b'),row(6,b'a'),row(1,b'work'),row(5,b'b',b'work/other.bin')])
    assert len(nested)==120 and code.count(nested)==1
    assert len(rebuilt)==626 and code.count(rebuilt)==1
    assert 'check_meta 4096,2,1,nested_name' in source.read_text()
    assert 'check_meta 0,1,1,empty_leaf' in source.read_text()
    assert 'p.repeat_batches==3 && p.repeat_writes==1 && p.repeat_seq==5' in u
    assert 'READS=10 WRITES=40' in t and 'READS=10 WRITES=40' in parser
    assert [tuple(map(int,m)) for m in re.findall(r'@\{request=(\d+);ops=(\d+);count=(\d+);old=(\d+);new=(\d+)\}',parser)]==[(2,1,1,1190436635,3068511927),(9,1,2,3068511927,502446179),(34,5,8,502446179,229986314),(37,10,8,229986314,502446179)]
    assert commit.index('v.flushes!=6')<commit.index('ZEROOS_P3_WORKSPACE_USER_ENDPOINT')<commit.index('ZEROOS_P3_WORKSPACE_USER_COMMITTED')
    assert 'if !stage.aborted || stage.len!=0' in commit and 'ZEROOS_P3_WORKSPACE_USER_ABORT OPS=' in commit
    assert 'Workspace atomic ENOSPC abort ordering' in parser and 'Workspace stop count including rejected transaction' in parser
    assert 'mov qword ptr [rbx+8],4090' in peer_source.read_text() and 'mov al,0x5a' in peer_source.read_text()
    assert 'file_stack_alias(space,ptr,ENTRY_METADATA_BYTES as u64)' in metadata
    assert metadata.index('read_volatile')<metadata.index('storage.user_ext2_metadata')<metadata.index('write_volatile')
    assert 'Ok(None) if op==24=>0' in metadata and 'Err(E::Missing)=>-2' in metadata
    nv=(ROOT/'src/nvme.rs').read_text().split('fn user_ext2_metadata(',1)[1].split('fn ext2_nvme_probe(',1)[0]
    assert 'self.with_session(u64::MAX,true,false' in nv and 'runtime_partition(disk,4)' in nv
    assert 'entry_metadata(relative,index)' in nv and 'write_blocks' not in nv
    fs=(ROOT/'src/ext2.rs').read_text().split('fn entry_metadata(',1)[1].split('impl<Bk:Backend> Filesystem',1)[0]
    assert 'lookup_entry_with_parent(path)' in fs and 'self.scan_dir(ino,parent,&inode' in fs
    abi=(ROOT/'src/vfs.rs').read_text().split('const ENTRY_METADATA_BYTES',1)[1].split('// Relative paths',1)[0]
    assert 'usize=80' in abi and 'raw[..8].copy_from_slice(&self.size.to_le_bytes())' in abi
    assert 'raw[8]=self.kind;raw[9]=self.len;raw[16..].copy_from_slice(&self.name)' in abi
    assert 'Wait-Guest \'ZEROOS_P3_EXT2_PERSIST_WRITE_OK\'' in q
    print('PASS: independent workspace client rebuild, recovery-before-admission and live partition write contracts')
if __name__=='__main__':batch_contract();model_binary();static();cold_model();intent_model();repeat_contract();workspace_contract();workspace_user_contract()
