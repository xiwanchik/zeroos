"""Independent old/new sector recovery model. No real I/O or VM execution."""
from pathlib import Path
import hashlib,json,re,gzip
ROOT=Path(__file__).resolve().parents[1]
SECTOR=512
LBAS=(2,8,24,32,35,40,1024,1032,1040,2032,2040)
MARK='ZEROOS_P3_EXT2_RECOVERY_OK CASES=14 RETRY=10 REJECTS=3 FLUSH_FAIL=1 READBACK_FAIL=1'
def sha(data):return hashlib.sha256(data).hexdigest()
def load():
    base=(ROOT/'fixtures/ext2-nvme-double.img').read_bytes()
    spec=json.loads((ROOT/'tests/ext2-lifecycle-expected.json').read_text())
    assert len(base)==1048576 and sha(base)==spec['base_sha256']=='16c1e704b0443b34cd18225e2aa700185cf0eba960bccf03cf952f5136968941'
    assert tuple(row['lba'] for row in spec['sectors'])==LBAS
    final=bytearray(base)
    for row in spec['sectors']:
        off=row['lba']*SECTOR;payload=bytes.fromhex(row['hex'])
        assert len(payload)==SECTOR and payload!=base[off:off+SECTOR]
        final[off:off+SECTOR]=payload
    assert sha(final)==spec['result_sha256']=='afe93d3939dd608859ed162a7daa3d51ea831b4e487c469131d6842cc1ff1e23'
    return base,bytes(final)
def classify(image,base,final):
    if len(image)!=len(base):return None
    mask,start=0,0
    for bit,lba in enumerate(LBAS):
        off=lba*SECTOR;end=off+SECTOR
        if image[start:off]!=base[start:off]:return None
        sector=image[off:end]
        if sector==final[off:end]:mask|=1<<bit
        elif sector!=base[off:end]:return None
        start=end
    if image[start:]!=base[start:]:return None
    return mask
def rollback(image,base,final):
    mask=classify(image,base,final)
    if mask is None:return None
    if mask in (0,(1<<len(LBAS))-1):return bytes(image)
    result=bytearray(image)
    for bit,lba in enumerate(LBAS):
        if mask&(1<<bit):
            off=lba*SECTOR;result[off:off+SECTOR]=base[off:off+SECTOR]
    return bytes(result)
def main():
    base,final=load();full=(1<<len(LBAS))-1
    for mask in range(full+1):
        image=bytearray(base)
        for bit,lba in enumerate(LBAS):
            if mask&(1<<bit):
                off=lba*SECTOR;image[off:off+SECTOR]=final[off:off+SECTOR]
        assert classify(image,base,final)==mask
        before=bytes(image)
        assert rollback(image,base,final)==(final if mask==full else base)
        assert image==before
    print('PASS: all 2048 old/new sector masks, 2046 partial states, both endpoints preserved')
    transitions=0
    for mask in range(1,full):
        remaining=mask
        while True:
            assert remaining&~mask==0 and remaining<full
            transitions+=1
            if remaining==0:break
            remaining=(remaining-1)&mask
    assert transitions==3**len(LBAS)-1-2**len(LBAS)
    print(f'PASS: {transitions} possible interrupted rollback transitions remain old/partial')
    rejected=0
    for lba in range(len(base)//SECTOR):
        for source in (base,final):
            image=bytearray(source);off=lba*SECTOR
            image[off]=next(v for v in range(256) if v not in (base[off],final[off]))
            before=bytes(image)
            assert classify(image,base,final) is None
            assert rollback(image,base,final) is None and image==before
            rejected+=1
    for image in (base[:-1],base+b'\x00'):
        assert rollback(image,base,final) is None;rejected+=1
    print(f'PASS: {rejected} corrupt/size variants rejected without mutation')
    source=(ROOT/'src/ext2.rs').read_text()
    order=re.search(r'LIFE_WRITE_ORDER:\[u64;11\]=\[([^\]]+)\]',source)
    assert order and tuple(sorted(map(int,order[1].split(','))))==LBAS
    restore=source.split('fn life_restore_sectors<',1)[1].split('fn life_recover<',1)[0]
    assert 'limit>mask.count_ones()' in restore and 'disk.write_blocks(lba,1,&raw[at..at+512])' in restore and 'remaining&=!(1u16<<bit)' in restore and 'if restored==limit{break;}' in restore
    recovery=source.split('fn life_recover<',1)[1].split('struct LifeRecoveryVolume',1)[0]
    at=0
    for token in ('life_recovery_mask(disk,stage)?','mask==0 || mask==LIFE_RECOVERY_FULL','life_finish_recovery(disk,stage,mask)','life_restore_sectors(disk,mask,mask.count_ones())?','disk.flush()','life_recovery_mask(disk,stage)?!=0'):
        at=recovery.index(token,at)+len(token)
    # All previous recovery probes remain mandatory and propagate errors;
    # the new generic namespace probe is appended before success.
    double=source.split('fn double_test()',1)[1].split('pub(crate) fn self_test()',1)[0]
    assert 'lifecycle::probe()?;life_recovery_probe()?;binary_intent_probe()?;lifecycle::namespace_probe()?;sector_journal::probe()?;Ok(())' in double
    for path in ('src/ext2.rs','smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py'):
        assert (ROOT/path).read_text().count(MARK)==1,path
    assert 'python3 tests/check_ext2_interrupted_commit.py | tee evidence/recovery-model.txt' in (ROOT/'.github/workflows/ci.yml').read_text()
    # Independent host cut oracle and recovery harness source contracts.
    raw=gzip.decompress((ROOT/'tests/nvme-ext2-test.img.gz').read_bytes())
    spec=json.loads((ROOT/'tests/ext2-persistence-expected.json').read_text())
    assert len(raw)==spec['disk_size']==74727936 and sha(raw)==spec['base_disk_sha256']
    start=spec['partition_start_lba']*512
    assert raw[start:start+len(base)]==base
    cut_order=(2032,2040,24,32,35,1040,8,1032,2,1024,40)
    assert tuple(map(int,order[1].split(',')))==cut_order
    hashes=set()
    for count in (1,3,5,10):
        cut_lbas=(cut_order[0],cut_order[2],cut_order[9]) if count==3 else cut_order[:count]
        partial=bytearray(raw)
        for lba in cut_lbas:
            offset=lba*SECTOR;at=start+offset
            partial[at:at+SECTOR]=final[offset:offset+SECTOR]
        digest=sha(partial)
        assert digest not in (sha(raw),spec['result_disk_sha256']) and digest not in hashes
        hashes.add(digest)
        assert classify(partial[start:start+len(base)],base,final)==sum(1<<LBAS.index(n) for n in cut_lbas)
        assert partial[:start]==raw[:start] and partial[start+len(base):]==raw[start+len(base):]
        print(f'PASS: independent full disk cut {count} SHA256={digest}')
    cut=source.split('fn fixture_recovery_cut<',1)[1].split('fn fixture_recovery_rollback<',1)[0]
    assert 'runtime_partition(disk,4)' in cut and 'compare_disk(disk,None)?' in cut and 'let mask=match count{1=>1u16,3=>517,5=>31,10=>1023,_=>return Err(Error::Unsupported)}' in cut and 'mask&(1u16<<bit)==0' in cut
    assert 'disk.flush()' not in cut
    roll=source.split('fn fixture_recovery_rollback<',1)[1].split('fn fixture_recovery_recut<',1)[0]
    assert 'runtime_partition(disk,4)' in roll and 'before==0 || before>=LIFE_RECOVERY_FULL' in roll
    assert roll.count('life_recovery_mask(&mut volume,&stage)')==1 # actual rollback (scope below) plus recut separately
    assert 'life_finish_recovery(&mut volume,&stage,before)?!=0' in roll
    assert 'classification!=Err(Error::Format) || adapter.writes!=0 || adapter.flushes!=0' in roll
    # Independent intermediate oracle: sectors 0,1 restored, 2..4 remain new.
    recut_image=bytearray(raw)
    for lba in cut_order[2:5]:
        offset=lba*SECTOR;at=start+offset
        recut_image[at:at+SECTOR]=final[offset:offset+SECTOR]
    recut_digest=sha(recut_image)
    assert recut_digest not in hashes and recut_digest not in (sha(raw),spec['result_disk_sha256'])
    assert classify(recut_image[start:start+len(base)],base,final)==sum(1<<LBAS.index(n) for n in cut_order[2:5])
    assert rollback(recut_image[start:start+len(base)],base,final)==base
    print('PASS: independent repeated-cut full disk SHA256='+recut_digest)
    corrupt=bytearray(raw)
    for lba in cut_order[:5]:
        offset=lba*SECTOR;at=start+offset
        corrupt[at:at+SECTOR]=final[offset:offset+SECTOR]
    corrupt[start+2047*SECTOR]^=1
    assert classify(corrupt[start:start+len(base)],base,final) is None
    assert rollback(corrupt[start:start+len(base)],base,final) is None
    assert sha(corrupt) not in hashes and sha(corrupt)!=recut_digest
    print('PASS: independent unknown-sector image SHA256='+sha(corrupt))
    recut=source.split('fn fixture_recovery_recut<',1)[1].split('struct LifeRecoveryDisk',1)[0]
    assert 'before!=31' in recut and 'life_restore_sectors(&mut volume,before,2)?!=28' in recut and 'life_recovery_mask(&mut volume,&stage)?!=28' in recut
    assert 'flush()' not in recut
    n=(ROOT/'src/nvme.rs').read_text();p=(ROOT/'persistence.ps1').read_text();q=(ROOT/'qmp-input.ps1').read_text();smoke=(ROOT/'smoke.ps1').read_text()
    assert 'EXT2_LIFE_WRITE_TARGET|EXT2_LIFE_CUT_TARGET|EXT2_LIFE_ROLLBACK_TARGET' in n
    assert 'command(1,1,self.data,lba as u32,(lba>>32) as u32,1<<30)' in n
    host=p.split('function Invoke-ZeroRecoveryTest',1)[1]
    assert host.count('New-ZeroFlash -Pair $Pair')==1 and "$phases=if ($WorkspaceUser){@('cut','recover','read')}elseif ($RepeatCut) {@('cut','recut','recover')} elseif ($RejectCorruption) {@('cut','reject')} else {@('cut','recover')}" in host and 'foreach ($phase in $phases)' in host
    at=0
    for token in ('Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase','$proc.Kill()','cut_host_kill=1','$proc.WaitForExit(15000)','$exitCode=$proc.ExitCode','Assert-ZeroRecoveryLog','Get-FileHash -LiteralPath $private'):
        at=host.index(token,at)+len(token)
    cut=q.split("elseif ($PersistencePhase -eq 'cut')",1)[1].split('} else {',1)[0]
    assert 'CUT_READY' in cut and 'return # NO QMP quit.' in cut and "execute='quit'" not in cut
    assert "($effectiveMode -eq 'FULL' -and $recoveryStatus -ne 'PASS')" in smoke
    assert 'foreach ($cut in @(1,3,5,10)) { Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout $cut }' in smoke
    assert '$cutOrder=@(2032,2040,24,32,35,1040,8,1032,2,1024,40)' in host and '$cutOrder[0..($CutWrites-1)]' in host
    assert '$mask=(1 -shl $CutWrites)-1' in p and 'WRITES=$CutWrites MASK=$mask' in p and 'BEFORE=$mask AFTER=0' in p
    assert '-PersistencePhase $phase -RecoveryCutWrites $CutWrites' in host
    assert "$keys+=@('o','n','e')" in q and "$keys+=@('t','e','n')" in q
    assert "foreach ($case in @('recovery-1','recovery-3','recovery','recovery-10','recovery-repeat','recovery-reject'))" in (ROOT/'.github/workflows/ci.yml').read_text()
    assert 'Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -RepeatCut' in smoke
    assert 'recut_host_kill=1' in host and 'expected_recut_sha256=$recutHash' in host and "elseif ($phase -eq 'recut') {$recutHash}" in host
    assert 'if ($RepeatCut){$mask=28}' in p and 'ROLLBACK_CUT_FUA BEFORE=31 AFTER=28 WRITES=2' in p
    recut_q=q.split("elseif ($PersistencePhase -eq 'recut')",1)[1].split('} else {',1)[0]
    assert 'ROLLBACK_CUT_READY' in recut_q and 'return # NO QMP quit.' in recut_q and "execute='quit'" not in recut_q
    assert '$mask=517' in p and '$cutOrder[0],$cutOrder[2],$cutOrder[9]' in host
    assert 'Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -RejectCorruption' in smoke
    assert 'host_corruption_lba=2047' in host and '$handle.Flush($true)' in host and "elseif ($phase -eq 'reject') {$rejectHash}" in host
    assert 'ROLLBACK_REJECT_OK WRITES=0 FLUSHES=0' in p and 'ROLLBACK_REJECT_READY' in q
    print('MODEL/STATIC ONLY: actual forced VM termination, corruption rejection and recovery require Windows FULL; no torn-sector repair')
if __name__=='__main__':main()
