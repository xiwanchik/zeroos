"""Independent policy/protocol model; does not execute the Rust scheduler."""
from pathlib import Path
import re
root = Path(__file__).resolve().parents[1]
source = (root/'src/scheduler.rs').read_text()
def array(name):
    return list(map(int,re.search(r'const '+name+r':[^=]+=\s*\[([^]]+)\]',source)[1].split(',')))
weights, rounds, expected = (array(n) for n in ('WEIGHTS','ROUNDS','EXPECTED'))
for cpus in (1,2,4,16):
    arrival_mask=0
    total=probes=finished=0
    for cpu in range(cpus):
        left=rounds[:]; credit=weights[:]; cursor=0; trace=[]
        arrival_mask |= 1<<cpu
        while any(left):
            if not any(a and b for a,b in zip(left,credit)):
                credit=[w if a else 0 for w,a in zip(weights,left)]
            i=next((cursor+k)%len(left) for k in range(len(left)) if left[(cursor+k)%len(left)] and credit[(cursor+k)%len(left)])
            left[i]-=1; credit[i]-=1; cursor=(i+1)%len(left); trace.append(i)
            if left[i]: probes+=1
            else: finished+=1
        assert trace==expected
        total+=len(trace)
    assert (arrival_mask,total,probes,finished)==((1<<cpus)-1,8*cpus,5*cpus,3*cpus)
    print(f'MODEL PASS: {cpus} CPU, {finished} threads, {total} dispatches, {probes} probes')
