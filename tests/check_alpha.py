"""Independent Alpha client assembly + exact normal GUI trace (no VM emulation)."""
from pathlib import Path
import re, subprocess, tempfile, sys
ROOT=Path(__file__).resolve().parents[1]
COLORS=[0x65b59a,0x8c9bc8,0xd9b78c]
PREFIX='ZEROOS_P6_ALPHA_'

def expected(pids):
    return [*[f'CLIENT SLOT={i} PID={pids[i]}' for i in range(3)],'SESSION_OPEN',
            *[f'PRESENT SLOT={i} REV=1 RGB={COLORS[i]}' for i in range(3)],'THREE_VISIBLE',
            'FOCUS SLOT=0',f'PRESENT SLOT=0 REV=2 RGB={COLORS[0]^120}', 'INPUT_VISIBLE SLOT=0 US=*',
            'FOCUS SLOT=1','CLIENT_END SLOT=1 STATE=FAULTED', 'FOCUS SLOT=2',
            f'PRESENT SLOT=2 REV=2 RGB={COLORS[2]^120}', 'INPUT_VISIBLE SLOT=2 US=*',
            'CLIENT_END SLOT=2 STATE=EXITED','SESSION_CLEAN','RETURN','PROMPT_READY']

def validate(data):
    if len(re.findall(r'(?m)^BOOT_MODE_NORMAL\r?$',data))!=1: raise ValueError('not normal')
    if 'ALPHA_FRAMEBUFFER_SELF_TEST_FAILED' in data or 'ALPHA_RECLAIM_SELF_TEST_FAILED' in data or 'ALPHA INPUT QUEUE FULL' in data: raise ValueError('GUI fault/queue')
    actual=re.findall(r'(?m)^'+PREFIX+r'([^\r\n]+)\r?$',data)
    if len(actual)<3: raise ValueError('missing clients')
    pids=[]
    for i in range(3):
        m=re.fullmatch(fr'CLIENT SLOT={i} PID=([1-9][0-9]*)',actual[i])
        if not m: raise ValueError('client identity')
        pids.append(int(m[1]))
    if len(set(pids))!=3: raise ValueError('reused PID')
    want=expected(pids)
    if len(actual)!=len(want): raise ValueError(f'GUI event inventory {len(actual)} != {len(want)}')
    # Initial scheduling order is not a contract; all three must present before readiness.
    if set(actual[4:7])!=set(want[4:7]): raise ValueError('initial pixel readback')
    for i,(a,b) in enumerate(zip(actual,want)):
        if 4<=i<7: continue
        if b.endswith('*'):
            if not re.fullmatch(re.escape(b[:-1])+r'[0-9]+',a): raise ValueError('visible latency sample')
        elif a!=b: raise ValueError(f'GUI event {i}: {a!r} != {b!r}')
    exits=re.findall(fr'(?m)^TASK ELF EXIT: {pids[2]} STATUS: ([0-9]+)\r?$',data)
    if exits!=['0']: raise ValueError('client C exit status')
    end=data.index(PREFIX+'PROMPT_READY')
    if not end<data.index('pkg bad',end): raise ValueError('package phase ordering')


DESKTOP='ZEROOS_P6_DESKTOP_'
def digest(text):
    h=0xcbf29ce484222325
    for b in b'NOTEPAD / VOLATILE'.ljust(32)+text.ljust(160):
        h=((h^b)*0x100000001b3)&((1<<64)-1)
    return h

def desktop_expected(p,q):
    texts=[b'',b'a',b'ab',b'abc',b'ab',b'abd',b'abd',b'abd'+b' '*29+b'e']
    visible=[f'NOTE_VISIBLE PID={p} REV={i+1} DIGEST={digest(t)}' for i,t in enumerate(texts)]
    restored=f'NOTE_RESTORED PID={p} REV=8 DIGEST={digest(texts[-1])}'
    return ['MENU_OPEN',f'LAUNCH SLOT=3 PID={p}',*visible,
            'MENU_OPEN','MENU_CLOSED','MENU_OPEN','RESIZE SLOT=3 W=288 H=216',restored,
            'MENU_OPEN','MINIMIZE SLOT=3','MENU_OPEN',f'ACTIVATE SLOT=3 PID={p}',restored,
            'CONFIRM_DISCARD','KEEP_NOTE',restored,'CONFIRM_DISCARD',f'NOTE_END PID={p} STATE=CANCELLED',
            'MENU_OPEN',f'LAUNCH SLOT=3 PID={q}',f'NOTE_VISIBLE PID={q} REV=1 DIGEST={digest(b"")}',
            'CONFIRM_DISCARD',f'NOTE_END PID={q} STATE=CANCELLED']

def validate_desktop(data, files=False):
    if 'DESKTOP LAUNCH REFUSED' in data: raise ValueError('desktop launch refused')
    rows=re.findall(r'(?m)^'+DESKTOP+r'([^\r\n]+)\r?$',data)
    launched=[re.fullmatch(r'LAUNCH SLOT=3 PID=([1-9][0-9]*)',s) for s in rows if s.startswith('LAUNCH ')]
    if len(launched)!=2 or not all(launched):raise ValueError('two independent note admissions required')
    p,q=(int(m[1]) for m in launched)
    probes={int(x) for x in re.findall(r'(?m)^'+PREFIX+r'CLIENT SLOT=[0-2] PID=([1-9][0-9]*)\r?$',data)}
    if p==q or p in probes or q in probes:raise ValueError('desktop PID reuse')
    want=desktop_expected(p,q)+(['MENU_OPEN'] if files else [])
    if rows!=want:raise ValueError(f'desktop trace mismatch: {next(((i,a,b) for i,(a,b) in enumerate(zip(rows,want)) if a!=b),(len(rows),len(want)))}')
    if not data.index(PREFIX+'CLIENT_END SLOT=2 STATE=EXITED')<data.index(DESKTOP+'MENU_OPEN')<data.rindex(DESKTOP+f'NOTE_END PID={q} STATE=CANCELLED')<data.index(PREFIX+'SESSION_CLEAN'):raise ValueError('desktop phase or reclaim order')



# Independent expected screen cells, not derived from the native assembly.
FILES='ZEROOS_P6_FILES_'
def file_digest(path,entry,preview=b''):
    h=0xcbf29ce484222325
    for b in b'FILES / READ ONLY'.ljust(32)+path.ljust(32)+entry.ljust(32)+preview.ljust(32)+b' '*32+b'N/P ENTER B:ROOT Q:EXIT'.ljust(32):
        h=((h^b)*0x100000001b3)&((1<<64)-1)
    return h
FILE_DIGESTS=[file_digest(b'/ext2',b'F hello.bin'),file_digest(b'/ext2',b'F hello.bin',b'13 38 5D 82 A7 CC F1 16 '),file_digest(b'/ext2',b'F indirect.bin'),file_digest(b'/ext2',b'D games'),file_digest(b'/ext2/games',b'D data'),file_digest(b'/ext2',b'F hello.bin')]

def validate_files(data):
    start=list(re.finditer(r'(?m)^'+FILES+r'LAUNCH PID=([1-9][0-9]*)\r?$',data))
    if len(start)!=1:raise ValueError('Files launch inventory')
    pid=start[0][1]
    other=re.findall(r'(?m)^(?:'+PREFIX+r'CLIENT SLOT=[0-2]|'+DESKTOP+r'LAUNCH SLOT=3) PID=([1-9][0-9]*)\r?$',data)
    if pid in other:raise ValueError('Files PID reused')
    end=list(re.finditer(r'(?m)^'+FILES+rf'END PID={pid} STATE=EXITED\r?$',data))
    if len(end)!=1 or not start[0].start()<end[0].start()<data.index(PREFIX+'SESSION_CLEAN'):raise ValueError('Files lifecycle')
    part=data[start[0].start():end[0].end()]
    markers=re.findall(r'(?m)^'+FILES+r'([^\r\n]+)\r?$',data)
    want=[f'LAUNCH PID={pid}',*[f'VISIBLE PID={pid} REV={i+1} DIGEST={d}' for i,d in enumerate(FILE_DIGESTS)],f'END PID={pid} STATE=EXITED']
    if markers!=want:raise ValueError('Files framebuffer inventory')
    ret=list(re.finditer(r'(?m)^ZEROOS_P3_USER_FILE_RET PID=([1-9][0-9]*) TOKEN=([1-9][0-9]*) RESULT=([0-9]+)\r?$',part))
    dma=list(re.finditer(r'(?m)^ZEROOS_P3_CACHE_DMA_CMDS: ([0-9]+)\r?$',part))
    visible=list(re.finditer(r'(?m)^'+FILES+r'VISIBLE [^\r\n]+\r?$',part))
    if len(ret)!=7 or [int(m[3]) for m in ret]!=[2**64-38,1,8,1,1,1,1] or any(m[1]!=pid for m in ret):raise ValueError('Files syscall results')
    if not all(int(a[2])<int(b[2]) for a,b in zip(ret,ret[1:])):raise ValueError('Files token sequence')
    if len(dma)!=6 or any(int(m[1])<=0 for m in dma):raise ValueError('Files DMA inventory')
    for i in range(6):
        before=ret[0].start() if i==0 else visible[i-1].start()
        if not before<dma[i].start()<ret[i+1].start()<visible[i].start():raise ValueError('Files read/visible order')
    exited=re.findall(r'(?m)^TASK ELF EXIT: '+pid+r' STATUS: ([0-9]+)\r?$',part)
    reap=list(re.finditer(r'(?m)^ZEROOS_P3_USER_FILE_REAP PID='+pid+r' HANDLES=0\r?$',part))
    if exited!=['0'] or len(reap)!=1 or not visible[-1].start()<part.index('TASK ELF EXIT: '+pid)<reap[0].start():raise ValueError('Files exit/reclaim')

def files_static():
    # The fixture contains actual entries and binary data at these paths.
    import gzip, struct
    disk=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes())
    u32=lambda o:struct.unpack_from('<I',disk,o)[0]
    u64=lambda o:struct.unpack_from('<Q',disk,o)[0]
    part=u64(u64(512+72)*512+4*128+32)*512
    bs=1024<<u32(part+1024+24); table=part+u32(part+bs+8)*bs
    inode=lambda n:table+(n-1)*128
    def entries(n):
        at=part+u32(inode(n)+40)*bs;end=at+bs;out=[]
        while at<end:
            ino,rec,size,kind=struct.unpack_from('<IHBB',disk,at)
            name=disk[at+8:at+8+size]
            if ino and name not in (b'.',b'..'):out.append((name,ino,kind))
            at+=rec
        return out
    root=entries(2)
    assert root[:3]==[(b'hello.bin',11,1),(b'indirect.bin',33,1),(b'games',12,2)]
    assert entries(12)[0]==(b'data',13,2)
    at=part+u32(inode(11)+40)*bs
    assert disk[at:at+8].hex()=='13385d82a7ccf116'
    with tempfile.TemporaryDirectory() as td:
        obj=Path(td)/'files.o';raw=Path(td)/'files.bin'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(ROOT/'apps/alpha_files.S'),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(raw)],check=True)
        assert raw.read_bytes()==(ROOT/'apps/alpha_files.bin').read_bytes()
        assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(obj)],text=True)
        # Execute the real client instructions against an independent ABI
        # stand-in on Linux x86-64; no kernel/VM success is inferred.
        import platform
        if sys.platform=='linux' and platform.machine()=='x86_64':
            harness=Path(td)/'files-harness'
            subprocess.run(['clang','-O2','-Wall','-Wextra','-Werror',str(ROOT/'tests/check_alpha_files_native.c'),'-o',str(harness)],check=True)
            for denied in ('0','1'):
                subprocess.run([str(harness),str(raw),denied],check=True,timeout=10)
            print('PASS: native Files instructions with admitted/denied mock ABI (not ZeroOS)')
        else:print('SKIP: native Files host harness requires Linux x86-64')
    g=(ROOT/'src/user_surface.rs').read_text();u=(ROOT/'src/user.rs').read_text();a=(ROOT/'src/alpha.rs').read_text();q=(ROOT/'qmp-input.ps1').read_text();h=(ROOT/'smoke.ps1').read_text()
    assert 'if role==4{t.file_probe=true;}' in g and 'spawn_runtime_elf(frames,&FILES)!=Some(24006)' in g
    assert 'if !matches!(op,0|1|3|4|5|6) {return -38;}' in u
    assert 'ZEROOS_P6_FILES_VISIBLE PID=' in a and 'self.text_visible(f,a,cells)' in a
    assert '$legacyData=$legacyData.Substring(0,$files[0].Index)' in h
    assert all(f'REV={i+1} DIGEST={d}' in q for i,d in enumerate(FILE_DIGESTS))
    pid=42;seq=[FILES+f'LAUNCH PID={pid}',f'ZEROOS_P3_USER_FILE_RET PID={pid} TOKEN=1 RESULT={2**64-38}']
    for i,d in enumerate(FILE_DIGESTS):seq.extend(['ZEROOS_P3_CACHE_DMA_CMDS: 71',f'ZEROOS_P3_USER_FILE_RET PID={pid} TOKEN={i+2} RESULT={8 if i==1 else 1}',FILES+f'VISIBLE PID={pid} REV={i+1} DIGEST={d}'])
    seq.extend([f'TASK ELF EXIT: {pid} STATUS: 0',f'ZEROOS_P3_USER_FILE_REAP PID={pid} HANDLES=0',FILES+f'END PID={pid} STATE=EXITED',PREFIX+'SESSION_CLEAN'])
    evidence='\n'.join(seq)+'\n';validate_files(evidence)
    bad=[evidence.replace('RESULT=8','RESULT=7'),evidence.replace('HANDLES=0','HANDLES=1'),evidence.replace('TOKEN=2','TOKEN=1'),evidence.replace('DMA_CMDS: 71','DMA_CMDS: 0',1),evidence.replace('STATE=EXITED','STATE=FAULTED'),evidence.replace(f'DIGEST={FILE_DIGESTS[0]}','DIGEST=0',1)]
    for case in bad:
        try:validate_files(case)
        except ValueError:continue
        raise AssertionError('malformed Files evidence accepted')
    print('PASS: independently rebuilt native Files client, actual ext2 fixture, 6 ordered reads and 6 negative parser cases (static only)')

def static():
    with tempfile.TemporaryDirectory() as td:
        for name,color in zip('abc',COLORS):
            obj=Path(td)/'app.o';raw=Path(td)/'app.bin'
            subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',f'-Wa,-defsym,COLOR={color}',str(ROOT/'apps/alpha_client.S'),'-o',str(obj)],check=True)
            subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(raw)],check=True)
            assert raw.read_bytes()==(ROOT/f'apps/alpha_{name}.bin').read_bytes() and len(raw.read_bytes())==308
            assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(obj)],text=True)
        obj=Path(td)/'note.o';raw=Path(td)/'note.bin'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(ROOT/'apps/alpha_note.S'),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(raw)],check=True)
        assert raw.read_bytes()==(ROOT/'apps/alpha_note.bin').read_bytes() and len(raw.read_bytes())==492
        assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(obj)],text=True)
    u=(ROOT/'src/user.rs').read_text();g=(ROOT/'src/user_surface.rs').read_text();a=(ROOT/'src/alpha.rs').read_text();t=(ROOT/'src/terminal.rs').read_text()
    assert 'Some(Block::Gui(lease.generation))' in u and 'self.service_gui()' in u and 't.surface=None' in u
    assert 't.process.uid==abi::UID_GUEST && t.surface.is_some()' in u and 'self.surface.is_some(){return false;}' in u
    assert 'file_stack_alias(space,ptr,len)' in g and 'file_stack_alias(space,buffer,count)' in g and 'self.pixels=next' in g
    assert g.index('if *pixel>0xffffff')<g.index('self.pixels=next')
    assert 'if self.len==0{return None;}' in g and 'self.revision.checked_add(1)' in g and 'observed!=9' in g
    assert 'self.reap_for(frames,Some(24001))' in g and 'frames.audit_allocated()!=Some(allocated)' in g
    assert 'self.focused()' in a and 'tasks.gui_event(a.pid' in a and 'f.clipped(a.body())' in a and 'f.rgb_at(x,y)' in a
    assert 'a.needs_poll(&tasks)' in t and 'if alpha_discard' in t and 'alpha.take().unwrap().stop' in t
    host=(ROOT/'smoke.ps1').read_text(); ci=(ROOT/'.github/workflows/ci.yml').read_text();q=(ROOT/'qmp-input.ps1').read_text()
    assert '& python tests/check_alpha.py $log' in host and '$packageTraceOk -and $alphaTraceOk' in host
    assert 'python3 tests/check_alpha.py | tee' in ci and '& python tests/check_alpha.py "$matrix/$profile.serial.log"' in ci
    normal_q=q[q.index("if ($NormalOnly)"): ]
    assert normal_q.index("Wait-Guest 'ZEROOS_P6_ALPHA_THREE_VISIBLE'")<normal_q.index("Wait-Guest 'ZEROOS_P6_ALPHA_CLIENT_END SLOT=1 STATE=FAULTED'")<normal_q.index("Wait-Guest 'ZEROOS_P6_ALPHA_PRESENT SLOT=2 REV=2'")<normal_q.index("Wait-Guest 'ZEROOS_P6_ALPHA_PROMPT_READY'")
    for w,h in [(640,480),(800,600),(1024,768),(1280,720)]:
        rects=[(24+i*(w-48-192)//2,80+i*24) for i in range(3)]
        assert all(x>=0 and x+192<=w and y+168<=h-50 for x,y in rects)
        assert all(rects[i][0]+192<=rects[i+1][0] for i in range(2))
    seq=[x.replace('*','42') for x in expected([1,2,3])];seq.insert(-4,'TASK ELF EXIT: 3 STATUS: 0')
    data='BOOT_MODE_NORMAL\n'+'\n'.join(x if x.startswith('TASK') else PREFIX+x for x in seq)+'\npkg bad\n'
    validate(data)
    bad=[data.replace('PID=2','PID=1'),data.replace('REV=2','REV=3',1),data.replace('STATE=FAULTED','STATE=EXITED'),data.replace('STATUS: 0','STATUS: 1'),data.replace(PREFIX+'SESSION_CLEAN','MISSING'),data.replace('US=42','US=-1',1),data.replace(f'RGB={COLORS[0]^120}','RGB=0'),data+PREFIX+'RETURN\n']
    for x in bad:
        try:validate(x)
        except ValueError:continue
        raise AssertionError('malformed Alpha trace accepted')
    note=(ROOT/'apps/alpha_note.S').read_text();k=(ROOT/'src/keyboard.rs').read_text()
    assert 'GUI_TEXT if count==TEXT_CELLS as u64 && self.text.is_some()' in g and 'Surface::new(role>=3)' in g
    assert 'self.text.is_none()' in g and g.index('if !(32..=126).contains(b)')<g.index('self.text=Some(next)')
    assert 'cmp rax,-38' in note and 'cmp rax,-14' in note and 'cmp rax,-22' in note
    assert 'self.text_visible(f,a,cells)' in a and 'crate::screen::glyph(b)' in a and 'f.rgb_at(x,y)' in a
    assert 'self.menu=Some(Menu::new())' in a and 'm.first()' in a and 'self.note_restored(f,tasks)' in a
    assert 'if self.windows[NOTE].is_some()' in a and 'self.ask_discard(f,tasks)' in a and 'if !tasks.cancel(a.pid)' in a
    assert 'self.spawn_runtime_elf(frames,&NOTE)!=Some(24005)' in g and 's.text()==Some(&blank)' in g and 'self.reap_for(frames,Some(24004))' in g
    assert '0x0f => 9' in k and 'Drag::Resize(i)' in a and 'self.windows[..3]' in a
    assert 'a.key(f,&mut tasks,frames,byte)' in t and 'a.pointer(f,&mut tasks,frames,' in t
    for w,h in [(640,480),(800,600),(1024,768),(1280,720)]:
        mh=min(h-50-12-56,410);assert 24+400<=w and h-50-12-mh>=56 and mh>=330
        for x,y in [(0,56),(w-192,h-50-168),(w//2,h//2)]:
            for ww,hh in [(192,168),(288,216),(w,h)]:
                ww=min(max(ww,192),w);hh=min(max(hh,168),h-50-56)
                xx=min(x,w-ww);yy=min(max(y,56),h-50-hh)
                assert xx+ww<=w and yy+hh<=h-50 and yy>=56
    dseq=desktop_expected(10,11)
    desktop_data=data.replace(PREFIX+'SESSION_CLEAN','\n'.join(DESKTOP+x for x in dseq)+'\n'+PREFIX+'SESSION_CLEAN')
    validate_desktop(desktop_data)
    mutations=[desktop_data.replace('LAUNCH SLOT=3 PID=11','LAUNCH SLOT=3 PID=10'),desktop_data.replace('LAUNCH SLOT=3 PID=10','LAUNCH SLOT=3 PID=1'),desktop_data.replace('STATE=CANCELLED','STATE=EXITED',1),desktop_data.replace('W=288 H=216','W=192 H=168'),desktop_data.replace('KEEP_NOTE','DISCARD_NOTE'),desktop_data.replace('REV=8 DIGEST=','REV=9 DIGEST=',1),desktop_data.replace(f'DIGEST={digest(b"abd")}', 'DIGEST=0',1),desktop_data.replace('MENU_CLOSED','MENU_OPEN',1),desktop_data.replace('ACTIVATE SLOT=3 PID=10','LAUNCH SLOT=3 PID=12'),desktop_data.replace(DESKTOP+'NOTE_RESTORED','MISSING_RESTORED',1)]
    for x in mutations:
        try:validate_desktop(x)
        except ValueError:continue
        raise AssertionError('malformed desktop trace accepted')
    print('PASS: independently rebuilt four clients, legacy Alpha contracts, launcher/resize/text and 18 negative parser cases (static only)')

if __name__=='__main__':
    if len(sys.argv)==2:
        try:
            data=Path(sys.argv[1]).read_text(encoding='utf-8-sig');validate(data);validate_desktop(data,files=True);validate_files(data)
        except (ValueError,OSError) as exc:sys.exit(f'FAIL: Alpha trace: {exc}')
        print('PASS: normal Alpha live client/visible/fault/cleanup trace')
    else:static();files_static()
