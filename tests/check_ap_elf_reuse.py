"""AP ELF mailbox reuse contract: source checks and a state model, not VM execution."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
a=(r/'src/ap_ring3.rs').read_text(); s=(r/'src/smp.rs').read_text()
publish=a.split('unsafe fn publish_elf_job',1)[1].split('pub(crate) fn elf_ack',1)[0]
consume=a.split('pub(crate) fn consume_elf_ack',1)[1].split('fn elf_read_phys',1)[0]
assert 'ELF_IDLE | ELF_CONSUMED' in publish
assert 'job.key.generation<=previous.key.generation' in publish
assert publish.index('job.key.generation<=previous.key.generation')<publish.index('ELF_ACK).write(None)')<publish.index('ELF_JOB).write(Some(job))')<publish.index('ELF_STATE.store(ELF_READY,Ordering::Release)')
assert consume.index('!=ELF_DONE')<consume.index('ack.key!=key')<consume.index('ELF_STATE.store(ELF_CONSUMED,Ordering::Release)')
assert 'ELF_DONE => unsafe { Ok(core::ptr::addr_of!(ELF_ACK).read()) }' in a
assert 'slot.idle_entries.load(Ordering::Acquire)<=slot.idle_returns.load(Ordering::Acquire)' in s.split('fn elf_target()',1)[1].split('fn has_runtime_ap',1)[0]
assert 'elf_target()!=Some(job.key.apic)' in s.split('fn post_elf(',1)[1]
# Model the single-producer mailbox; neither failure nor DONE is permission to reuse.
class Lane:
    def __init__(self): self.state='idle'; self.job=None; self.ack=None
    def publish(self,key,idle=True):
        if not idle or self.state not in ('idle','consumed') or key[1]<=0 or (self.job and key[1]<=self.job[1]): return False
        self.job,self.ack,self.state=key,None,'ready'; return True
    def run(self):
        assert self.state=='ready'; self.state='running'
    def complete(self,ok):
        assert self.state=='running'; self.state='done' if ok else 'failed'; self.ack=self.job if ok else None
    def consume(self,key):
        if self.state!='done' or key!=self.ack: return False
        self.state='consumed'; return True
old=(1,1,42,0x1000); new=(1,2,43,0x1000)
q=Lane(); assert q.publish(old); assert not q.publish(new); q.run(); assert not q.publish(new); q.complete(True)
assert not q.publish(new) and not q.consume(new) and q.consume(old)
assert not q.publish(old) and not q.publish(new,idle=False) and q.publish(new)
assert q.ack is None and not q.consume(old); q.run(); q.complete(True)
assert not q.consume(old) and q.consume(new)
f=Lane(); assert f.publish(old); f.run(); f.complete(False)
assert not f.consume(old) and not f.publish(new)
print('PASS: exact ACK, generation monotonicity and idle-gated AP ELF mailbox reuse (static/model)')
