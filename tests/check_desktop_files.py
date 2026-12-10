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

def states(phase,commands=None):
    cmds=commands if commands is not None else (WRITE if phase=='write' else READ)
    visible=[digest('','READY')];results=[];status='READY'
    for cmd,ret,new_status in cmds:
        for i in range(1,len(cmd)+1):visible.append(digest(cmd[:i],status))
        status=new_status;visible.append(digest('',status));results.append(len(visible))
    visible.append(digest('q',status))
    return visible,results

def validate(data,phase,cut=None):
    if cut is None and phase not in ('write','read') or cut is not None and (cut not in ('old','new') or phase not in ('recover','reject')):raise ValueError('phase')
    if phase=='reject' and cut!='old':raise ValueError('reject mode')
    def rows(p):return list(re.finditer(r'(?m)^'+p+r'\r?$',data))
    def one(p):
        found=rows(p)
        if len(found)!=1:raise ValueError('missing/duplicate '+p)
        return found[0].start()
    if re.search(r'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|DESKTOP LAUNCH REFUSED|ALPHA INPUT QUEUE FULL',data):raise ValueError('guest failure')
    mode=one('BOOT_MODE_NORMAL');ready=one('ZEROOS_KERNEL_READY');cap=one(PREFIX+'DATA_MODE')
    launch=rows(PREFIX+r'LAUNCH PID=([1-9][0-9]*)')
    if len(launch)!=1 or not mode<ready<cap<launch[0].start():raise ValueError('launch')
    pid=launch[0][1];cmds=cut_commands(phase,cut) if cut else (WRITE if phase=='write' else READ);expected,revisions=states(phase,cmds)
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
    modes=rows(PREFIX+'CUT_MODE');scopes=rows(PREFIX+'RECOVERY_SCOPE_OK');rec=rows(PREFIX+r'RECOVERED BEFORE=[0-9]+ AFTER=[0-9]+ WRITES=[0-9]+ FLUSHES=[0-9]+');rejections=rows(PREFIX+'RECOVERY_REJECT WRITES=0 FLUSHES=0')
    recovery_inventory=rows(PREFIX+r'(?:CUT(?:_MODE)?|RECOVERED|RECOVERY_SCOPE_OK|RECOVERY_REJECT)[^\r\n]*')
    if len(recovery_inventory)!=len(modes)+len(scopes)+len(rec)+len(rejections):raise ValueError('malformed/extra recovery marker')
    if cut is None:
        if modes or scopes or rec or rejections:raise ValueError('unexpected recovery')
    else:
        if len(modes)!=1 or not cap<modes[0].start()<launch[0].start():raise ValueError('cut admission')
        classified=rows('ZEROOS_P3_WORKSPACE_CLASSIFIED');old_audit=rows('ZEROOS_P3_WORKSPACE_OLD_AUDIT_OK');new_audit=rows('ZEROOS_P3_WORKSPACE_NEW_AUDIT_OK')
        if len(classified)!=1 or len(old_audit)!=1 or len(new_audit)!=1:raise ValueError('recovery audit inventory')
        if not vis[revisions[0]-2].start()<classified[0].start()<old_audit[0].start()<new_audit[0].start():raise ValueError('recovery audit order')
        if phase=='recover':
            value='7 AFTER=0 WRITES=22' if cut=='old' else '511 AFTER=511 WRITES=19'
            if len(scopes)!=1 or len(rec)!=1 or rejections or rec[0][0].strip()!=PREFIX+'RECOVERED BEFORE='+value+' FLUSHES=3':raise ValueError('recovery accounting')
            if not new_audit[0].start()<scopes[0].start()<rec[0].start()<dma[0].start():raise ValueError('recovery scope order')
        elif scopes or rec or len(rejections)!=1 or not new_audit[0].start()<rejections[0].start()<dma[0].start():raise ValueError('forgery accepted or not proven rejected')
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

# Independent physical journal oracle for the 1 MiB ext2 partition.
GAP=110976*512;VOL=256*BS;AREA=65*512

def journal(old,new):
    assert len(old)==len(new)==VOL
    records=[(i//512,old[i:i+512],new[i:i+512]) for i in range(0,VOL,512) if old[i:i+512]!=new[i:i+512]]
    assert 1<=len(records)<=32
    h=bytearray(512);h[:8]=b'ZOSSECJ1';struct.pack_into('<H',h,8,len(records))
    struct.pack_into('<II',h,12,zlib.crc32(old),zlib.crc32(new))
    for i,(lba,a,b) in enumerate(records):struct.pack_into('<III',h,20+12*i,lba,zlib.crc32(a),zlib.crc32(b))
    struct.pack_into('<I',h,508,zlib.crc32(h[:508]))
    return bytes(h)+b''.join(a+b for _,a,b in records)+bytes(AREA-512-1024*len(records)),records

def partial_volume(old,records,mask):
    current=bytearray(old)
    for i,(lba,a,b) in enumerate(records):
        if mask&(1<<i):current[lba*512:(lba+1)*512]=b
    return bytes(current)

def recovery_oracle(current,area,allowed):
    # This fixture oracle compares actual endpoints with independently modeled
    # allowed operations; the kernel instead replays the general mutation engine.
    if len(current)!=VOL or len(area)!=AREA:raise ValueError('geometry')
    h=area[:512]
    if not any(h):
        if any(area):raise ValueError('ambiguous uncommitted record')
        return current,0,0,0
    n=struct.unpack_from('<H',h,8)[0]
    if h[:8]!=b'ZOSSECJ1' or not 1<=n<=32 or any(h[10:12]) or any(h[20+12*n:508]) or zlib.crc32(h[:508])!=struct.unpack_from('<I',h,508)[0] or any(area[512+1024*n:]):raise ValueError('header/tail')
    old=bytearray(current);new=bytearray(current);mask=0;last=-1
    for i in range(n):
        lba,ac,bc=struct.unpack_from('<III',h,20+12*i);a=area[512+1024*i:1024+1024*i];b=area[1024+1024*i:1536+1024*i]
        if not last<lba<2048 or zlib.crc32(a)!=ac or zlib.crc32(b)!=bc or a==b:raise ValueError('record')
        last=lba;at=lba*512;actual=current[at:at+512]
        if actual==b:mask|=1<<i
        elif actual!=a:raise ValueError('unknown current sector')
        old[at:at+512]=a;new[at:at+512]=b
    old=bytes(old);new=bytes(new)
    if (zlib.crc32(old),zlib.crc32(new))!=struct.unpack_from('<II',h,12):raise ValueError('endpoint CRC')
    if (old,new) not in allowed:raise ValueError('scope')
    target=mask if mask==(1<<n)-1 else 0
    return new if target else old,mask,target,1+2*n+(mask.bit_count() if target!=mask else 0)

def cut_images(base,cut):
    if cut not in ('old','new'):raise ValueError('cut mode')
    initial,_,_,mid=endpoints(base)
    def marked(img):
        data=bytearray(img);data[MARKER:MARKER+512]=('ZEROOS DESKTOP FILES CUT '+cut.upper()+' V1').encode().ljust(512,b'\0');return bytes(data)
    a=marked(initial);b=marked(mid[0]);av=a[BASE:BASE+VOL];bv=b[BASE:BASE+VOL]
    area,records=journal(av,bv);assert len(records)==9
    mask=7 if cut=='old' else 511
    current=partial_volume(av,records,mask)
    img=bytearray(a);img[BASE:BASE+VOL]=current;img[GAP:GAP+AREA]=area;partial=bytes(img)
    # The forged record changes the contents of the protected hello.bin file,
    # leaving its ext2 metadata and every real staged sector valid. Re-sign all
    # CRCs; a CRC-only / ownership-only recovery would wrongly accept it.
    forged=bytearray(bv);block=struct.unpack_from('<I',av,4*BS+10*128+40)[0];assert block<254
    forged[block*BS]^=1;foreign,rows=journal(av,bytes(forged));assert len(rows)==10
    img[GAP:GAP+AREA]=foreign
    return a,partial,(a if cut=='old' else b),bytes(img)

def recovery_model(base,a,b,mid,pins):
    volumes=[v[BASE:BASE+VOL] for v in [a,*mid,b]];allowed=list(zip(volumes,volumes[1:]));cases=0
    for old,new in allowed:
        area,records=journal(old,new);n=len(records)
        for mask in range(1<<n):
            current=partial_volume(old,records,mask);target=mask if mask==(1<<n)-1 else 0
            assert recovery_oracle(current,area,allowed)==(new if target else old,mask,target,1+2*n+(mask.bit_count() if target!=mask else 0));cases+=1
    assert cases==1282
    for cut in ('old','new'):
        initial,partial,final,forged=cut_images(base,cut)
        expected=dict(initial=sha(initial),partial=sha(partial),final=sha(final))
        if cut=='old':expected['reject']=sha(forged)
        assert pins['cuts'][cut]==expected
        recovered,_,_,_=recovery_oracle(partial[BASE:BASE+VOL],partial[GAP:GAP+AREA],allowed)
        assert recovered==final[BASE:BASE+VOL]
        # Both endpoints and the cut copy are independently checked in Linux.
        if cut=='old' and shutil.which('e2fsck'):
            foreign_new=bytearray(volumes[1]);block=struct.unpack_from('<I',volumes[0],4*BS+10*128+40)[0];foreign_new[block*BS]^=1
            with tempfile.TemporaryDirectory() as td:
                path=Path(td)/'forged-but-structurally-valid.img';path.write_bytes(foreign_new);subprocess.run(['e2fsck','-fn',str(path)],check=True)
    initial,partial,_,forged=cut_images(base,'old');current=partial[BASE:BASE+VOL];area=partial[GAP:GAP+AREA]
    bad=[]
    for i in (0,8,10,12,16,20,24,28,508,512,1024,AREA-1):
        copy=bytearray(area);copy[i]^=1;bad.append((current,bytes(copy)))
    bad.append((current,bytes(512)+area[512:]))
    wrong=bytearray(current);wrong[0]^=1;bad.append((bytes(wrong),area))
    bad.append((current,forged[GAP:GAP+AREA]))
    # A fully checksummed protected-only transaction is also out of scope.
    old=volumes[0];foreign=bytearray(old);foreign[100]^=1;foreign_area,_=journal(old,bytes(foreign));bad.append((old,foreign_area))
    for cur,j in bad:
        try:recovery_oracle(cur,j,allowed)
        except ValueError:pass
        else:raise AssertionError('unsafe recovery accepted')
    print(f'PASS: {cases} namespace journal masks and {len(bad)} rejected recovery images, exact scope/endpoint oracle (not VM)')

def cut_commands(phase,cut):
    if phase=='reject' and cut=='old':return [('l 0',-5,'DISK ERROR')]
    if phase=='recover' and cut=='old':return [('l 0',0,'EMPTY'),('o user-a',-2,'NOT FOUND'),('l 1',0,'EMPTY')]
    if phase=='recover' and cut=='new':return [('l 0',6,'user-a'),('o user-a',5,'hello'),('l 1',0,'EMPTY')]
    raise ValueError('cut commands')

def validate_cut(data,phase,cut):
    if cut not in ('old','new'):raise ValueError('cut mode')
    if phase!='cut':return validate(data,phase,cut)
    if re.search(r'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|DESKTOP LAUNCH REFUSED|ALPHA INPUT QUEUE FULL',data):raise ValueError('guest failure')
    def rows(p):return list(re.finditer(r'(?m)^'+p+r'\r?$',data))
    def one(p):
        m=rows(p)
        if len(m)!=1:raise ValueError('cut inventory '+p)
        return m[0].start()
    begin=one('BOOT_MODE_NORMAL');ready=one('ZEROOS_KERNEL_READY');cap=one(PREFIX+'DATA_MODE');mode=one(PREFIX+'CUT_MODE')
    launch=rows(PREFIX+r'LAUNCH PID=([1-9][0-9]*)')
    if len(launch)!=1 or not begin<ready<cap<mode<launch[0].start():raise ValueError('cut admission')
    pid=launch[0][1];cmd='c user-a hello';expected=[digest(cmd[:i],'READY') for i in range(len(cmd)+1)]
    vis=rows(PREFIX+r'VISIBLE PID=([1-9][0-9]*) REV=([0-9]+) DIGEST=([0-9]+)')
    if [(m[1],int(m[2]),int(m[3])) for m in vis]!=[(pid,i+1,d) for i,d in enumerate(expected)]:raise ValueError('cut framebuffer')
    ret=rows(PREFIX+r'DATA_RET PID=([1-9][0-9]*) TOKEN=([1-9][0-9]*) RESULT=([0-9]+)')
    if len(ret)!=1 or ret[0][1]!=pid or int(ret[0][3])!=2**64-22 or not launch[0].start()<ret[0].start()<vis[0].start():raise ValueError('cut syscall')
    stage=one('ZEROOS_P3_WORKSPACE_USER_STAGED OPS=1 RECORDS=9')
    audits=[(m.start(),m[1]) for m in rows(r'ZEROOS_P3_WORKSPACE_(CLASSIFIED|OLD_AUDIT_OK|NEW_AUDIT_OK)')]
    cutpos=one(PREFIX+('CUT MASK=7 WRITES=22 FLUSHES=3' if cut=='old' else 'CUT MASK=511 WRITES=28 FLUSHES=3'))
    if len(rows(PREFIX+r'CUT[^\r\n]*'))!=2:raise ValueError('extra cut marker')
    if [v for _,v in audits]!=['CLASSIFIED','OLD_AUDIT_OK','NEW_AUDIT_OK']*2 or not vis[-1].start()<stage<audits[0][0]<audits[-1][0]<cutpos:raise ValueError('cut audit order')
    if re.search(r'ZEROOS_P3_WORKSPACE_USER_COMMITTED|ZEROOS_P3_WORKSPACE_USER_ENDPOINT|ZEROOS_P3_WORKSPACE_STOP_OK|ZEROOS_P3_WORKSPACE_DMA:|ZEROOS_P6_FILES_(MUTATION_VERIFIED|RECOVERED|RECOVERY_REJECT|RECOVERY_SCOPE_OK|END)|ZEROOS_P6_ALPHA_SESSION_CLEAN',data):raise ValueError('cut completed instead of interrupted')

def cut_trace_self_test():
    cases=[]
    for cut in ('old','new'):
        prefix=['BOOT_MODE_NORMAL','ZEROOS_KERNEL_READY',PREFIX+'DATA_MODE',PREFIX+'CUT_MODE',PREFIX+'LAUNCH PID=42',PREFIX+f'DATA_RET PID=42 TOKEN=1 RESULT={2**64-22}']
        audit=['ZEROOS_P3_WORKSPACE_CLASSIFIED','ZEROOS_P3_WORKSPACE_OLD_AUDIT_OK','ZEROOS_P3_WORKSPACE_NEW_AUDIT_OK']
        cmd='c user-a hello';cutseq=prefix+[PREFIX+f'VISIBLE PID=42 REV={i+1} DIGEST={digest(cmd[:i],"READY")}' for i in range(len(cmd)+1)]+['ZEROOS_P3_WORKSPACE_USER_STAGED OPS=1 RECORDS=9']+audit*2+[PREFIX+('CUT MASK=7 WRITES=22 FLUSHES=3' if cut=='old' else 'CUT MASK=511 WRITES=28 FLUSHES=3')]
        cases.append(('cut',cut,'\n'.join(cutseq)+'\n'))
        for phase in (('recover','reject') if cut=='old' else ('recover',)):
            cmds=cut_commands(phase,cut);expected,revs=states(phase,cmds);seq=prefix.copy();token=1
            for rev,d in enumerate(expected,1):
                if rev in revs:
                    i=revs.index(rev);_,result,_=cmds[i]
                    if i==0:seq+=audit+([PREFIX+'RECOVERY_REJECT WRITES=0 FLUSHES=0'] if phase=='reject' else [PREFIX+'RECOVERY_SCOPE_OK',PREFIX+('RECOVERED BEFORE=7 AFTER=0 WRITES=22 FLUSHES=3' if cut=='old' else 'RECOVERED BEFORE=511 AFTER=511 WRITES=19 FLUSHES=3')])
                    seq+=['ZEROOS_P3_WORKSPACE_DMA: 123','ZEROOS_P3_WORKSPACE_STOP_OK'];token+=1;seq.append(PREFIX+f'DATA_RET PID=42 TOKEN={token} RESULT={result%(1<<64)}')
                seq.append(PREFIX+f'VISIBLE PID=42 REV={rev} DIGEST={d}')
            seq+=['TASK ELF EXIT: 42 STATUS: 0','ZEROOS_P3_USER_FILE_REAP PID=42 HANDLES=0',PREFIX+'END PID=42 STATE=EXITED','ZEROOS_P6_ALPHA_SESSION_CLEAN','ZEROOS_P6_ALPHA_RETURN','ZEROOS_P6_ALPHA_PROMPT_READY'];cases.append((phase,cut,'\n'.join(seq)+'\n'))
    rejected=0
    for phase,cut,data in cases:
        validate_cut(data,phase,cut)
        variants=[data.replace(PREFIX+'CUT_MODE','MISSING_MODE'),data.replace('ZEROOS_P3_WORKSPACE_OLD_AUDIT_OK','MISSING_AUDIT',1),data.replace('REV=1 ','REV=2 ',1),data.replace('FLUSHES=3','FLUSHES=4',1) if phase!='reject' else data.replace('WRITES=0','WRITES=1'),data+PREFIX+'MUTATION_VERIFIED\n']
        for bad in variants:
            try:validate_cut(bad,phase,cut)
            except ValueError:rejected+=1
            else:raise AssertionError('unsafe cut trace accepted')
    print(f'PASS: {len(cases)} synthetic recovery traces, {rejected} negative trace cases (not VM)')

def static():
    base=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes());a,b,crcs,mid=endpoints(base)
    pins=json.loads(PIN.read_text());assert {k:v for k,v in pins.items() if k!='cuts'}==dict(base=sha(base),initial=sha(a),final=sha(b),bytes=len(a),crc_chain=crcs,record_counts=record_counts(a,b,mid))
    recovery_model(base,a,b,mid,pins)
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
    assert 'ZEROOS DESKTOP FILES V1' in j and 'desktop_namespace_attach(&mut volume)' in j.split('fn desktop_files<',1)[1] and 'workspace_commit(disk,core::iter::once(op),cut)' in j
    attach=j.split('fn desktop_namespace_attach<',1)[1].split('fn desktop_files_cut_mode(',1)[0]
    assert attach.index('workspace_inspect(volume)?')<attach.index('desktop_replay(volume,')<attach.index('recover(volume)?')<attach.rindex('virgin(volume)?')
    replay=j.split('fn desktop_replay<',1)[1].split('fn desktop_namespace_attach<',1)[0]
    assert 'stage.apply_mutation(op)' in replay and 'row[512..]!=p.bytes' in replay and 'changed!=count(h)' in replay
    assert 'v.writes==0 && v.flushes==0' in j and 'if !enabled && matches_marker(b"ZEROOS DESKTOP FILES V1")' in j
    assert 'v.writes!=19+n as u32 || v.flushes!=3' in j and 'ZEROOS_P6_FILES_CUT MASK=' in j
    assert 'desktop_files_cut_probe()?' in j and 'namespace_cut:cut' not in s and 'surface.namespace_cut=cut' in s
    assert 'if word(0)!=27{return -38;}' in u and 'raw[16+n as usize..].iter().any' in u and 'C::parse(&raw[16..16+n as usize])' in u
    assert 'name.starts_with("user-")' in v and 'valid_relative(name)' in v and 'surface.namespace=true' in s and 'Command::AlphaFiles|Command::AlphaFilesCut' in t and 'cmd==Command::AlphaFilesCut' in t
    assert 'spawn_runtime_elf(frames,&FILE_DATA)' in s
    q=(ROOT/'qmp-input.ps1').read_text();host=(ROOT/'desktop-persistence.ps1').read_text();smoke=(ROOT/'smoke.ps1').read_text();ci=(ROOT/'.github/workflows/ci.yml').read_text()
    assert all("'"+cmd+"'" in q for cmd,_,_ in WRITE+READ)
    assert 'Wait-Guest "REV=$revision DIGEST="' in q and '--trace $log $phase' in host and 'tests/check_desktop_files.py --build $base $private' in host
    assert 'Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout files' in smoke and 'desktop_files=1/1' in ci and 'Desktop Files aggregate trace failed' in ci
    assert '--forge-cut $private $reject $cutName' in host and '--trace-cut $log $phase $cutName' in host
    assert 'ZEROOS_P6_FILES_CUT MASK=7 WRITES=22 FLUSHES=3' in q and 'ZEROOS_P6_FILES_CUT MASK=511 WRITES=28 FLUSHES=3' in q
    assert 'Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout files-old' in smoke and 'Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout files-new' in smoke
    assert 'desktop_files_cuts=2/2' in ci and 'desktop_files_forgery_reject=1/1' in ci and 'Desktop Files cut aggregate trace failed' in ci
    trace_self_test();cut_trace_self_test()
    print('PASS: independent five-state ext2 oracle, native client rebuild and admitted/denied host instruction tests (not VM)')

if __name__=='__main__':
    if len(sys.argv)==4 and sys.argv[1]=='--build':
        a,b,_,_=endpoints(Path(sys.argv[2]).read_bytes());p=json.loads(PIN.read_text());assert sha(a)==p['initial'] and sha(b)==p['final']
        with Path(sys.argv[3]).open('xb') as f:f.write(a)
    elif len(sys.argv)==5 and sys.argv[1]=='--build-cut':
        a,partial,b,forged=cut_images(Path(sys.argv[2]).read_bytes(),sys.argv[4]);p=json.loads(PIN.read_text())['cuts'][sys.argv[4]];assert sha(a)==p['initial']
        with Path(sys.argv[3]).open('xb') as f:f.write(a)
    elif len(sys.argv)==5 and sys.argv[1]=='--forge-cut':
        if sys.argv[4]!='old':sys.exit('invalid forgery mode')
        base=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes());_,partial,_,forged=cut_images(base,'old');p=json.loads(PIN.read_text())['cuts']['old']
        assert Path(sys.argv[2]).read_bytes()==partial and sha(forged)==p['reject']
        with Path(sys.argv[3]).open('xb') as f:f.write(forged)
    elif len(sys.argv)==5 and sys.argv[1]=='--trace-cut':validate_cut(Path(sys.argv[2]).read_text(encoding='utf-8-sig'),sys.argv[3],sys.argv[4]);print('PASS: real scoped recovery trace',sys.argv[3],sys.argv[4])
    elif len(sys.argv)==4 and sys.argv[1]=='--trace':validate(Path(sys.argv[2]).read_text(encoding='utf-8-sig'),sys.argv[3]);print('PASS: real desktop namespace trace',sys.argv[3])
    elif len(sys.argv)==1:static()
    else:sys.exit('invalid arguments')
