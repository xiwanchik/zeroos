"""Independent LAPIC reference-window contract and exact boot evidence.
The model is not a QEMU run. Real qualification uses --shard on archived logs.
"""
from pathlib import Path
import collections
import re
import sys

ROOT=Path(__file__).resolve().parents[1]
INVENTORY={'Matrix':13,'Recovery1':34,'Recovery2':29}

def validate(data):
    def one(pattern):
        rows=list(re.finditer(r'(?m)^'+pattern+r'\r?$',data))
        if len(rows)!=1:raise ValueError('missing/duplicate '+pattern)
        return rows[0]
    if re.search(r'LAPIC_SELF_TEST_FAILED|LAPIC CALIBRATION FAILED',data):raise ValueError('guest LAPIC failure')
    rate=one(r'CAL TSC HZ: ([1-9][0-9]*)');reload=one(r'CAL RELOAD: ([1-9][0-9]*)')
    cal=one('TIMER_CALIBRATION_SELF_TEST_OK')
    window=one(r'LAPIC IRQ WINDOW: ARM=([0-9]+) LIMIT=([0-9]+) ELAPSED=([0-9]+) EARLY=([0-9]+) PIT=([01]) CURRENT=([0-9]+) PENDING=([01]) STOPPED=([01])')
    irq=one(r'LAPIC TIMER IRQ COUNT: ([0-9]+)');passed=one('LAPIC_TIMER_IRQ_SELF_TEST_OK');runtime=one('TIMER_RATE_SELF_TEST_OK')
    arm,limit,elapsed,early,pit,current,pending,stopped=map(int,window.groups());hits=int(irq[1])
    if not rate.start()<reload.start()<cal.start()<window.start()<irq.start()<passed.start()<runtime.start():raise ValueError('window marker order')
    if not (0<arm<=limit==int(rate[1])//1000 and elapsed>0 and early==0 and pit==1 and current<=int(reload[1]) and stopped==1 and 4<=hits<=7):raise ValueError('window bounds')
    return hits,arm,elapsed,pending

def static():
    source=(ROOT/'src/timer.rs').read_text();body=source.split('// Independent ~50 ms PIT reference;',1)[1].split('serial::line("LAPIC_TIMER_IRQ_SELF_TEST_OK")',1)[0]
    order=['pit_prepare(CHECK_COUNT)','TICKS.store(0','asm!("sti"','let arm_start = tsc()','apic.write(INITIAL, reload)','pit_start()','let reference_start = tsc()','let early = TICKS.load','let ok = pit_wait()','asm!("cli"','let reference_end = tsc()','let hits = TICKS.load','apic.write(LVT_TIMER, MASK','apic.write(INITIAL, 0)','pit_stop();\n    let stopped','LAPIC IRQ WINDOW: ARM=','LAPIC TIMER IRQ COUNT: ']
    assert [body.index(x) for x in order]==sorted(body.index(x) for x in order)
    assert body.count('pit_wait()')==1 and body.count('pit_start()')==1
    assert 'const CHECK_COUNT: u16 = 59_659;' in source and 'const TARGET_HZ: u64 = 100;' in source
    assert '!(4..=7).contains(&hits)' in body and 'early != 0' in body and 'arm > limit' in body and 'let limit = tsc_rate / 1000' in body
    assert 'if !ok || !(4..=7).contains(&hits) || !stopped' in body and 'elapsed == 0 || current > reload' in body
    # Synthetic boundary traces. Never accept missed IRQs, early IRQ credit,
    # delayed arming, missing PIT completion, or an incompletely stopped timer.
    def trace(arm=200,limit=2445000,elapsed=122250000,early=0,pit=1,current=600000,pending=0,stopped=1,hits=5):
        return ('CAL TSC HZ: 2445000000\nCAL RELOAD: 625138\nTIMER_CALIBRATION_SELF_TEST_OK\n'
                f'LAPIC IRQ WINDOW: ARM={arm} LIMIT={limit} ELAPSED={elapsed} EARLY={early} PIT={pit} CURRENT={current} PENDING={pending} STOPPED={stopped}\n'
                f'LAPIC TIMER IRQ COUNT: {hits}\nLAPIC_TIMER_IRQ_SELF_TEST_OK\nTIMER_RATE_SELF_TEST_OK\n')
    good=[trace(hits=h,arm=a,pending=p) for h in range(4,8) for a in (1,2445000) for p in (0,1)]
    for t in good:validate(t)
    bad=[trace(hits=3),trace(hits=8),trace(hits=0),trace(early=1),trace(arm=0),trace(arm=2445001),trace(limit=2445001),trace(elapsed=0),trace(pit=0),trace(stopped=0),trace(current=625139),trace(pending=2),trace()+ 'LAPIC_SELF_TEST_FAILED\n',trace().replace('LAPIC IRQ WINDOW:','MISSING:'),trace().replace('LAPIC TIMER IRQ COUNT: 5\n',''),trace().replace('TIMER_RATE_SELF_TEST_OK\n',''),trace()+ 'LAPIC TIMER IRQ COUNT: 5\n',trace().replace('TIMER_CALIBRATION_SELF_TEST_OK\n',''),trace().replace('CAL TSC HZ: 2445000000','CAL TSC HZ: 1000')]
    for t in bad:
        try:validate(t)
        except ValueError:continue
        raise AssertionError('unsafe timer evidence accepted')
    ci=(ROOT/'.github/workflows/ci.yml').read_text();assert 'python3 tests/check_lapic_window.py | tee evidence/lapic-window-model.txt' in ci and 'python tests/check_lapic_window.py --shard $shard' in ci and 'lapic-window-model.txt' in ci.split('  windows-full:',1)[1]
    print(f'PASS: unchanged 4..7 IRQ/100 Hz/50 ms gate, arming order and bounds, {len(good)} positive and {len(bad)} rejected synthetic traces (not VM)')

def shard(name,folder):
    logs=sorted(Path(folder).glob('*.serial.log'))
    if len(logs)!=INVENTORY[name]:raise ValueError(f'{name} boot inventory {len(logs)} != {INVENTORY[name]}')
    counts=collections.Counter();max_arm=0
    for log in logs:
        try:h,a,e,p=validate(log.read_text(encoding='utf-8-sig'))
        except ValueError as exc:raise ValueError(f'{log.name}: {exc}') from exc
        counts[h]+=1;max_arm=max(a,max_arm)
        print(f'{log.name}: IRQ={h} ARM_TSC={a} ELAPSED_TSC={e} PENDING={p}')
    print(f'PASS {name}: {len(logs)}/{INVENTORY[name]} actual IRQ windows, counts={dict(sorted(counts.items()))}, max_arm_tsc={max_arm}')

if __name__=='__main__':
    if len(sys.argv)==1:static()
    elif len(sys.argv)==4 and sys.argv[1]=='--shard':shard(sys.argv[2],sys.argv[3])
    else:sys.exit('invalid arguments')
