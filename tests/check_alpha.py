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

def validate_desktop(data):
    if 'DESKTOP LAUNCH REFUSED' in data: raise ValueError('desktop launch refused')
    rows=re.findall(r'(?m)^'+DESKTOP+r'([^\r\n]+)\r?$',data)
    launched=[re.fullmatch(r'LAUNCH SLOT=3 PID=([1-9][0-9]*)',s) for s in rows if s.startswith('LAUNCH ')]
    if len(launched)!=2 or not all(launched):raise ValueError('two independent note admissions required')
    p,q=(int(m[1]) for m in launched)
    probes={int(x) for x in re.findall(r'(?m)^'+PREFIX+r'CLIENT SLOT=[0-2] PID=([1-9][0-9]*)\r?$',data)}
    if p==q or p in probes or q in probes:raise ValueError('desktop PID reuse')
    want=desktop_expected(p,q)
    if rows!=want:raise ValueError(f'desktop trace mismatch: {next(((i,a,b) for i,(a,b) in enumerate(zip(rows,want)) if a!=b),(len(rows),len(want)))}')
    if not data.index(PREFIX+'CLIENT_END SLOT=2 STATE=EXITED')<data.index(DESKTOP+'MENU_OPEN')<data.rindex(DESKTOP+f'NOTE_END PID={q} STATE=CANCELLED')<data.index(PREFIX+'SESSION_CLEAN'):raise ValueError('desktop phase or reclaim order')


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
    assert q.index("Wait-Guest 'ZEROOS_P6_ALPHA_THREE_VISIBLE'")<q.index("Wait-Guest 'ZEROOS_P6_ALPHA_CLIENT_END SLOT=1 STATE=FAULTED'")<q.index("Wait-Guest 'ZEROOS_P6_ALPHA_PRESENT SLOT=2 REV=2'")<q.index("Wait-Guest 'ZEROOS_P6_ALPHA_PROMPT_READY'")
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
    assert 'GUI_TEXT if count==TEXT_CELLS as u64 && self.text.is_some()' in g and 'Surface::new(role==3)' in g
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
            data=Path(sys.argv[1]).read_text(encoding='utf-8-sig');validate(data);validate_desktop(data)
        except (ValueError,OSError) as exc:sys.exit(f'FAIL: Alpha trace: {exc}')
        print('PASS: normal Alpha live client/visible/fault/cleanup trace')
    else:static()
