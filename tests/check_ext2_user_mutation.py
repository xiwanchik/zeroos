"""Static source/ELF and strict CPL3 persistence evidence model; not VM execution."""
from pathlib import Path
import hashlib, re, struct, subprocess, sys, tempfile, zipfile
from check_ext2_persistence import START, WRITE, SECTORS, END, valid as disk_valid, expected
from check_ext2_lifecycle import BASE, SPEC
import json
ROOT=Path(__file__).resolve().parents[1]
PREFIX='ZEROOS_P3_USER_MUTATION_'
COPY='ZEROOS_P3_EXT2_COPY_OK BYTES=1024 FNV32=3009087941 REJECTS=7 INDEPENDENT=1'
DURABLE='ZEROOS_P3_EXT2_DURABLE_COPY_OK BYTES=24 INODE=15 MOVE=1 REJECTS=4'
NAMES='ZEROOS_P3_EXT2_COPY_NAMES_OK SRC=tmp-in.bin DST=tmp-output-long.bin'
GROW='ZEROOS_P3_EXT2_GROW_OK FROM=512 TO=1024 PREFIX_FNV32=2258809285 INODE=14 REJECTS=2'
DURABLE_GROW='ZEROOS_P3_EXT2_DURABLE_GROW_OK FROM=12 TO=24 INODE=14'
RESULTS=[-14,-22,-14,-22,-22,-22,0,0,-22,0,0,0,0,0,0,0,-22,-22,-22,-22,-14,0,-22,-22,-22,-14,0,-22,-22,-22,-22,-14,-22,0,0,-22,0,-22,0,-22,-14,-22,0,0,0,-22,0,-22,-22,0,24,-1]

def valid(text,phase,results=RESULTS):
    commit=len(results)-2
    if not disk_valid(text,phase):return False
    rows=list(re.finditer(r'(?m)^'+PREFIX+r'[^\r\n]*',text))
    if phase=='read':return not rows and not re.search(r'(?m)^ZEROOS_P3_EXT2_(GROW_OK|COPY_OK|COPY_NAMES_OK|DURABLE_GROW_OK|DURABLE_COPY_OK)',text)
    if len(rows)!=len(results)+3:return False
    begin=re.fullmatch(PREFIX+r'BEGIN PID=([1-9][0-9]*) FREE=([1-9][0-9]*)',rows[0][0])
    if not begin:return False
    pid,free=begin.groups()
    def one(pattern):
        matches=list(re.finditer(r'(?m)^'+pattern+r'\r?$',text))
        return matches[0] if len(matches)==1 else None
    ready=one('ZEROOS_KERNEL_READY');base=one(WRITE[0]);stop=one(END[-1]);done=one('ZEROOS_P3_EXT2_PERSIST_WRITE_OK')
    if not (ready and base and stop and done):return False
    if results==RESULTS:
        grow=one(GROW);copy=one(COPY);names=one(re.escape(NAMES));durable_grow=one(DURABLE_GROW);durable=one(DURABLE);flush=one(WRITE[1])
        if not (grow and copy and names and durable_grow and durable and flush and base.start()<grow.start()<copy.start()<names.start()<durable_grow.start()<durable.start()<flush.start()) or len(re.findall(r'(?m)^ZEROOS_P3_EXT2_GROW_OK',text))!=1 or len(re.findall(r'(?m)^ZEROOS_P3_EXT2_COPY_OK',text))!=1 or len(re.findall(r'(?m)^ZEROOS_P3_EXT2_DURABLE_GROW_OK',text))!=1 or len(re.findall(r'(?m)^ZEROOS_P3_EXT2_DURABLE_COPY_OK',text))!=1 or len(re.findall(r'(?m)^ZEROOS_P3_EXT2_COPY_NAMES_OK',text))!=1:return False
    # PID reuse during boot is legal; retain absolute indices in this lifetime.
    blocks=[m for m in re.finditer(r'(?m)^(?:zero> )?TASK BLOCK: '+pid+r'\r?$',text) if m.start()>rows[0].start()]
    exits=[m for m in re.finditer(r'(?m)^TASK ELF EXIT: '+pid+r' STATUS: ([0-9]+)\r?$',text) if m.start()>rows[0].start()]
    exit=exits[0] if len(exits)==1 else None
    if len(blocks)!=len(results) or not exit or exit[1]!='77' or rows[0].start()<=ready.start():return False
    last=0
    for i,result in enumerate(results):
        row=rows[i+1];m=re.fullmatch(PREFIX+r'RET PID='+pid+r' TOKEN=([1-9][0-9]*) RESULT='+str(result%(1<<64)),row[0])
        if not m or not last<int(m[1])<1<<64:return False
        last=int(m[1])
        if not rows[i].start()<blocks[i].start()<row.start():return False
        if i<commit and row.start()>=base.start():return False
        if i==commit and not (blocks[i].start()<base.start() and row.start()>stop.start()):return False
    return (rows[len(results)+1][0]==PREFIX+'REAP PID='+pid+' HANDLES=0' and rows[len(results)+2][0]==PREFIX+'CLEAN PID='+pid+' FREE='+free
        and rows[len(results)].start()<exit.start()<rows[len(results)+1].start() and rows[len(results)+2].start()<done.start())

def static():
    with tempfile.TemporaryDirectory() as td:
        obj=Path(td)/'file_mutation.o';elf=Path(td)/'file_mutation.elf'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(ROOT/'apps/file_mutation.S'),'-o',str(obj)],check=True)
        subprocess.run(['ld.lld','-m','elf_x86_64','-z','max-page-size=4096','-T',str(ROOT/'apps/hello.ld'),str(obj),'-o',str(elf)],check=True)
        raw=elf.read_bytes();assert raw==(ROOT/'apps/file_mutation.elf').read_bytes()
        assert raw[:9]==b'\x7fELF\x02\x01\x01\x00\x00' and struct.unpack_from('<Q',raw,24)[0]==0x400000000000
        typ,flags,off,va,pa,size,mem,align=struct.unpack_from('<IIQQQQQQ',raw,64)
        assert (typ,flags,off,va,pa,align)==(1,5,4096,0x400000000000,0x400000000000,4096) and 0<size<=mem<=4096
        print(f'PASS: independently rebuilt mutation ELF, RX payload {size} bytes')
    user=(ROOT/'src/user.rs').read_text();terminal=(ROOT/'src/terminal.rs').read_text();nvme=(ROOT/'src/nvme.rs').read_text();ext=(ROOT/'src/ext2.rs').read_text();life=(ROOT/'src/ext2_lifecycle.rs').read_text();ps=(ROOT/'persistence.ps1').read_text()
    assert user.count('file_mutation:None')==2 and user.count('file_mutation=Some(MutationPlan::new())')==1
    assert 'include_bytes!("../apps/file_mutation.elf")' in user
    assert 'if !matches!(op,0|1|3|4|5|6) {return -38;}' in user
    h=user.split('fn serve_mutation_request(',1)[1].split('fn finished(',1)[0]
    order=['if plan.consumed','file_stack_alias(space,ptr,64)','if op!=7','word(8)!=0','file_stack_alias(space,word(16),word(24))','payload.as_slice()!=PAYLOAD','plan.consumed=true','storage.ext2_user_mutation(&plan.data,&plan.steps,&plan.copy_data[..plan.copy_len],(src,dst),plan.copy_initial_len)','plan.committed=true']
    at=0
    for token in order:at=h.index(token,at)+len(token)
    assert 't.owner.is_none() && t.process.state==ProcessState::Blocked' in user
    done=user.split('fn file_probe_done(',1)[1].split('fn io_wait_request(',1)[0]
    # The repeat capability adds cleanup and progress requirements without
    # relaxing the existing committed predicate for any mutation task.
    assert 't.owner.is_some() || !finished(t.process.state)' in done
    assert 't.process.state==ProcessState::Exited && t.exit_status==Some(77)' in done
    assert 't.file_mutation.as_ref().map_or(true,|p|p.committed && (!p.repeat || (p.repeat_fd.is_none() && p.repeat_batches==2 && p.repeat_writes==2 && p.repeat_seq==4 && p.repeat_next==4)))' in done
    assert 'if !diagnostic || storage.async_active()' in terminal and 'tasks.spawn_file_mutation(frames)' in terminal
    assert 'commit_fixture_lifecycle_plan(disk,payload,steps,copy_data,names,initial_len)' in nvme and 'lifecycle_stage_plan(&mut stage,payload,steps,copy_data,names,initial_len)' in ext
    assert 'stage.life_transaction_plan(payload,steps,copy_data,names,initial_len)' in ext and 'self.life_sequence(data,steps,copy_data,names,initial_len)' in life
    assert 'self.life_create(dir,"draft.bin",false,data)' in life
    assert 'Assert-ZeroUserMutationLog $evidence $phase' in ps and '$all.Count -ne 55' in ps and '$blocks.Count -ne 52' in ps
    assert 'op==14' in h and '(14,b"copy-source.bin",3)' in h and 'steps:[u8;18]' in user
    assert 'LIFE_COPY_STEPS:[u8;18]=[8,9,10,11,9,11,12,9,16,14,11,11,9,16,14,11,8,15]' in ext
    copy=life.split('fn life_copy(',1)[1].split('fn life_rename(',1)[0]
    assert copy.index('fs.stat_file(source)?')<copy.index('fs.read_range(source,0,&mut bytes[..count])?')<copy.index('self.life_create(parent,destination,false,&bytes[..count])')
    assert 'if source!=14 || target!=15' in life and 'self.life_missing(src)?;self.life_payload(dst,copy_data)?' in life
    assert 'serial::write("ZEROOS_P3_EXT2_COPY_OK BYTES=")' in ext and COPY in ps
    assert 'copy_data.iter().fold(2166136261u32' in ext
    assert '(14..=16).contains(&op)' in h and '(15,b"copy-target.bin",4)' in h
    assert DURABLE in ext and DURABLE in ps and DURABLE_GROW in ext and DURABLE_GROW in ps
    assert '(op==9 && plan.len==12) || (op==16 && plan.len==13)' in h
    assert 'if half.as_slice()!=&PAYLOAD[offset..offset+12]' in h and 'if op==9{plan.data=[0;24];}' in h and 'plan.data[offset..offset+12].copy_from_slice(&half)' in h
    final=life.split('// Keep the original boot regression unchanged.',1)[1]
    create=final.index('self.life_create(2,"copy-source.bin",false,&data[..12])?')
    grow=final.index('self.stage_direct_inner(source,12,&data[12..])?')
    copy_at=final.index('self.life_copy("copy-source.bin",2,"copy-target.bin")?')
    assert create<grow<copy_at
    assert 'self.life_payload("copy-source.bin",&data[..12])?' in final and 'self.life_payload("copy-source.bin",data)?' in final
    move=life.split('fn life_move_file(',1)[1].split('fn life_unlink(',1)[0]
    assert move.index('insert(&mut dst,new,ino,kind)?')<move.index('remove(&mut src,old)?')<move.index('self.life_block(source_block,&src)?')<move.index('self.life_check()?!=plan')
    assert 'i.mode!=0x8000 || i.links!=1' in move
    assert 'if self.life_move_file(2,"copy-target.bin",dir,"saved.bin")?!=target' in life
    assert 'let target=self.life_copy("copy-source.bin",2,"copy-target.bin")?' in life
    assert 'if !(1..=512).contains(&count)' in h and 'plan.copy_len=count as usize' in h
    assert 'file_stack_alias(space,word(16),count)' in h and 'plan.copy_data[..count as usize].iter_mut()' in h
    assert 'self.life_create(2,src,false,&copy_data[..initial_len])' in life
    # Independent reference hash for the guest's non-fixture binary pattern.
    pattern=bytes((i*37+11)&255 for i in range(512));fnv=2166136261
    for byte in pattern:fnv=((fnv^byte)*16777619)&0xffffffff
    assert len(set(pattern))==256 and fnv==2258809285 and f'PREFIX_FNV32={fnv}' in GROW
    appended=bytes((i*19+93)&255 for i in range(512))
    for byte in appended:fnv=((fnv^byte)*16777619)&0xffffffff
    assert len(set(appended))==256 and fnv==3009087941 and f'FNV32={fnv}' in COPY
    assert 'op==16 && plan.len==8' in h and 'plan.copy_data[plan.copy_len..end].iter_mut()' in h
    assert 'self.stage_direct_inner(source,initial_len as u64,&copy_data[initial_len..])?' in life
    assert 'self.life_payload(src,&copy_data[..initial_len])?' in life and 'self.life_check()?!=before' in life
    assert 'ZEROOS_P3_EXT2_GROW_OK FROM=' in ext and GROW in ps
    asm=(ROOT/'apps/file_mutation.S').read_text()
    assert 'mov al,11\nfill_copy:\n    stosb\n    add al,37' in asm
    assert 'stage 9, copy_source, 0, 12, 0, 15\n    mov rdi,r12\n    xor eax,eax\n    mov ecx,12\n    rep stosb' in asm
    assert 'stage 16, copy_source, 0, 12, 0, 15\n    mov rdi,r12\n    xor eax,eax\n    mov ecx,12\n    rep stosb' in asm
    assert 'mov al,93\nfill_append:\n    stosb\n    add al,19' in asm
    assert 'stage 16, temp_source, 0, 512, 0, 10\n    mov rdi,r12\n    xor eax,eax\n    mov ecx,512\n    rep stosb' in asm
    assert 'stage 9, temp_source, 0, 512, 0, 10\n    mov rdi,r12\n    xor eax,eax\n    mov ecx,512\n    rep stosb' in asm
    assert 'plan.copy_src[..name.len()].copy_from_slice(name)' in h and 'plan.copy_dst=dest;plan.copy_dst_len=count as usize' in h
    assert '8|9|10=>name==&plan.copy_src[..plan.copy_src_len]' in h and '11=>name==&plan.copy_dst[..plan.copy_dst_len]' in h
    assert 'name.starts_with("tmp-")' in ext and 'crate::vfs::valid_relative(name)' in ext
    assert 'let (src,dst)=names' in life and 'let target=self.life_copy(src,2,dst)?' in life
    assert 'stage 14, temp_source, 3, 19, 0, 10\n    mov rdi,r12\n    xor eax,eax\n    mov ecx,19\n    rep stosb' in asm
    assert 'ZEROOS_P3_EXT2_COPY_NAMES_OK SRC=' in ext and 'ZEROOS_P3_EXT2_COPY_NAMES_OK SRC=' in ps
    print('PASS: capability, private stack copying, one-shot admission, actual payload propagation, host task evidence (static)')

def model():
    pid='1099';free='12345';rows=START+[PREFIX+f'BEGIN PID={pid} FREE={free}']
    for i,r in enumerate(RESULTS):
        rows.append(('zero> ' if i==0 else '')+f'TASK BLOCK: {pid}')
        if i==len(RESULTS)-2:rows+=WRITE[:1]+[GROW,COPY,NAMES,DURABLE_GROW,DURABLE]+WRITE[1:]+SECTORS+[s.replace('[1-9][0-9]{3,}','1542') for s in END]
        rows.append(PREFIX+f'RET PID={pid} TOKEN={100+i*2} RESULT={r%(1<<64)}')
    rows += [f'TASK ELF EXIT: {pid} STATUS: 77',PREFIX+f'REAP PID={pid} HANDLES=0',PREFIX+f'CLEAN PID={pid} FREE={free}','ZEROOS_P3_EXT2_PERSIST_WRITE_OK']
    assert valid('\n'.join(rows),'write') and valid('\r\n'.join(rows),'write')
    n=0
    for i in range(len(rows)):
        for bad in [rows[:i]+rows[i+1:],rows[:i]+[rows[i]]+rows[i:]]+([rows[:i]+[rows[i+1],rows[i]]+rows[i+2:]] if i+1<len(rows) else []):
            # Some adjacent swaps remain legal if they do not cross checked evidence boundaries.
            if valid('\n'.join(bad),'write'):
                raise AssertionError(('accepted structural mutation',i,rows[i][:100]))
            n+=1
    log='\n'.join(rows)
    for old,new in [('TOKEN=102','TOKEN=100'),('TOKEN=102','TOKEN=18446744073709551616'),('RESULT=24','RESULT=25'),('HANDLES=0','HANDLES=1'),('CLEAN PID=1099 FREE=12345','CLEAN PID=1099 FREE=12344'),('STATUS: 77','STATUS: 1'),('RET PID=1099 TOKEN=102','RET PID=1000 TOKEN=102')]:
        assert not valid(log.replace(old,new),'write');n+=1
    read=START+SECTORS+[s.replace('[1-9][0-9]{3,}','1542') for s in END]+['ZEROOS_P3_EXT2_PERSIST_READ_OK']
    assert valid('\n'.join(read),'read');assert not valid('\n'.join(read+[rows[2]]),'read');n+=1
    assert not valid('\n'.join(read+[COPY]),'read');n+=1
    assert not valid('\n'.join(read+[DURABLE]),'read');n+=1
    assert not valid('\n'.join(read+[NAMES]),'read');n+=1
    assert not valid('\n'.join(read+[GROW]),'read');n+=1
    assert not valid('\n'.join(read+[DURABLE_GROW]),'read');n+=1
    # Same PID before admission must not be attributed to this task.
    boot=START[:1]+[f'TASK BLOCK: {pid}',f'TASK ELF EXIT: {pid} STATUS: 1']+rows[1:]
    assert valid('\n'.join(boot),'write') and valid('\r\n'.join(boot),'write')
    for extra in (f'TASK BLOCK: {pid}',f'TASK ELF EXIT: {pid} STATUS: 77'):
        assert not valid('\n'.join(boot[:5]+[extra]+boot[5:]),'write');n+=1
        assert not valid('\n'.join(boot+[extra]),'write');n+=1
    print(f'PASS: synthetic mutation evidence rejects {n} malformed variants; pre-admission PID reuse accepted')

def replay_prior(path):
    spec=json.loads(SPEC.read_text());base=BASE.read_bytes()
    with zipfile.ZipFile(path) as z:
        for phase in ('write','read'):
            name=next(n for n in z.namelist() if n.replace('\\','/').endswith('/persistence-'+phase+'.serial.log'))
            text=z.read(name).decode();assert disk_valid(text,phase)
            result=bytearray(base)
            for row in re.finditer(r'(?m)^ZEROOS_P3_EXT2_LIFE_DISK_SECTOR LBA=(\d+) HEX=([0-9a-f]{1024})\r?$',text):
                off=int(row[1])*512;result[off:off+512]=bytes.fromhex(row[2])
            assert hashlib.sha256(result).hexdigest()==spec['result_sha256']==expected['partition_sha256']
            assert valid(text,phase)==(phase=='read') # prior write has no CPL3 evidence
            print('PASS: prior actual cold-boot disk evidence',phase)

def replay_current(path):
    with zipfile.ZipFile(path) as z:
        assert z.testzip() is None
        def get(name):
            return z.read(next(n for n in z.namelist() if n.replace('\\','/').endswith('/'+name))).decode()
        report=get('persistence-result.txt');text=get('persistence-write.serial.log')
        assert 'reason=CPL3 mutation task evidence' in report and 'final_status=FAIL' in report
        assert 'write_exit_code=0' in report and 'write_qmp_quit_ack=1' in report
        legacy=[-14,-22,-14,-22,24,-1]
        assert valid(text,'write',legacy) and not valid(text,'write')
        begin=re.search(r'(?m)^'+PREFIX+r'BEGIN PID=([1-9][0-9]*) FREE=',text)
        pid=begin[1]
        blocks=list(re.finditer(r'(?m)^(?:zero> )?TASK BLOCK: '+pid+r'\r?$',text))
        assert len(blocks)==7 and sum(m.start()<begin.start() for m in blocks)==1
        spec=json.loads(SPEC.read_text());result=bytearray(BASE.read_bytes())
        for row in re.finditer(r'(?m)^ZEROOS_P3_EXT2_LIFE_DISK_SECTOR LBA=(\d+) HEX=([0-9a-f]{1024})\r?$',text):
            off=int(row[1])*512;result[off:off+512]=bytes.fromhex(row[2])
        assert hashlib.sha256(result).hexdigest()==spec['result_sha256']==expected['partition_sha256']
        # Preserve strictness on actual evidence: insert a duplicate block after admission.
        pos=blocks[1].start();assert not valid(text[:pos]+blocks[1][0]+'\n'+text[pos:],'write',legacy)
        assert not valid(text.replace('STATUS: 77','STATUS: 76'),'write',legacy)
        print('PASS: actual failed write log replay; one pre-admission block, six current blocks, exact sector hash; read phase not run')

if __name__=='__main__':
    static();model()
    if len(sys.argv)==2:replay_prior(sys.argv[1])
    if len(sys.argv)==3 and sys.argv[1]=='--current':replay_current(sys.argv[2])
