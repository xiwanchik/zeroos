"""Independent desktop document disk oracle, ELF rebuild and live trace validator."""
from pathlib import Path
import gzip, hashlib, json, re, struct, subprocess, sys, tempfile, zlib
ROOT=Path(__file__).resolve().parents[1]
BASE=143872*512; BS=4096; BLOCK=254; OFFSET=BASE+BLOCK*BS; MARKER=111041*512
MARK=b'ZEROOS DESKTOP DATA V1'; SIZE=176
PIN=ROOT/'tests/desktop-document-expected.json'

def sha(raw):return hashlib.sha256(raw).hexdigest().upper()
def payload(text=b'',cursor=0):
    assert 0<=cursor<=160 and len(text)<=cursor and all(32<=b<=126 for b in text)
    return struct.pack('<H',cursor)+text.ljust(160,b' ')
def sector(raw):
    assert len(raw)==162 and int.from_bytes(raw[:2],'little')<=160
    record=b'ZOSDOC01'+raw[:2]+b'\0\0'+raw[2:]
    return (record+struct.pack('<I',zlib.crc32(record))).ljust(512,b'\0')
def decode(raw):
    if len(raw)!=512 or raw[:8]!=b'ZOSDOC01' or any(raw[10:12]) or any(raw[176:]) or struct.unpack_from('<I',raw,172)[0]!=zlib.crc32(raw[:172]):raise ValueError('record format/CRC')
    n=struct.unpack_from('<H',raw,8)[0];cells=raw[12:172]
    if n>160 or any(not 32<=v<=126 for v in cells) or any(v!=32 for v in cells[n:]):raise ValueError('cursor/cells')
    return raw[8:10]+cells

def build(base):
    pin=json.loads((ROOT/'tests/p03-baseline.json').read_text())['fixtures']['nvme-ext2-test.img']
    assert len(base)==74727936 and sha(base)==pin
    img=bytearray(base)
    assert not any(img[MARKER:MARKER+512]) and not any(img[110976*512:111041*512])
    img[MARKER:MARKER+512]=MARK.ljust(512,b'\0')
    # Independently allocate one inode and one block in the pinned ext2 layout.
    # Primary and backup free counts follow the already qualified allocation format.
    u16=lambda at:struct.unpack_from('<H',img,at)[0]
    u32=lambda at:struct.unpack_from('<I',img,at)[0]
    def p16(at,x):struct.pack_into('<H',img,at,x)
    def p32(at,x):struct.pack_into('<I',img,at,x)
    assert [u32(BASE+BS+4*i) for i in range(3)]==[2,3,4]
    assert [u32(BASE+BS+32+4*i) for i in range(3)]==[130,131,132]
    assert u32(BASE+1024+12)==2 and u32(BASE+1024+16)==45
    for sb in (BASE+1024,BASE+128*BS):
        p32(sb+12,1);p32(sb+16,44)
    for gd in (BASE+BS,BASE+129*BS):
        p16(gd+14,18);p16(gd+32+12,1)
    ib=BASE+3*BS;bb=BASE+130*BS
    assert not img[ib+13//8]&(1<<(13%8)) and not img[bb+126//8]&(1<<(126%8))
    img[ib+13//8]|=1<<(13%8);img[bb+126//8]|=1<<(126%8)
    ino=BASE+4*BS+13*128
    assert not any(img[ino:ino+128]) and not any(img[OFFSET:OFFSET+BS])
    p16(ino,0x81a4);p32(ino+4,SIZE)
    for i in (8,12,16):p32(ino+i,1700000000)
    p16(ino+26,1);p32(ino+28,8);p32(ino+40,BLOCK)
    root=BASE+5*BS;last=root+64
    assert u32(last)==12 and u16(last+4)==4032 and img[last+8:last+13]==b'games'
    p16(last+4,16);entry=last+16
    img[entry:root+BS]=bytes(root+BS-entry)
    struct.pack_into('<IHBB',img,entry,14,root+BS-entry,11,1)
    img[entry+8:entry+19]=b'desktop.txt'
    img[OFFSET:OFFSET+512]=sector(payload())
    return bytes(img)

FINAL_TEXT=b'zero'.ljust(32,b' ')+b'os'
FINAL=payload(FINAL_TEXT,34)
def endpoint(base):
    a=build(base);b=bytearray(a);b[OFFSET:OFFSET+512]=sector(FINAL);return a,bytes(b)
def dig(status,text):
    h=0xcbf29ce484222325
    for b in (status+b' F2 SAVE F3 OPEN').ljust(32)+text.ljust(160):h=((h^b)*0x100000001b3)&((1<<64)-1)
    return h
WRITE_STATES=[(b'READY',b''),(b'EDITED',b'z'),(b'EDITED',b'ze'),(b'EDITED',b'zer'),(b'EDITED',b'zero'),(b'SAVED',b'zero'),(b'EDITED',b'zerox'),(b'OPENED',b'zero'),(b'SAVED',b'zero'),(b'EDITED',b'zero'),(b'EDITED',b'zero'.ljust(32,b' ')+b'o'),(b'EDITED',FINAL_TEXT),(b'SAVED',FINAL_TEXT)]
READ_STATES=[(b'READY',FINAL_TEXT)]
def validate(data,phase):
    def rows(p):return list(re.finditer(r'(?m)^'+p+r'\r?$',data))
    def one(p):
        found=rows(p)
        if len(found)!=1:raise ValueError('missing/duplicate '+p)
        return found[0].start()
    if phase not in ('write','read'):raise ValueError('phase')
    if re.search(r'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|DESKTOP LAUNCH REFUSED|ALPHA INPUT QUEUE FULL',data):raise ValueError('guest failure')
    mode=one('BOOT_MODE_NORMAL');ready=one('ZEROOS_KERNEL_READY');doc=one('ZEROOS_P6_DOCUMENT_MODE')
    launch=rows(r'ZEROOS_P6_DESKTOP_LAUNCH SLOT=3 PID=([1-9][0-9]*)')
    if len(launch)!=1 or not mode<ready<doc<launch[0].start():raise ValueError('launch')
    pid=launch[0][1]
    visible=rows(r'ZEROOS_P6_DESKTOP_NOTE_VISIBLE PID=([1-9][0-9]*) REV=([0-9]+) DIGEST=([0-9]+)')
    states=WRITE_STATES if phase=='write' else READ_STATES
    if [(m[1],int(m[2]),int(m[3])) for m in visible]!=[(pid,i+1,dig(*state)) for i,state in enumerate(states)]:raise ValueError('screen digest inventory')
    ret=rows(r'ZEROOS_P6_DOCUMENT_RET PID=([1-9][0-9]*) TOKEN=([1-9][0-9]*) RESULT=([0-9]+)')
    expected=[-22,-14,-22,-38,-22]+[162]*(5 if phase=='write' else 1)
    if [int(m[3]) for m in ret]!=[v%(1<<64) for v in expected] or any(m[1]!=pid for m in ret):raise ValueError('document syscall results')
    if not launch[0].start()<ret[0].start() or not all(int(a[2])<int(b[2]) for a,b in zip(ret,ret[1:])):raise ValueError('token order')
    # First open, actual save, reload, idempotent save, changed save.
    acts=['OPEN_VERIFIED','SAVE_VERIFIED','OPEN_VERIFIED','SAVE_VERIFIED','SAVE_VERIFIED'] if phase=='write' else ['OPEN_VERIFIED']
    revisions=[1,6,8,9,13] if phase=='write' else [1]
    verified=rows(r'ZEROOS_P6_DOCUMENT_(OPEN_VERIFIED|SAVE_VERIFIED)');dma=rows(r'ZEROOS_P6_DOCUMENT_DMA: ([1-9][0-9]*)');stop=rows('ZEROOS_P6_DOCUMENT_STOP_OK')
    if [m[1] for m in verified]!=acts or len(dma)!=len(acts) or len(stop)!=len(acts):raise ValueError('document transport inventory')
    for i,rev in enumerate(revisions):
        before=ret[4].start() if not i else visible[revisions[i-1]-1].start()
        if not before<verified[i].start()<dma[i].start()<stop[i].start()<ret[5+i].start()<visible[rev-1].start():raise ValueError('verified save/open order')
    committed=rows('ZEROOS_P6_DOCUMENT_COMMITTED WRITES=7 FLUSHES=6');unchanged=rows('ZEROOS_P6_DOCUMENT_UNCHANGED')
    if phase=='write':
        if len(committed)!=2 or len(unchanged)!=1 or not visible[4].start()<committed[0].start()<verified[1].start() or not visible[7].start()<unchanged[0].start()<verified[3].start() or not visible[11].start()<committed[1].start()<verified[4].start():raise ValueError('durability accounting')
    elif committed or unchanged:raise ValueError('cold read wrote')
    if rows(r'ZEROOS_P6_DOCUMENT_RECOVERED.*'):raise ValueError('clean pair unexpected recovery')
    end=one(r'ZEROOS_P6_DESKTOP_NOTE_END PID='+pid+' STATE=CANCELLED');reap=one(r'ZEROOS_P3_USER_FILE_REAP PID='+pid+' HANDLES=0')
    if not visible[-1].start()<reap<end<one('ZEROOS_P6_ALPHA_SESSION_CLEAN')<one('ZEROOS_P6_ALPHA_RETURN')<one('ZEROOS_P6_ALPHA_PROMPT_READY'):raise ValueError('reclaim')


def trace_self_test():
    rejected=0
    for phase,states in [('write',WRITE_STATES),('read',READ_STATES)]:
        seq=['BOOT_MODE_NORMAL','ZEROOS_KERNEL_READY','ZEROOS_P6_DOCUMENT_MODE','ZEROOS_P6_DESKTOP_LAUNCH SLOT=3 PID=42'];token=0
        def ret(n):
            nonlocal token
            token+=1;seq.append(f'ZEROOS_P6_DOCUMENT_RET PID=42 TOKEN={token} RESULT={n%(1<<64)}')
        for n in [-22,-14,-22,-38,-22]:ret(n)
        for i,state in enumerate(states,1):
            if i in (1,6,8,9,13):
                if i in (6,13):seq.append('ZEROOS_P6_DOCUMENT_COMMITTED WRITES=7 FLUSHES=6')
                if i==9:seq.append('ZEROOS_P6_DOCUMENT_UNCHANGED')
                seq.extend(['ZEROOS_P6_DOCUMENT_'+('OPEN_VERIFIED' if i in (1,8) else 'SAVE_VERIFIED'),'ZEROOS_P6_DOCUMENT_DMA: 123','ZEROOS_P6_DOCUMENT_STOP_OK']);ret(162)
            seq.append(f'ZEROOS_P6_DESKTOP_NOTE_VISIBLE PID=42 REV={i} DIGEST={dig(*state)}')
        seq.extend(['ZEROOS_P3_USER_FILE_REAP PID=42 HANDLES=0','ZEROOS_P6_DESKTOP_NOTE_END PID=42 STATE=CANCELLED','ZEROOS_P6_ALPHA_SESSION_CLEAN','ZEROOS_P6_ALPHA_RETURN','ZEROOS_P6_ALPHA_PROMPT_READY'])
        data='\n'.join(seq)+'\n';validate(data,phase)
        bad=[data.replace('RESULT=162','RESULT=161',1),data.replace('DMA: 123','DMA: 0',1),data.replace('TOKEN=2 ','TOKEN=1 ',1),data.replace('HANDLES=0','HANDLES=1'),data.replace('STATE=CANCELLED','STATE=FAULTED'),data.replace('DIGEST='+str(dig(*states[0])),'DIGEST=0',1),data+'ZEROOS_P6_DOCUMENT_RECOVERED MASK=0\n',data.replace('ZEROOS_P6_DOCUMENT_STOP_OK','MISSING_STOP',1)]
        if phase=='write':bad.extend([data.replace('WRITES=7','WRITES=6',1),data.replace('ZEROOS_P6_DOCUMENT_UNCHANGED','MISSING_UNCHANGED')])
        else:bad.append(data+'ZEROOS_P6_DOCUMENT_COMMITTED WRITES=7 FLUSHES=6\n')
        for sample in bad:
            try:validate(sample,phase)
            except ValueError:rejected+=1
            else:raise AssertionError('malformed trace accepted')
    print(f'PASS: 2 synthetic cold-pair traces and {rejected} negative trace cases (not VM)')


def static():
    trace_self_test()
    base=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes());a,b=endpoint(base)
    pins=json.loads(PIN.read_text());assert pins=={'base':sha(base),'initial':sha(a),'final':sha(b),'bytes':len(base),'file_lba':OFFSET//512,'marker_lba':MARKER//512}
    assert [i//512 for i in range(0,len(a),512) if a[i:i+512]!=b[i:i+512]]==[OFFSET//512]
    assert decode(a[OFFSET:OFFSET+512])==payload() and decode(b[OFFSET:OFFSET+512])==FINAL
    for pos in (0,8,10,12,171,172,176,511):
        bad=bytearray(b[OFFSET:OFFSET+512]);bad[pos]^=1
        try:decode(bad)
        except ValueError:pass
        else:raise AssertionError('corruption accepted')
    with tempfile.TemporaryDirectory() as td:
        obj=Path(td)/'document.o';raw=Path(td)/'document.bin'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(ROOT/'apps/alpha_document.S'),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(raw)],check=True)
        assert raw.read_bytes()==(ROOT/'apps/alpha_document.bin').read_bytes() and 'There are no relocations' in subprocess.check_output(['readelf','-r',str(obj)],text=True)
        # Host-only instruction harness validates real client behavior.
        if sys.platform=='linux':
            harness=Path(td)/'document-harness';subprocess.run(['clang','-O2','-Wall','-Wextra','-Werror',str(ROOT/'tests/check_desktop_document_native.c'),'-o',str(harness)],check=True)
            for phase in ('write','read','denied','missing'):subprocess.run([str(harness),str(raw),phase],check=True,timeout=10)
        import shutil
        if shutil.which('e2fsck'):
            part=Path(td)/'ext2.img';part.write_bytes(a[BASE:BASE+1048576]);subprocess.run(['e2fsck','-fn',str(part)],check=True)
        else:print('SKIP local e2fsck (required in Linux CI)')
    src=(ROOT/'src/ext2_journal.rs').read_text();nv=(ROOT/'src/nvme.rs').read_text();u=(ROOT/'src/user.rs').read_text()
    assert 'lba==NVME_EXT2_FIRST+DOCUMENT_SECTOR || (GAP..GAP+3).contains(&lba)' in src
    assert src.index('document_journal(&mut v,&h)?;')<src.index('let (_,before)=workspace_inspect(&mut v)?;')<src.index('if recover(&mut v)?!=Some((before,before,1))')
    assert 'if write && !crate::ext2::desktop_document_payload(record)' in nv and 'else if self.write_target==EXT2_DOCUMENT_TARGET' in nv
    assert 'if !matches!(op,25|26){return -38;}' in u and 'dest<source+len && source<dest+DOCUMENT_BYTES as u64' in u
    q=(ROOT/'qmp-input.ps1').read_text();p=(ROOT/'desktop-persistence.ps1').read_text();h=(ROOT/'smoke.ps1').read_text();ci=(ROOT/'.github/workflows/ci.yml').read_text()
    assert all(f'REV={i+1} DIGEST={dig(*state)}' in q for i,state in enumerate(WRITE_STATES))
    assert f'REV=1 DIGEST={dig(*READ_STATES[0])}' in q
    assert '-DesktopPersistence' in p and '--trace $log $phase' in p and 'snapshot=off,file=$private' in p
    assert 'Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout' in h and 'Assert-Report $first \'desktop-document\'' in ci and 'desktop_document=1/1' in ci
    print('PASS: document disk oracle, exact single-sector difference, 8 corruptions rejected, native rebuild and ABI model (not VM)')

if __name__=='__main__':
    if len(sys.argv)==4 and sys.argv[1]=='--build':
        a,b=endpoint(Path(sys.argv[2]).read_bytes());pins=json.loads(PIN.read_text());assert sha(a)==pins['initial'] and sha(b)==pins['final']
        with Path(sys.argv[3]).open('xb') as f:f.write(a)
    elif len(sys.argv)==4 and sys.argv[1]=='--trace':
        validate(Path(sys.argv[2]).read_text(encoding='utf-8-sig'),sys.argv[3]);print('PASS: document live trace',sys.argv[3])
    elif len(sys.argv)==1:static()
    else:sys.exit('invalid arguments')
