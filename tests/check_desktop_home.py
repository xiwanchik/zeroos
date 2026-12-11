"""Independent shared-home disk and live GUI oracle. Models are not VM results."""
import gzip,json,re,struct,subprocess,sys,tempfile,shutil,zlib
from pathlib import Path
import check_desktop_document as d
import check_desktop_files as f
ROOT=d.ROOT; PIN=ROOT/'tests/desktop-home-expected.json'
BASE,BS,MARKER,OFFSET=d.BASE,d.BS,d.MARKER,d.OFFSET
MARK=b'ZEROOS DESKTOP HOME V1'; MODES=('home','home-doc','home-files','home-reject')
WRITE=[('d desktop.txt',-22,'INVALID'),('c user-a hello',0,'OK'),('p user-a user-b',-28,'NO SPACE'),('r user-a user-b',0,'OK'),('o user-b',5,'hello'),('l 0',6,'user-b')]
READ=[('l 0',6,'user-b'),('o user-b',5,'hello'),('o user-a',-2,'NOT FOUND')]
EMPTY=[('l 0',0,'EMPTY'),('o user-a',-2,'NOT FOUND')]
REJECT=[('l 0',-5,'DISK ERROR')]

def endpoints(base):
    a=bytearray(d.build(base));a[MARKER:MARKER+512]=MARK.ljust(512,b'\0');a=bytes(a)
    doc=bytearray(a);doc[OFFSET:OFFSET+512]=d.sector(d.payload(b'z',1));doc=bytes(doc)
    # Allocate the last free block (255) and inode 15. The existing document
    # inode and block are preserved; protected fixture metadata is untouched
    # except the allocation counters/bitmaps and root entry insertion.
    def create(image):
        img=bytearray(image)
        u16=lambda at:struct.unpack_from('<H',img,at)[0]
        u32=lambda at:struct.unpack_from('<I',img,at)[0]
        def p16(at,x):struct.pack_into('<H',img,at,x)
        def p32(at,x):struct.pack_into('<I',img,at,x)
        for sb in (BASE+1024,BASE+128*BS):
            assert u32(sb+12)==1;p32(sb+12,0);p32(sb+16,u32(sb+16)-1)
        for gd in (BASE+BS,BASE+129*BS):
            p16(gd+14,u16(gd+14)-1);p16(gd+32+12,0)
        for at,bit in ((BASE+3*BS,14),(BASE+130*BS,127)):
            assert not img[at+bit//8]&(1<<(bit%8));img[at+bit//8]|=1<<(bit%8)
        pos=BASE+4*BS+14*128;assert not any(img[pos:pos+128]);p16(pos,0x81a4);p32(pos+4,5)
        for k in (8,12,16):p32(pos+k,1700000000)
        p16(pos+26,1);p32(pos+28,8);p32(pos+40,255)
        img[BASE+255*BS:BASE+256*BS]=b'hello'.ljust(BS,b'\0')
        root=BASE+5*BS;prev=root+80;at=prev+20
        assert u32(prev)==14 and img[prev+8:prev+19]==b'desktop.txt'
        p16(prev+4,20);img[at:root+BS]=bytes(root+BS-at)
        struct.pack_into('<IHBB',img,at,15,root+BS-at,6,1);img[at+8:at+14]=b'user-a'
        return bytes(img)
    file=create(a);both=create(doc);final=bytearray(both);at=BASE+5*BS+108;assert final[at:at+6]==b'user-a';final[at:at+6]=b'user-b';final=bytes(final)
    def pending(old,new,mask):
        av=old[BASE:BASE+f.VOL];bv=new[BASE:BASE+f.VOL];area,records=f.journal(av,bv)
        image=bytearray(old);image[BASE:BASE+f.VOL]=f.partial_volume(av,records,mask);image[f.GAP:f.GAP+f.AREA]=area
        return bytes(image),records
    doc_pending,doc_records=pending(a,doc,1);files_pending,file_records=pending(a,file,7)
    forged,foreign_records=pending(a,both,0)
    assert len(doc_records)==1 and len(file_records)==9 and len(foreign_records)==10
    return {'home':(a,final),'home-doc':(doc_pending,doc),'home-files':(files_pending,a),'home-reject':(forged,forged)},[a,doc,file,both,final]

def expected(mode,phase):
    if mode=='home' and phase=='write':return WRITE,[(b'READY',b''),(b'EDITED',b'z'),(b'SAVED',b'z'),(b'OPENED',b'z')],True
    if mode=='home' and phase=='read':return READ,[(b'READY',b'z')],False
    if mode=='home-doc' and phase=='read':return EMPTY,[(b'READY',b'z')],False
    if mode=='home-files' and phase=='read':return EMPTY,[(b'READY',b'')],True
    if mode=='home-reject' and phase=='read':return REJECT,[],False
    raise ValueError('mode/phase')

def validate(data,mode,phase):
    cmds,notes,note_first=expected(mode,phase)
    def rows(p):return list(re.finditer(r'(?m)^'+p+r'\r?$',data))
    def one(p):
        rr=rows(p)
        if len(rr)!=1:raise ValueError('missing/duplicate '+p)
        return rr[0]
    if re.search(r'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|DESKTOP LAUNCH REFUSED|ALPHA INPUT QUEUE FULL',data):raise ValueError('guest failure')
    boot=one('BOOT_MODE_NORMAL');ready=one('ZEROOS_KERNEL_READY');home=one('ZEROOS_P6_HOME_MODE');fm=one('ZEROOS_P6_FILES_DATA_MODE');dm=one('ZEROOS_P6_DOCUMENT_MODE')
    clients=rows(r'ZEROOS_P6_ALPHA_CLIENT SLOT=([0-2]) PID=([1-9][0-9]*)')
    presents=rows(r'ZEROOS_P6_ALPHA_PRESENT SLOT=([0-2]) REV=1 RGB=([0-9]+)')
    three=one('ZEROOS_P6_ALPHA_THREE_VISIBLE')
    rgb_pids={m[2] for m in clients}
    if [m[1] for m in clients]!=['0','1','2'] or len(rgb_pids)!=3 or any(not ready.start()<m.start()<home.start() for m in clients):raise ValueError('RGB client inventory')
    if sorted((int(m[1]),int(m[2])) for m in presents)!=[(0,6665626),(1,9214920),(2,14268300)] or any(not home.start()<m.start()<three.start() for m in presents):raise ValueError('RGB framebuffer inventory')
    if rows(r'ZEROOS_P6_ALPHA_CLIENT_END SLOT=.*'):raise ValueError('RGB client removed before session cleanup')
    fl=one(r'ZEROOS_P6_FILES_LAUNCH PID=([1-9][0-9]*)');fp=fl[1];fv=rows(r'ZEROOS_P6_FILES_VISIBLE PID=([1-9][0-9]*) REV=([0-9]+) DIGEST=([0-9]+)');exp,fr=f.states('read',cmds)
    if fp in rgb_pids or not three.start()<fl.start():raise ValueError('Files identity/launcher order')
    if [(m[1],int(m[2]),int(m[3])) for m in fv]!=[(fp,i+1,x) for i,x in enumerate(exp)]:raise ValueError('files screen')
    ft=rows(r'ZEROOS_P6_FILES_DATA_RET PID=([1-9][0-9]*) TOKEN=([1-9][0-9]*) RESULT=([0-9]+)')
    if [(m[1],int(m[3])) for m in ft]!=[(fp,x%(1<<64)) for x in [-22]+[v for _,v,_ in cmds]]:raise ValueError('files ABI')
    if not boot.start()<ready.start()<min(fm.start(),dm.start())<home.start()<fl.start()<ft[0].start()<fv[0].start():raise ValueError('launch order')
    if not all(int(a[2])<int(b[2]) for a,b in zip(ft,ft[1:])):raise ValueError('files tokens')
    for i,rev in enumerate(fr):
        if not fv[rev-2].start()<ft[i+1].start()<fv[rev-1].start():raise ValueError('files result order')
    fe=one(r'ZEROOS_P6_FILES_END PID='+fp+' STATE=EXITED');fx=one(r'TASK ELF EXIT: '+fp+' STATUS: 0');freap=one(r'ZEROOS_P3_USER_FILE_REAP PID='+fp+' HANDLES=0')
    if not fv[-1].start()<fx.start()<freap.start()<fe.start():raise ValueError('files cleanup')
    nl=rows(r'ZEROOS_P6_DESKTOP_LAUNCH SLOT=3 PID=([1-9][0-9]*)');nv=rows(r'ZEROOS_P6_DESKTOP_NOTE_VISIBLE PID=([1-9][0-9]*) REV=([0-9]+) DIGEST=([0-9]+)');nt=rows(r'ZEROOS_P6_DOCUMENT_RET PID=([1-9][0-9]*) TOKEN=([1-9][0-9]*) RESULT=([0-9]+)')
    if len(nl)!=int(bool(notes)):raise ValueError('note inventory')
    if notes:
        np=nl[0][1]
        if np==fp or np in rgb_pids or not three.start()<nl[0].start() or (nl[0].start()<fl.start())!=note_first:raise ValueError('app identities/order')
        if [(m[1],int(m[2]),int(m[3])) for m in nv]!=[(np,i+1,d.dig(*state)) for i,state in enumerate(notes)]:raise ValueError('note screen')
        results=[-22,-14,-22,-38,-22,162]+([162,162] if phase=='write' else [])
        if [(m[1],int(m[3])) for m in nt]!=[(np,x%(1<<64)) for x in results] or not all(int(a[2])<int(b[2]) for a,b in zip(nt,nt[1:])):raise ValueError('note ABI/tokens')
        if not nl[0].start()<nt[0].start()<nt[5].start()<nv[0].start():raise ValueError('note launch')
        if phase=='write' and not nv[1].start()<nt[6].start()<nv[2].start()<fl.start()<fe.start()<nt[7].start()<nv[3].start():raise ValueError('mixed active session')
        ne=one(r'ZEROOS_P6_DESKTOP_NOTE_END PID='+np+' STATE=CANCELLED');nr=one(r'ZEROOS_P3_USER_FILE_REAP PID='+np+' HANDLES=0')
        if not nv[-1].start()<nr.start()<ne.start():raise ValueError('note cleanup')
        end=max(fe.start(),ne.start())
    else:
        if nv or nt:raise ValueError('unexpected note')
        end=fe.start()
    if not end<one('ZEROOS_P6_ALPHA_SESSION_CLEAN').start()<one('ZEROOS_P6_ALPHA_RETURN').start()<one('ZEROOS_P6_ALPHA_PROMPT_READY').start():raise ValueError('session cleanup')
    rec=rows(r'ZEROOS_P6_HOME_RECOVER (DOCUMENT|FILES) BEFORE=([0-9]+) AFTER=([0-9]+)');attach=rows('ZEROOS_P6_HOME_ATTACHED')
    recovery={'home-doc':('DOCUMENT','1','1'),'home-files':('FILES','7','0')}.get(mode)
    if [m.groups() for m in rec]!=([recovery] if recovery else []):raise ValueError('recovery dispatch')
    if recovery:
        first=ft[1] if mode=='home-doc' else nt[5]
        if not rec[0].start()<attach[0].start()<first.start():raise ValueError('cross recovery order')
    # Every valid request must attach; invalid scope is rejected before I/O.
    # A rejected mixed journal must not reach either operation.
    valid=sum(v!=-22 for _,v,_ in cmds)+(len(nt)-5 if notes else 0)
    if len(attach)!=(0 if mode=='home-reject' else valid):raise ValueError('attach inventory')
    commits=rows(r'ZEROOS_P3_WORKSPACE_USER_ENDPOINT OLD=([0-9]+) NEW=([0-9]+)');staged=rows(r'ZEROOS_P3_WORKSPACE_USER_STAGED OPS=1 RECORDS=([1-9][0-9]*)');done=rows(r'ZEROOS_P3_WORKSPACE_USER_COMMITTED RECORDS=([1-9][0-9]*)');verify=rows('ZEROOS_P6_FILES_MUTATION_VERIFIED')
    pin=json.loads(PIN.read_text());want=pin['write_crc_pairs'] if phase=='write' else [];counts=pin['write_counts'] if phase=='write' else []
    if [list(map(int,m.groups())) for m in commits]!=want or [int(m[1]) for m in staged]!=counts or [int(m[1]) for m in done]!=counts or len(verify)!=len(want):raise ValueError('namespace commit inventory')
    for i,idx in enumerate([i for i,(c,v,_) in enumerate(cmds) if c[0] in 'cprd' and v==0]):
        if not fv[fr[idx]-2].start()<staged[i].start()<commits[i].start()<done[i].start()<verify[i].start()<ft[idx+1].start():raise ValueError('commit order')
    ds=rows('ZEROOS_P6_DOCUMENT_SAVE_VERIFIED');dc=rows('ZEROOS_P6_DOCUMENT_COMMITTED WRITES=7 FLUSHES=6');do=rows('ZEROOS_P6_DOCUMENT_OPEN_VERIFIED')
    if len(ds)!=int(phase=='write') or len(dc)!=len(ds) or len(do)!=(2 if phase=='write' else int(bool(notes))):raise ValueError('document commit inventory')
    if phase=='write' and not nv[1].start()<dc[0].start()<ds[0].start()<nt[6].start():raise ValueError('document commit order')
    w=rows(r'ZEROOS_P3_WORKSPACE_DMA: [1-9][0-9]*');ws=rows('ZEROOS_P3_WORKSPACE_STOP_OK');dd=rows(r'ZEROOS_P6_DOCUMENT_DMA: [1-9][0-9]*');dds=rows('ZEROOS_P6_DOCUMENT_STOP_OK')
    if len(w)!=valid or len(ws)!=valid or len(dd)!=(len(nt)-5 if notes else 0) or len(dds)!=len(dd):raise ValueError('transport inventory')
    for a,b in zip(w,ws):
        if a.start()>=b.start():raise ValueError('workspace stop order')
    for a,b in zip(dd,dds):
        if a.start()>=b.start():raise ValueError('document stop order')
    intervals=[(fv[rev-2].start(),ft[i+1].start(),False) for i,rev in enumerate(fr) if cmds[i][1]!=-22]
    if notes:
        intervals.append((nt[4].start(),nt[5].start(),True))
        if phase=='write':intervals.extend([(nv[1].start(),nt[6].start(),True),(fe.start(),nt[7].start(),True)])
    intervals.sort(key=lambda i:i[1]);k=0
    for i,(start,end,is_doc) in enumerate(intervals):
        if not start<w[i].start()<ws[i].start()<end:raise ValueError('request transport order')
        if mode!='home-reject' and not start<attach[i].start()<w[i].start():raise ValueError('request attach order')
        if is_doc:
            if not ws[i].start()<dd[k].start()<dds[k].start()<end:raise ValueError('document transport order')
            k+=1
    reject=rows('ZEROOS_P6_HOME_REJECT WRITES=0 FLUSHES=0')
    if len(reject)!=int(mode=='home-reject'):raise ValueError('rejection inventory')
    if mode=='home-reject' and (commits or rec or attach or dd or not fv[fr[0]-2].start()<reject[0].start()<w[0].start()<ft[1].start()):raise ValueError('unsafe recovery')

def pins(base):
    pairs,states=endpoints(base);a,doc,file,both,final=states
    vols=[x[BASE:BASE+f.VOL] for x in (doc,both,final)]
    return dict(base=d.sha(base),bytes=len(base),cases={k:dict(initial=d.sha(a),final=d.sha(b)) for k,(a,b) in pairs.items()},write_crc_pairs=[[zlib.crc32(x),zlib.crc32(y)] for x,y in zip(vols,vols[1:])],write_counts=[len(f.journal(x,y)[1]) for x,y in zip(vols,vols[1:])])

def trace_self_test():
    """Construct only test data for the validator; never count it as a guest run."""
    pins=json.loads(PIN.read_text());rejected=0;good=0
    for mode,phases in [('home',('write','read')),('home-doc',('read',)),('home-files',('read',)),('home-reject',('read',))]:
        for phase in phases:
            cmds,notes,note_first=expected(mode,phase);seq=['BOOT_MODE_NORMAL','ZEROOS_KERNEL_READY',*[f'ZEROOS_P6_ALPHA_CLIENT SLOT={i} PID={30+i}' for i in range(3)],'ZEROOS_P6_DOCUMENT_MODE','ZEROOS_P6_FILES_DATA_MODE','ZEROOS_P6_HOME_MODE',*[f'ZEROOS_P6_ALPHA_PRESENT SLOT={i} REV=1 RGB={rgb}' for i,rgb in enumerate((6665626,9214920,14268300))],'ZEROOS_P6_ALPHA_THREE_VISIBLE'];token=0;attached=False
            def ret(prefix,pid,value):
                nonlocal token
                token+=1;seq.append(f'{prefix} PID={pid} TOKEN={token} RESULT={value%(1<<64)}')
            def attach():
                nonlocal attached
                if not attached:
                    if mode=='home-doc':seq.append('ZEROOS_P6_HOME_RECOVER DOCUMENT BEFORE=1 AFTER=1')
                    if mode=='home-files':seq.append('ZEROOS_P6_HOME_RECOVER FILES BEFORE=7 AFTER=0')
                attached=True
                if mode=='home-reject':seq.append('ZEROOS_P6_HOME_REJECT WRITES=0 FLUSHES=0')
                else:seq.append('ZEROOS_P6_HOME_ATTACHED')
            def workspace():seq.extend(['ZEROOS_P3_WORKSPACE_DMA: 1','ZEROOS_P3_WORKSPACE_STOP_OK'])
            def note_io(save=False):
                attach();workspace()
                if save:seq.extend(['ZEROOS_P6_DOCUMENT_COMMITTED WRITES=7 FLUSHES=6','ZEROOS_P6_DOCUMENT_SAVE_VERIFIED'])
                else:seq.append('ZEROOS_P6_DOCUMENT_OPEN_VERIFIED')
                seq.extend(['ZEROOS_P6_DOCUMENT_DMA: 1','ZEROOS_P6_DOCUMENT_STOP_OK']);ret('ZEROOS_P6_DOCUMENT_RET',42,162)
            def note_rev(rev):seq.append(f'ZEROOS_P6_DESKTOP_NOTE_VISIBLE PID=42 REV={rev} DIGEST={d.dig(*notes[rev-1])}')
            def note_open():
                seq.append('ZEROOS_P6_DESKTOP_LAUNCH SLOT=3 PID=42')
                for v in [-22,-14,-22,-38,-22]:ret('ZEROOS_P6_DOCUMENT_RET',42,v)
                note_io();note_rev(1)
            if note_first:
                note_open()
                if phase=='write':note_rev(2);note_io(True);note_rev(3)
            seq.append('ZEROOS_P6_FILES_LAUNCH PID=43');ret('ZEROOS_P6_FILES_DATA_RET',43,-22)
            visible,revs=f.states('read',cmds);j=0
            for rev,v in enumerate(visible,1):
                if rev in revs:
                    cmd,result,_=cmds[revs.index(rev)]
                    if result!=-22:
                        attach()
                        if cmd[0] in 'cprd' and result==0:
                            n=pins['write_counts'][j];old,new=pins['write_crc_pairs'][j]
                            seq.extend([f'ZEROOS_P3_WORKSPACE_USER_STAGED OPS=1 RECORDS={n}',f'ZEROOS_P3_WORKSPACE_USER_ENDPOINT OLD={old} NEW={new}',f'ZEROOS_P3_WORKSPACE_USER_COMMITTED RECORDS={n}','ZEROOS_P6_FILES_MUTATION_VERIFIED']);j+=1
                        workspace()
                    ret('ZEROOS_P6_FILES_DATA_RET',43,result)
                seq.append(f'ZEROOS_P6_FILES_VISIBLE PID=43 REV={rev} DIGEST={v}')
            seq.extend(['TASK ELF EXIT: 43 STATUS: 0','ZEROOS_P3_USER_FILE_REAP PID=43 HANDLES=0','ZEROOS_P6_FILES_END PID=43 STATE=EXITED'])
            if notes:
                if not note_first:note_open()
                if phase=='write':note_io();note_rev(4)
                seq.extend(['ZEROOS_P3_USER_FILE_REAP PID=42 HANDLES=0','ZEROOS_P6_DESKTOP_NOTE_END PID=42 STATE=CANCELLED'])
            seq.extend(['ZEROOS_P6_ALPHA_SESSION_CLEAN','ZEROOS_P6_ALPHA_RETURN','ZEROOS_P6_ALPHA_PROMPT_READY']);data='\n'.join(seq)+'\n';validate(data,mode,phase);good+=1
            bad=[data.replace('ZEROOS_P6_HOME_MODE','MISSING_MODE'),data.replace('ZEROOS_P3_WORKSPACE_DMA: 1','ZEROOS_P3_WORKSPACE_DMA: 0',1),data.replace('ZEROOS_P3_WORKSPACE_STOP_OK','MISSING_STOP',1),data.replace('HANDLES=0','HANDLES=1',1),data.replace('STATE=EXITED','STATE=FAULTED',1),data.replace('RESULT='+str(2**64-22),'RESULT=0',1),data.replace('DIGEST='+str(visible[0]),'DIGEST=0',1),data+'ZEROOS_P6_HOME_RECOVER FILES BEFORE=7 AFTER=0\n']
            bad.extend([data.replace('SLOT=2 PID=32','SLOT=2 PID=31',1),data.replace('ZEROOS_P6_ALPHA_THREE_VISIBLE','MISSING_THREE',1),data.replace('RGB=9214920','RGB=0',1),data+'ZEROOS_P6_ALPHA_CLIENT_END SLOT=1 STATE=CANCELLED\n',data.replace('ZEROOS_P6_FILES_LAUNCH PID=43','ZEROOS_P6_FILES_LAUNCH PID=30',1)])
            if mode=='home-reject':bad.append(data.replace('WRITES=0 FLUSHES=0','WRITES=1 FLUSHES=0'))
            else:bad.append(data.replace('ZEROOS_P6_HOME_ATTACHED','MISSING_ATTACH',1))
            for sample in bad:
                try:validate(sample,mode,phase)
                except ValueError:rejected+=1
                else:raise AssertionError('malformed Home evidence accepted')
    print(f'PASS: {good} synthetic Home traces, {rejected} invalid traces rejected (not VM)')

def static():
    base=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes());p=json.loads(PIN.read_text());assert pins(base)==p
    pairs,states=endpoints(base);a,doc,file,both,final=states
    vols=[x[BASE:BASE+f.VOL] for x in states];allowed=[(vols[0],vols[1]),(vols[0],vols[2]),(vols[1],vols[3]),(vols[3],vols[4])];cases=0
    for old,new in allowed:
        area,rec=f.journal(old,new)
        for mask in range(1<<len(rec)):
            target=mask==(1<<len(rec))-1
            assert f.recovery_oracle(f.partial_volume(old,rec,mask),area,allowed)[0]==(new if target else old);cases+=1
    bad=pairs['home-reject'][0]
    try:f.recovery_oracle(bad[BASE:BASE+f.VOL],bad[f.GAP:f.GAP+f.AREA],allowed)
    except ValueError:pass
    else:raise AssertionError('mixed journal accepted')
    if shutil.which('e2fsck'):
        with tempfile.TemporaryDirectory() as td:
            for i,image in enumerate(states):
                path=Path(td)/f'home-{i}.img';path.write_bytes(image[BASE:BASE+f.VOL]);subprocess.run(['e2fsck','-fn',str(path)],check=True)
    else:print('SKIP local e2fsck (required in Linux CI)')
    src=(ROOT/'src/ext2_journal.rs').read_text();home=src.split('fn home_recover<',1)[1].split('fn desktop_files_cut_mode(',1)[0];nv=(ROOT/'src/nvme.rs').read_text();t=(ROOT/'src/terminal.rs').read_text()
    assert home.index('workspace_inspect(v)?')<home.index('home_document(&mut fs,&raw)?')<home.index('desktop_replay(v,')<home.index('recover(v)?')
    assert 'document_journal(v,&h)?' in home and 'if !home_marker(&marker)' in home and 'home_marker_probe()?' in src
    assert 'self.with_session(EXT2_WORKSPACE_TARGET,false,false,|disk|crate::ext2::desktop_home_attach(disk))' in nv and 'self.with_session(EXT2_DOCUMENT_TARGET,false,false,|disk|crate::ext2::desktop_document' in nv and 'Command::AlphaHome' in t
    q=(ROOT/'qmp-input.ps1').read_text();host=(ROOT/'desktop-persistence.ps1').read_text();smoke=(ROOT/'smoke.ps1').read_text();ci=(ROOT/'.github/workflows/ci.yml').read_text()
    assert 'desktop_home_cross_recovery=2/2' in ci and 'desktop_home_mixed_reject=1/1' in ci and 'Home aggregate trace failed' in ci and 'desktop-home-model.txt' in ci
    assert '--trace $log $Cut $phase' in host and '--build $base $private $Cut' in host and '$homeCase' in smoke
    assert all("'"+c+"'" in q for c,_,_ in WRITE+READ+EMPTY+REJECT)
    trace_self_test()
    print(f'PASS: shared home endpoint pins, {cases} recovery masks, mixed-journal refusal and source scope (not VM)')

if __name__=='__main__':
    if len(sys.argv)==5 and sys.argv[1]=='--build':
        base=Path(sys.argv[2]).read_bytes();mode=sys.argv[4];a,b=endpoints(base)[0][mode];p=json.loads(PIN.read_text())['cases'][mode];assert (d.sha(a),d.sha(b))==(p['initial'],p['final'])
        with Path(sys.argv[3]).open('xb') as out:out.write(a)
    elif len(sys.argv)==5 and sys.argv[1]=='--trace':validate(Path(sys.argv[2]).read_text(encoding='utf-8-sig'),sys.argv[3],sys.argv[4]);print('PASS: shared home live trace',sys.argv[3],sys.argv[4])
    elif len(sys.argv)==1:static()
    else:sys.exit('invalid arguments')
