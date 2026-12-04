#include <assert.h>
#include <stddef.h>
#include <stdint.h>
#include <stdatomic.h>
#include <pthread.h>
#include <stdio.h>
#include <time.h>

typedef struct __attribute__((aligned(64))) {
    _Atomic uint64_t ready,id,sp,done,command,input,count,result,completed,tables;
} Slot;
_Static_assert(sizeof(Slot)==128 && offsetof(Slot,command)==32 && offsetof(Slot,input)==40 && offsetof(Slot,count)==48 && offsetof(Slot,result)==56 && offsetof(Slot,completed)==64 && offsetof(Slot,tables)==72,"layout");
extern void ap_mailbox_worker(Slot *);
static Slot slots[3];
static void *run(void *arg) { ap_mailbox_worker(arg); return NULL; }
static uint64_t prefix(uint64_t n) { return n*(n+1)*(2*n+1)/6; }
static void wait_for(Slot *s,uint64_t seq) {
    struct timespec begin, now; clock_gettime(CLOCK_MONOTONIC,&begin);
    while(atomic_load_explicit(&s->completed,memory_order_acquire)!=seq) {
        __asm__ volatile("pause"); clock_gettime(CLOCK_MONOTONIC,&now);
        assert(now.tv_sec-begin.tv_sec<5);
    }
}
int main(void) {
    pthread_t workers[3];
    for(int i=0;i<3;i++) assert(!pthread_create(&workers[i],NULL,run,&slots[i]));
    for(uint64_t seq=1;seq<=1000;seq++) {
        for(int i=0;i<3;i++) {
            atomic_store_explicit(&slots[i].input,seq*100+i+1,memory_order_relaxed);
            atomic_store_explicit(&slots[i].count,seq%31+i,memory_order_relaxed);
            atomic_store_explicit(&slots[i].command,seq,memory_order_release);
        }
        for(int i=0;i<3;i++) {
            uint64_t n=seq*100+i+1, count=seq%31+i;
            wait_for(&slots[i],seq);
            assert(atomic_load_explicit(&slots[i].result,memory_order_relaxed)==prefix(n+count-1)-prefix(n-1));
        }
    }
    for(int i=0;i<3;i++) atomic_store_explicit(&slots[i].command,UINT64_MAX,memory_order_release);
    for(int i=0;i<3;i++) { wait_for(&slots[i],UINT64_MAX); assert(!pthread_join(workers[i],NULL)); }
    puts("PASS: 3000 actual assembly mailbox jobs, three host threads, stop acknowledgements");
}
