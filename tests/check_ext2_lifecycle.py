"""Independent expected namespace image and strict guest RAM sector evidence.
The model does not execute Rust. Actual evidence must come from the FULL serial logs.
"""
from pathlib import Path
import hashlib,json,re,struct,sys,zipfile,tempfile,shutil,subprocess
ROOT=Path(__file__).resolve().parents[1]
BASE=ROOT/'fixtures/ext2-nvme-double.img'
SPEC=ROOT/'tests/ext2-lifecycle-expected.json'
MARK='ZEROOS_P3_EXT2_LIFE_OK MKDIR=2 CREATE=3 RENAME=2 UNLINK=2 RMDIR=1 REUSE=1 ROLLBACK=1'
STAGE='ZEROOS_P3_EXT2_STAGE_WRITE_OK BYTES=8490 BLOCK=254 ROLLBACK=1'
NS_MARK='ZEROOS_P3_EXT2_NAMESPACE_OK OPS=7 REPEAT=1 ENOSPC=1 ABORT=1 PATH_REJECT=1'
NS_START='ZEROOS_P3_EXT2_BINARY_INTENT_OK CASES=9 REJECTS=3 RETRY=2 ORPHAN=1'
NS_SPEC=ROOT/'tests/ext2-namespace-expected.json'
B=4096;PAYLOAD=b'ZeroOS lifecycle payload'
def sha(x):return hashlib.sha256(x).hexdigest()
def model():
    base=BASE.read_bytes();assert sha(base)=='16c1e704b0443b34cd18225e2aa700185cf0eba960bccf03cf952f5136968941'
    a=bytearray(base);p16=lambda o,v:struct.pack_into('<H',a,o,v);p32=lambda o,v:struct.pack_into('<I',a,o,v)
    def inode(n):return 4*B+(n-1)*128
    def ent(o,n,l,k,name):
        a[o:o+l]=bytes(l);struct.pack_into('<IHBB',a,o,n,l,len(name),k);a[o+8:o+8+len(name)]=name
    # Build only the final expected image, independently of Rust insertion/deletion.
    root=5*B;assert struct.unpack_from('<IHBB',a,root+64)==(12,4032,5,2)
    p16(root+68,16);ent(root+80,14,4016,2,b'work')
    p16(inode(2)+26,struct.unpack_from('<H',base,inode(2)+26)[0]+1)
    for n,mode,size,links,block in ((14,0x41ed,B,2,254),(15,0x81a4,len(PAYLOAD),1,255)):
        o=inode(n);assert not any(a[o:o+128]);p16(o,mode);p32(o+4,size)
        for off in (8,12,16):p32(o+off,1700000000)
        p16(o+26,links);p32(o+28,8);p32(o+40,block)
        local=n-1;assert not a[3*B+local//8]&(1<<(local%8));a[3*B+local//8]|=1<<(local%8)
    ent(254*B,14,12,2,b'.');ent(254*B+12,2,12,2,b'..');ent(254*B+24,15,4072,1,b'saved.bin')
    a[255*B:256*B]=PAYLOAD.ljust(B,b'\0')
    for n in (254,255):
        local=n-128;assert not a[130*B+local//8]&(1<<(local%8));a[130*B+local//8]|=1<<(local%8)
    for sb in (1024,128*B):p32(sb+12,0);p32(sb+16,43)
    for gd in (B,129*B):
        p16(gd+14,struct.unpack_from('<H',base,gd+14)[0]-2)
        p16(gd+16,struct.unpack_from('<H',base,gd+16)[0]+1);p16(gd+32+12,0)
    result=bytes(a)
    sectors=[dict(lba=o//512,hex=result[o:o+512].hex()) for o in range(0,len(base),512) if base[o:o+512]!=result[o:o+512]]
    return result,dict(base_sha256=sha(base),result_sha256=sha(result),sectors=sectors)
def verify_log(text):
    spec=json.loads(SPEC.read_text());base=BASE.read_bytes();assert sha(base)==spec['base_sha256']
    def unique(s):
        rows=list(re.finditer(r'(?m)^'+re.escape(s)+r'\r?$',text));
        if len(rows)!=1:raise ValueError('missing/duplicate '+s)
        return rows[0].start()
    start,end=unique(STAGE),unique(MARK);after=unique('ZEROOS_P3_EXT2_NVME_BEGIN')
    if not start<end<after:raise ValueError('namespace evidence order')
    rows=list(re.finditer(r'(?m)^ZEROOS_P3_EXT2_LIFE_SECTOR LBA=([0-9]+) HEX=([0-9a-f]{1024})\r?$',text))
    expected={p['lba']:p['hex'] for p in spec['sectors']};seen={};out=bytearray(base)
    if len(rows)!=len(expected) or len(re.findall(r'(?m)^ZEROOS_P3_EXT2_LIFE_SECTOR ',text))!=len(rows):raise ValueError('sector count/format')
    for row,want in zip(rows,spec['sectors']):
        n=int(row[1]);h=row[2]
        if n!=want['lba']:raise ValueError('sector order')
        if not start<row.start()<end or n in seen or expected.get(n)!=h:raise ValueError('invalid lifecycle sector')
        seen[n]=h;out[n*512:(n+1)*512]=bytes.fromhex(h)
    if seen!=expected or sha(out)!=spec['result_sha256']:raise ValueError('result mismatch')
    return bytes(out)
def namespace_model():
    base=BASE.read_bytes();canonical,_=model();result=bytearray(canonical)
    # Construct the different final namespace directly, not by replaying the
    # guest operations. Allocation follows the independently pinned base.
    root=5*B+80;directory=254*B+24
    result[root+6]=7;result[root+8:root+4016]=b'archive'.ljust(4008,b'\0')
    result[directory+6]=11;result[directory+8:directory+4072]=b'renamed.dat'.ljust(4064,b'\0')
    struct.pack_into('<I',result,4*B+14*128+4,4)
    result[255*B:256*B]=bytes((0,153,0,129)).ljust(B,b'\0')
    rows=[dict(lba=o//512,hex=result[o:o+512].hex()) for o in range(0,len(base),512) if result[o:o+512]!=base[o:o+512]]
    return bytes(result),dict(sectors=rows)
def verify_namespace(text):
    result,spec=namespace_model()
    if json.loads(NS_SPEC.read_text())!=spec:raise ValueError('namespace oracle mismatch')
    def one(s):
        hits=list(re.finditer(r'(?m)^'+re.escape(s)+r'\r?$',text))
        if len(hits)!=1:raise ValueError('namespace marker: '+s)
        return hits[0].start()
    start,end,after=one(NS_START),one(NS_MARK),one('ZEROOS_P3_EXT2_NVME_BEGIN')
    rows=list(re.finditer(r'(?m)^ZEROOS_P3_EXT2_NAMESPACE_SECTOR LBA=([0-9]+) HEX=([0-9a-f]{1024})\r?$',text))
    if not start<end<after or len(rows)!=len(spec['sectors']) or len(re.findall(r'(?m)^ZEROOS_P3_EXT2_NAMESPACE_SECTOR ',text))!=len(rows):raise ValueError('namespace evidence size/order')
    for row,want in zip(rows,spec['sectors']):
        if not start<row.start()<end or int(row[1])!=want['lba'] or row[2]!=want['hex']:raise ValueError('namespace sector mismatch')
    return result
def offline(logzip):
    fsck=shutil.which('e2fsck')
    if not fsck:raise RuntimeError('BLOCKED: e2fsck unavailable')
    with zipfile.ZipFile(logzip) as z,tempfile.TemporaryDirectory() as td:
        if z.testzip() is not None:raise ValueError('ZIP CRC')
        for ram,cpu in ((256,1),(512,2),(2048,4)):
            name=f'ram{ram}-cpu{cpu}.serial.log';matches=[i for i in z.infolist() if i.filename.replace('\\','/').rsplit('/',1)[-1]==name]
            if len(matches)!=1 or matches[0].file_size>8*1024*1024:raise ValueError('missing/ambiguous/oversized '+name)
            text=z.read(matches[0]).decode('utf-8-sig')
            result=verify_log(text);p=Path(td)/'lifecycle.img';p.write_bytes(result)
            print('=== '+name+' ===',flush=True)
            if subprocess.run([fsck,'-fn',str(p)]).returncode or p.read_bytes()!=result:raise ValueError('e2fsck failed or image changed')
            print('PASS: actual RAM evidence SHA256='+sha(result),flush=True)
            result=verify_namespace(text);p=Path(td)/'namespace.img';p.write_bytes(result)
            if subprocess.run([fsck,'-fn',str(p)]).returncode or p.read_bytes()!=result:raise ValueError('namespace e2fsck failed or image changed')
            print('PASS: actual generic namespace evidence SHA256='+sha(result),flush=True)
    print('EXT2_LIFECYCLE_OFFLINE PASS=3 FAIL=0 TOTAL=3')
def self_test():
    result,spec=model();assert json.loads(SPEC.read_text())==spec
    rows=[f"ZEROOS_P3_EXT2_LIFE_SECTOR LBA={p['lba']} HEX={p['hex']}" for p in spec['sectors']]
    log='\n'.join([STAGE]+rows+[MARK,'ZEROOS_P3_EXT2_NVME_BEGIN'])
    assert verify_log(log)==result
    for bad in (log.replace(rows[0],''),log.replace(rows[0],rows[1]),log.replace(rows[0],rows[0][:-1]+'z'),log.replace(MARK,MARK+'\n'+MARK),log.replace(STAGE,STAGE+'\n'+MARK),log.replace(rows[0],rows[0][:-2]+'00') if rows[0][-2:]!='00' else log.replace(rows[0],rows[0][:-2]+'ff')):
        try:verify_log(bad)
        except ValueError:pass
        else:raise AssertionError('bad log accepted')
    for path in ('smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py','src/ext2_lifecycle.rs'):assert (ROOT/path).read_text().count(MARK)==1,path
    result,spec=namespace_model();assert json.loads(NS_SPEC.read_text())==spec
    rows=[f"ZEROOS_P3_EXT2_NAMESPACE_SECTOR LBA={p['lba']} HEX={p['hex']}" for p in spec['sectors']]
    log='\n'.join([NS_START]+rows+[NS_MARK,'ZEROOS_P3_EXT2_NVME_BEGIN'])
    assert verify_namespace(log)==result
    for bad in (log.replace(rows[0],''),log.replace(rows[0],rows[1]),log.replace(NS_MARK,NS_MARK+'\n'+NS_MARK),log.replace(rows[0],rows[0][:-1]+'z')):
        try:verify_namespace(bad)
        except ValueError:pass
        else:raise AssertionError('bad namespace log accepted')
    with tempfile.TemporaryDirectory() as td:
        img=Path(td)/'namespace.img';img.write_bytes(result)
        subprocess.run(['e2fsck','-fn',str(img)],check=True);assert img.read_bytes()==result
    for path in ('smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py','src/ext2_lifecycle.rs'):
        assert (ROOT/path).read_text().count(NS_MARK)==1,path
    print('PASS: independent final image, exact sector evidence, six negative parser cases and five gate/producer contracts')
    print('PASS: general namespace final image and four negative evidence cases')
if __name__=='__main__':
    if len(sys.argv)==3 and sys.argv[1]=='--generate':
        result,spec=model();SPEC.write_text(json.dumps(spec,indent=2)+'\n');Path(sys.argv[2]).write_bytes(result);print(spec['result_sha256'],len(spec['sectors']))
    elif len(sys.argv)==2:offline(sys.argv[1])
    elif len(sys.argv)==1:self_test()
    else:raise SystemExit('usage: check_ext2_lifecycle.py [FULL-log.zip]')
