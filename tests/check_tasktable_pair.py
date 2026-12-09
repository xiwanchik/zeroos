"""Independent fixture build, source/handshake checks, and optional actual UART gate.
Without --logs this is static/model evidence only; it does not execute ZeroOS.
"""
from pathlib import Path
import argparse, os, re, struct, subprocess, tempfile

ROOT=Path(__file__).resolve().parents[1]
EVENTS=(('AP_POST',0),('AP_PROGRESS_BEFORE',44),('BSP_PROGRESS_BEFORE',43),
        ('AP_PROGRESS_OVERLAP',45),('BSP_FAULT',6),('BSP_ACK',0),
        ('AP_PROGRESS_AFTER',46),('AP_EXIT',44),('AP_ACK',0),('BSP_RECLAIM',6),('AP_RECLAIM',6))
PATTERN=re.compile(r'^TASKTABLE_AP_EVENT ([A-Z_]+) APIC=(\d+) PID=(\d+) GEN=(\d+) ROOT=(\d+) VALUE=(\d+)$')

def check_uart(raw, expected):
    lines=raw.splitlines()
    assert 'TASKTABLE_C_FAILED' not in raw and 'TASKTABLE_B_FAILED' not in raw
    selected=[(i,x) for i,x in enumerate(lines) if x.startswith('TASKTABLE_AP_EVENT')]
    if not expected:
        assert not selected and 'TASKTABLE_C_BEGIN' not in raw and 'TASKTABLE_C_END' not in raw
        assert 'TASKTABLE_B_BEGIN' not in raw and 'TASKTABLE_B_END' not in raw
        return
    assert lines.count('TASKTABLE_C_BEGIN')==lines.count('TASKTABLE_C_END')==1
    assert lines.count('TASKTABLE_B_END')==1
    assert len(selected)==len(EVENTS)
    assert lines.index('TASKTABLE_B_END')<lines.index('TASKTABLE_C_BEGIN')<selected[0][0]<selected[-1][0]<lines.index('TASKTABLE_C_END')
    identities={}
    for (_,line),(name,value) in zip(selected,EVENTS):
        m=PATTERN.fullmatch(line); assert m and m[1]==name and int(m[6])==value, line
        role='AP' if name.startswith('AP_') else 'BSP'
        identity=tuple(map(int,m.groups()[1:5])); cpu,pid,gen,root=identity
        assert 0<=cpu<256 and pid==(44 if role=='AP' else 43) and gen>0 and root>0 and root%4096==0
        assert identities.setdefault(role,identity)==identity
    ap,bsp=identities['AP'],identities['BSP']
    assert ap[0]!=bsp[0] and ap[3]!=bsp[3] and bsp[2]==ap[2]+1
    oldgen=re.findall(r'^TASKTABLE_B_GENERATION: (\d+)$',raw,re.M)
    oldap=re.findall(r'^TASKTABLE_B_APIC: (\d+)$',raw,re.M)
    oldbsp=re.findall(r'^TASKTABLE_B_BSP_APIC: (\d+)$',raw,re.M)
    assert len(oldgen)==len(oldap)==len(oldbsp)==1
    assert ap[2]>int(oldgen[0]) and ap[0]==int(oldap[0]) and bsp[0]==int(oldbsp[0])

def fixture_and_source():
    with tempfile.TemporaryDirectory() as td:
        payloads=[]
        for role,stop in (('bsp',0xb7),('ap',0x10f)):
            obj=Path(td)/f'{role}.o'; out=Path(td)/f'{role}.elf'
            args=['clang','-c','-target','x86_64-unknown-linux-gnu']
            if role=='ap': args+=['-Wa,-defsym,C_AP=1']
            subprocess.run(args+[str(ROOT/'apps/tasktable_c.S'),'-o',str(obj)],check=True)
            subprocess.run(['ld.lld.exe' if os.name == 'nt' else 'ld.lld','-m','elf_x86_64','-z','max-page-size=4096','-T',str(ROOT/'apps/hello.ld'),str(obj),'-o',str(out)],check=True)
            b=out.read_bytes(); assert b==(ROOT/f'apps/tasktable_c_{role}.elf').read_bytes()
            assert b[:9]==b'\x7fELF\x02\x01\x01\x00\x00' and struct.unpack_from('<Q',b,24)[0]==0x400000000000
            assert struct.unpack_from('<H',b,56)[0]==1
            typ,flags,off,va,pa,size,mem,align=struct.unpack_from('<IIQQQQQQ',b,64)
            assert (typ,flags,off,va,pa,align)==(1,5,4096,0x400000000000,0x400000000000,4096)
            assert 0<size==mem<4096 and off+size<=len(b)
            code=b[off:off+size]; payloads.append(code)
            assert code[stop:stop+2]==b'\x0f\x0b' and code.startswith(b'\xb8\x27\x00\x00\x00\xcd\x80')
            assert code.count(b'\xb8\x01\x5a\x00\x00')==(4 if role=='ap' else 2)
            assert code.count(b'\xb8\x00\x5b\x00\x00')==5
            assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(out)],text=True)
        assert payloads[0]!=payloads[1] and payloads[1][0x10d:0x10f]==b'\xcd\x80'
    p=(ROOT/'src/tasktable_pair.rs').read_text(); u=(ROOT/'src/user.rs').read_text(); a=(ROOT/'src/ap_ring3.rs').read_text(); t=(ROOT/'src/terminal.rs').read_text()
    assert 'self.spawn_elf(frames,BSP_ELF)' in p and 'self.spawn_elf(frames,AP_ELF)' in p
    assert p.index('ap.owner=Some(ap_lease)')<p.index('SPEC).write(Some(spec))')<p.index('crate::smp::post_elf(job)')
    assert 'bsp.process.space.pages.iter().any(|p|*p==0 || ap.process.space.pages.contains(p))' in p
    assert 'word(spec.ap_stack,24)==spec.ap.pid+1 => advance(2,3)' in p
    assert '1=>advance(1,2), 2=>wait_phase(2,3)' in p
    assert 'if expired(since,rate)' in p and 'if expired(spec.since,spec.rate)' in p
    assert p.index('self.dispatch()!=Some((spec.bsp.pid,"FAULTED"))')<p.index('f[0]!=6')<p.index('event("BSP_ACK"')<p.index('if advance(3,4)!=4')
    assert p.index('consume_elf_ack(spec.ap)')<p.index('ap.owner=None')<p.index('self.reap(frames)!=2')<p.index('event("AP_RECLAIM"')
    assert 'word(spec.ap_stack,32)==spec.ap.pid+2' in p and 'frames.audit_allocated()!=Some(probe.allocated)' in p
    assert 'if number==pair::SYSCALL' in u and 'if ack.pair || ack.key!=key' in u
    assert 'job.pair && number==crate::user::pair::SYSCALL' in a and 'crate::user::pair::ap_finished(job)' in a
    run=a.split('fn run_elf_job',1)[1]
    assert run.index('paging::switch_test_root(old)')<run.index('crate::user::pair::ap_finished(job)')<run.index('ELF_STATE[index].store(if ok {ELF_DONE} else {ELF_FAILED},Ordering::Release)')
    assert t.index('if diagnostic && crate::smp::has_runtime_ap()')<t.index('tasks.poll_ap_elf')<t.index('tasks.start_ap_pair')<t.index('tasks.poll_ap_pair')<t.index('events.pump(ps2,mouse_ready)')
    # Synthetic checker self-tests: these strings are NOT guest evidence.
    prefix='TASKTABLE_B_APIC: 1\nTASKTABLE_B_BSP_APIC: 0\nTASKTABLE_B_GENERATION: 1\nTASKTABLE_B_END\nTASKTABLE_C_BEGIN\n'
    rows=[f'TASKTABLE_AP_EVENT {n} APIC={1 if n.startswith("AP_") else 0} PID={44 if n.startswith("AP_") else 43} GEN={2 if n.startswith("AP_") else 3} ROOT={4096 if n.startswith("AP_") else 8192} VALUE={v}' for n,v in EVENTS]
    good=prefix+'\n'.join(rows)+'\nTASKTABLE_C_END\n'
    check_uart(good,True); check_uart('NORMAL\n',False)
    bad=[good.replace('BSP_FAULT','BSP_FAKE'),good.replace('AP_ACK APIC=1','AP_ACK APIC=0'),good.replace('AP_PROGRESS_AFTER APIC=1 PID=44 GEN=2 ROOT=4096 VALUE=46','AP_PROGRESS_AFTER APIC=1 PID=44 GEN=2 ROOT=4096 VALUE=45'),prefix+'\n'.join(rows[:-1])+'\nTASKTABLE_C_END\n',prefix+'\n'.join(rows[:4]+rows[5:6]+rows[4:5]+rows[6:])+'\nTASKTABLE_C_END\n']
    for raw,expected in [(v,True) for v in bad]+[(good,False),('',True)]:
        try: check_uart(raw,expected)
        except AssertionError: pass
        except IndexError: pass
        else: raise AssertionError('checker accepted invalid synthetic evidence')
    print('PASS: independent pair ELF build, exact fault/exit offsets, source lifetime and UART checker self-tests (static/model)')

def logs_gate(directory,mode):
    profiles=([('ram512-cpu2-normal',False),('ram512-cpu2-fast',True)] if mode=='FAST' else
              [(f'ram{ram}-cpu{cpu}{suffix}',cpu>1 and not suffix) for ram,cpu in ((256,1),(512,2),(2048,4)) for suffix in ('-normal','')])
    for name,expected in profiles:
        check_uart((directory/f'{name}.serial.log').read_text(encoding='utf-8',errors='replace'),expected)
    print(f'PASS: C UART gate {mode}, {len(profiles)} profiles (actual supplied logs)')

if __name__=='__main__':
    parser=argparse.ArgumentParser(); parser.add_argument('--logs',type=Path); parser.add_argument('--mode',choices=('FAST','FULL'))
    args=parser.parse_args()
    if args.logs:
        if not args.mode: parser.error('--logs requires --mode')
        logs_gate(args.logs,args.mode)
    else: fixture_and_source()
