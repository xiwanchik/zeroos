"""Independent expected full raw-disk transition and cold-boot evidence model.
This does not execute Rust, QEMU, or PowerShell. A successful FULL must run
both extra VMs on a private disk, not merely pass this model.
"""
from pathlib import Path
import gzip, hashlib, json, re, sys, zipfile
from check_ext2_lifecycle import BASE, SPEC, model
ROOT=Path(__file__).resolve().parents[1]
sha=lambda b:hashlib.sha256(b).hexdigest()
expected=json.loads((ROOT/'tests/ext2-persistence-expected.json').read_text())
spec=json.loads(SPEC.read_text())

def check_disk():
    raw=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes())
    pos=expected['partition_start_lba']*512
    assert len(raw)==expected['disk_size']==74727936
    assert sha(raw)==expected['base_disk_sha256']
    pin=json.loads((ROOT/'tests/p03-baseline.json').read_text())
    assert sha(raw).upper()==pin['fixtures']['nvme-ext2-test.img']
    assert raw[pos:pos+1048576]==BASE.read_bytes()
    final,_=model();result=bytearray(raw);result[pos:pos+len(final)]=final
    assert sha(result)==expected['result_disk_sha256']
    assert sha(final)==expected['partition_sha256']==spec['result_sha256']
    changed=[i for i in range(len(final)//512) if final[i*512:(i+1)*512]!=raw[pos+i*512:pos+(i+1)*512]]
    assert changed==[s['lba'] for s in spec['sectors']]
    result[0]^=1;assert sha(result)!=expected['result_disk_sha256']
    print('PASS: independent full disk hash, unchanged outside ext2, exactly 11 sectors, wrong-disk mutation rejected')

START=['BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY']
WRITE=['ZEROOS_P3_EXT2_LIFE_BASE_OK BLOCKS=2048','ZEROOS_P3_EXT2_LIFE_COMMIT_FLUSH SECTORS=11','ZEROOS_P3_EXT2_LIFE_COMMIT_DMA: 1103','ZEROOS_P3_EXT2_LIFE_COMMIT_STOP_OK']
SECTORS=['ZEROOS_P3_EXT2_LIFE_DISK_SECTOR LBA='+str(s['lba'])+' HEX='+s['hex'] for s in spec['sectors']]
END=['ZEROOS_P3_EXT2_LIFE_DISK_COMPARE BLOCKS=2048 BYTES=1048576',r'ZEROOS_P3_EXT2_LIFE_REOPEN_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_LIFE_REOPEN_STOP_OK','ZEROOS_P3_QUIESCE_ALREADY_STOPPED','ZEROOS_P3_QUIESCE_STOP_OK']
def valid(text,phase):
    if re.search(r'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED',text):return False
    if phase=='read' and re.search(r'(?m)^ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)',text):return False
    if len(re.findall(r'(?m)^ZEROOS_P3_EXT2_LIFE_DISK_SECTOR ',text))!=11:return False
    last=-1
    for p in START+(WRITE if phase=='write' else [])+SECTORS+END+['ZEROOS_P3_EXT2_PERSIST_'+phase.upper()+'_OK']:
        m=list(re.finditer(r'(?m)^'+p+r'\r?$',text))
        if len(m)!=1 or m[0].start()<=last:return False
        last=m[0].start()
    return not re.search(r'(?m)^ZEROOS_P3_EXT2_PERSIST_'+('READ' if phase=='write' else 'WRITE')+r'_OK\r?$',text)

def exercise(real):
    count=0
    for phase in ('write','read'):
        rows=START+(WRITE if phase=='write' else [])+SECTORS+END+['ZEROOS_P3_EXT2_PERSIST_'+phase.upper()+'_OK']
        rows=[r.replace('[1-9][0-9]{3,}',real) for r in rows]
        assert valid('\n'.join(rows),phase) and valid('\r\n'.join(rows),phase)
        for i in range(len(rows)):
            bad=[rows[:i]+rows[i+1:],rows[:i]+[rows[i]]+rows[i:]]
            if i+1<len(rows):bad.append(rows[:i]+[rows[i+1],rows[i]]+rows[i+2:])
            if rows[i] in SECTORS:bad.append(rows[:i]+[rows[i][:-1]+('1' if rows[i][-1]=='0' else '0')]+rows[i+1:])
            for b in bad:assert not valid('\n'.join(b),phase);count+=1
        assert not valid('\n'.join(rows+['ZEROOS PANIC']),phase);count+=1
        other='READ' if phase=='write' else 'WRITE'
        assert not valid('\n'.join(rows+['ZEROOS_P3_EXT2_PERSIST_'+other+'_OK']),phase);count+=1
        if phase=='read':
            for w in WRITE:
                assert not valid('\n'.join(rows[:2]+[w]+rows[2:]),phase);count+=1
    print(f'PASS: cold-boot evidence model, {count} invalid variants rejected')

def source_contract():
    p=(ROOT/'persistence.ps1').read_text();smoke=(ROOT/'smoke.ps1').read_text();n=(ROOT/'src/nvme.rs').read_text();t=(ROOT/'src/terminal.rs').read_text();q=(ROOT/'qmp-input.ps1').read_text()
    # Each protocol owns one separate private disk. The recovery gate has
    # its own source contract; do not let its markers satisfy the clean
    # persistence checks or mistake its separate disk for a second clean disk.
    assert p.count('function Invoke-ZeroPersistenceTest(')==1
    assert p.count('function Invoke-ZeroRecoveryTest(')==1
    assertions,host=p.split('function Invoke-ZeroPersistenceTest(',1)
    clean,recovery=host.split('function Assert-ZeroRecoveryLog(',1)
    assert 'function Invoke-ZeroRecoveryTest(' in recovery
    assert 'New-ZeroFlash -Pair $Pair' not in assertions
    assert clean.count('New-ZeroFlash -Pair $Pair')==1
    assert recovery.count('New-ZeroFlash -Pair $Pair')==1
    assert 'Invoke-ZeroRecoveryTest' not in clean
    p=assertions+clean
    body=n.split('pub(crate) fn ext2_user_mutation',1)[1].split('pub fn read(',1)[0]
    assert 'self.with_session(EXT2_LIFE_WRITE_TARGET' in body and 'commit_fixture_lifecycle_plan(disk,payload,steps,copy_data,names,initial_len)' in body
    read=body.split('pub(crate) fn ext2_persistence_read',1)[1]
    assert 'EXT2_LIFE_WRITE_TARGET' not in read and 'EXT2_LIFE_REOPEN_TARGET,false,false' in read and 'self.quiesce().is_ok()' in read
    assert 'Command::PersistWrite | Command::PersistRead' in t and 'let write=cmd==Command::PersistWrite' in t
    for marker in WRITE+END+START:assert marker in p,marker
    assert "$phases=if ($Batch){@('write','update','read')}else{@('write','read')}" in p and 'foreach ($phase in $phases)' in p and p.count('New-ZeroFlash -Pair $Pair')==1
    assert "$flash.Nvme.Replace('snapshot=on','snapshot=off')" in p
    assert '$proc.WaitForExit(15000)' in p and 'Get-FileHash -LiteralPath $private' in p
    # Fix1: preserve the actual Process handle until exit, fail closed on all
    # three failure modes and never write a synthetic zero exit code.
    ordered = ['Start-Process -FilePath $Pair.Qemu', '$processHandle=$proc.Handle',
               'Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase',
               '${phase}_qmp_quit_ack=1', '$exited=$proc.WaitForExit(15000)',
               'if (-not $exited)', '$exitCode=$proc.ExitCode',
               'if ($null -eq $exitCode)', '${phase}_exit_code=$exitCode',
               'if ($exitCode -ne 0)', '$proc.Dispose();$proc=$null',
               'Assert-ZeroPersistenceLog $evidence $phase $spec', 'Assert-ZeroUserMutationLog $evidence $phase',
               '$hash=(Get-FileHash -LiteralPath $private', '${phase}_status=PASS']
    start = 0
    for token in ordered:
        start = p.index(token,start)+len(token)
    assert '${phase}_exit_code=0' not in p and '${phase}_exit_code=UNAVAILABLE' in p
    assert 'QEMU exit timeout (15000ms after QMP quit)' in p
    assert 'QEMU exited with code $exitCode' in p
    assert 'persistence=$persistenceStatus' in smoke and "($effectiveMode -eq 'FULL' -and $persistenceStatus -ne 'PASS')" in smoke
    assert "Send-Qmp @{execute='quit'}" in q and '-PersistencePhase $phase' in p
    print('PASS: two-boot host/guest integration and snapshot scope (static)')

if __name__=='__main__':
    check_disk();exercise('1542');source_contract()
    if len(sys.argv)==2:
        from check_ext2_disk_lifecycle import verify_log
        with zipfile.ZipFile(sys.argv[1]) as z:
            for ram,cpu in ((256,1),(512,2),(2048,4)):
                name=f'ram{ram}-cpu{cpu}.serial.log';entry=next(i for i in z.namelist() if i.replace('\\','/').endswith('/'+name));data=z.read(entry).decode()
                assert sha(verify_log(data))==expected['partition_sha256']
                print('PASS: prior actual lifecycle readback',name)
