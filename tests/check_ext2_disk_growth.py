"""Validate real guest readback and optionally run independent e2fsck on reconstructed image."""
from pathlib import Path
import hashlib,json,re,shutil,subprocess,sys,tempfile,zipfile
ROOT=Path(__file__).resolve().parents[1]
EXPECTED=json.loads((ROOT/'tests/ext2-growth-expected.json').read_text())

def sha(data): return hashlib.sha256(data).hexdigest()

def verify_log(text,last=None):
    def marker(pattern):
        nonlocal last
        rows=list(re.finditer(r'(?m)^'+pattern+r'\r?$',text))
        if len(rows)!=1 or rows[0].start()<=last: raise ValueError('missing/duplicate/out-of-order '+pattern)
        last=rows[0].start()
    if last is None:
        last=-1;marker('ZEROOS_P3_EXT2_NVME_DONE')
    for pat in ('ZEROOS_P3_EXT2_COMMIT_FLUSH SECTORS=14','ZEROOS_P3_EXT2_COMMIT_DMA: 1106','ZEROOS_P3_EXT2_COMMIT_STOP_OK'):marker(pat)
    rows=list(re.finditer(r'(?m)^ZEROOS_P3_EXT2_DISK_SECTOR LBA=([0-9]+) HEX=([0-9a-f]{1024})\r?$',text))
    if len(rows)!=14 or len(re.findall(r'(?m)^ZEROOS_P3_EXT2_DISK_SECTOR ',text))!=14:raise ValueError('missing or malformed sector evidence')
    base=(ROOT/'fixtures/ext2-nvme-double.img').read_bytes()
    if sha(base)!=EXPECTED['base_sha256']:raise ValueError('base image differs')
    out=bytearray(base)
    for row,want in zip(rows,EXPECTED['sectors']):
        lba=int(row[1]);data=bytes.fromhex(row[2])
        if row.start()<=last or lba!=want['lba'] or row[2]!=want['hex']:raise ValueError('invalid sector evidence')
        out[lba*512:(lba+1)*512]=data;last=row.start()
    for pat in ('ZEROOS_P3_EXT2_DISK_COMPARE BLOCKS=2048 BYTES=1048576','ZEROOS_P3_EXT2_REOPEN_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_REOPEN_STOP_OK','ZEROOS_P3_EXT2_DISK_GROWTH_OK BYTES=8490 SECTORS=14'):marker(pat)
    if sha(out)!=EXPECTED['result_sha256']:raise ValueError('result image differs')
    return bytes(out)

def offline(logzip):
    fsck=shutil.which('e2fsck')
    if not fsck:raise RuntimeError('BLOCKED: e2fsck unavailable')
    names=[f'ram{ram}-cpu{cpu}.serial.log' for ram,cpu in ((256,1),(512,2),(2048,4))]
    with zipfile.ZipFile(logzip) as z, tempfile.TemporaryDirectory() as td:
        if z.testzip() is not None:raise ValueError('invalid log ZIP CRC')
        for name in names:
            entries=[i for i in z.infolist() if i.filename.replace('\\','/').rsplit('/',1)[-1]==name]
            if len(entries)!=1 or entries[0].file_size>8*1024*1024:raise ValueError('missing/ambiguous/oversized '+name)
            result=verify_log(z.read(entries[0]).decode('utf-8-sig'))
            target=Path(td)/'readback.img';target.write_bytes(result)
            print('=== '+name+' ===',flush=True)
            rc=subprocess.run([fsck,'-fn',str(target)],check=False).returncode
            if rc!=0 or target.read_bytes()!=result:raise ValueError('e2fsck failed or changed reconstructed image')
            print('PASS: readback reconstructed from actual sector evidence, SHA256='+sha(result),flush=True)
    print('EXT2_DISK_GROWTH_OFFLINE PASS=3 FAIL=0 TOTAL=3')

def self_test():
    # Synthetic log only: validates parser against independently generated expected bytes.
    log='\n'.join(['ZEROOS_P3_EXT2_NVME_DONE','ZEROOS_P3_EXT2_COMMIT_FLUSH SECTORS=14','ZEROOS_P3_EXT2_COMMIT_DMA: 1106','ZEROOS_P3_EXT2_COMMIT_STOP_OK']+[f"ZEROOS_P3_EXT2_DISK_SECTOR LBA={p['lba']} HEX={p['hex']}" for p in EXPECTED['sectors']]+['ZEROOS_P3_EXT2_DISK_COMPARE BLOCKS=2048 BYTES=1048576','ZEROOS_P3_EXT2_REOPEN_DMA: 1500','ZEROOS_P3_EXT2_REOPEN_STOP_OK','ZEROOS_P3_EXT2_DISK_GROWTH_OK BYTES=8490 SECTORS=14'])
    assert sha(verify_log(log))==EXPECTED['result_sha256']
    for bad in (log.replace('COMMIT_DMA: 1106','COMMIT_DMA: 1105'),log.replace('LBA=73 HEX=','LBA=72 HEX='),log.replace(EXPECTED['sectors'][0]['hex'],'0'*1024),log+'\n'+log.splitlines()[4],log.replace('ZEROOS_P3_EXT2_REOPEN_STOP_OK','')):
        try:verify_log(bad)
        except ValueError:pass
        else:raise AssertionError('bad log accepted')
    print('PASS: synthetic evidence parser, five negative cases (not VM execution)')

if __name__=='__main__':
    if len(sys.argv)==2:offline(sys.argv[1])
    elif len(sys.argv)==1:self_test()
    else:raise SystemExit('usage: check_ext2_disk_growth.py [FULL-log.zip]')
