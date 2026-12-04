"""Independent bounded assignment/ownership model, not Rust execution."""
for cpus in range(1,17):
    loads=[0]*cpus
    tasks=[{'phase':2,'owner':0} for _ in range(2*cpus)]
    for t in tasks:
        dest=min(range(cpus),key=loads.__getitem__)
        loads[dest]+=1; t['target']=dest
    assert loads==[2]*cpus
    for dest in range(cpus):
        for t in tasks:
            if t['target']!=dest: continue
            assert t['phase']==2
            t['phase']=3; t['owner']=dest; t['phase']=4
    assert all(t['phase']==4 for t in tasks)
    assert sum(t['owner']!=0 for t in tasks)==2*(cpus-1)
print('MODEL PASS: balance and ownership for 1 through 16 CPUs')
