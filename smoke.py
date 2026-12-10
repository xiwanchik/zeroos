"""Run after build; requires Python 3, QEMU and an x64 UEFI firmware file."""
import argparse
import hashlib
import re
from pathlib import Path
import subprocess
import tempfile
import time
import socket
import sys

parser = argparse.ArgumentParser()
parser.add_argument('--qemu', default='qemu-system-x86_64')
parser.add_argument('--firmware', required=True)
parser.add_argument('--timeout', type=float, default=60)
a = parser.parse_args()
root = Path(__file__).resolve().parent
if not (root / 'esp/EFI/BOOT/BOOTX64.EFI').is_file():
    raise SystemExit('Build first using build.ps1 or build.sh')
firmware = Path(a.firmware).resolve(strict=True)
import json,shutil
pins=json.loads((root/'tests/p03-baseline.json').read_text())['fixtures']
sys.path.insert(0,str(root / 'tests'))
from prepare_ext2_nvme_fixture import prepare
prepare(root)
def check_fixtures():
    for name in ('read-test.img','nvme-test.img','nvme-ext2-test.img'):
        if hashlib.sha256((root/'fixtures'/name).read_bytes()).hexdigest().upper()!=pins[name]:
            raise SystemExit('FAIL: protected fixture differs: '+name)
check_fixtures()
backing = root / 'fixtures/nvme-ext2-test.img'
backing_hash = hashlib.sha256(backing.read_bytes()).digest()
with tempfile.TemporaryDirectory() as tmp:
    private_backing=Path(tmp)/'nvme-ext2-test.img'
    shutil.copyfile(backing,private_backing)
    log = Path(tmp) / 'serial.log'
    xstate_trace = Path(tmp) / 'xstate.log'
    command = [a.qemu, '-machine', 'q35', '-accel', 'tcg', '-cpu', 'qemu64,+xsave,+avx,+xgetbv1,enforce=on', '-m', '512M', '-smp', '2', '-bios', str(firmware), '-drive', f'format=raw,file=fat:{root / "esp"}', '-drive', f'if=none,id=zero_fixture,format=raw,snapshot=on,file={root / "fixtures/read-test.img"}', '-device', 'ide-hd,drive=zero_fixture,bus=ide.1', '-drive', f'if=none,id=zero_nvme,format=raw,snapshot=on,file={private_backing}', '-device', 'nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0','-vga','std','-device','virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu', '-net', 'none', '-debugcon', f'file:{xstate_trace}', '-global', 'isa-debugcon.iobase=0xe9', '-serial', f'file:{log}', '-monitor', 'none', '-display', 'none', '-no-reboot', '-no-shutdown']
    sys.path.insert(0,str(root / 'tests'))
    from qmp_input import exercise
    with socket.socket() as reservation:
        reservation.bind(('127.0.0.1',0))
        port=reservation.getsockname()[1]
    command += ['-fw_cfg','name=opt/zeroos/boot-mode,string=diagnostic','-qmp',f'tcp:127.0.0.1:{port},server=on,wait=off']
    p = subprocess.Popen(command)
    try:
        deadline = time.monotonic() + a.timeout
        result = ''
        while time.monotonic() < deadline:
            if log.exists():
                result = log.read_text(encoding='ascii', errors='replace')
            if 'ZEROOS_KERNEL_READY' in result or p.poll() is not None:
                break
            time.sleep(.2)
        if 'ZEROOS_KERNEL_READY' in result:
            exercise(port,log)
            end = time.monotonic()+10
            while time.monotonic()<end:
                result=log.read_text(encoding='ascii',errors='replace')
                if all(m in result for m in ['TERMINAL_LIVE_HELP_OK','MOUSE_LIVE_MOVE_OK','MOUSE_LIVE_PRESS_OK','MOUSE_LIVE_RELEASE_OK','DESKTOP_LAYOUT_SELF_TEST_OK','DESKTOP_FRAMEBUFFER_SELF_TEST_OK','DESKTOP_LIVE_OPEN_OK','DESKTOP_LIVE_INFO_OK','DESKTOP_LIVE_TERMINAL_OK','DESKTOP_LIVE_RESUME_OK','WM_LIVE_RESUME_OK','APPS_LIVE_RESUME_OK','FILES_LIVE_RESUME_OK','SETTINGS_RETURN_OK','GFX_RETURN_OK','VIRTIO_GPU_2D_STOP_OK']): break
                if p.poll() is not None: break
                time.sleep(.1)
        print(result)
        ap_rows=re.findall(r'(?m)^ZEROOS_P2_AP_ELF APIC=(\d+) PID=(101[23]) MODE=([12])\r?$',result)
        if len(ap_rows)!=2 or {row[1] for row in ap_rows}!={'1012','1013'} or len({row[0] for row in ap_rows})!=1 or any(row[0]=='0' or row[2]!='2' for row in ap_rows):
            raise RuntimeError('missing fair AP ELF timer progress')
        sleep_markers=['TASK BLOCK: 1014','TASK WAKE: 1014','TASK AP PREEMPT: 1014','TASK AP RECLAIM_OK PID=1014']
        if any(result.splitlines().count(m)!=1 for m in sleep_markers) or [result.index(m) for m in sleep_markers]!=sorted(result.index(m) for m in sleep_markers):
            raise RuntimeError('missing ordered AP sleep/wake/progress/reclaim')
        sleep_rows=re.findall(r'(?m)^ZEROOS_P2_AP_ELF APIC=([1-9]\d*) PID=1014 MODE=2\r?$',result)
        if len(sleep_rows)!=1 or sleep_rows[0]!=ap_rows[0][0]:
            raise RuntimeError('AP sleep worker did not resume on the AP')
        wait_rows=re.findall(r'(?m)^ZEROOS_P2_AP_WAIT PID=1016 TARGET=1015 APIC=([1-9]\d*)\r?$',result)
        fault_rows=re.findall(r'(?m)^ZEROOS_P2_AP_FAULT PID=1017 APIC=([1-9]\d*) VECTOR=6 RIP=70368744177664 MODE=2\r?$',result)
        if len(wait_rows)!=1 or len(fault_rows)!=1 or wait_rows[0]!=fault_rows[0]:
            raise RuntimeError('missing AP wait/fault evidence')
        lifecycle=['TASK ELF PREEMPT: 1015','TASK BLOCK: 1016',f'ZEROOS_P2_AP_WAIT PID=1016 TARGET=1015 APIC={wait_rows[0]}','TASK AP FAULT: 1017 VECTOR: 6',f'ZEROOS_P2_AP_FAULT PID=1017 APIC={fault_rows[0]} VECTOR=6 RIP=70368744177664 MODE=2','TASK 1016 BLOCKED','TASK 1015 CANCELLED','TASK WAKE: 1016','TASK AP EXIT: 1016 STATUS: 77']
        pos=-1
        for marker in lifecycle:
            hits=list(re.finditer(r'(?m)^(?:zero> )?'+re.escape(marker)+r'\r?$',result))
            if len(hits)!=1 or hits[0].start()<=pos:
                raise RuntimeError('AP lifecycle order: '+marker)
            pos=hits[0].start()
        for pid in (1016,1017):
            marker=f'TASK AP RECLAIM_OK PID={pid}'
            if result.splitlines().count(marker)!=1 or result.index(marker)<=pos:
                raise RuntimeError('AP lifecycle reclaim: '+marker)
        if not re.search(r'TASK REAPED: 3\r?\n[\s\S]*TASK TABLE EMPTY',result[pos:]):
            raise RuntimeError('AP lifecycle table did not drain')
        bsp_rows=re.findall(r'(?m)^SMP BSP APIC ID: (\d+)\r?$',result)
        if len(bsp_rows)!=1:
            raise RuntimeError('missing BSP identity')
        last_progress=-1
        for pid in (1018,1019):
            rows=list(re.finditer(rf'(?m)^ZEROOS_P2_EXEC_ADMIT PID={pid} APIC=(\d+) MODE=2\r?$',result))
            if len(rows)!=1:
                raise RuntimeError('EXEC admission missing')
            apic=rows[0][1]
            if (pid==1018 and apic!=bsp_rows[0]) or (pid==1019 and apic!=ap_rows[0][0]):
                raise RuntimeError('EXEC placement mismatch')
            marker=f'TASK {"ELF" if pid==1018 else "AP"} PREEMPT: {pid}'
            progress=list(re.finditer(r'(?m)^(?:zero> )?'+re.escape(marker)+r'\r?$',result))
            if len(progress)!=1 or progress[0].start()<=rows[0].start():
                raise RuntimeError('EXEC actual progress missing')
            last_progress=max(last_progress,progress[0].start())
            if pid==1019 and (result.splitlines().count(f'ZEROOS_P2_AP_ELF APIC={apic} PID={pid} MODE=2')!=1 or result.splitlines().count(f'TASK AP RECLAIM_OK PID={pid}')!=1):
                raise RuntimeError('EXEC AP evidence missing')
        tail=result[last_progress:]
        if any(len(re.findall(rf'(?m)^(?:zero> )?TASK {pid} CANCELLED\r?$',tail))!=1 for pid in (1018,1019)) or not re.search(r'TASK REAPED: 2\r?\n[\s\S]*TASK TABLE EMPTY',tail):
            raise RuntimeError('EXEC task table not drained')
        beg=list(re.finditer(r'(?m)^ZEROOS_P3_ASYNC_BEGIN CID=(\d+)\r?$',result))
        done=list(re.finditer(r'(?m)^ZEROOS_P3_ASYNC_DONE COUNT=32 CID=(\d+) FNV32=86269381\r?$',result))
        bounds=list(re.finditer(r'(?m)^ZEROOS_P3_ASYNC_WORKERS_(START|END)\r?$',result))
        workers=list(re.finditer(r'(?m)^ZEROOS_P3_ASYNC_WORKER PHASE=(START|END) PID=(\d+) SLICES=(\d+) DATA=(\d+)\r?$',result))
        if len(beg)!=1 or len(done)!=1 or [m[1] for m in bounds]!=['START','END'] or len(workers)!=4:
            raise RuntimeError('missing asynchronous NVMe evidence')
        if not (beg[0].start()<bounds[0].start()<done[0].start()<bounds[1].start() and int(done[0][1])==(int(beg[0][1])+32)%65536):
            raise RuntimeError('invalid asynchronous NVMe boundaries')
        bounds_ok=list(re.finditer(r'(?m)^ZEROOS_P3_ASYNC_BOUNDS_OK\r?$',result))
        list_begin=list(re.finditer(r'(?m)^ZEROOS_P3_ASYNC_LIST_BEGIN CID=(\d+)\r?$',result))
        list_done=list(re.finditer(r'(?m)^ZEROOS_P3_ASYNC_LIST_DONE COUNT=3 CID=(\d+) FNV32=566966469\r?$',result))
        if len(bounds_ok)!=1 or len(list_begin)!=1 or len(list_done)!=1 or not (bounds_ok[0].start()<beg[0].start() and bounds[1].start()<list_begin[0].start()<list_done[0].start() and int(list_begin[0][1])==int(done[0][1]) and int(list_done[0][1])==(int(list_begin[0][1])+3)%65536):
            raise RuntimeError('invalid async request bounds or second list')
        for pid in (1018,1019):
            before=[m for m in workers if m[1]=='START' and int(m[2])==pid]
            after=[m for m in workers if m[1]=='END' and int(m[2])==pid]
            if len(before)!=1 or len(after)!=1 or not (beg[0].start()<before[0].start()<bounds[0].start() and done[0].start()<after[0].start()<bounds[1].start() and int(before[0][3])<int(after[0][3]) and int(before[0][4])<int(after[0][4])):
                raise RuntimeError('worker stalled during asynchronous NVMe read')
        if len(re.findall(r'(?m)^ZEROOS_P3_IO_SPAWN PID=\d+\r?$',result))!=2 or len(re.findall(r'(?m)^ZEROOS_P3_IO_AP_BLOCK PID=',result))!=1 or len(re.findall(r'(?m)^ZEROOS_P3_IO_AP_EXIT PID=',result))!=1 or 'ZEROOS_P3_IO_AP_UNAVAILABLE' in result:
            raise RuntimeError('missing BSP/AP I/O wait coverage')
        for peer,waiter,on_ap in ((1020,1021,False),(1022,1023,True)):
            prefix='AP' if on_ap else 'ELF'
            patterns=(
                rf'ZEROOS_P3_IO_SPAWN PID={waiter}',
                rf'ZEROOS_P3_IO_BLOCK PID={waiter} TOKEN=([1-9]\d*) SLICES=(\d+)',
                rf'ZEROOS_P3_IO_SUBMIT PID={waiter} TOKEN=([1-9]\d*) CID=(\d+)',
                rf'ZEROOS_P3_IO_PEER PHASE=START TOKEN=([1-9]\d*) PID={peer} SLICES=(\d+) DATA=(\d+)',
                rf'ZEROOS_P3_IO_COMPLETE PID={waiter} TOKEN=([1-9]\d*) CID=(\d+) FNV32=86269381',
                rf'ZEROOS_P3_IO_PEER PHASE=END TOKEN=([1-9]\d*) PID={peer} SLICES=(\d+) DATA=(\d+)',
                rf'ZEROOS_P3_IO_WAKE PID={waiter} TOKEN=([1-9]\d*) RESULT=86269381 SLICES=(\d+)',
                rf'TASK {prefix} EXIT: {waiter} STATUS: 86269381',
            )
            records=[]
            for pattern in patterns:
                hits=list(re.finditer(r'(?m)^'+pattern+r'\r?$',result))
                if len(hits)!=1 or (records and hits[0].start()<=records[-1].start()):
                    raise RuntimeError('missing or unordered I/O wait evidence: '+pattern)
                records.append(hits[0])
            spawn,block,submit,peer_start,complete,peer_end,wake,exit_row=records
            if not (all(r[1]==block[1] for r in (submit,peer_start,complete,peer_end,wake)) and block[2]==wake[2] and
                    int(complete[2])==(int(submit[2])+32)%65536 and int(peer_end[2])>int(peer_start[2]) and
                    int(peer_end[3])>int(peer_start[3]) and 'ZEROOS_P3_IO_DISCARDED' not in result and
                    re.search(rf'TASK {peer} CANCELLED\r?\n[\s\S]*TASK REAPED: 2\r?\n[\s\S]*TASK TABLE EMPTY',result[exit_row.start():])):
                raise RuntimeError('invalid I/O wake or peer progress')
            if on_ap:
                ap_block=list(re.finditer(rf'(?m)^ZEROOS_P3_IO_AP_BLOCK PID={waiter} TOKEN=([1-9]\d*) APIC=(\d+) MODE=([12])\r?$',result))
                ap_exit=list(re.finditer(rf'(?m)^ZEROOS_P3_IO_AP_EXIT PID={waiter} APIC=(\d+) MODE=([12])\r?$',result))
                reclaim=list(re.finditer(rf'(?m)^TASK AP RECLAIM_OK PID={waiter}\r?$',result))
                if len(ap_block)!=1 or len(ap_exit)!=1 or len(reclaim)!=1 or not (block.start()<ap_block[0].start()<submit.start() and exit_row.start()<ap_exit[0].start()<reclaim[0].start() and ap_block[0][1]==block[1] and int(ap_block[0][2])!=int(bsp_rows[0]) and ap_block[0][2]==ap_exit[0][1] and ap_block[0][3]==ap_exit[0][2]=='2'):
                    raise RuntimeError('invalid AP I/O wait lease evidence')
        old,new=1024,1025
        patterns=(
            rf'ZEROOS_P3_IO_CANCEL_BEGIN PID={old} FREE=([1-9]\d*)',
            rf'ZEROOS_P3_IO_BLOCK PID={old} TOKEN=([1-9]\d*) SLICES=0',
            rf'ZEROOS_P3_IO_SUBMIT PID={old} TOKEN=([1-9]\d*) CID=(\d+)',
            rf'ZEROOS_P3_IO_CANCEL_REAP PID={old} TOKEN=([1-9]\d*) CID=(\d+) FREE=([1-9]\d*) NEXT={new}',
            rf'ZEROOS_P3_IO_BLOCK PID={new} TOKEN=([1-9]\d*) SLICES=0',
            rf'ZEROOS_P3_IO_COMPLETE PID={old} TOKEN=([1-9]\d*) CID=(\d+) FNV32=86269381',
            rf'ZEROOS_P3_IO_STALE_REJECT PID={old} TOKEN=([1-9]\d*) NEXT={new} NEXT_TOKEN=([1-9]\d*)',
            rf'ZEROOS_P3_IO_SUBMIT PID={new} TOKEN=([1-9]\d*) CID=(\d+)',
            rf'ZEROOS_P3_IO_COMPLETE PID={new} TOKEN=([1-9]\d*) CID=(\d+) FNV32=86269381',
            rf'ZEROOS_P3_IO_WAKE PID={new} TOKEN=([1-9]\d*) RESULT=86269381 SLICES=0',
            rf'TASK ELF EXIT: {new} STATUS: 86269381',
            r'ZEROOS_P3_IO_CANCEL_CLEAN FREE=([1-9]\d*)',
        )
        rows=[]
        for pattern in patterns:
            hits=list(re.finditer(r'(?m)^'+pattern+r'\r?$',result))
            if len(hits)!=1 or (rows and hits[0].start()<=rows[-1].start()):
                raise RuntimeError('invalid cancellation evidence: '+pattern)
            rows.append(hits[0])
        old_token,new_token=rows[1][1],rows[4][1]
        if not (old_token!=new_token and rows[6][2]==new_token and
                rows[0][1]==rows[3][3]==rows[11][1] and rows[2][2]==rows[3][2] and
                int(rows[5][2])==(int(rows[2][2])+32)%65536 and rows[5][2]==rows[7][2] and
                int(rows[8][2])==(int(rows[7][2])+32)%65536 and
                all(rows[i][1]==old_token for i in (2,3,5,6)) and all(rows[i][1]==new_token for i in (7,8,9)) and
                not re.search(rf'(?m)^(?:ZEROOS_P3_IO_WAKE PID={old} |TASK (?:ELF|AP) EXIT: {old} )',result) and
                re.search(r'TASK REAPED: 1\r?\n[\s\S]*TASK TABLE EMPTY',result[rows[10].start():rows[11].start()])):
            raise RuntimeError('cancellation token, CID or reclaim mismatch')
        bad,good=1026,1027
        patterns=(
            rf'ZEROOS_P3_IO_ERROR_BEGIN PID={bad} FREE=([1-9]\d*)',
            rf'ZEROOS_P3_IO_BLOCK PID={bad} TOKEN=([1-9]\d*) SLICES=0',
            rf'ZEROOS_P3_IO_SUBMIT PID={bad} TOKEN=([1-9]\d*) CID=(\d+)',
            r'ZEROOS_P3_IO_ERROR_CQ SC=128 CID=(\d+)',
            rf'ZEROOS_P3_IO_ERROR PID={bad} TOKEN=([1-9]\d*) CID=(\d+)',
            rf'ZEROOS_P3_IO_WAKE PID={bad} TOKEN=([1-9]\d*) RESULT=18446744073709551611 SLICES=0',
            rf'TASK ELF EXIT: {bad} STATUS: 18446744073709551611',
            rf'ZEROOS_P3_IO_ERROR_RESET PID={good}',
            rf'ZEROOS_P3_IO_BLOCK PID={good} TOKEN=([1-9]\d*) SLICES=(0|[1-9][0-9]{{0,19}})',
            rf'ZEROOS_P3_IO_SUBMIT PID={good} TOKEN=([1-9]\d*) CID=0',
            rf'ZEROOS_P3_IO_COMPLETE PID={good} TOKEN=([1-9]\d*) CID=32 FNV32=86269381',
            rf'ZEROOS_P3_IO_WAKE PID={good} TOKEN=([1-9]\d*) RESULT=86269381 SLICES=(0|[1-9][0-9]{{0,19}})',
            rf'TASK ELF EXIT: {good} STATUS: 86269381',
            r'ZEROOS_P3_IO_ERROR_CLEAN FREE=([1-9]\d*)',
        )
        err=[]
        for pattern in patterns:
            hits=list(re.finditer(r'(?m)^'+pattern+r'\r?$',result))
            if len(hits)!=1 or hits[0].start()<=(err[-1].start() if err else rows[11].start()):
                raise RuntimeError('invalid process I/O error evidence: '+pattern)
            err.append(hits[0])
        if not (err[8][2]==err[11][2] and int(err[8][2])<=2**64-1 and err[1][1]!=err[8][1] and err[0][1]==err[13][1] and err[2][2]==rows[8][2] and
                int(err[3][1])==(int(err[2][2])+1)%65536 and err[3][1]==err[4][2] and
                all(err[i][1]==err[1][1] for i in (2,4,5)) and all(err[i][1]==err[8][1] for i in (9,10,11)) and
                not re.search(rf'(?m)^ZEROOS_P3_IO_COMPLETE PID={bad} ',result) and
                all(re.search(r'TASK REAPED: 1\r?\n[\s\S]*TASK TABLE EMPTY',result[err[x].start():err[y].start()]) for x,y in ((6,7),(12,13)))):
            raise RuntimeError('invalid error delivery or reset')
        begin=list(re.finditer(r'(?m)^ZEROOS_P3_CACHE_BEGIN CID=32\r?$',result))
        cache=list(re.finditer(r'(?m)^ZEROOS_P3_CACHE_READ INDEX=(\d+) LBA=(\d+) HIT=([01]) START=(\d+) END=(\d+)\r?$',result))
        dma=list(re.finditer(r'(?m)^ZEROOS_P3_CACHE_DMA_CMDS: (\d+)\r?$',result))
        drop=list(re.finditer(r'(?m)^ZEROOS_P3_CACHE_INVALIDATE CID=36\r?$',result))
        bound=list(re.finditer(r'(?m)^ZEROOS_P3_CACHE_BOUNDS_OK\r?$',result))
        end=list(re.finditer(r'(?m)^ZEROOS_P3_CACHE_DONE CID=37\r?$',result))
        if not (len(begin)==len(drop)==len(bound)==len(end)==1 and len(cache)==10 and len(dma)==101 and
                err[13].start()<begin[0].start()<cache[0].start() and cache[7].start()<drop[0].start()<cache[8].start() and
                cache[9].start()<bound[0].start()<end[0].start()):
            raise RuntimeError('missing cache evidence')
        cid,last,dma_index=32,begin[0].start(),0
        for i,(lba,hit) in enumerate(zip((7,7,24,7,23,23,7,24,7,7),(0,1,0,1,0,1,0,1,0,1))):
            row=cache[i];next_cid=(cid+1-hit)%65536
            if tuple(map(int,row.groups()))!=(i,lba,hit,cid,next_cid) or row.start()<=last:
                raise RuntimeError('invalid cache CID or replacement')
            if not hit:
                d=dma[dma_index];dma_index+=1
                if d[1]!='1' or not last<d.start()<row.start():
                    raise RuntimeError('invalid cache DMA miss')
            cid,last=next_cid,row.start()
        coh=list(re.finditer(r'(?m)^ZEROOS_P3_COHERENCE_BEGIN CID=37\r?$',result))
        warm=list(re.finditer(r'(?m)^ZEROOS_P3_COHERENCE_WARM FNV32=(\d+)\r?$',result))
        flush=list(re.finditer(r'(?m)^ZEROOS_P3_COHERENCE_FLUSH_OK\r?$',result))
        writes=list(re.finditer(r'(?m)^ZEROOS_P3_COHERENCE_DMA_CMDS: ([1-9]\d*)\r?$',result))
        stops=list(re.finditer(r'(?m)^ZEROOS_P3_COHERENCE_STOP_OK\r?$',result))
        reads=list(re.finditer(r'(?m)^ZEROOS_P3_COHERENCE_READ INDEX=([01]) CID=1 FNV32=(\d+)\r?$',result))
        restored=list(re.finditer(r'(?m)^ZEROOS_P3_COHERENCE_RESTORED\r?$',result))
        if not (len(coh)==len(warm)==len(restored)==1 and len(flush)==len(writes)==len(stops)==len(reads)==2 and
                end[0].start()<coh[0].start()<dma[5].start()<warm[0].start() and dma[5][1]=='1' and reads[1].start()<restored[0].start()):
            raise RuntimeError('missing cache coherence evidence')
        original=warm[0][1]
        if original not in ('1299645893','127087045','1810274757'):
            raise RuntimeError('unexpected scratch contents')
        changed='1810274757' if original=='127087045' else '127087045'
        last=warm[0].start()
        for i,expected_hash in enumerate((changed,original)):
            d=dma[6+i]
            if not (last<flush[i].start()<writes[i].start()<stops[i].start()<d.start()<reads[i].start()
                    and int(writes[i][1])>=7 and d[1]=='1' and int(reads[i][1])==i and reads[i][2]==expected_hash):
                raise RuntimeError('stale cache, flush or restore mismatch')
            last=reads[i].start()
        last=restored[0].start()
        for marker in ('ZEROOS_P3_QUIESCE_BUSY_OK','ZEROOS_P3_QUIESCE_DRAIN CID=2','ZEROOS_P3_QUIESCE_FLUSH CID=3','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_QUIESCE_BLOCKED_OK','ZEROOS_P3_QUIESCE_REOPEN CID=1'):
            hits=list(re.finditer(r'(?m)^'+re.escape(marker)+r'\r?$',result))
            if len(hits)!=1 or hits[0].start()<=last:
                raise RuntimeError('invalid quiesce evidence: '+marker)
            if marker.endswith('REOPEN CID=1') and not (last<dma[8].start()<hits[0].start() and dma[8][1]=='1'):
                raise RuntimeError('quiesce reopen did not issue fresh read')
            last=hits[0].start()
        for marker in ('ZEROOS_P3_FILE_API_BEGIN','ZEROOS_P3_FILE_API_OPEN_OK SIZE=700 SLOTS=4','ZEROOS_P3_FILE_API_RANGE_OK OFFSET=500 BYTES=200','ZEROOS_P3_FILE_API_EOF_OK OFFSET=4294967296','ZEROOS_P3_FILE_API_CHAIN_OK','ZEROOS_P3_FILE_API_HANDLES_OK','ZEROOS_P3_FILE_API_DONE'):
            hits=list(re.finditer(r'(?m)^'+re.escape(marker)+r'\r?$',result))
            if len(hits)!=1 or hits[0].start()<=last:
                raise RuntimeError('invalid file API evidence: '+marker)
            if marker.endswith('API_DONE') and not (last<dma[9].start()<hits[0].start() and int(dma[9][1])>0):
                raise RuntimeError('file API did not use real NVMe session')
            last=hits[0].start()
        for marker in ('ZEROOS_P3_FAT32_API_BEGIN','ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=3','ZEROOS_P3_FAT32_API_RANGE_OK OFFSET=500 BYTES=256','ZEROOS_P3_FAT32_API_TAIL_OK OFFSET=756 BYTES=144','ZEROOS_P3_FAT32_API_EOF_OK OFFSET=18446744073709551615','ZEROOS_P3_FAT32_API_CHAIN_OK','ZEROOS_P3_FAT32_API_HANDLES_OK','ZEROOS_P3_FAT32_API_DONE'):
            hits=list(re.finditer(r'(?m)^'+re.escape(marker)+r'\r?$',result))
            if len(hits)!=1 or hits[0].start()<=last:
                raise RuntimeError('invalid FAT32 file API evidence: '+marker)
            if marker.endswith('API_DONE') and not (last<dma[10].start()<hits[0].start() and int(dma[10][1])>0):
                raise RuntimeError('FAT32 file API did not use real NVMe session')
            last=hits[0].start()
        for marker in ('ZEROOS_P3_NTFS_API_BEGIN','ZEROOS_P3_NTFS_API_DIRECTORY_OK ENTRIES=2','ZEROOS_P3_NTFS_API_RESIDENT_OK OFFSET=6 BYTES=12','ZEROOS_P3_NTFS_API_RANGE_OK OFFSET=4080 BYTES=256','ZEROOS_P3_NTFS_API_TAIL_OK OFFSET=4900 BYTES=100','ZEROOS_P3_NTFS_API_EOF_OK OFFSET=18446744073709551615','ZEROOS_P3_NTFS_API_HANDLES_OK','ZEROOS_P3_NTFS_API_DONE'):
            hits=list(re.finditer(r'(?m)^'+re.escape(marker)+r'\r?$',result))
            if len(hits)!=1 or hits[0].start()<=last:
                raise RuntimeError('invalid NTFS file API evidence: '+marker)
            if marker.endswith('API_DONE') and not (last<dma[11].start()<hits[0].start() and int(dma[11][1])>0):
                raise RuntimeError('NTFS file API did not use real NVMe session')
            last=hits[0].start()

        for marker in ('ZEROOS_P3_EXFAT_API_BEGIN','ZEROOS_P3_EXFAT_API_DIRECTORY_OK ENTRIES=5','ZEROOS_P3_EXFAT_API_FRAGMENTED_OK OFFSET=4080 BYTES=256','ZEROOS_P3_EXFAT_API_CONTIGUOUS_OK OFFSET=4080 BYTES=120','ZEROOS_P3_EXFAT_API_TAIL_OK OFFSET=4900 BYTES=100','ZEROOS_P3_EXFAT_API_EOF_OK OFFSET=18446744073709551615','ZEROOS_P3_EXFAT_API_CHAIN_OK','ZEROOS_P3_EXFAT_API_HANDLES_OK','ZEROOS_P3_EXFAT_API_DONE'):
            hits=list(re.finditer(r'(?m)^'+re.escape(marker)+r'\r?$',result))
            if len(hits)!=1 or hits[0].start()<=last:
                raise RuntimeError('invalid EXFAT file API evidence: '+marker)
            if marker.endswith('API_DONE') and not (last<dma[12].start()<hits[0].start() and int(dma[12][1])>0):
                raise RuntimeError('EXFAT file API did not use real NVMe session')
            last=hits[0].start()
        ub=list(re.finditer(r'(?m)^ZEROOS_P3_USER_FILE_BEGIN PID=([1-9]\d*) FREE=([1-9]\d*)\r?$',result))
        ur=list(re.finditer(r'(?m)^ZEROOS_P3_USER_FILE_RET PID=([1-9]\d*) TOKEN=([1-9]\d*) RESULT=(\d+)\r?$',result))
        uc=list(re.finditer(r'(?m)^ZEROOS_P3_USER_FILE_CLEAN PID=([1-9]\d*) FREE=([1-9]\d*)\r?$',result))
        expected_user=('700','200','0','18446744073709551614','18446744073709551611','18446744073709551602','18446744073709551602','18446744073709551594','18446744073709551578','18446744073709551594','900','144','18','12','256','5000','256','120','18446744073709551611','18446744073709551521','18446744073709551602','1','2','3','4','18446744073709551592','0','200','0','256','18446744073709551611','0','256','18446744073709551602','256','0','18446744073709551607','5','0','0','0','0','0','18446744073709551607','4294967313','6','0','17','0','0','256','0','18446744073709551607','18446744073709551614','18446744073709551594')
        if not (len(ub)==len(uc)==1 and len(ur)==len(expected_user) and last<ub[0].start() and ub[0].groups()==uc[0].groups()):
            raise RuntimeError('invalid user file lifecycle')
        last=ub[0].start();token=0
        for i,(row,expected) in enumerate(zip(ur,expected_user)):
            if not (last<row.start() and row[1]==ub[0][1] and int(row[2])>token and row[3]==expected):
                raise RuntimeError('invalid user file result or token')
            cmds=[d for d in dma if last<d.start()<row.start()]
            needs_dma=i<5 or 10<=i<19 or i in (21, 22, 23, 24, 27, 29, 30, 32, 34, 37, 44, 45, 47, 50, 53)
            if (needs_dma and not (len(cmds)==1 and int(cmds[0][1])>0)) or (not needs_dma and cmds):
                raise RuntimeError('unexpected user file DMA')
            last=row.start();token=int(row[2])
        exits=list(re.finditer(r'(?m)^TASK ELF EXIT: '+ub[0][1]+r' STATUS: 77\r?$',result))
        reclaimed=list(re.finditer(r'(?m)^ZEROOS_P3_USER_FILE_REAP PID='+ub[0][1]+r' HANDLES=1\r?$',result))
        if not (len(exits)==len(reclaimed)==1 and last<exits[0].start()<reclaimed[0].start()<uc[0].start()) or any(last<d.start()<uc[0].start() for d in dma):
            raise RuntimeError('user file program or reclamation failed')
        pb=list(re.finditer(r'(?m)^ZEROOS_P3_FILE_PAIR_BEGIN A=([1-9]\d*) B=([1-9]\d*) FREE=([1-9]\d*)\r?$',result))
        pc=list(re.finditer(r'(?m)^ZEROOS_P3_FILE_PAIR_CLEAN A=([1-9]\d*) B=([1-9]\d*) FREE=([1-9]\d*)\r?$',result))
        pr=list(re.finditer(r'(?m)^ZEROOS_P3_FILE_PAIR_RET PID=([1-9]\d*) TOKEN=([1-9]\d*) RESULT=(\d+)\r?$',result))
        if not (len(pb)==len(pc)==1 and pb[0].groups()==pc[0].groups() and uc[0].start()<pb[0].start()<pc[0].start()
                and int(pb[0][1])==int(ub[0][1])+1 and int(pb[0][2])==int(pb[0][1])+1 and pb[0][3]==uc[0][2] and len(pr)==2*len(expected_user)):
            raise RuntimeError('invalid file pair lifecycle')
        pids=pb[0].groups()[:2];counts=dict.fromkeys(pids,0);last_rows={};last=pb[0].start()
        for row in pr:
            pid=row[1];i=counts.get(pid,-1)
            if not (0<=i<len(expected_user) and last<row.start()<pc[0].start() and int(row[2])>token and row[3]==expected_user[i]):
                raise RuntimeError('invalid file pair result or ownership')
            # Both processes must own all four IDs before either closes ID 1.
            if i==35 and any(v<25 for v in counts.values()):
                raise RuntimeError('file descriptors did not overlap')
            cmds=[d for d in dma if last<d.start()<row.start()]
            needs_dma=i<5 or 10<=i<19 or i in (21,22,23,24,27,29,30,32,34,37,44,45,47,50,53)
            if (needs_dma and not (len(cmds)==1 and int(cmds[0][1])>0)) or (not needs_dma and cmds):
                raise RuntimeError('invalid file pair DMA')
            counts[pid]+=1;last_rows[pid]=row.start();last=row.start();token=int(row[2])
        if any(v!=len(expected_user) for v in counts.values()) or any(last<d.start()<pc[0].start() for d in dma):
            raise RuntimeError('incomplete file pair')
        for pid in pids:
            ex=list(re.finditer(r'(?m)^TASK ELF EXIT: '+pid+r' STATUS: 77\r?$',result))
            rp=list(re.finditer(r'(?m)^ZEROOS_P3_FILE_PAIR_REAP PID='+pid+r' HANDLES=1\r?$',result))
            if not (len(ex)==len(rp)==1 and last_rows[pid]<ex[0].start()<rp[0].start()<pc[0].start() and last<rp[0].start()):
                raise RuntimeError('file pair exit or reclamation failed')
        if len(re.findall(r'(?m)^ZEROOS_P3_FILE_PAIR_REAP PID=',result))!=2:
            raise RuntimeError('unexpected file pair reap')
        clocks=list(re.finditer(r'(?m)^ZEROOS_P2_PERF TSC_HZ=([1-9]\d*)\r?$',result))
        e2range=list(re.finditer(r'(?m)^ZEROOS_P3_EXT2_RANGE_OK OFFSET=4000 BYTES=256\r?$',result))
        e2reject=list(re.finditer(r'(?m)^ZEROOS_P3_EXT2_REJECT_OK CASES=6\r?$',result))
        if not (len(e2range)==len(e2reject)==1 and pc[0].start()<e2range[0].start()<e2reject[0].start()) or any(pc[0].start()<d.start()<e2reject[0].start() for d in dma):
            raise RuntimeError('invalid ext2 admission evidence')
        last=e2reject[0].start()
        for marker in ('ZEROOS_P3_EXT2_INDIRECT_OK BYTES=53265 CASES=8 FNV32=3103856341','ZEROOS_P3_EXT2_GROUPS_OK GROUPS=2 INODE=33 BYTES=53265 CASES=9 FNV32=3103856341','ZEROOS_P3_EXT2_NESTED_OK DEPTH=3 BYTES=53265 CASES=6 FNV32=3103856341','ZEROOS_P3_EXT2_MULTIDIR_OK BLOCKS=2 CASES=4 FNV32=3103856341','ZEROOS_P3_EXT2_BULK_REJECT_OK CASES=6','ZEROOS_P3_EXT2_SPARSE_OK LOGICAL=4239377 DATA=5 CASES=6','ZEROOS_P3_EXT2_DOUBLE_OK LOGICAL=4294967313 DATA=5 CASES=8','ZEROOS_P3_EXT2_OWNERSHIP_OK BLOCKS=256 INODES=64 CASES=4','ZEROOS_P3_EXT2_METADATA_OK CASES=6','ZEROOS_P3_EXT2_ALLOC_PLAN_OK BLOCKS=2 INODES=45','ZEROOS_P3_EXT2_STAGE_WRITE_OK BYTES=8490 BLOCK=254 ROLLBACK=1','ZEROOS_P3_EXT2_LIFE_OK MKDIR=2 CREATE=3 RENAME=2 UNLINK=2 RMDIR=1 REUSE=1 ROLLBACK=1','ZEROOS_P3_EXT2_RECOVERY_OK CASES=14 RETRY=10 REJECTS=3 FLUSH_FAIL=1 READBACK_FAIL=1','ZEROOS_P3_EXT2_BINARY_INTENT_OK CASES=9 REJECTS=3 RETRY=2 ORPHAN=1','ZEROOS_P3_EXT2_NAMESPACE_OK OPS=7 REPEAT=1 ENOSPC=1 ABORT=1 PATH_REJECT=1','ZEROOS_P3_EXT2_SECTOR_JOURNAL_OK CUTS=3 REJECTS=3','ZEROOS_P3_EXT2_NVME_BEGIN','ZEROOS_P3_EXT2_NVME_RANGE_OK OFFSET=4000 BYTES=256','ZEROOS_P3_EXT2_NVME_FULL_OK BYTES=5000 FNV32=3995708437','ZEROOS_P3_EXT2_NVME_INDIRECT_RANGE_OK OFFSET=49133 BYTES=256','ZEROOS_P3_EXT2_NVME_INDIRECT_FULL_OK BYTES=53265 FNV32=3103856341','ZEROOS_P3_EXT2_NVME_GROUPS_OK GROUPS=2 INODE=33 OFFSET=4077 BYTES=256 FNV32=3103856341','ZEROOS_P3_EXT2_NVME_NESTED_OK DEPTH=3 DIRBLOCKS=2 BYTES=53265 FNV32=3103856341','ZEROOS_P3_EXT2_NVME_BULK_OK BYTES=782353 BLOCKS=192 FNV32=2950281591','ZEROOS_P3_EXT2_NVME_SPARSE_OK LOGICAL=4239377 DATA=5','ZEROOS_P3_EXT2_NVME_DOUBLE_OK LOGICAL=4294967313 DATA=5','ZEROOS_P3_EXT2_NVME_OWNERSHIP_OK BLOCKS=256 INODES=64','ZEROOS_P3_EXT2_NVME_METADATA_OK','ZEROOS_P3_EXT2_NVME_ALLOC_PLAN_OK BLOCKS=2 INODES=45','ZEROOS_P3_EXT2_NVME_DONE'):
            matches=list(re.finditer(r'(?m)^'+re.escape(marker)+r'\r?$',result))
            if len(matches)!=1 or matches[0].start()<=last:
                raise RuntimeError('invalid ext2 NVMe evidence: '+marker)
            if marker.endswith('NVME_DONE') and not (last<dma[-1].start()<matches[0].start() and int(dma[-1][1])>0):
                raise RuntimeError('ext2 NVMe probe has no actual DMA')
            last=matches[0].start()
        from check_ext2_lifecycle import verify_log as verify_lifecycle
        verify_lifecycle(result)
        from check_ext2_lifecycle import verify_namespace
        verify_namespace(result)
        from check_ext2_disk_growth import verify_log
        verify_log(result, last)
        from check_ext2_disk_lifecycle import verify_log as verify_disk_lifecycle
        verify_disk_lifecycle(result)
        perf=list(re.finditer(r'(?m)^ZEROOS_P2_PERF_CPU CPU=(\d+) APIC=(\d+) N=(\d+) TOTAL=(\d+) P50_US=(\d+) P95_US=(\d+) P99_US=(\d+) ELAPSED_US=(\d+) IDLE_PERMILLE=(\d+)\r?$',result))
        ends=list(re.finditer(r'(?m)^ZEROOS_P2_PERF_END\r?$',result))
        if len(clocks)!=1 or len(ends)!=1 or len(perf)!=2:
            raise RuntimeError('missing scheduler measurements')
        input_rows=list(re.finditer(r'(?m)^ZEROOS_P2_INPUT_LATENCY TYPE=(KEY|MOUSE) N=(\d+) TOTAL=(\d+) P50_US=(\d+) P95_US=(\d+) P99_US=(\d+)\r?$',result))
        if [row[1] for row in input_rows]!=['KEY','MOUSE']:
            raise RuntimeError('missing input latency')
        for row in input_rows:
            n,total,p50,p95,p99=map(int,row.groups()[1:])
            if not (16<=n==min(64,total) and 0<=p50<=p95<=p99 and p99>0 and row.start()<clocks[0].start()):
                raise RuntimeError('invalid input latency: '+row[0])
        for index,row in enumerate(perf):
            cpu,apic,n,total,p50,p95,p99,elapsed,idle=map(int,row.groups())
            if not (clocks[0].start()<row.start()<ends[0].start() and cpu==index and apic==int(bsp_rows[0] if index==0 else ap_rows[0][0]) and 16<=n==min(64,total) and 0<=p50<=p95<=p99 and p99>0 and elapsed>0 and 1<=idle<=1000):
                raise RuntimeError('invalid scheduler measurements: '+row[0])
        if 'ZEROOS_P2_AP_REBALANCE ' in result:
            raise RuntimeError('unexpected migration with only one AP')
        if 'ZEROOS_P2_AP_PARALLEL_OK' in result:
            raise RuntimeError('unexpected multi-AP overlap on 2 CPUs')
        for marker in ('TASK AP EXIT: 1011 STATUS: 1','TASK AP PREEMPT: 1012','TASK AP PREEMPT: 1013','TASK AP RECLAIM_OK PID=1011','TASK AP RECLAIM_OK PID=1012','TASK AP RECLAIM_OK PID=1013'):
            if result.splitlines().count(marker)!=1:
                raise RuntimeError('missing AP ELF lifecycle: '+marker)
        for marker in ('ZEROOS_P2_INPUT_QUEUE_SELF_TEST_OK','ZEROOS_P2_INPUT_KEY_OK','ZEROOS_P2_INPUT_MOUSE_OK','ZEROOS_P2_INPUT_IRQ_WAKE_OK'):
            if result.splitlines().count(marker)!=1:
                raise RuntimeError('missing input event qualification: '+marker)
        for marker in ('ZEROOS_P2_KEYBOARD_IRQ_READY','ZEROOS_P2_KEYBOARD_IRQ_LIVE_OK','ZEROOS_P2_KEYBOARD_IRQ_USER_OK','ZEROOS_P2_MOUSE_IRQ_READY','ZEROOS_P2_MOUSE_IRQ_LIVE_OK','ZEROOS_P2_MOUSE_IRQ_USER_OK'):
            if result.splitlines().count(marker)!=1:
                raise RuntimeError('missing hardware keyboard IRQ evidence: '+marker)
        if 'ZEROOS_P2_KEYBOARD_IRQ_OVERFLOW' in result or 'ZEROOS_P2_MOUSE_IRQ_OVERFLOW' in result:
            raise RuntimeError('keyboard IRQ queue overflow')
        if result.count("BOOT_MODE_DIAGNOSTIC") != 1 or "BOOT_MODE_NORMAL" in result or "BOOT_DIAGNOSTICS_COMPLETE" not in result:
            raise SystemExit("FAIL: wrong diagnostic boot profile")
        markers = ['ZEROOS 0.30.7: UEFI ENTRY','VIRTIO_GPU_PARTIAL_TRANSFER_OK','VIRTIO_GPU_BENCHMARK_OK','GPU3D_DEPTH_OK','GPU3D_SCANOUT_OK','GPU3D_STOP_OK','GPU3D_SPIN_SCANOUT_OK','GPU3D_SPIN_STOP_OK','GPU3D_LIVE_HD_OK','GPU3D_MATERIAL_ON_OK','GPU3D_MATERIAL_OFF_OK','GPU3D_ASSET_LOAD_OK','GPU3D_ASSET_RETURN_OK','GPU3D_LIVE_START_OK','GPU3D_LIVE_CYCLE_OK','GPU3D_LIVE_RESET_OK','GPU3D_LIVE_STEP_OK','GPU3D_LIVE_RESUME_OK','GPU3D_LIVE_STOP_OK','GPU3D_LIVE_RETURN_OK','VIRTIO_GPU_COMPOSITOR_READY_OK','VIRTIO_GPU_COMPOSITOR_UPDATE_OK','VIRTIO_GPU_COMPOSITOR_STOP_OK','VIRTIO_GPU_RESOURCE_CREATE_OK','VIRTIO_GPU_BACKING_ATTACH_OK','VIRTIO_GPU_TRANSFER_OK','VIRTIO_GPU_SCANOUT_OK','VIRTIO_GPU_FLUSH_OK','VIRTIO_GPU_2D_READY_OK','VIRTIO_GPU_2D_STOP_OK','VIRTIO_GPU_PCI_CAPS_OK','VIRTIO_GPU_MMIO_OK','VIRTIO_GPU_FEATURES_OK','VIRTIO_GPU_QUEUE_OK','VIRTIO_GPU_DISPLAY_INFO_OK','VIRTIO_GPU_DMA_STOP_OK','VIRTIO_GPU_SELF_TEST_OK','VIRTIO GPU RESPONSE BYTES: 408', 'EXIT_BOOT_SERVICES: OK', 'MEMORY DESCRIPTORS:', 'PMM_SELF_TEST_OK', 'KERNEL_STACK_SELF_TEST_OK','TSS_SELF_TEST_OK','IST_SWITCH_SELF_TEST_OK','KERNEL_STACK_FINAL_SELF_TEST_OK','GDT_SELF_TEST_OK', 'IDT_SELF_TEST_OK', 'INT3_SELF_TEST_OK','VMM_CR3_SELF_TEST_OK','VMM_ALIAS_SELF_TEST_OK','VMM_REMAP_SELF_TEST_OK','VMM_UNMAP_WALK_SELF_TEST_OK','VMM_SELF_TEST_OK', 'LAPIC_SELF_TEST_OK', 'LAPIC_TIMER_IRQ_SELF_TEST_OK','TIMER_CALIBRATION_SELF_TEST_OK','TIMER_RATE_SELF_TEST_OK', 'FRAME_REUSE_SELF_TEST_OK', 'FRAME_ACCOUNTING_SELF_TEST_OK', 'FRAME_SELF_TEST_OK', 'HEAP_ALIGNMENT_SELF_TEST_OK', 'HEAP_REUSE_SELF_TEST_OK', 'HEAP_EXHAUSTION_SELF_TEST_OK', 'HEAP_SELF_TEST_OK','THREAD_REGISTER_SELF_TEST_OK','THREAD_STACK_SELF_TEST_OK','THREAD_SWITCH_SELF_TEST_OK','THREAD SEQUENCE: 6','SCHED_WEIGHT_SELF_TEST_OK','SCHED_ORDER_SELF_TEST_OK','SCHED_LIFECYCLE_SELF_TEST_OK','SCHED_EMPTY_SELF_TEST_OK','SCHED DISPATCHES: 8','SCHED_SELF_TEST_OK', 'PREEMPT_PROGRESS_SELF_TEST_OK','PREEMPT_REGISTER_SELF_TEST_OK','PREEMPT_RETURN_SELF_TEST_OK','PREEMPT_SELF_TEST_OK','PREEMPT IRQ COUNT: 9','SMP_TOPOLOGY_SELF_TEST_OK','SMP_STARTUP_SELF_TEST_OK','SMP_SHARED_WORK_SELF_TEST_OK','SMP_AP_TABLES_SELF_TEST_OK','SMP_SHARED_ROOT_SELF_TEST_OK','SMP_SHARED_ALIAS_SELF_TEST_OK','SMP_IPI_SELF_SEND_SELF_TEST_OK','SMP_IPI_ROUNDTRIP_SELF_TEST_OK','SMP_IPI_EOI_SELF_TEST_OK','SMP IPI BSP RX: 6','SMP IPI ROUNDTRIPS: 3','SMP IPI TOTAL IRQ: 9','SMP IPI AP ID: 1','SMP SHARED ROOT CPUS: 2','SMP SHARED ROOT ID: 1','SMP AP TABLES READY: 1','SMP AP TABLES ID: 1','SMP_SELF_TEST_OK','SMP_RUNTIME_READY','SMP_RUNTIME_CONTEXT_OK','SMP_RUNTIME_AP_RING3_OK','SMP_RUNTIME_AP_QUEUE_OK','SMP_RUNTIME_AP_LIVE_QUEUE_OK','SMP_RUNTIME_AP_PREEMPT_OK','SMP_RUNTIME_AP_ROUND_ROBIN_OK','SMP_RUNTIME_AP_ASYNC_OK','SMP_RUNTIME_PROBE_OK','SMP_DISPATCH_REUSE_SELF_TEST_OK','SMP_DISPATCH_STOP_SELF_TEST_OK','SMP_DISPATCH_SELF_TEST_OK','SMP DISPATCH JOBS: 6','SMP DISPATCH CHECKSUM: 31360324170','SMP STOP ACKS: 1','SMP DISCOVERED CPUS: 2','SMP ONLINE CPUS: 2','SMP SHARED WORK: 8192','SMP_IDLE_WAKE_SELF_TEST_OK','SMP_TLB_PRIME_SELF_TEST_OK','SMP_TLB_SHOOTDOWN_SELF_TEST_OK','SMP_WAKE_DELIVERY_SELF_TEST_OK','SMP TLB ACK CPUS: 2','SMP IDLE AP CPUS: 1','SMP WAKE IRQ COUNT: 10','SMP_SCHED_BARRIER_SELF_TEST_OK','SMP_SCHED_CONTEXT_SELF_TEST_OK','SMP_SCHED_LIFECYCLE_SELF_TEST_OK','SMP_SCHED_SELF_TEST_OK','SMP SCHED CPUS: 2','SMP SCHED THREADS: 6','SMP SCHED DISPATCHES: 16','SMP SCHED REGISTER PROBES: 10','SMP SCHED CPU ID: 0','SMP SCHED CPU ID: 1','SMP_PREEMPT_PROGRESS_SELF_TEST_OK','SMP_PREEMPT_CONTEXT_SELF_TEST_OK','SMP_PREEMPT_RETURN_SELF_TEST_OK','SMP MIGRATION THREADS: 4','SMP MIGRATION MOVED: 2','SMP MIGRATION PROBES: 4','SMP MIGRATION CPU ID: 0','SMP MIGRATION CPU ID: 1','SMP_PREEMPT_SELF_TEST_OK','SMP_MIGRATION_BALANCE_SELF_TEST_OK','SMP_MIGRATION_CONTEXT_SELF_TEST_OK','SMP_MIGRATION_SELF_TEST_OK','SMP PREEMPT CPUS: 2','SMP PREEMPT IRQS: 18','SMP PREEMPT CPU ID: 0','SMP PREEMPT CPU ID: 1','SMP_UNIFIED_IRQ_MIGRATION_SELF_TEST_OK','SMP_UNIFIED_WEIGHT_SELF_TEST_OK','SMP_UNIFIED_SELF_TEST_OK','SMP UNIFIED CPU ID: 0','SMP UNIFIED CPU ID: 1','SMP UNIFIED THREADS: 4','SMP UNIFIED MOVED: 2','SMP UNIFIED PRIME IRQS: 6','SMP UNIFIED RESUME IRQS: 14','SMP UNIFIED HIGH SLICES: 8','SMP UNIFIED NORMAL SLICES: 4','USER_ROOT_SELF_TEST_OK','USER_CPL_SELF_TEST_OK','USER_SUPERVISOR_READ_FAULT_SELF_TEST_OK','USER_CODE_WRITE_FAULT_SELF_TEST_OK','USER_GATE_STACK_SELF_TEST_OK','USER_RETURN_SELF_TEST_OK','USER_SYSCALL_RETURN_SELF_TEST_OK','USER_SYSCALL_WRITE_SELF_TEST_OK','USER_SYSCALL_BAD_POINTER_SELF_TEST_OK','USER_SYSCALL_UNKNOWN_SELF_TEST_OK','USER_SYSCALL_CONTEXT_SELF_TEST_OK','USER_SYSCALL_EXIT_SELF_TEST_OK','USER RETURNING SYSCALLS: 8','Hello from Ring 3!','USER_SELF_TEST_OK','PROCESS_ADDRESS_SPACE_SELF_TEST_OK','PROCESS_PID_SELF_TEST_OK','PROCESS_ISOLATION_SELF_TEST_OK','PROCESS_REUSE_SELF_TEST_OK','PROCESS_RECLAIM_SELF_TEST_OK','PROCESS COMPLETED: 3','PROCESS_SELF_TEST_OK','PROCESS_FAULT_UD_SELF_TEST_OK','PROCESS_FAULT_DE_SELF_TEST_OK','PROCESS_FAULT_GP_SELF_TEST_OK','PROCESS_FAULT_PF_SELF_TEST_OK','PROCESS_FAULT_SURVIVOR_SELF_TEST_OK','PROCESS_FAULT_RECLAIM_SELF_TEST_OK','PROCESS FAULTS: 4','PROCESS_FAULT_SELF_TEST_OK','TASK_TABLE_CAPACITY_OK','TASK_TABLE_DISPATCH_OK','TASK_TABLE_RECLAIM_OK','USER_CONTEXT_SAVE_OK','USER_CONTEXT_RESUME_OK','USER_CONTEXT_RECLAIM_OK','TASK_RESUME_ROUND_ROBIN_OK','TASK_RESUME_STACKS_OK','TASK_RESUME_RECLAIM_OK','TASK_TIMER_PREEMPT_OK','TASK_TIMER_PROGRESS_OK','TASK_TIMER_RECLAIM_OK','TASK_BLOCK_PROGRESS_OK','TASK_BLOCK_WAKE_OK','TASK_BLOCK_RECLAIM_OK','TASK_ELF_VFS_PREEMPT_OK','TASK_ELF_VFS_BLOCK_OK','TASK_ELF_VFS_RECLAIM_OK','TASK LIFECYCLE CYCLES: 1000','TASK LIFECYCLE RESULTS: EXIT 500 FAULT 250 CANCEL 250','TASK_LIFECYCLE_RECLAIM_OK','TASK_QUAL_FAULT_CONTAINMENT_OK','TASK_QUAL_SYSCALL_BOUNDS_OK','ZEROOS_P4_IPC_FIFO_PERMISSION_RECLAIM_OK','ZEROOS_P4_STDIO_SHELL_ISOLATION_OK','ZEROOS_P4_PACKAGE_INTEGRITY_OK','ZEROOS_P4_PRINCIPAL_SERVICE_LIFECYCLE_OK','ZEROOS_P6_ALPHA_SURFACE_ISOLATION_OK','TASK_QUAL_RECLAIM_OK','TASK TIMER SPAWN: 1004','TASK TIMER SPAWN: 1005','TASK TIMER PROGRESS: 1004','TASK TIMER PROGRESS: 1005','TASK 1004 CANCELLED','TASK 1005 CANCELLED','TASK RESUME SPAWN: 1002','TASK RESUME SPAWN: 1003','TASK 1002 YIELDED','TASK 1003 YIELDED','TASK 1002 EXITED','TASK 1003 EXITED','TASK SPAWN: 1000','TASK SPAWN: 1001','TASK 1000 READY','TASK 1001 READY','TASK 1000 EXITED','TASK 1001 CANCELLED','TASK REAPED: 2','TASK TABLE EMPTY','ELF_REJECTION_SELF_TEST_OK','ELF_HEADER_SELF_TEST_OK','ELF_SEGMENT_SELF_TEST_OK','ELF_ENTRY_SELF_TEST_OK','ELF_EXECUTION_SELF_TEST_OK','ELF_RECLAIM_SELF_TEST_OK','Hello from ELF64!','ELF_SELF_TEST_OK','ELF_MULTI_REJECTION_SELF_TEST_OK','ELF_MULTI_MAP_SELF_TEST_OK','ELF_MULTI_BSS_SELF_TEST_OK','ELF_MULTI_DATA_SELF_TEST_OK','ELF_MULTI_RO_SELF_TEST_OK','ELF_MULTI_NX_SELF_TEST_OK','ELF_MULTI_RECLAIM_SELF_TEST_OK','Hello from multi-segment ELF!','ELF_MULTI_SELF_TEST_OK','ELF_NATIVE_MAP_SELF_TEST_OK','ELF_NATIVE_EXECUTION_SELF_TEST_OK','ELF_NATIVE_DATA_SELF_TEST_OK','ELF_NATIVE_RECLAIM_SELF_TEST_OK','Hello from native Rust!','ELF_NATIVE_SELF_TEST_OK','PCI_CONFIG_SELF_TEST_OK','PCI_MULTIFUNCTION_SELF_TEST_OK','PCI_Q35_AHCI_SELF_TEST_OK','PCI_SELF_TEST_OK','PCI_MCFG_SELF_TEST_OK','PCI_ECAM_COMPARE_SELF_TEST_OK','PCI_ECAM_EXTENDED_READ_SELF_TEST_OK','PCI_ECAM_SELF_TEST_OK','MMIO_BAR_SELF_TEST_OK','MMIO_BOUNDS_SELF_TEST_OK','AHCI_REGISTERS_SELF_TEST_OK','AHCI_PORTS_SELF_TEST_OK','MMIO_UNMAP_SELF_TEST_OK','MMIO_REUSE_SELF_TEST_OK','MMIO_SELF_TEST_OK','AHCI_IDENTIFY_DMA_FRAME_SELF_TEST_OK','AHCI_IDENTIFY_TARGET_SELF_TEST_OK','AHCI_IDENTIFY_STOP_SELF_TEST_OK','AHCI_IDENTIFY_DMA_SETUP_SELF_TEST_OK','AHCI_IDENTIFY_DMA_STOP_SELF_TEST_OK','AHCI_IDENTIFY_BUFFER_SELF_TEST_OK','AHCI_IDENTIFY_DATA_SELF_TEST_OK','AHCI_IDENTIFY_SELF_TEST_OK','AHCI_READ_DMA_FRAME_SELF_TEST_OK','AHCI_READ_FIXTURE_SELF_TEST_OK','AHCI_READ_CONTENT_SELF_TEST_OK','AHCI_READ_REUSE_SELF_TEST_OK','AHCI_READ_GUARD_SELF_TEST_OK','AHCI_READ_DMA_STOP_SELF_TEST_OK','AHCI_READ_SELF_TEST_OK','BLOCK_GEOMETRY_SELF_TEST_OK','BLOCK_ALIGNED_SELF_TEST_OK','BLOCK_CHUNKING_SELF_TEST_OK','BLOCK_UNALIGNED_SELF_TEST_OK','BLOCK_LAST_SECTOR_SELF_TEST_OK','BLOCK_BOUNDS_SELF_TEST_OK','BLOCK_SELF_TEST_OK','BLOCK REJECTED REQUESTS: 9','BLOCK BACKEND READ COMMANDS: 6','BLOCK DELIVERED BYTES: 2616','NVME_DMA_FRAMES_SELF_TEST_OK','NVME_CAP_SELF_TEST_OK','NVME_RESET_SELF_TEST_OK','NVME_ADMIN_QUEUE_SELF_TEST_OK','NVME_IDENTIFY_CONTROLLER_SELF_TEST_OK','NVME_IDENTIFY_NAMESPACE_SELF_TEST_OK','NVME_IO_QUEUE_SELF_TEST_OK','NVME_READ_SELF_TEST_OK','NVME_QUEUE_WRAP_SELF_TEST_OK','NVME_BLOCK_SELF_TEST_OK','NVME_STOP_SELF_TEST_OK','FAT16_MOUNT_SELF_TEST_OK','FAT16_LOOKUP_SELF_TEST_OK','FAT16_FRAGMENTED_READ_SELF_TEST_OK','FAT16_BOUNDS_CHAIN_SELF_TEST_OK','FAT16 FILE BYTES: 700','FAT16_SELF_TEST_OK','FAT32_MOUNT_SELF_TEST_OK','FAT32_ROOT_CHAIN_SELF_TEST_OK','FAT32_FRAGMENTED_READ_SELF_TEST_OK','FAT32_ERRORS_SELF_TEST_OK','FAT32_VFS_SELF_TEST_OK','FAT32 FILE BYTES: 900','FAT32_SELF_TEST_OK','GPT_PMBR_SELF_TEST_OK','GPT_HEADER_CRC_SELF_TEST_OK','GPT_ARRAY_CRC_SELF_TEST_OK','GPT_BACKUP_SELF_TEST_OK','GPT PARTITIONS: 5','GPT_PARTITION_SELF_TEST_OK','GPT_REJECTION_SELF_TEST_OK','GPT_VOLUME_BOUNDS_SELF_TEST_OK','GPT_VFS_SELF_TEST_OK','GPT_SELF_TEST_OK','NTFS_MOUNT_SELF_TEST_OK','NTFS_MFT_FIXUP_SELF_TEST_OK','NTFS_ROOT_SELF_TEST_OK','NTFS_MFT_RUNS_SELF_TEST_OK','NTFS_INDX_FIXUP_SELF_TEST_OK','NTFS_INDEX_BOUNDS_SELF_TEST_OK','NTFS_INDEX_ALLOCATION_SELF_TEST_OK','NTFS_RESIDENT_SELF_TEST_OK','NTFS_NONRESIDENT_SELF_TEST_OK','NTFS_BOUNDS_SELF_TEST_OK','NTFS_VFS_SELF_TEST_OK','NTFS_SELF_TEST_OK','EXFAT_BOOT_CHECKSUM_SELF_TEST_OK','EXFAT_BITMAP_UPCASE_SELF_TEST_OK','EXFAT_DIRECTORY_SELF_TEST_OK','EXFAT_FRAGMENTED_SELF_TEST_OK','EXFAT_CONTIGUOUS_SELF_TEST_OK','EXFAT_REJECTION_SELF_TEST_OK','EXFAT_VFS_SELF_TEST_OK','EXFAT_SELF_TEST_OK','VFS_MOUNT_SELF_TEST_OK','VFS_ROUTING_SELF_TEST_OK','VFS_PATH_SELF_TEST_OK','VFS_ERRORS_SELF_TEST_OK','VFS_CATALOG_SELF_TEST_OK','VFS_EXEC_READ_SELF_TEST_OK','VFS_SELF_TEST_OK','DISK_APP_READ_SELF_TEST_OK','DISK APP BYTES: 4784','DISK_APP_ELF_SELF_TEST_OK','Hello from NVMe FAT16!','DISK_APP_EXECUTION_SELF_TEST_OK','DISK_APP_RECLAIM_SELF_TEST_OK','DISK_APP_SELF_TEST_OK','NVME_SELF_TEST_OK','NVME NAMESPACE BLOCKS: 145953','NVME READ COMMANDS: 7','NVME IO CQ HEAD: 3','TERMINAL_KEY_DECODE_SELF_TEST_OK','TERMINAL_EDITOR_SELF_TEST_OK','TERMINAL_COMMAND_SELF_TEST_OK','TERMINAL_SELF_TEST_OK','TERMINAL_PS2_READY','TERMINAL_READY','IDLE_TIMER_WAKE_OK','IDLE_STATS_OK','MOUSE_PACKET_SELF_TEST_OK','MOUSE_BOUNDS_SELF_TEST_OK','MOUSE_PS2_READY','TERMINAL_LIVE_HELP_OK','MOUSE_LIVE_MOVE_OK','MOUSE_LIVE_PRESS_OK','MOUSE_LIVE_RELEASE_OK','DESKTOP_LAYOUT_SELF_TEST_OK','DESKTOP_FRAMEBUFFER_SELF_TEST_OK','DESKTOP_LIVE_OPEN_OK','DESKTOP_LIVE_INFO_OK','DESKTOP_LIVE_TERMINAL_OK','DESKTOP_LIVE_RESUME_OK','COMPOSITOR_CLIP_SELF_TEST_OK','COMPOSITOR_DAMAGE_SELF_TEST_OK','COMPOSITOR_LIVE_PARTIAL_SELF_TEST_OK','WM_STATE_SELF_TEST_OK','WM_LIVE_OPEN_OK','WM_LIVE_FOCUS_OK','WM_LIVE_DRAG_OK','WM_LIVE_MINIMIZE_OK','WM_LIVE_RESTORE_OK','WM_LIVE_CLOSE_OK','WM_LIVE_RETURN_OK','WM_LIVE_RESUME_OK','APPS_LAYOUT_SELF_TEST_OK','APPS_REGISTRY_SELF_TEST_OK','APPS_LIVE_TERMINAL_OK','APPS_LIVE_OPEN_OK','APPS_LIVE_GUI_OK','APPS_LIVE_RECLAIM_OK','APPS_LIVE_RETURN_OK','APPS_LIVE_RESUME_OK','FILES ROOT ENTRIES: 6','FILES_CATALOG_SELF_TEST_OK','FILES_PREVIEW_SELF_TEST_OK','FILES_LAYOUT_SELF_TEST_OK','FILES_LIVE_OPEN_OK','FILES_LIVE_PREVIEW_OK','FILES_LIVE_EMPTY_OK','FILES_LIVE_CORRUPT_OK','FILES_LIVE_RETURN_OK','FILES_LIVE_RESUME_OK','STORAGE LIVE READ: /nvme/hello.txt BYTES: 700 FNV32: 3835500681','STORAGE LIVE READ: /fat32/hello.txt BYTES: 900 FNV32: 451357409','STORAGE LIVE READ: /ntfs/small.txt BYTES: 18 FNV32: 1363038642','STORAGE LIVE READ: /exfat/contiguous file.bin BYTES: 4200 FNV32: 1533960653','STORAGE LIVE ERROR: MISSING','STORAGE_LIVE_REFRESH_OK','STORAGE_LIVE_STOP_OK','STORAGE_WRITE_TARGET_OK','STORAGE_WRITE_BOUNDS_OK','STORAGE_WRITE_DMA_OK','STORAGE_WRITE_FLUSH_OK','STORAGE_WRITE_REOPEN_OK','STORAGE_WRITE_GUARDS_OK','STORAGE WRITE LBA: 8190 BYTES: 512 FNV32: 127087045','STORAGE_WRITE_SELF_TEST_OK','FILE_SAVE_TARGET_OK','FILE_SAVE_BOUNDS_OK','FILE_SAVE_FLUSH_OK','FILE_SAVE_REOPEN_OK','FILE SAVE BYTES: 64 FNV32: 1510907785','FILE_SAVE_SELF_TEST_OK','STORAGE LIVE READ: /nvme/save.txt BYTES: 64 FNV32: 1510907785','NOTE TEXT: hello zeroos','SETTINGS_CODEC_SELF_TEST_OK','SETTINGS_LAYOUT_SPEED_SELF_TEST_OK','SETTINGS_OPEN_OK','SETTINGS_THEME_LIGHT_OK','SETTINGS_SPEED_2X_OK','SETTINGS_WRITE_BOUNDS_OK','SETTINGS_WRITE_REOPEN_OK','SETTINGS_SAVE_OK','SETTINGS_RESET_OK','SETTINGS_LOAD_LIGHT_2X_OK','SETTINGS_TERMINAL_THEME_OK','SETTINGS_RETURN_OK','GFX_RING3_EXECUTION_OK','GFX_REQUEST_REJECTION_OK','GFX_PROCESS_RECLAIM_OK','GFX_FRAMEBUFFER_OK','GFX_LIVE_OPEN_OK','GFX_RETURN_OK','ZEROOS_KERNEL_READY']
        if any(len(re.findall(rf'(?m)^BOOT PROFILE {phase} TSC: [1-9][0-9]*\r?$', result)) != 1 for phase in ('PCI_GPU','STORAGE','SMP','PROCESSES','TERMINAL')) or len(re.findall(r'(?m)^BOOT PROFILE TSC HZ: [1-9][0-9]*\r?$',result)) != 1:
            raise SystemExit('FAIL: missing or invalid post-calibration boot timings')
        if re.findall(r'(?m)^SMP RUNTIME AP RING3 EXITS: (\d+)\r?$',result)!=['3','3'] or result.splitlines().count('SMP_RUNTIME_AP_RING3_OK')!=1:
            raise SystemExit('FAIL: AP CPL3 exit accounting')
        if re.findall(r'(?m)^SMP RUNTIME AP QUEUE LANE: (\d+) JOBS: (\d+)\r?$',result)!=[('1','3'),('1','3')] or result.splitlines().count('SMP_RUNTIME_AP_QUEUE_OK')!=1:
            raise SystemExit('FAIL: AP FIFO accounting')
        if re.findall(r'(?m)^SMP RUNTIME AP LIVE ENQUEUES: (\d+)\r?$',result)!=['0','2'] or result.splitlines().count('SMP_RUNTIME_AP_LIVE_QUEUE_OK')!=1:
            raise SystemExit('FAIL: AP live enqueue accounting')
        if re.findall(r'(?m)^SMP RUNTIME AP PREEMPTIONS: (\d+)\r?$',result)!=['4','4'] or result.splitlines().count('SMP_RUNTIME_AP_PREEMPT_OK')!=1:
            raise SystemExit('FAIL: AP timer suspension/resume accounting')
        if re.findall(r'(?m)^SMP RUNTIME AP RR LANE: (\d+) TRACE: (\d+)\r?$',result)!=[('1','1212123')]*2 or result.splitlines().count('SMP_RUNTIME_AP_ROUND_ROBIN_OK')!=1:
            raise SystemExit('FAIL: AP round-robin trace')
        polls = [int(n) for n in re.findall(r'(?m)^SMP RUNTIME BSP POLLS: (\d+)\r?$', result)]
        if len(polls)!=2 or polls[0]<1 or polls[1]<3 or result.splitlines().count('SMP_RUNTIME_AP_ASYNC_OK')!=1:
            raise SystemExit('FAIL: asynchronous AP controller polling')
        xs = re.findall(r'(?m)^ZEROOS_P2_XSTATE CPU=(\d+) MODE=([12])\r?$', result)
        if len(xs)!=4 or [a for a,b in xs]!=['0','1','0','1'] or any(b!='2' for a,b in xs):
            raise RuntimeError('invalid per-CPU XSAVE/AVX evidence: MODE=2 required')
        if re.findall(r'(?m)^ZEROOS_P2_XSTATE_SWITCH CPU=(\d+)\r?$', result)!=['0','1','0','1']:
            raise RuntimeError('missing real extended context switch evidence')
        if re.findall(r'(?m)^ZEROOS_P2_XSTATE_ALL_YMM CPU=(\d+)\r?$', result)!=['0','1','0','1']:
            raise RuntimeError('missing all-register YMM context switch evidence')
        if result.splitlines().count('ZEROOS_P2_USER_XSTATE_OK')!=1:
            raise RuntimeError('missing scoped BSP user XSAVE evidence')
        timer_rows=re.findall(r'(?m)^ZEROOS_P2_USER_XSTATE_TIMER PID=(\d+) SLICES=(\d+)\r?$',result)
        if result.splitlines().count('ZEROOS_P2_USER_XSTATE_TIMER_OK')!=1 or [p for p,n in timer_rows]!=['83','101'] or any(not 4<=int(n)<=8 for p,n in timer_rows):
            raise RuntimeError('missing bounded BSP user XSAVE timer preemption evidence')
        table_rows=re.findall(r'(?m)^ZEROOS_P2_XSTATE_TASKTABLE PID=(\d+) MODE=([12]) SLICES=(\d+)\r?$',result)
        if result.splitlines().count('ZEROOS_P2_XSTATE_TASKTABLE_OK')!=1 or [(p,m) for p,m,n in table_rows]!=[('181','2'),('182','1'),('183','2')] or any(not 4<=int(n)<=8 for p,m,n in table_rows):
            raise RuntimeError('missing mixed TaskTable XSAVE/FXSAVE qualification')
        if result.splitlines().count('ZEROOS_P2_XSTATE_RUNTIME_ELF_OK')!=1:
            raise RuntimeError('missing runtime ELF XSAVE exit/fault qualification')
        if result.splitlines().count('ZEROOS_P2_XSTATE_AUDIT_OK')!=1:
            raise RuntimeError('missing final bounded XSAVE audit')
        migration_rows=re.findall(r'(?m)^ZEROOS_P2_XSTATE_MIGRATION ([A-Z_]+) APIC=(\d+) PID=46 GEN=(\d+) ROOT=(\d+) VALUE=(\d+)\r?$',result)
        if result.splitlines().count('ZEROOS_P2_XSTATE_MIGRATION_OK')!=1 or len(migration_rows)!=6:
            raise RuntimeError('missing extended migration evidence')
        if [x[0] for x in migration_rows]!=['BSP_YIELD','BSP_ACK','AP_POST','AP_EXIT','AP_ACK','RECLAIM'] or [x[4] for x in migration_rows]!=['46','0','0','46','0','6']:
            raise RuntimeError('invalid extended migration sequence')
        bsp,ap=migration_rows[0][1],migration_rows[2][1]
        gen,root=int(migration_rows[0][2]),migration_rows[0][3]
        if bsp==ap or gen==0 or root=='0' or any(x[1]!=(bsp if i<2 else ap) or int(x[2])!=gen+(i>=2) or x[3]!=root for i,x in enumerate(migration_rows)):
            raise RuntimeError('invalid extended migration ownership')
        if re.findall(r'(?m)^ZEROOS_P2_XSTATE_AP_TIMER APIC=(\d+) PID=46 SLICES=(\d+)\r?$',result)!=[(ap,'4')]:
            raise RuntimeError('missing AP AVX timer evidence')
        if re.findall(r'(?m)^SMP RUNTIME CONTEXT CPUS: (\d+)\r?$',result)!=['2','2'] or re.findall(r'(?m)^SMP RUNTIME CONTEXT SWITCHES: (\d+)\r?$',result)!=['12','12'] or result.splitlines().count('SMP_RUNTIME_CONTEXT_OK')!=1:
            raise RuntimeError('invalid per-CPU runtime context evidence')
        if re.findall(r'(?m)^SMP RUNTIME ROUND CPUS: (\d+)\r?$',result)!=['2','2'] or re.findall(r'(?m)^SMP RUNTIME CHECKSUM: (\d+)\r?$',result)!=['1574096600', '8166883406'] or result.splitlines().count('SMP RUNTIME READY CPUS: 2')!=1 or result.splitlines().count('SMP_RUNTIME_PROBE_OK')!=1:
            raise SystemExit('FAIL: runtime SMP mailbox accounting')
        count = re.search(r"(?m)^LAPIC TIMER IRQ COUNT: (\d+)\r?$", result)
        if any(len(re.findall(rf'(?m)^SMP PREEMPT WORK {task}: [1-9][0-9]*\r?$', result)) != 2 for task in 'AB'):
            raise SystemExit('FAIL: missing per-CPU preemption work')
        devices = re.findall(r'(?m)^PCI DEVICE ([0-9a-f]{2}:[0-9a-f]{2}\.[0-7]) ID=[0-9a-f]{4}:[0-9a-f]{4} CLASS=([0-9a-f]{6}) HDR=[0-9a-f]{2} CMD=[0-9a-f]{4}\r?$', result)
        pci_count = re.search(r'(?m)^PCI DEVICES: (\d+)\r?$', result)
        if not pci_count or int(pci_count[1]) != len(devices) or len({d[0] for d in devices}) != len(devices) or not any(a == '00:00.0' and c.startswith('0600') for a,c in devices) or ('00:1f.2','010601') not in devices:
            raise SystemExit('FAIL: PCI inventory mismatch')
        ecam = re.findall(r'(?m)^PCI ECAM MATCH ([0-9a-f]{2}:[0-9a-f]{2}\.[0-7])\r?$', result)
        ecam_count = re.search(r'(?m)^PCI ECAM MATCHED DEVICES: (\d+)\r?$', result)
        if not ecam_count or int(ecam_count[1]) != len(ecam) or sorted(ecam) != sorted(d[0] for d in devices if d[0].startswith('00:')) or not all(re.search(rf'(?m)^PCI ECAM AHCI EXT {offset}: [0-9a-f]{{8}}\r?$', result) for offset in ('100','FFC')):
            raise SystemExit('FAIL: ECAM inventory mismatch')
        pi = re.search(r'(?m)^AHCI PI: ([0-9a-f]{8})\r?$', result)
        ports = [int(x) for x in re.findall(r'(?m)^AHCI PORT ([0-5]) SIG=[0-9a-f]{8} SSTS=[0-9a-f]{8}\r?$', result)]
        bar = re.search(r'(?m)^AHCI MMIO BASE: ([0-9a-f]{16})\r?$', result)
        pci_bar = re.search(r'(?m)^PCI BAR 00:1f\.2 INDEX=5 TYPE=MEM32 BASE=([0-9a-f]{16})\r?$', result)
        nports = re.search(r'(?m)^AHCI PORTS IMPLEMENTED: ([1-6])\r?$', result)
        if not pi or not 1 <= int(pi[1],16) <= 63 or ports != [i for i in range(6) if int(pi[1],16) & (1<<i)] or not bar or not pci_bar or bar[1] != pci_bar[1] or not nports or int(nports[1]) != len(ports) or not re.search(r'(?m)^AHCI VS: 0001[0-9a-f]{4}\r?$',result):
            raise SystemExit('FAIL: MMIO register inventory mismatch')
        sectors = re.search(r'(?m)^AHCI IDENTIFY SECTORS: ([1-9][0-9]*)\r?$', result)
        size = re.search(r'(?m)^AHCI IDENTIFY SECTOR BYTES: ([1-9][0-9]*)\r?$', result)
        capacity = re.search(r'(?m)^AHCI IDENTIFY CAPACITY BYTES: ([1-9][0-9]*)\r?$', result)
        if not sectors or not size or not capacity or int(size[1]) < 512 or int(sectors[1])*int(size[1]) != int(capacity[1]) or not re.search(r'(?m)^AHCI IDENTIFY MODEL: [ -~]+\r?$', result) or not re.search(r'(?m)^AHCI IDENTIFY PRDBC: 512\r?$', result) or not re.search(r'(?m)^AHCI IDENTIFY LBA48: [01]\r?$', result):
            raise SystemExit('FAIL: AHCI IDENTIFY data mismatch')
        if re.findall(r'(?m)^AHCI READ LBA: [^\r\n]+', result) != ['AHCI READ LBA: 7 COUNT: 1 PRDBC: 512 FNV32: 3265553861', 'AHCI READ LBA: 23 COUNT: 2 PRDBC: 1024 FNV32: 3274928325', 'AHCI READ LBA: 7 COUNT: 1 PRDBC: 512 FNV32: 3265553861'] or not re.search(r'(?m)^AHCI READ TOTAL BYTES: 2048\r?$', result):
            raise SystemExit('FAIL: AHCI read data mismatch')
        if not all(re.search(rf'(?m)^BLOCK {label}: {value}\r?$', result) for label,value in [('REJECTED REQUESTS',9),('BACKEND READ COMMANDS',6),('DELIVERED BYTES',2616)]):
            raise SystemExit('FAIL: block counts mismatch')
        if re.findall(r'(?m)^APPS LIVE LAUNCHES: ([0-9]+)\r?$',result)!=['1','2'] or len(re.findall(r'(?m)^Hello from NVMe FAT16!\r?$',result))!=3 or len(re.findall(r'(?m)^APPS_LIVE_RECLAIM_OK\r?$',result))!=2 or 'APPS_SELF_TEST_FAILED' in result or 'FILES_SELF_TEST_FAILED' in result:
            raise SystemExit('FAIL: application launch accounting')
        last=-1
        for pattern in (
            'ZEROOS_P3_NVME_ERROR SC=128 CID=1',
            'ZEROOS_P3_NVME_RECOVERY_STOP ERROR',
            'ZEROOS_P3_NVME_AFTER_ERROR_READ_OK CID=1',
            'NVME COMMAND TIMEOUT',
            r'ZEROOS_P3_NVME_DEADLINE_MS: (\d+)',
            'ZEROOS_P3_NVME_RECOVERY_STOP DEADLINE',
            'ZEROOS_P3_NVME_SPLIT_OK CID=1 HEAD=1',
        ):
            rows=list(re.finditer(r'(?m)^'+pattern+r'\r?$',result))
            if len(rows)!=1 or rows[0].start()<=last or (pattern.startswith('ZEROOS_P3_NVME_DEADLINE_MS') and int(rows[0][1])<3000):
                raise SystemExit('FAIL: NVMe error/deadline recovery: '+pattern)
            last=rows[0].start()
        if result.splitlines().count('ZEROOS_P3_NVME_SPLIT_OK CID=1 HEAD=1')!=1:
            raise SystemExit('FAIL: real split NVMe read')
        read_rows=list(re.finditer(r'(?m)^ZEROOS_P3_NVME_READ_QUEUE REUSED=([01]) START_CID=(\d+) END_CID=(\d+) CMDS=(\d+) HEAD=(\d+) PHASE=([01])\r?$',result))
        quiet=list(re.finditer(r'(?m)^ZEROOS_P3_NVME_READ_QUIESCENT\r?$',result))
        cache_rows=list(re.finditer(r'(?m)^ZEROOS_P3_VFS_CACHE REQUESTS=(\d+) HITS=(\d+) DMA=(\d+)\r?$',result))
        dma_rows=list(re.finditer(r'(?m)^STORAGE LIVE DMA COMMANDS: (\d+)\r?$',result))
        expected=[0,1,1,1,1,0,1,0]
        if len(read_rows)!=len(expected) or len(quiet)!=len(expected) or len(cache_rows)!=len(expected) or len(dma_rows)!=14:
            raise SystemExit('FAIL: persistent NVMe read sessions')
        cid,total_hits=0,0
        matched=set()
        for i,(row,reuse_expected,requests) in enumerate(zip(read_rows,expected,[73,73,92,109,69,71,111,71])):
            reused,start,end,n,head,phase=map(int,row.groups())
            c=cache_rows[i];logical,hits,commands=map(int,c.groups())
            session_dma=[d for d in dma_rows if c.start()<d.start()<row.start()]
            if logical!=requests or commands!=n or hits+n!=requests or len(session_dma)!=1 or int(session_dma[0][1])!=n or not c.start()<row.start()<quiet[i].start() or (i>0 and c.start()<=quiet[i-1].start()):
                raise SystemExit('FAIL: VFS cache read accounting')
            matched.add(session_dma[0].start());total_hits+=hits
            if not reuse_expected:
                cid=0
            if (reused,start,end,head,phase)!=(reuse_expected,cid,(cid+n)%65536,(cid+n)%4,1-((cid+n)//4)%2):
                raise SystemExit('FAIL: persistent NVMe queue continuity')
            cid=end
        if total_hits==0 or any(int(d[1])==0 for d in dma_rows if d.start() not in matched) or len(re.findall(r"(?m)^STORAGE_LIVE_STOP_OK\r?$",result))!=6:
            raise SystemExit("FAIL: runtime storage session accounting")
        if re.findall(r'(?m)^STORAGE LIVE DMA COMMANDS: ([0-9]+)\r?$',result)[:2]!=['72','70'] or 'STORAGE_WRITE_SELF_TEST_FAILED' in result or 'FILE_SAVE_SELF_TEST_FAILED' in result or 'SETTINGS_OPERATION_FAILED' in result or 'SETTINGS_SELF_TEST_FAILED' in result:
            raise SystemExit('FAIL: write session accounting')
        damage = re.search(r'(?m)^COMPOSITOR DAMAGE PIXELS: ([1-9][0-9]*)\r?$', result)
        screen = re.search(r'(?m)^COMPOSITOR SCREEN PIXELS: ([1-9][0-9]*)\r?$', result)
        gpu_bytes = [int(x) for x in re.findall(r'(?m)^VIRTIO GPU UPDATE BYTES: ([1-9][0-9]*)\r?$', result)]
        gpu_ticks = re.findall(r'(?m)^VIRTIO GPU UPDATE TSC: ([1-9][0-9]*)\r?$', result)
        if len(gpu_bytes) < 5 or len(gpu_ticks) != len(gpu_bytes) or max(gpu_bytes) > 4096000 or 185600 not in gpu_bytes:
            raise SystemExit('FAIL: GPU partial transfer metrics')
        for mode,expected_bytes in [('FULL',32768000),('PARTIAL',1484800)]:
            samples=[int(x) for x in re.findall(rf'(?m)^GPU BENCH {mode} TSC: ([1-9][0-9]*)\r?$',result)]
            if len(samples)!=8 or f'GPU BENCH {mode} TOTAL TSC: {sum(samples)}\n' not in result or f'GPU BENCH {mode} BYTES: {expected_bytes}\n' not in result:
                raise SystemExit('FAIL: GPU benchmark accounting')
        if 'GPU BENCH SAMPLES PER MODE: 8\n' not in result or not re.search(r'(?m)^GPU BENCH TSC HZ: [1-9][0-9]*\r?$',result):
            raise SystemExit('FAIL: GPU benchmark sample count or calibration')
        spin_hashes=re.findall(r'(?m)^GPU3D SPIN RGB FNV32: ([0-9]+)\r?$',result)
        spin_ticks=[int(x) for x in re.findall(r'(?m)^GPU3D SPIN FRAME TSC: ([1-9][0-9]*)\r?$',result)]
        spin_hz=re.search(r'(?m)^GPU3D SPIN TSC HZ: ([1-9][0-9]*)\r?$',result)
        spin_fps=re.search(r'(?m)^GPU3D SPIN FPS MILLI: ([0-9]+)\r?$',result)
        if ','.join(spin_hashes)!='313432413,1571631936,1877846077,3541966083,3907738321,1765578720,3036058081,1077044853' or len(spin_ticks)!=8 or not spin_hz or not spin_fps or int(spin_fps[1])!=int(spin_hz[1])*8000//sum(spin_ticks) or f'GPU3D SPIN TOTAL TSC: {sum(spin_ticks)}\n' not in result or 'GPU3D SPIN FRAMES: 8\n' not in result:
            raise SystemExit('FAIL: spin benchmark accounting')
        if not damage or not screen or int(damage[1]) >= int(screen[1]) or 'COMPOSITOR_SELF_TEST_FAILED' in result or 'WM_SELF_TEST_FAILED' in result or 'DESKTOP_SELF_TEST_FAILED' in result or 'MOUSE_SELF_TEST_FAILED' in result or 'TERMINAL_SELF_TEST_FAILED' in result or 'DISK_APP_SELF_TEST_FAILED' in result or 'DISK_APP_READ_SELF_TEST_FAILED' in result or 'FAT16_SELF_TEST_FAILED' in result or 'NVME_SELF_TEST_FAILED' in result or 'AHCI_READ_SELF_TEST_FAILED' in result or 'AHCI_IDENTIFY_SELF_TEST_FAILED' in result or 'MMIO_SELF_TEST_FAILED' in result or 'PCI_ECAM_SELF_TEST_FAILED' in result or 'PCI_SELF_TEST_FAILED' in result or 'ELF_MULTI_SELF_TEST_FAILED' in result or 'ELF_SELF_TEST_FAILED' in result or not all(marker in result for marker in markers) or not count or not 4 <= int(count[1]) <= 7:
            raise SystemExit('FAIL: missing boot markers')
        print('PASS: firmware exit and kernel entry confirmed by serial log')
    finally:
        if xstate_trace.exists():
            print('XSAVE BSP trace:', xstate_trace.read_bytes().decode('ascii', errors='replace'))
        if p.poll() is None:
            p.terminate()
            try: p.wait(timeout=5)
            except subprocess.TimeoutExpired: p.kill(); p.wait()

        check_fixtures()
        if hashlib.sha256(private_backing.read_bytes()).digest()!=backing_hash:
            raise SystemExit('FAIL: NVMe backing image was modified')
        print('NVME_BACKING_SHA256_OK')
