/* Native x86-64 instruction harness, NOT ZeroOS or VM qualification.
 * Replace the three INT 0x80 instructions in a private executable copy with
 * UD2; the signal handler supplies the bounded independent ABI model. */
#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <signal.h>
#include <unistd.h>
#include <sys/mman.h>
#include <ucontext.h>

static unsigned calls,visible,events;
static int deny;
static const uint64_t digests[]={953846675998304368ULL,2247672140135848244ULL,5622253842784076460ULL,14346006119841482314ULL,5678714393575936955ULL,953846675998304368ULL};
static const char keys[]={13,'n','n',13,'b','q'};
static void check(int ok){if(!ok)_exit(90);}
static void trap(int sig, siginfo_t *info, void *ctx){
    (void)sig;(void)info;
    greg_t *r=((ucontext_t*)ctx)->uc_mcontext.gregs;
    uint64_t *q=(uint64_t*)(uintptr_t)r[REG_RDX];
    uint64_t n=r[REG_R8],result=0;
    if(r[REG_RAX]==0x5b02){
        check(n==80);unsigned i=calls++;
        if(i==0){check(q[0]==17);result=(uint64_t)-38;}
        else if(deny){check(i==1&&q[0]==24);result=(uint64_t)-38;}
        else if(i==2){
            static const unsigned char bytes[]={0x13,0x38,0x5d,0x82,0xa7,0xcc,0xf1,0x16};
            check(q[0]==1&&q[1]==0&&q[3]==8&&q[4]==15&&memcmp((char*)q+40,"/ext2/hello.bin",15)==0);
            memcpy((void*)(uintptr_t)q[2],bytes,8);result=8;
        }else{
            const char *path=i==5?"/ext2/games":"/ext2";
            const char *name=i==1||i==6?"hello.bin":i==3?"indirect.bin":i==4?"games":"data";
            unsigned index=i==3?1:i==4?2:0;
            check(i<=6&&q[0]==24&&q[1]==index&&q[3]==strlen(path)&&q[4]==0);
            unsigned char *p=(unsigned char*)(uintptr_t)q[2];check(memcmp(p,path,strlen(path))==0);
            memset(p,0,80);p[8]=(i==4||i==5)?2:1;p[9]=strlen(name);memcpy(p+16,name,strlen(name));result=1;
        }
    }else if(r[REG_RAX]==0x5b06){
        check(!deny&&n==32&&q[3]==0);
        if(q[0]==3){
            check(q[2]==192&&visible<6);const unsigned char *p=(const unsigned char*)(uintptr_t)q[1];
            uint64_t h=0xcbf29ce484222325ULL;for(unsigned i=0;i<192;i++)h=(h^p[i])*0x100000001b3ULL;
            if(h!=digests[visible])_exit(91);
            visible++;
        }else{check(q[0]==2&&q[1]==0&&q[2]==0&&events<6&&visible==events+1);result=(1ULL<<32)|(unsigned char)keys[events++];}
    }else if(r[REG_RAX]==60){
        check(deny?(r[REG_RDX]==77&&calls==2&&visible==0&&events==0):(r[REG_RDX]==0&&calls==7&&visible==6&&events==6));_exit(0);
    }else _exit(92);
    r[REG_RAX]=result;r[REG_RIP]+=2;
}
int main(int argc,char **argv){
    check(argc==3);deny=atoi(argv[2]);FILE *f=fopen(argv[1],"rb");check(f!=NULL);
    unsigned char *p=mmap(NULL,4096,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);check(p!=MAP_FAILED);
    size_t n=fread(p,1,4096,f);fclose(f);check(n>0&&n<4096);unsigned patched=0;
    for(size_t i=0;i+1<n;i++)if(p[i]==0xcd&&p[i+1]==0x80){p[i]=0x0f;p[i+1]=0x0b;patched++;i++;}
    check(patched==3&&mprotect(p,4096,PROT_READ|PROT_EXEC)==0);
    struct sigaction action={0};action.sa_sigaction=trap;action.sa_flags=SA_SIGINFO;sigemptyset(&action.sa_mask);check(sigaction(SIGILL,&action,NULL)==0);
    ((void(*)(void))p)();return 93;
}
