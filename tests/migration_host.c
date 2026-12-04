// Run the actual kernel ABI switch/probe across two live Linux host threads.
// This is not a test of the Rust scheduler or QEMU CPU IDs.
#include <assert.h>
#include <pthread.h>
#include <sched.h>
#include <stdalign.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/syscall.h>
#include <unistd.h>
typedef struct { uint64_t regs[10]; alignas(16) unsigned char fx[512]; } Context;
static Context from, to, task;
static alignas(16) unsigned char stack[32768];
static _Atomic int phase, verified;
static long source_tid, dest_tid;
extern __attribute__((ms_abi)) void context_switch(Context*,Context*);
extern __attribute__((ms_abi)) unsigned context_probe(Context*,Context*,uint64_t);
static __attribute__((ms_abi)) void entry(void) {
    volatile uint64_t local=0x5aab123456780003ULL;
    assert(syscall(SYS_gettid)==source_tid);
    assert((uintptr_t)&local >= (uintptr_t)stack && (uintptr_t)&local < (uintptr_t)(stack+sizeof(stack)));
    assert(context_probe(&task,&from,local)==1);
    assert(syscall(SYS_gettid)==dest_tid && dest_tid!=source_tid);
    assert(local==0x5aab123456780003ULL);
    atomic_store(&verified,1);
    context_switch(&task,&to);
    abort();
}
static void *consumer(void *unused) {
    (void)unused;
    dest_tid=syscall(SYS_gettid);
    for(int i=0;i<1000;i++) {
        while(atomic_load_explicit(&phase,memory_order_acquire)!=1) sched_yield();
        context_switch(&to,&task);
        assert(atomic_load(&verified)==1);
        atomic_store_explicit(&phase,2,memory_order_release);
    }
    return NULL;
}
int main(void) {
    pthread_t t; source_tid=syscall(SYS_gettid);
    assert(pthread_create(&t,NULL,consumer,NULL)==0);
    for(int i=0;i<1000;i++) {
        atomic_store(&verified,0);
        uintptr_t *sp=(uintptr_t*)(stack+sizeof(stack)-48); sp[0]=(uintptr_t)entry; sp[1]=0;
        task.regs[0]=(uintptr_t)sp;
        __asm__ volatile("fxsave64 %0" : "=m"(task.fx));
        context_switch(&from,&task);
        assert(atomic_load(&verified)==0);
        atomic_store_explicit(&phase,1,memory_order_release);
        while(atomic_load_explicit(&phase,memory_order_acquire)!=2) sched_yield();
        assert(atomic_load(&verified)==1);
    }
    assert(pthread_join(t,NULL)==0);
    puts("PASS: 1000 suspended stack transfers across two live Linux threads, GPR/XMM6/MXCSR and stack locals");
}
