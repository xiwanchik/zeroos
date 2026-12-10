/* Execute actual client instructions against an independent host ABI model.
 * Private mmap copy only, replace three INT 0x80 with UD2, not a VM test. */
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
static int phase;
static unsigned char record[162];
static const unsigned char keys[]={'z','e','r','o',0x81,'x',0x82,0x81,13,'o','s',0x81};
static const uint64_t digests[]={9815071378817622844ULL,13689905535205470410ULL,8129159106447574169ULL,12204585660129878939ULL,5112200322374557010ULL,17461164035817966062ULL,6858559256728849482ULL,8928134813304517770ULL,17461164035817966062ULL,5112200322374557010ULL,11561772554004640541ULL,3510940987269703452ULL,6463292391775282176ULL};
static void check(int ok){if(!ok)_exit(90);}
static void trap(int sig,siginfo_t *info,void *ctx){
    (void)sig;(void)info;greg_t *r=((ucontext_t*)ctx)->uc_mcontext.gregs;
    uint64_t *q=(uint64_t*)(uintptr_t)r[REG_RDX];uint64_t result=0;
    if(r[REG_RAX]==0x5b02){
        check(r[REG_R8]==64);unsigned i=calls++;
        if(i==0){check(q[0]==25&&q[3]==161);result=(uint64_t)(phase==2?-38:-22);}
        else if(i==1){check(q[0]==25&&q[2]==0&&q[3]==162);result=(uint64_t)-14;}
        else if(i==2){check(q[0]==25&&q[2]==(uintptr_t)q);result=(uint64_t)-22;}
        else if(i==3){check(q[0]==17);result=(uint64_t)-38;}
        else if(i==4){check(q[0]==26&&*(uint16_t*)(uintptr_t)q[2]==161);result=(uint64_t)-22;}
        else {
            check(q[1]==0&&q[3]==162&&q[4]==0&&q[5]==0&&q[6]==0&&q[7]==0);
            unsigned char *p=(unsigned char*)(uintptr_t)q[2];
            check(i<=9&&q[0]==((i==5||i==7)?25:26));
            if(phase==3){check(i==5);result=(uint64_t)-95;}
            else if(q[0]==25){memcpy(p,record,162);result=162;}
            else {
                check(phase==0&&p[1]==0&&p[0]==(i==9?34:4)&&memcmp(p+2,"zero",4)==0);
                if(i==9)check(p[34]=='o'&&p[35]=='s');
                for(unsigned j=4;j<160;j++)if(i!=9||(j!=32&&j!=33))check(p[j+2]==' ');
                memcpy(record,p,162);result=162;
            }
        }
    }else if(r[REG_RAX]==0x5b06){
        check(phase!=2&&r[REG_R8]==32&&q[3]==0);
        if(q[0]==3){
            check(q[2]==192);const unsigned char *p=(const unsigned char*)(uintptr_t)q[1];
            uint64_t h=0xcbf29ce484222325ULL;for(unsigned i=0;i<192;i++)h=(h^p[i])*0x100000001b3ULL;
            if(phase==0){check(visible<13&&h==digests[visible]);visible++;}
            else if(phase==1){check(visible==0&&h==1606578045196761904ULL);visible++;}
            else{check(visible==0&&memcmp(p,"DISK ERROR F2 SAVE F3 OPEN",26)==0);visible++;}
        }else{
            check(q[0]==2&&q[1]==0&&q[2]==0&&visible==events+1);
            if(phase==1||phase==3){check(calls==6&&visible==1);_exit(0);}
            if(events==12){check(calls==10&&visible==13&&record[0]==34&&record[34]=='o'&&record[35]=='s');_exit(0);}
            result=(1ULL<<32)|keys[events++];
        }
    }else if(r[REG_RAX]==60){check(phase==2&&r[REG_RDX]==77&&calls==1&&visible==0);_exit(0);}
    else _exit(92);
    r[REG_RAX]=result;r[REG_RIP]+=2;
}
int main(int argc,char **argv){
    check(argc==3);phase=!strcmp(argv[2],"write")?0:!strcmp(argv[2],"read")?1:!strcmp(argv[2],"denied")?2:3;
    memset(record+2,' ',160);if(phase==1){record[0]=34;memcpy(record+2,"zero",4);memcpy(record+34,"os",2);}
    FILE *f=fopen(argv[1],"rb");check(f!=NULL);unsigned char *p=mmap(NULL,4096,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);check(p!=MAP_FAILED);
    size_t n=fread(p,1,4096,f);fclose(f);check(n>0&&n<4096);unsigned patched=0;
    for(size_t i=0;i+1<n;i++)if(p[i]==0xcd&&p[i+1]==0x80){p[i]=0x0f;p[i+1]=0x0b;patched++;i++;}
    check(patched==3&&mprotect(p,4096,PROT_READ|PROT_EXEC)==0);
    struct sigaction action={0};action.sa_sigaction=trap;action.sa_flags=SA_SIGINFO;sigemptyset(&action.sa_mask);check(sigaction(SIGILL,&action,NULL)==0);
    ((void(*)(void))p)();return 93;
}
