"""Independent fw_cfg directory model and source/host integration; not a guest execution."""
from pathlib import Path
import struct,re,zipfile
r=Path(__file__).resolve().parents[1]
main=(r/'src/main.rs').read_text(); smp=(r/'src/smp.rs').read_text(); nv=(r/'src/nvme.rs').read_text(); term=(r/'src/terminal.rs').read_text(); host=(r/'smoke.ps1').read_text(); qmp=(r/'qmp-input.ps1').read_text()
name=b'opt/zeroos/boot-mode'
def entry(key, payload, name=name):
 return struct.pack('>IHH56s',len(payload),key,0,name)
def model(signature,directory,files):
 if signature!=b'QEMU' or len(directory)<4: return False
 n=struct.unpack_from('>I',directory)[0]
 if n>256 or len(directory)<4+n*64: return False
 for i in range(n):
  size,key,_,nm=struct.unpack_from('>IHH56s',directory,4+64*i)
  if nm[:len(name)+1]!=name+b'\0': continue
  return 0x20<=key<0x4000 and size==10 and files.get(key)==b'diagnostic'
 return False
payload=b'diagnostic';good=struct.pack('>I',1)+entry(0x20,payload)
assert model(b'QEMU',good,{0x20:payload})
assert not model(b'QEMU',struct.pack('>I',0),{})
assert not model(b'QEMU',struct.pack('>I',257)+good[4:],{0x20:payload})
assert not model(b'NOPE',good,{0x20:payload})
assert not model(b'QEMU',struct.pack('>I',1)+entry(0x4020,payload),{0x4020:payload})
assert not model(b'QEMU',struct.pack('>I',1)+entry(0x20,payload+b'\0'),{0x20:payload+b'\0'})
assert not model(b'QEMU',struct.pack('>I',1)+entry(0x20,payload,name+b'X'),{0x20:payload})
assert not model(b'QEMU',good,{0x20:b'DIAGNOSTIC'})
assert 'select(0x19)' in main and 'count > 256' in main and 'read::<10>() == *b"diagnostic"' in main
assert '0x510u16' in main and '0x511u16' in main and 'size != 10' in main
assert main.index('let diagnostic = unsafe { diagnostic_boot() }') < main.index('memory::EarlyAllocator::new')
# Common initialization remains outside diagnostic blocks.
for shared in ('cpu::init()','paging::init(&mut allocator)','timer::self_test()','virtio_gpu::self_test','nvme::self_test','smp::self_test','heap::Heap::new','allocator::Frames::new'):
 line=next(l for l in main.splitlines() if shared in l);assert line.startswith('    ') and not line.startswith('        '),shared
for diagnostic in ('memory::self_test','ahci::read_self_test','user::self_test','user::process_self_test','user::process_fault_self_test','user::task_table_self_test','user::elf_native_self_test','heap::self_test','thread::self_test','scheduler::self_test','preempt::self_test'):
 line=next(l for l in main.splitlines() if diagnostic in l);assert line.startswith('        '),diagnostic
assert smp.index('shootdown_test(ap_count, rate, base)')<smp.index('if !dispatch_test(ap_count, rate, base)')<smp.index('SMP_NORMAL_STOP_OK')
assert smp.count('if !stop_aps(ap_count, rate, base)')==2
boot=nv[nv.index('pub unsafe fn self_test('):nv.index('pub struct Runtime')];assert boot.index('let passed=if diagnostic')<boot.index('let stopped=stop_controller(regs)')<boot.index('let disabled=pci::nvme_enable_dma(false)')
assert 'regs.write32(0x14,0) && ready(regs,false)' in nv[nv.index('unsafe fn stop_controller('):nv.index('unsafe fn reg64')]
normal=nv.split('unsafe fn load_boot_data(')[1].split('pub unsafe fn self_test')[0]
assert 'open(regs,db,p)' in normal and 'runtime_partition(&mut disk,0)' in normal and 'load_catalog_app' in normal
assert 'write_blocks' not in normal
assert term.index('if diagnostic {')<term.index('compositor_self_test()')<term.index('let ps2 = keyboard::init()')
assert '$cases = @($normalCases) + @($cases)' in host
assert 'if ($RepeatP03 -and' in host
assert "if ($case.Normal) { $argsLine = $argsLine.Replace('-display none','-display sdl,gl=off') }" in host
assert "else { $argsLine += ' -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic'" in host
assert 'BOOT_MODE_DIAGNOSTIC' in (r/'smoke.py').read_text() and '-fw_cfg' in (r/'smoke.py').read_text()
assert 'if ($Diagnostic)' in (r/'run.ps1').read_text()
assert 'Invoke-ZeroInputTest -Port $qmpPort -Log $log -NormalOnly' in host
assert 'BOOT_NORMAL_INIT_COMPLETE' in host and '$bootOnlyForbidden' in host and 'EFI changed between boot profiles' in host
assert 'Qualified P0.3 environment differs' in host and 'Protected fixture changed' in host
normal_input=qmp.split('if ($NormalOnly) {',1)[1].split('if ($BenchmarkOnly)',1)[0]
for m in ('IDLE_STATS_OK','APPS_LIVE_RECLAIM_OK','TASK SPAWN: 1000','TASK 1000 EXITED','TASK REAPED: 1','TASK TABLE EMPTY','STORAGE LIVE READ: /nvme/hello.txt','STORAGE LIVE READ: /fat32/hello.txt','STORAGE LIVE READ: /ntfs/small.txt','STORAGE LIVE READ: /exfat/contiguous file.bin','MOUSE_LIVE_MOVE_OK','VIRTIO_GPU_COMPOSITOR_READY_OK','VIRTIO_GPU_COMPOSITOR_STOP_OK','FILES_LIVE_OPEN_OK','VIRTIO_GPU_2D_STOP_OK'):
 assert m in (qmp if m=='IDLE_STATS_OK' else normal_input),m
assert 'gpubench' not in normal_input and 'STORAGE_WRITE_SELF_TEST_OK' not in normal_input and 'SETTINGS_SAVE_OK' not in normal_input
print('PASS: bounded fw_cfg mode model, shared init/teardown, normal real-input contract, both modes and same-EFI checks (static/model)')

# Regression: AHCI's valid DMA-frame marker is not allocator FRAME_SELF_TEST_OK.
required=re.findall(r"'([^']+)'",host.split('$required = @(',1)[1].split(')',1)[0])
forbidden=re.findall(r"'([^']+)'",host.split('$forbidden = @(',1)[1].split(')',1)[0])
boot_only=forbidden+re.findall(r"'([^']+)'",host.split('$bootOnlyForbidden = @($forbidden) + @(',1)[1].split(')',1)[0])
assert host.count("$serialLines = $data -split '\\r?\\n'")==2
assert '$required | Where-Object { $serialLines -cnotcontains $_ }' in host
assert '$bootOnlyForbidden | Where-Object { $serialLines -ccontains $_ }' in host
assert '$forbidden | Where-Object { $serialLines -ccontains $_ }' in host
def validate_lines(data, banned):
 lines=set(data.splitlines())
 return [m for m in required if m not in lines], [m for m in banned if m in lines]
for newline in ('\n','\r\n'):
 sample=newline.join(required+['AHCI_IDENTIFY_DMA_FRAME_SELF_TEST_OK','IDLE_TIMER_WAKE_OK'])+newline
 assert 'FRAME_SELF_TEST_OK' in sample
 assert validate_lines(sample,boot_only)==([],[])
 for marker in boot_only:
  assert validate_lines(sample+marker+newline,boot_only)==([],[marker])
 for marker in required:
  assert validate_lines(sample.replace(marker+newline,'PREFIX_'+marker+newline),boot_only)[0]==[marker]
 assert validate_lines(sample+'APPS_LIVE_TERMINAL_OK'+newline,forbidden)==([],[])
print('PASS: exact-line normal boot/runtime marker regression (LF/CRLF, all forbidden markers and missing required markers)')
