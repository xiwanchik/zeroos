"""Independent namespace endpoint and native GUI trace oracle; not VM emulation."""
from pathlib import Path
import gzip, hashlib, json, re, struct, subprocess, sys, tempfile, shutil, zlib
from check_desktop_document import BASE, BS, MARKER, sha
ROOT=Path(__file__).resolve().parents[1]
PIN=ROOT/'tests/desktop-files-expected.json'
PREFIX='ZEROOS_P6_FILES_'
# Each command/result pair is independently specified, including scope, duplicate,
# ENOSPC and missing-source failures. All four positive namespace operations.
WRITE=[('d hello.bin',-22,'INVALID'),('c user-a hello',0,'OK'),('c user-a again',-95,'REFUSED'),('p user-a user-b',0,'OK'),('c user-z extra',-28,'NO SPACE'),('r user-b user-c',0,'OK'),('d user-a',0,'OK'),('o user-a',-2,'NOT FOUND'),('l 0',6,'user-c'),('o user-c',5,'hello')]
READ=[('l 0',6,'user-c'),('o user-c',5,'hello'),('o user-a',-2,'NOT FOUND'),('l 1',0,'EMPTY')]

def endpoints(base):
    p=json.loads((ROOT/'tests/p03-baseline.json').read_text())['fixtures']['nvme-ext2-test.img']
    assert len(base)==74727936 and sha(base)==p
    img=bytearray(base);assert not any(img[MARKER:MARKER+512]);img[MARKER:MARKER+512]=b'ZEROOS DESKTOP FILES V1'.ljust(512,b'\0');initial=bytes(img)
    u16=lambda at:struct.unpack_from('<H',img,at)[0]
    u32=lambda at:struct.unpack_from('<I',img,at)[0]
    def p16(at,x):struct.pack_into('<H',img,at,x)
    def p32(at,x):struct.pack_into('<I',img,at,x)
    root=BASE+5*BS;ib=BASE+3*BS;bb=BASE+130*BS
    assert u32(root+64)==12 and u16(root+68)==4032 and img[root+72:root+77]==b'games'
    assert u32(BASE+1024+12)==2 and u32(BASE+1024+16)==45
    assert not any(img[BASE+254*BS:BASE+256*BS])
    def allocation(ino,block,delta):
        for sb in (BASE+1024,BASE+128*BS):
            p32(sb+12,u32(sb+12)-delta);p32(sb+16,u32(sb+16)-delta)
        for gd in (BASE+BS,BASE+129*BS):
            p16(gd+14,u16(gd+14)-delta);p16(gd+32+12,u16(gd+32+12)-delta)
        for at,bit in ((ib,ino-1),(bb,block-128)):
            assert bool(img[at+bit//8]&(1<<(bit%8)))==(delta<0)
            img[at+bit//8]^=1<<(bit%8)
    def entry(at,n,ino,name):
        img[at:at+n]=bytes(n);struct.pack_into('<IHBB',img,at,ino,n,len(name),1);img[at+8:at+8+len(name)]=name
    def create(ino,block,previous,at,name):
        allocation(ino,block,1);pos=BASE+4*BS+(ino-1)*128;assert not any(img[pos:pos+128]);p16(pos,0x81a4);p32(pos+4,5)
        for k in (8,12,16):p32(pos+k,1700000000)
        p16(pos+26,1);p32(pos+28,8);p32(pos+40,block)
        img[BASE+block*BS:BASE+(block+1)*BS]=b'hello'.ljust(BS,b'\0')
        p16(previous+4,at-previous);entry(at,root+BS-at,ino,name)
    def crc():return zlib.crc32(img[BASE:BASE+256*BS])
    crcs=[crc()]
    create(14,254,root+64,root+80,b'user-a');crcs.append(crc());a=bytes(img)
    create(15,255,root+80,root+96,b'user-b');crcs.append(crc());b=bytes(img)
    entry(root+96,root+BS-(root+96),15,b'user-c');crcs.append(crc());c=bytes(img)
    # unlink clears inode and dir entry but does NOT erase freed data block.
    img[root+80:root+96]=bytes(16);p16(root+68,32);allocation(14,254,-1)
    pos=BASE+4*BS+13*128;img[pos:pos+128]=bytes(128);crcs.append(crc())
    final=bytes(img)
    return initial,final,crcs,[a,b,c]

def record_counts(a,b,mid):
    states=[a,*mid,b]
    return [sum(x[i:i+512]!=y[i:i+512] for i in range(BASE,BASE+256*BS,512)) for x,y in zip(states,states[1:])]

def cells(line,status):
    return b''.join(x.encode().ljust(32,b' ') for x in ('FILES / USER DATA','C CREATE P COPY R RENAME','D DELETE O OPEN L LIST',line,status,'USER-...  ENTER  Q EXIT'))
def digest(line,status):
    h=0xcbf29ce484222325
    for b in cells(line,status):h=((h^b)*0x100000001b3)&((1<<64)-1)
    return h

def states(phase):
    cmds=WRITE if phase=='write' else READ
    visible=[digest('','READY')];results=[];status='READY'
    for cmd,ret,new_status in cmds:
        for i in range(1,len(cmd)+1):visible.append(digest(cmd[:i],status))
        status=new_status;visible.append(digest('',status));results.append(len(visible))
    visible.append(digest('q',status))
    return visible,results

def validate(data,phase):
    if phase not in ('write','read'):raise ValueError('phase')
    def rows(p):return list(re.finditer(r'(?m)^'+p+r'\r?$',data))
    def one(p):
        found=rows(p)
        if len(found)!=1:raise ValueError('missing/duplicate '+p)
        return found[0].start()
    if re.search(r'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|DESKTOP LAUNCH REFUSED|ALPHA INPUT QUEUE FULL',data):raise ValueError('guest failure')
    mode=one('BOOT_MODE_NORMAL');ready=one('ZEROOS_KERNEL_READY');cap=one(PREFIX+'DATA_MODE')
    launch=rows(PREFIX+r'LAUNCH PID=([1-9][0-9]*)')
    if len(launch)!=1 or not mode<ready<cap<launch[0].start():raise ValueError('launch')
    pid=launch[0][1];expected,revisions=states(phase);cmds=WRITE if phase=='write' else READ
    vis=rows(PREFIX+r'VISIBLE PID=([1-9][0-9]*) REV=([0-9]+) DIGEST=([0-9]+)')
    if [(m[1],int(m[2]),int(m[3])) for m in vis]!=[(pid,i+1,d) for i,d in enumerate(expected)]:raise ValueError('framebuffer evidence')
    ret=rows(PREFIX+r'DATA_RET PID=([1-9][0-9]*) TOKEN=([1-9][0-9]*) RESULT=([0-9]+)')
    if [int(m[3]) for m in ret]!=[(-22)%(1<<64)]+[v%(1<<64) for _,v,_ in cmds] or any(m[1]!=pid for m in ret):raise ValueError('syscall result')
    if not launch[0].start()<ret[0].start()<vis[0].start() or not all(int(a[2])<int(b[2]) for a,b in zip(ret,ret[1:])):raise ValueError('token order')
    commits=rows(r'ZEROOS_P3_WORKSPACE_USER_ENDPOINT OLD=([0-9]+) NEW=([0-9]+)');complete=rows(r'ZEROOS_P3_WORKSPACE_USER_COMMITTED RECORDS=([1-9][0-9]*)');verify=rows(PREFIX+'MUTATION_VERIFIED')
    pin=json.loads(PIN.read_text());pins=pin['crc_chain'];want=list(zip(pins,pins[1:])) if phase=='write' else []
    counts=pin['record_counts'] if phase=='write' else []
    staged=rows(r'ZEROOS_P3_WORKSPACE_USER_STAGED OPS=1 RECORDS=([1-9][0-9]*)')
    if [(int(m[1]),int(m[2])) for m in commits]!=want or [int(m[1]) for m in complete]!=counts or [int(m[1]) for m in staged]!=counts or len(verify)!=len(want):raise ValueError('journal endpoints')
    dma=rows(r'ZEROOS_P3_WORKSPACE_DMA: ([1-9][0-9]*)');stop=rows('ZEROOS_P3_WORKSPACE_STOP_OK')
    if len(dma)!=sum(v!=-22 for _,v,_ in cmds) or len(stop)!=len(dma):raise ValueError('transport inventory')
    j=0;k=0
    for i,((cmd,v,_),rev) in enumerate(zip(cmds,revisions)):
        if not vis[rev-2].start()<ret[i+1].start()<vis[rev-1].start():raise ValueError('input/result order')
        if v!=-22:
            if not vis[rev-2].start()<dma[k].start()<stop[k].start()<ret[i+1].start():raise ValueError('transport order')
            if cmd[0] in 'cprd' and v==0:
                if not vis[rev-2].start()<staged[j].start()<commits[j].start()<complete[j].start()<verify[j].start()<dma[k].start():raise ValueError('commit order')
                j+=1
            k+=1
    exit=one(r'TASK ELF EXIT: '+pid+' STATUS: 0');reap=one(r'ZEROOS_P3_USER_FILE_REAP PID='+pid+' HANDLES=0');end=one(PREFIX+'END PID='+pid+' STATE=EXITED')
    if not vis[-1].start()<exit<reap<end<one('ZEROOS_P6_ALPHA_SESSION_CLEAN')<one('ZEROOS_P6_ALPHA_RETURN')<one('ZEROOS_P6_ALPHA_PROMPT_READY'):raise ValueError('reclaim')

def trace_self_test():
    rejected=0
    pin=json.loads(PIN.read_text());pins=pin['crc_chain'];counts=pin['record_counts']
    for phase,cmds in [('write',WRITE),('read',READ)]:
        expected,revs=states(phase);seq=['BOOT_MODE_NORMAL','ZEROOS_KERNEL_READY',PREFIX+'DATA_MODE',PREFIX+'LAUNCH PID=42'];token=1;j=0
        seq.append(PREFIX+f'DATA_RET PID=42 TOKEN={token} RESULT={2**64-22}')
        for rev,d in enumerate(expected,1):
            if rev in revs:
                i=revs.index(rev);cmd,result,_=cmds[i]
                if cmd[0] in 'cprd' and result==0:
                    seq.extend([f'ZEROOS_P3_WORKSPACE_USER_STAGED OPS=1 RECORDS={counts[j]}',f'ZEROOS_P3_WORKSPACE_USER_ENDPOINT OLD={pins[j]} NEW={pins[j+1]}',f'ZEROOS_P3_WORKSPACE_USER_COMMITTED RECORDS={counts[j]}',PREFIX+'MUTATION_VERIFIED']);j+=1
                if result!=-22:seq.extend(['ZEROOS_P3_WORKSPACE_DMA: 123','ZEROOS_P3_WORKSPACE_STOP_OK'])
                token+=1;seq.append(PREFIX+f'DATA_RET PID=42 TOKEN={token} RESULT={result%(1<<64)}')
            seq.append(PREFIX+f'VISIBLE PID=42 REV={rev} DIGEST={d}')
        seq.extend(['TASK ELF EXIT: 42 STATUS: 0','ZEROOS_P3_USER_FILE_REAP PID=42 HANDLES=0',PREFIX+'END PID=42 STATE=EXITED','ZEROOS_P6_ALPHA_SESSION_CLEAN','ZEROOS_P6_ALPHA_RETURN','ZEROOS_P6_ALPHA_PROMPT_READY'])
        data='\n'.join(seq)+'\n';validate(data,phase)
        variants=[data.replace('TOKEN=2 ','TOKEN=1 ',1),data.replace('RESULT='+str(2**64-22),'RESULT=0',1),data.replace('DIGEST='+str(expected[0]),'DIGEST=0',1),data.replace('REV=2 ','REV=3 ',1),data.replace('HANDLES=0','HANDLES=1'),data.replace('STATE=EXITED','STATE=FAULTED'),data.replace('STATUS: 0','STATUS: 1'),data.replace(PREFIX+'DATA_MODE','MISSING_MODE'),data.replace('ZEROOS_P3_WORKSPACE_STOP_OK','MISSING_STOP',1),data.replace('ZEROOS_P3_WORKSPACE_DMA: 123','ZEROOS_P3_WORKSPACE_DMA: 0',1)]
        if phase=='write':variants.extend([data.replace('OLD='+str(pins[0]),'OLD=0',1),data.replace(PREFIX+'MUTATION_VERIFIED','MISSING_COMMIT',1),data.replace('RECORDS='+str(counts[0]),'RECORDS=0',1)])
        else:variants.append(data+PREFIX+'MUTATION_VERIFIED\n')
        for bad in variants:
            try:validate(bad,phase)
            except ValueError:rejected+=1
            else:raise AssertionError('malformed namespace evidence accepted')
    print(f'PASS: 2 synthetic namespace traces and {rejected} negative trace cases (not VM)')

def static():
    base=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes());a,b,crcs,mid=endpoints(base)
    pins=json.loads(PIN.read_text());assert pins==dict(base=sha(base),initial=sha(a),final=sha(b),bytes=len(a),crc_chain=crcs,record_counts=record_counts(a,b,mid))
    with tempfile.TemporaryDirectory() as td:
        td=Path(td);obj=td/'app.o';raw=td/'app.bin'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(ROOT/'apps/alpha_file_data.S'),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(raw)],check=True)
        assert raw.read_bytes()==(ROOT/'apps/alpha_file_data.bin').read_bytes() and 'There are no relocations' in subprocess.check_output(['readelf','-r',str(obj)],text=True)
        if shutil.which('e2fsck'):
            for i,image in enumerate([a,*mid,b]):
                part=td/f'part{i}.img';part.write_bytes(image[BASE:BASE+256*BS]);subprocess.run(['e2fsck','-fn',str(part)],check=True)
        else:print('SKIP local e2fsck (required in Linux CI)')
        if sys.platform=='linux':
            # C harness receives independently specified commands, results and exact screen digests.
            for phase,cmds in [('write',WRITE),('read',READ)]:
                visible,_=states(phase);keys=''.join(c+'\n' for c,_,_ in cmds)+'q\n'
                h=td/'case.h';h.write_text('static const char keys[]='+json.dumps(keys)+';\nstatic const char *commands[]={'+','.join(json.dumps(c) for c,_,_ in cmds)+'};\nstatic const int results[]={'+','.join(str(r) for _,r,_ in cmds)+'};\nstatic const char *statuses[]={'+','.join(json.dumps(s) for _,_,s in cmds)+'};\nstatic const uint64_t digests[]={'+','.join(str(v)+'ULL' for v in visible)+'};\n')
                exe=td/'harness';subprocess.run(['clang','-O2','-Wall','-Wextra','-Werror','-I',str(td),str(ROOT/'tests/check_desktop_files_native.c'),'-o',str(exe)],check=True)
                for denied in ('0','1'):subprocess.run([str(exe),str(raw),denied],check=True,timeout=10)
    j=(ROOT/'src/ext2_journal.rs').read_text();u=(ROOT/'src/user.rs').read_text();v=(ROOT/'src/vfs.rs').read_text();s=(ROOT/'src/user_surface.rs').read_text();t=(ROOT/'src/terminal.rs').read_text()
    assert 'ZEROOS DESKTOP FILES V1' in j and 'virgin(&mut volume)?;' in j.split('fn desktop_files<',1)[1] and 'workspace_commit(disk,core::iter::once(op))' in j
    assert 'if word(0)!=27{return -38;}' in u and 'raw[16+n as usize..].iter().any' in u and 'C::parse(&raw[16..16+n as usize])' in u
    assert 'name.starts_with("user-")' in v and 'valid_relative(name)' in v and 'surface.namespace=true' in s and 'cmd==Command::AlphaFiles' in t
    assert 'spawn_runtime_elf(frames,&FILE_DATA)' in s
    q=(ROOT/'qmp-input.ps1').read_text();host=(ROOT/'desktop-persistence.ps1').read_text();smoke=(ROOT/'smoke.ps1').read_text();ci=(ROOT/'.github/workflows/ci.yml').read_text()
    assert all("'"+cmd+"'" in q for cmd,_,_ in WRITE+READ)
    assert 'Wait-Guest "REV=$revision DIGEST="' in q and '--trace $log $phase' in host and 'tests/check_desktop_files.py --build $base $private' in host
    assert 'Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout files' in smoke and 'desktop_files=1/1' in ci and 'Desktop Files aggregate trace failed' in ci
    trace_self_test()
    print('PASS: independent five-state ext2 oracle, native client rebuild and admitted/denied host instruction tests (not VM)')

if __name__=='__main__':
    if len(sys.argv)==4 and sys.argv[1]=='--build':
        a,b,_,_=endpoints(Path(sys.argv[2]).read_bytes());p=json.loads(PIN.read_text());assert sha(a)==p['initial'] and sha(b)==p['final']
        with Path(sys.argv[3]).open('xb') as f:f.write(a)
    elif len(sys.argv)==4 and sys.argv[1]=='--trace':validate(Path(sys.argv[2]).read_text(encoding='utf-8-sig'),sys.argv[3]);print('PASS: real desktop namespace trace',sys.argv[3])
    elif len(sys.argv)==1:static()
    else:sys.exit('invalid arguments')
