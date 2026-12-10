"""Independent package/derived disk oracle and assembly rebuild; not VM execution."""
from pathlib import Path
import hashlib, struct, tempfile, subprocess
from prepare_ext2_nvme_fixture import prepare
from make_p4_packages import build
r=Path(__file__).resolve().parents[1]
base=prepare(r).read_bytes();disk=build(base)
assert hashlib.sha256(disk).hexdigest().upper()==(r/'tests/p4-packages.sha256').read_text().strip()
with tempfile.TemporaryDirectory() as td:
    for name in ('shell','package_cat','package_service'):
        obj=Path(td)/'app.o';raw=Path(td)/'app.bin'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(r/f'apps/{name}.S'),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(raw)],check=True)
        assert raw.read_bytes()==(r/f'apps/{name}.bin').read_bytes()
        assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(obj)],text=True)
# Independent geometry and chain walk, restore *only* new directory entries,
# allocated sectors and corresponding mirrored FAT entries. Every other byte
# (including all GPT, ext2, FAT16, NTFS and exFAT data) must match the P3 pin.
start=8192*512;fat=start+32*512;mirror=start+582*512;data=start+1132*512
cluster=lambda c:data+(c-2)*512
u32=lambda at:struct.unpack_from('<I',disk,at)[0]
assert disk[fat:fat+550*512]==disk[mirror:mirror+550*512]
root=cluster(7);restored=bytearray(disk);used=set();contents={}
expected=[b'SHELL   ZPK',b'CAT     ZPK',b'SERVICE ZPK',b'BAD     ZPK',b'PKGINFO TXT']
for i,name in enumerate(expected):
    at=root+64+i*32;e=disk[at:at+32];assert e[:11]==name and e[11]==0x20
    c=struct.unpack_from('<H',e,26)[0];size=struct.unpack_from('<I',e,28)[0];out=b''
    while len(out)<size:
        assert 11<=c<65537 and c not in used;used.add(c)
        a=cluster(c);out+=disk[a:a+512]
        for p in (fat+c*4,mirror+c*4):
            assert base[p:p+4]==bytes(4);restored[p:p+4]=base[p:p+4]
        assert base[a:a+512]==bytes(512);restored[a:a+512]=base[a:a+512]
        c=u32(fat+c*4)&0xfffffff
    assert c>=0xffffff8 and not any(out[size:]);contents[name]=out[:size]
    assert base[at:at+32]==bytes(32);restored[at:at+32]=base[at:at+32]
assert restored==base
for role,name,app in zip((1,2,3),expected,('shell','package_cat','package_service')):
    p=contents[name];assert p[:12]==b'ZEROZPK1'+bytes([1,role,1,0]) and p[48:64]==bytes(16)
    n=struct.unpack_from('<I',p,12)[0];elf=p[64:];assert n==len(elf) and p[16:48]==hashlib.sha256(elf).digest()
    assert elf[:7]==b'\x7fELF\x02\x01\x01' and struct.unpack_from('<Q',elf,24)[0]==0x400000000000
    code=(r/f'apps/{app}.bin').read_bytes();assert elf[4096:]==code
    assert struct.unpack_from('<IIQQQQQQ',elf,64)==(1,5,4096,0x400000000000,0x400000000000,len(code),len(code),4096)
bad=contents[expected[3]];good=contents[expected[0]]
assert bad[:-1]==good[:-1] and bad[-1]==good[-1]^1 and bad[16:48]!=hashlib.sha256(bad[64:]).digest()
assert contents[expected[4]]==b'ZEROOS_P4_DISK_FILE_CONTENT\r\n'
s=(r/'src/package.rs').read_text();u=(r/'src/user.rs').read_text();t=(r/'src/terminal.rs').read_text();q=(r/'qmp-input.ps1').read_text()
assert 'sha256(image)!=head[16..48]' in s and 'head[9]!=role as u8' in s and 'raw.len()!=HEADER+n' in s
assert 'storage.user_file_at(path,true,0,raw)?!=size' in s and 'verify(raw,role)' in s
assert 't.file_probe=role==Role::Cat' in u and 'dst.process.uid!=uid' in u and 'if uid!=abi::UID_GUEST{return Some(-13);}' in u
assert 'q.push(Message{sender:0,value})' in u and 'if op==abi::IPC_WAIT{None}else{Some(-11)}' in u
assert 'let Some(result)=self.ipc_request(index,ptr,len) else{continue;}' in u and 'service_waiting' in u
assert 'crate::package::load(storage,&mut read_buffer,path,role)' in t and 'tasks.spawn_package(frames,image,role)' in t
assert 'Err(crate::vfs::Error::Format)=>console.line("ZEROOS_P4_PACKAGE_REJECTED")' in t
assert 'tasks.reap_for(frames,Some(pid))' in t and 'ZEROOS_P4_SERVICE_WAITING' in q
assert 'Test-PackageLifecycle $data' in (r/'smoke.ps1').read_text() and '.package-integrity.txt' in (r/'.github/workflows/ci.yml').read_text()
print('PASS: independently rebuilt native packages, SHA-256 envelope, exact private FAT32 derivative, role and blocking-service wiring (static/model)')

# The old P3 probe rejected entry 3 on the new disk. Check both complete
# layouts from raw FAT directory records, including end-of-directory.
def root_files(image):
    rows=[]
    for c in (2,7):
        for at in range(cluster(c),cluster(c)+512,32):
            entry=image[at:at+32]
            if entry[0]==0:return rows
            if entry[0]==0xe5 or entry[11]&0x18 or entry[11]==0x0f:continue
            name=entry[:8].rstrip()+b'.'+entry[8:11].rstrip()
            rows.append((name.decode(),struct.unpack_from('<I',entry,28)[0]))
    return rows
old=[('HELLO.TXT',900),('EMPTY.TXT',0),('BAD.BIN',512)]
new=old+[(name,64+4096+(r/f'apps/{app}.bin').stat().st_size) for name,app in [('SHELL.ZPK','shell'),('CAT.ZPK','package_cat'),('SERVICE.ZPK','package_service'),('BAD.ZPK','shell')]]+[('PKGINFO.TXT',29)]
assert root_files(base)==old and root_files(disk)==new
nv=(r/'src/nvme.rs').read_text();host=(r/'smoke.ps1').read_text();ci=(r/'.github/workflows/ci.yml').read_text()
assert 'let packages=v.root_entry("fat32",3)?.is_some()' in nv
assert 'v.root_entry("fat32",8)?.is_some()' in nv and 'e.name()?!=name || e.size!=size' in nv
for name,_ in new[3:]:assert name in nv
assert 'BOOT_MODE_NORMAL' in host and 'ENTRIES=8' in host and 'ENTRIES=3' in host and '$otherDirectory' in host
assert 'ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=8' in ci
assert "Wait-Guest 'zsh> ' 1 $shellStart" in q
print('PASS: exact three-entry P3 / eight-entry P4 directory layouts, pinned host and fresh prompt contracts')

# Preserve both old exact P3 counts and separate, mandatory P4 evidence.
assert "$legacyData=$Data.Substring(0,$boundary[0].Index)" in host
assert "$cacheDma=@([regex]::Matches($legacyData," in host and "$ur=@([regex]::Matches($legacyData," in host
assert '$cacheDma.Count -ne 101' in host and '$ur.Count -ne $expectedUser.Count' in host
assert '& python tests/check_package_trace.py $log' in host and '$packageTraceOk = ($LASTEXITCODE -eq 0)' in host
assert '$runtimeOk -and $nvmeOk -and $packageOk -and $packageTraceOk' in host
assert 'python3 tests/check_package_trace.py --self-test' in ci and '& python tests/check_package_trace.py "$matrix/$profile.serial.log"' in ci
assert 'Independent package trace failed' in ci
print('PASS: independent legacy/package trace accounting wired into normal FULL and aggregate')
