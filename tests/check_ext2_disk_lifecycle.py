"""Validate actual NVMe namespace commit evidence; no guest execution in self-test."""
from pathlib import Path
import hashlib,json,re,sys,zipfile,tempfile,shutil,subprocess
from check_ext2_lifecycle import BASE,SPEC,sha
from check_ext2_disk_growth import verify_log as verify_growth
START='ZEROOS_P3_EXT2_DISK_GROWTH_OK BYTES=8490 SECTORS=14'
BEFORE=['ZEROOS_P3_EXT2_LIFE_RESET_FLUSH SECTORS=14','ZEROOS_P3_EXT2_LIFE_RESET_DMA: 1106','ZEROOS_P3_EXT2_LIFE_RESET_STOP_OK','ZEROOS_P3_EXT2_LIFE_BASE_OK BLOCKS=2048','ZEROOS_P3_EXT2_LIFE_COMMIT_FLUSH SECTORS=11','ZEROOS_P3_EXT2_LIFE_COMMIT_DMA: 1103','ZEROOS_P3_EXT2_LIFE_COMMIT_STOP_OK']
AFTER=['ZEROOS_P3_EXT2_LIFE_DISK_COMPARE BLOCKS=2048 BYTES=1048576','ZEROOS_P3_EXT2_LIFE_REOPEN_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_LIFE_REOPEN_STOP_OK','ZEROOS_P3_EXT2_LIFE_DISK_OK SECTORS=11']
PREFIX='ZEROOS_P3_EXT2_LIFE_DISK_SECTOR '

def verify_log(text):
    spec=json.loads(SPEC.read_text());base=BASE.read_bytes();out=bytearray(base)
    if sha(base)!=spec['base_sha256']:raise ValueError('base mismatch')
    last=-1
    def marker(pattern):
        nonlocal last
        rows=list(re.finditer(r'(?m)^'+pattern+r'\r?$',text))
        if len(rows)!=1 or rows[0].start()<=last:raise ValueError('missing/duplicate/out-of-order '+pattern)
        last=rows[0].start()
    marker(START)
    for pat in BEFORE:marker(pat)
    rows=list(re.finditer(r'(?m)^'+PREFIX+r'LBA=([0-9]+) HEX=([0-9a-f]{1024})\r?$',text))
    if len(rows)!=11 or len(spec['sectors'])!=11 or len(re.findall(r'(?m)^'+PREFIX,text))!=11:raise ValueError('invalid sector count')
    for row,want in zip(rows,spec['sectors']):
        n=int(row[1]);h=row[2]
        if row.start()<=last or n!=want['lba'] or h!=want['hex']:raise ValueError('invalid disk sector')
        out[n*512:(n+1)*512]=bytes.fromhex(h);last=row.start()
    for pat in AFTER:marker(pat)
    if sha(out)!=spec['result_sha256']:raise ValueError('result mismatch')
    return bytes(out)

def synthetic_rows():
    return BEFORE+[f"{PREFIX}LBA={p['lba']} HEX={p['hex']}" for p in json.loads(SPEC.read_text())['sectors']]+[p.replace('[1-9][0-9]{3,}','1500') for p in AFTER]

def self_test():
    from check_ext2_lifecycle import model
    result,_=model();rows=[START]+synthetic_rows();log='\n'.join(rows)
    assert verify_log(log)==result
    for i in range(len(rows)):
        bads=[rows[:i]+rows[i+1:],rows[:i]+[rows[i]]+rows[i:]]
        if i+1<len(rows):bads.append(rows[:i]+[rows[i+1],rows[i]]+rows[i+2:])
        if rows[i].startswith(PREFIX):bads.append(rows[:i]+[rows[i][:-1]+('0' if rows[i][-1]!='0' else '1')]+rows[i+1:])
        for bad in bads:
            try:verify_log('\n'.join(bad))
            except ValueError:pass
            else:raise AssertionError('bad evidence accepted')
    # Model actual on-disk transition: grow, restore only authorized sectors, commit namespace.
    from check_ext2_disk_growth import EXPECTED
    base=BASE.read_bytes();out=bytearray(base)
    for p in EXPECTED['sectors']:
        n=p['lba'];out[n*512:(n+1)*512]=bytes.fromhex(p['hex'])
    assert sha(out)==EXPECTED['result_sha256']
    for p in EXPECTED['sectors']:
        n=p['lba'];out[n*512:(n+1)*512]=base[n*512:(n+1)*512]
    assert out==base
    spec=json.loads(SPEC.read_text())
    for p in spec['sectors']:
        n=p['lba'];out[n*512:(n+1)*512]=bytes.fromhex(p['hex'])
    assert bytes(out)==result
    source=(BASE.parents[1]/'src/ext2.rs').read_text()
    allow=re.search(r'LIFE_WRITE_ORDER:\[u64;11\]=\[([^\]]+)\]',source)
    assert allow and sorted(map(int,allow[1].split(',')))==[p['lba'] for p in spec['sectors']]
    print('PASS: independent grow/restore/lifecycle model, exact allowlist, strict disk readback parser and negative cases')

def offline(logzip):
    fsck=shutil.which('e2fsck')
    if not fsck:raise RuntimeError('BLOCKED: e2fsck unavailable')
    with zipfile.ZipFile(logzip) as z,tempfile.TemporaryDirectory() as td:
        if z.testzip() is not None:raise ValueError('ZIP CRC')
        for ram,cpu in ((256,1),(512,2),(2048,4)):
            name=f'ram{ram}-cpu{cpu}.serial.log'
            entries=[i for i in z.infolist() if i.filename.replace(chr(92),'/').rsplit('/',1)[-1]==name]
            if len(entries)!=1 or entries[0].file_size>8*1024*1024:raise ValueError('missing/ambiguous/oversized '+name)
            log=z.read(entries[0]).decode('utf-8-sig');verify_growth(log);result=verify_log(log);p=Path(td)/'lifecycle.img';p.write_bytes(result)
            print('=== '+name+' ===',flush=True)
            if subprocess.run([fsck,'-fn',str(p)]).returncode or p.read_bytes()!=result:raise ValueError('e2fsck failed or changed image')
            print('PASS: actual NVMe readback SHA256='+sha(result),flush=True)
    print('EXT2_DISK_LIFECYCLE_OFFLINE PASS=3 FAIL=0 TOTAL=3')

if __name__=='__main__':
    if len(sys.argv)==2:offline(sys.argv[1])
    elif len(sys.argv)==1:self_test()
    else:raise SystemExit('usage: check_ext2_disk_lifecycle.py [FULL-log.zip]')
