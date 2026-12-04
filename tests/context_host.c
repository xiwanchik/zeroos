#include <stdint.h>
#include <assert.h>
#include <stdio.h>
#include <stdalign.h>
#include <stdlib.h>
typedef struct { uint64_t regs[10]; alignas(16) unsigned char fx[512]; } Context;
static Context m,a,b;
static alignas(16) unsigned char sa[32768],sb[32768];
static int step;
extern __attribute__((ms_abi)) void context_switch(Context*,Context*);
extern __attribute__((ms_abi)) unsigned context_probe(Context*,Context*,uint64_t);
static __attribute__((ms_abi)) void thread_a(void) { volatile uint64_t local=0xabc; assert((uintptr_t)&local >= (uintptr_t)sa && (uintptr_t)&local < (uintptr_t)(sa+sizeof(sa))); assert(++step==1); assert(context_probe(&a,&b,0x1122334455667701ULL)); assert(local==0xabc); assert(++step==3); context_switch(&a,&b); assert(local==0xabc); assert(++step==5); context_switch(&a,&b); abort(); }
static __attribute__((ms_abi)) void thread_b(void) { volatile uint64_t local=0xdef; assert((uintptr_t)&local >= (uintptr_t)sb && (uintptr_t)&local < (uintptr_t)(sb+sizeof(sb))); assert(++step==2); assert(context_probe(&b,&m,0x8877665544332202ULL)); assert(local==0xdef); assert(++step==4); context_switch(&b,&m); assert(local==0xdef); assert(++step==6); context_switch(&b,&m); abort(); }
static void init(Context *c,unsigned char *s, void (__attribute__((ms_abi))*entry)(void)) { uintptr_t *sp=(uintptr_t*)(s+32768-48); sp[0]=(uintptr_t)entry; sp[1]=0; c->regs[0]=(uintptr_t)sp; __asm__ volatile("fxsave64 %0" : "=m"(c->fx)); }
int main(void){ for(int i=0;i<1000;i++){ step=0; init(&a,sa,thread_a); init(&b,sb,thread_b); assert(context_probe(&m,&a,0x1234567890abcd03ULL)); assert(step==2); context_switch(&m,&a); assert(step==4); context_switch(&m,&a); assert(step==6); } puts("PASS: 1000 rounds of context switches, stack locals, GPR/XMM6/MXCSR"); }
