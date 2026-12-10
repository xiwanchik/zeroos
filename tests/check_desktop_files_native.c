/* Native instructions against independent host-side ABI results, NOT ZeroOS. */
#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <signal.h>
#include <unistd.h>
#include <sys/mman.h>
#include <ucontext.h>
#include "case.h"
static unsigned calls,visible,events;
static int deny;
#define COUNT(a) (sizeof(a)/sizeof((a)[0]))
static void check(int ok){if(!ok)_exit(90);}
static void trap(int sig,siginfo_t *info,void *ctx){
    (void)sig;(void)info;greg_t *r=((ucontext_t*)ctx)->uc_mcontext.gregs;
    uint64_t *q=(uint64_t*)(uintptr_t)r[REG_RDX];uint64_t result=0;
    if(r[REG_RAX]==0x5b02){
        check(r[REG_R8]==64&&q[0]==27);unsigned i=calls++;
        if(i==0){check(q[1]==0);result=(uint64_t)(deny?-38:-22);}
        else{unsigned n=i-1;check(!deny&&n<COUNT(commands)&&q[1]==strlen(commands[n])&&!memcmp((char*)q+16,commands[n],q[1]));
            for(unsigned k=16+q[1];k<64;k++)check(((unsigned char*)q)[k]==0);
            result=(uint64_t)results[n];if(results[n]>=0&&(commands[n][0]=='o'||commands[n][0]=='l')){memset((char*)q+16,0,32);if(results[n])memcpy((char*)q+16,statuses[n],results[n]);}}
    }else if(r[REG_RAX]==0x5b06){
        check(!deny&&r[REG_R8]==32&&q[3]==0);
        if(q[0]==3){check(q[2]==192&&visible<COUNT(digests));const unsigned char *p=(const unsigned char*)(uintptr_t)q[1];uint64_t h=0xcbf29ce484222325ULL;for(unsigned i=0;i<192;i++)h=(h^p[i])*0x100000001b3ULL;check(h==digests[visible++]);}
        else{check(q[0]==2&&q[1]==0&&q[2]==0&&events<strlen(keys));result=(1ULL<<32)|(unsigned char)keys[events++];}
    }else if(r[REG_RAX]==60){check(deny?(r[REG_RDX]==77&&calls==1&&!visible):(r[REG_RDX]==0&&calls==COUNT(commands)+1&&visible==COUNT(digests)&&events==strlen(keys)));_exit(0);}
    else _exit(92);
    r[REG_RAX]=result;r[REG_RIP]+=2;
}
int main(int argc,char **argv){
    check(argc==3);deny=atoi(argv[2]);FILE *f=fopen(argv[1],"rb");check(f!=NULL);unsigned char *p=mmap(NULL,4096,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);check(p!=MAP_FAILED);
    size_t n=fread(p,1,4096,f);fclose(f);check(n>0&&n<4096);unsigned patched=0;
    for(size_t i=0;i+1<n;i++)if(p[i]==0xcd&&p[i+1]==0x80){p[i]=0x0f;p[i+1]=0x0b;patched++;i++;}
    check(patched==3&&mprotect(p,4096,PROT_READ|PROT_EXEC)==0);
    struct sigaction action={0};action.sa_sigaction=trap;action.sa_flags=SA_SIGINFO;sigemptyset(&action.sa_mask);check(sigaction(SIGILL,&action,NULL)==0);
    ((void(*)(void))p)();return 93;
}
