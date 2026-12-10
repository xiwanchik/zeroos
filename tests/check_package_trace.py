"""Validate the normal FULL P4 trace without weakening the P3 gates.

The host calls this exact parser on the original serial file. --self-test is
synthetic parser regression only; --replay checks archived real logs, not a VM.
"""
import argparse
from pathlib import Path
import re
import sys
import zipfile

DMA = r'ZEROOS_P3_CACHE_DMA_CMDS: ([0-9]+)'
RET = r'ZEROOS_P3_USER_FILE_RET PID=([1-9][0-9]*) TOKEN=([1-9][0-9]*) RESULT=([0-9]+)'
REAP = r'ZEROOS_P3_USER_FILE_REAP PID=([1-9][0-9]*) HANDLES=([0-9]+)'
BOUNDARY = r'(?:zero> )?pkg bad'
FG_EXIT = 'ZEROOS_P4_FOREGROUND_RETURN STATE=EXITED STATUS=0'
FG_READY = 'ZEROOS_P4_FOREGROUND_READY'


def require(ok, message):
    if not ok:
        raise ValueError(message)


def rows(data, pattern):
    return list(re.finditer(r'(?m)^' + pattern + r'\r?$', data))


def one(data, marker):
    found = rows(data, re.escape(marker))
    require(len(found) == 1, f'{marker}: expected 1, got {len(found)}')
    return found[0].start()


def validate(data):
    require(len(rows(data, 'BOOT_MODE_NORMAL')) == 1 and not rows(data, 'BOOT_MODE_DIAGNOSTIC'), 'not normal profile')
    boundary = rows(data, BOUNDARY)
    require(len(boundary) == 1, 'missing/duplicate package phase boundary')
    cut = boundary[0].start()
    legacy, tail = data[:cut], data[cut:]
    # The Alpha parser independently verifies every operation inside this
    # exact interval. Do not ignore any unrelated storage outside it.
    starts=rows(legacy,r'ZEROOS_P6_FILES_LAUNCH PID=([1-9][0-9]*)')
    if starts:
        require(len(starts)==1,'Files launch inventory')
        ends=rows(legacy,r'ZEROOS_P6_FILES_END PID='+starts[0][1]+r' STATE=EXITED')
        require(len(ends)==1 and starts[0].start()<ends[0].start(),'Files phase boundary')
        legacy=legacy[:starts[0].start()]+legacy[ends[0].end():]
    require(len(rows(legacy, DMA)) == 101 and len(rows(legacy, RET)) == 55, 'legacy P3 DMA/file count')
    require(len(rows(legacy, REAP)) == 1, 'legacy P3 reclaim count')
    require(one(legacy, 'ZEROOS_P3_EXT2_NVME_DONE') < one(legacy, 'ZEROOS_P3_EXT2_LIFE_DISK_OK SECTORS=11') < one(legacy, FG_READY), 'legacy phase incomplete or unordered')
    require(one(legacy, FG_EXIT) < one(legacy, FG_READY), 'boot shell did not return')
    one(legacy, 'ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=8')
    require(not rows(data, 'ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=3'), 'wrong FAT32 layout')
    require(not re.search(r'PACKAGE: (BUSY|INVALID OR FULL|CORRUPTION CHECK UNAVAILABLE)', data), 'package failure')
    # The four real commands must each have two positive storage sessions
    # (stat and complete copied read) before their respective outcome.
    outcomes = []
    total_dma = rows(tail, DMA)
    require(len(total_dma) == 10 and all(int(m[1]) > 0 for m in total_dma), 'package DMA count/zero')
    for i, (cmd, marker) in enumerate((('bad', 'ZEROOS_P4_PACKAGE_REJECTED'), ('service', 'ZEROOS_P4_PACKAGE_ADMITTED ROLE=SERVICE'), ('shell', 'ZEROOS_P4_PACKAGE_ADMITTED ROLE=SHELL'), ('cat', 'ZEROOS_P4_PACKAGE_ADMITTED ROLE=CAT'))):
        start = rows(tail, r'(?:zero> )?pkg ' + cmd)
        require(len(start) == 1, f'package command {cmd} missing/duplicate')
        end = one(tail, marker)
        require(len(rows(data, re.escape(marker))) == 1, f'global duplicate {marker}')
        require((not outcomes or outcomes[-1] < start[0].start()) and start[0].start() < total_dma[2*i].start() < total_dma[2*i+1].start() < end, f'{cmd}: package DMA/outcome order')
        outcomes.append(end)
    bad, svc, shell, cat = outcomes
    uids=rows(tail,r'PACKAGE UID: ([0-9]+)')
    require(not rows(legacy,r'PACKAGE UID: ([0-9]+)') and [int(m[1]) for m in uids]==[2000,1000,1000], 'package principal identities')
    ready = one(tail, 'ZEROOS_P4_SERVICE_READY')
    stopped = one(tail, 'SERVICE: STOPPED')
    returned = one(tail, 'ZEROOS_P4_SERVICE_RETURN STATE=EXITED STATUS=0')
    waits = rows(tail, 'ZEROOS_P4_SERVICE_WAITING')
    pongs = rows(tail, 'ZEROOS_P4_SERVICE_PONG')
    signals = rows(tail, 'SERVICE: SIGNAL QUEUED')
    spids = rows(tail, r'SERVICE PID: ([1-9][0-9]*)')
    require(len(waits) == len(pongs) == len(spids) == 2 and len(signals) == 3, 'service event count')
    require(spids[0][1] == spids[1][1], 'service identity changed')
    service_pid = spids[0][1]
    require(svc < uids[0].start() < ready < spids[0].start() < waits[0].start() < signals[0].start() < pongs[0].start() < shell < cat < spids[1].start() < waits[1].start() < signals[1].start() < pongs[1].start() < signals[2].start() < returned < stopped, 'service lifecycle order')
    # The independently executed shell and cat must finish and return the
    # foreground twice, distinct from the original boot VFS shell.
    exits, fg = rows(tail, FG_EXIT), rows(tail, FG_READY)
    require(len(exits) == len(fg) == 2 and len(rows(data, FG_EXIT)) == len(rows(data, FG_READY)) == 3, 'foreground event count')
    echo = list(re.finditer(r'(?m)^zsh> echo disk\r?\ndisk\r?$', tail))
    require(len(echo) == 1 and shell < uids[1].start() < echo[0].start() < exits[0].start() < fg[0].start() < cat, 'disk shell output/order')
    # Five file syscalls: denied mutation, open handle 1, 29-byte read,
    # EOF, close. Each is attributed to the same actual CAT PID; open/read
    # have a fresh positive DMA session and other returns must not have one.
    ret = rows(tail, RET)
    require([int(m[3]) for m in ret] == [2**64-38, 1, 29, 0, 0], 'CAT syscall results')
    pid = ret[0][1]
    require(pid != service_pid and all(m[1] == pid for m in ret), 'CAT PID mismatch')
    tokens = [int(m[2]) for m in ret]
    require(all(a < b for a,b in zip(tokens, tokens[1:])), 'CAT tokens not increasing')
    require(cat < uids[2].start() < ret[0].start() < total_dma[8].start() < ret[1].start() < total_dma[9].start() < ret[2].start(), 'CAT DMA/return order')
    content = one(tail, 'ZEROOS_P4_DISK_FILE_CONTENT')
    require(ret[2].start() < content < ret[3].start() < ret[4].start(), 'CAT read/EOF/close order')
    reap = rows(tail, REAP)
    require(len(reap) == 1 and reap[0][1] == pid and reap[0][2] == '0', 'CAT handle reclaim')
    task_exits = rows(tail, r'(?:zero> |zsh> exit)?TASK ELF EXIT: ([1-9][0-9]*) STATUS: ([0-9]+)')
    require(len(task_exits) == 3 and all(m[2] == '0' for m in task_exits), 'package task exits')
    require(len({m[1] for m in task_exits}) == 3 and task_exits[1][1] == pid and task_exits[2][1] == service_pid, 'package exit PIDs')
    require(echo[0].end() < task_exits[0].start() < exits[0].start(), 'shell exit order')
    require(ret[4].start() < task_exits[1].start() < reap[0].start() < exits[1].start() < fg[1].start() < spids[1].start(), 'CAT reclaim/foreground order')
    require(signals[2].start() < task_exits[2].start() < returned, 'service shutdown order')
    return cut


def negative_tests(data):
    """Mutate evidence, never turn an invalid result into a success."""
    cut = validate(data)
    a, b = data[:cut], data[cut:]
    dma = rows(b, DMA); ret = rows(b, RET); reap = rows(b, REAP)
    cases = [
        a + b.replace('pkg bad', 'pkg missing', 1),
        a + b + '\npkg bad\n',
        a.replace(rows(a, DMA)[0].group(), 'MISSING DMA', 1) + b,
        a.replace(rows(a, RET)[0].group(), 'MISSING RETURN', 1) + b,
        a + b[:dma[0].start()] + b[dma[0].end():],
        a + b[:dma[0].start()] + 'ZEROOS_P3_CACHE_DMA_CMDS: 0' + b[dma[0].end():],
        a + b[:ret[2].start()] + ret[2].group().replace('RESULT=29', 'RESULT=28') + b[ret[2].end():],
        a + b[:ret[1].start()] + ret[1].group().replace('PID='+ret[1][1], 'PID=99999') + b[ret[1].end():],
        a + b[:reap[0].start()] + reap[0].group().replace('HANDLES=0', 'HANDLES=1') + b[reap[0].end():],
        a + b.replace('ZEROOS_P4_SERVICE_PONG', 'MISSING PONG', 1),
        a + b.replace('ZEROOS_P4_PACKAGE_ADMITTED ROLE=CAT', 'ZEROOS_P4_PACKAGE_ADMITTED ROLE=SHELL'),
        a + b.replace('ZEROOS_P4_DISK_FILE_CONTENT', 'WRONG CONTENT'),
        a + b + '\nZEROOS_P3_CACHE_DMA_CMDS: 1\n',
        a + b + '\n' + ret[0].group() + '\n',
        a + b.replace('SERVICE: STOPPED', 'SERVICE: RUNNING'),
        a + b.replace('PACKAGE UID: 2000', 'PACKAGE UID: 0', 1),
        a + b.replace('PACKAGE UID: 1000', 'PACKAGE UID: 2000', 1),
        a + b.replace('PACKAGE UID: 2000', 'PACKAGE UID: 2000\nPACKAGE UID: 2000', 1),
    ]
    for i, invalid in enumerate(cases):
        try:
            validate(invalid)
        except ValueError:
            continue
        raise ValueError(f'negative case {i} accepted')
    return len(cases)


def self_test():
    # Explicitly synthetic minimal parser inputs; not a substitute for FULL.
    a = ['BOOT_MODE_NORMAL', 'ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=8']
    a += ['ZEROOS_P3_CACHE_DMA_CMDS: 1']*101
    a += [f'ZEROOS_P3_USER_FILE_RET PID=10 TOKEN={i} RESULT=0' for i in range(1,56)]
    a += ['ZEROOS_P3_USER_FILE_REAP PID=10 HANDLES=1', 'ZEROOS_P3_EXT2_NVME_DONE', 'ZEROOS_P3_EXT2_LIFE_DISK_OK SECTORS=11', FG_EXIT, FG_READY]
    b = ['pkg bad', 'ZEROOS_P3_CACHE_DMA_CMDS: 71', 'ZEROOS_P3_CACHE_DMA_CMDS: 94', 'ZEROOS_P4_PACKAGE_REJECTED',
         'pkg service', 'ZEROOS_P3_CACHE_DMA_CMDS: 71', 'ZEROOS_P3_CACHE_DMA_CMDS: 92', 'ZEROOS_P4_PACKAGE_ADMITTED ROLE=SERVICE', 'PACKAGE UID: 2000', 'ZEROOS_P4_SERVICE_READY', 'SERVICE PID: 11', 'ZEROOS_P4_SERVICE_WAITING', 'SERVICE: SIGNAL QUEUED', 'ZEROOS_P4_SERVICE_PONG',
         'pkg shell', 'ZEROOS_P3_CACHE_DMA_CMDS: 71', 'ZEROOS_P3_CACHE_DMA_CMDS: 94', 'ZEROOS_P4_PACKAGE_ADMITTED ROLE=SHELL', 'PACKAGE UID: 1000', 'zsh> echo disk', 'disk', 'zsh> exitTASK ELF EXIT: 12 STATUS: 0', FG_EXIT, FG_READY,
         'pkg cat', 'ZEROOS_P3_CACHE_DMA_CMDS: 71', 'ZEROOS_P3_CACHE_DMA_CMDS: 94', 'ZEROOS_P4_PACKAGE_ADMITTED ROLE=CAT', 'PACKAGE UID: 1000', f'ZEROOS_P3_USER_FILE_RET PID=13 TOKEN=56 RESULT={2**64-38}', 'ZEROOS_P3_CACHE_DMA_CMDS: 71', 'ZEROOS_P3_USER_FILE_RET PID=13 TOKEN=57 RESULT=1', 'ZEROOS_P3_CACHE_DMA_CMDS: 76', 'ZEROOS_P3_USER_FILE_RET PID=13 TOKEN=58 RESULT=29', 'ZEROOS_P4_DISK_FILE_CONTENT', 'ZEROOS_P3_USER_FILE_RET PID=13 TOKEN=59 RESULT=0', 'ZEROOS_P3_USER_FILE_RET PID=13 TOKEN=60 RESULT=0', 'TASK ELF EXIT: 13 STATUS: 0', 'ZEROOS_P3_USER_FILE_REAP PID=13 HANDLES=0', FG_EXIT, FG_READY,
         'SERVICE PID: 11', 'ZEROOS_P4_SERVICE_WAITING', 'SERVICE: SIGNAL QUEUED', 'ZEROOS_P4_SERVICE_PONG', 'SERVICE: SIGNAL QUEUED', 'zero> TASK ELF EXIT: 11 STATUS: 0', 'ZEROOS_P4_SERVICE_RETURN STATE=EXITED STATUS=0', 'SERVICE: STOPPED']
    data = '\r\n'.join(a+b)+'\r\n'
    n = negative_tests(data)
    print(f'PASS: package trace parser synthetic positive and {n} negative cases')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('log', nargs='?', type=Path)
    parser.add_argument('--self-test', action='store_true')
    parser.add_argument('--replay', type=Path)
    args = parser.parse_args()
    try:
        if args.self_test:
            self_test()
        elif args.replay:
            with zipfile.ZipFile(args.replay) as z:
                require(z.testzip() is None, 'archive CRC')
                names = [n for n in z.namelist() if n.endswith('-normal.serial.log')]
                require(len(names) == 3, 'archive normal profile inventory')
                for name in names:
                    data = z.read(name).decode('utf-8-sig')
                    n = negative_tests(data)
                    print(f'PASS: {name}, legacy 101/55 + package 10/5, {n} malformed variants rejected (offline replay only)')
        elif args.log:
            validate(args.log.read_bytes().decode('utf-8-sig'))
            print('PASS: independent normal package trace, legacy 101/55 and package 10/5, ordered role/exit/reclaim evidence')
        else:
            parser.error('specify a log, --self-test or --replay')
    except (ValueError, OSError, UnicodeError, zipfile.BadZipFile) as exc:
        print(f'FAIL: package trace: {exc}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
