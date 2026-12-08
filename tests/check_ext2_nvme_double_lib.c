/* Independent read-only e2fsprogs library check of the exact derived image. */
#include <ext2fs/ext2fs.h>
#include <com_err.h>
#include <stdio.h>
#include <stdlib.h>
static void ck(errcode_t err,const char *s){if(err){com_err(s,err,NULL);exit(1);}}
static void req(int ok,const char *s){if(!ok){fprintf(stderr,"FAIL: %s\n",s);exit(1);}}
static void file(ext2_filsys fs,const char *path,unsigned id,unsigned size,int large){
    ext2_ino_t n;struct ext2_inode in;ext2_file_t f;unsigned char buf[4096];unsigned got,pos=0;
    ck(ext2fs_namei(fs,2,2,path,&n),"namei");req(n==id,"inode");ck(ext2fs_read_inode(fs,n,&in),"inode read");req(in.i_size==size,"size");ck(ext2fs_file_open(fs,n,0,&f),"file open");
    while(pos<size){ck(ext2fs_file_read(f,buf,sizeof(buf),&got),"read");req(got>0&&got<=size-pos,"length");for(unsigned j=0;j<got;j++){unsigned k=pos+j;unsigned expected=(k*37+(large?k/4096*11:0)+19)&255; if(large==3 || (large==2 && !(k/4096==0||k/4096==11||k/4096==12||k/4096==140||k/4096==1035)))expected=0;req(buf[j]==expected,"payload");}pos+=got;}
    ck(ext2fs_file_read(f,buf,sizeof(buf),&got),"EOF");req(got==0,"EOF size");ck(ext2fs_file_close(f),"close file");printf("PASS: %s inode=%u bytes=%u\n",path,id,size);
}
static void double_file(ext2_filsys fs){
    const __u64 size=(1ULL<<32)+17;ext2_ino_t n;struct ext2_inode in;ext2_file_t f;unsigned char buf[4096];unsigned got;
    ck(ext2fs_namei(fs,2,2,"games/data/double.bin",&n),"double namei");req(n==38,"double inode");ck(ext2fs_read_inode(fs,n,&in),"double inode read");req(EXT2_I_SIZE(&in)==size,"64-bit size");ck(ext2fs_file_open(fs,n,0,&f),"double open");
    const __u64 offsets[]={0,1035ULL*4096,1036ULL*4096,1037ULL*4096,2059ULL*4096,2060ULL*4096,2061ULL*4096,1048574ULL*4096,1048575ULL*4096,1048576ULL*4096,1036ULL*4096-19,2060ULL*4096-19,(1ULL<<32)-19};
    for(unsigned i=0;i<sizeof(offsets)/sizeof(offsets[0]);i++){
        __u64 off=offsets[i],pos;ck(ext2fs_file_llseek(f,off,EXT2_SEEK_SET,&pos),"64-bit seek");req(pos==off,"seek offset");ck(ext2fs_file_read(f,buf,sizeof(buf),&got),"double read");req(got==(size-off<4096?size-off:4096),"range length");
        for(unsigned j=0;j<got;j++){__u64 k=off+j,b=k/4096;unsigned want=(b==1036||b==2059||b==2060||b==1048575||b==1048576)?(k*37+b*11+19)&255:0;req(buf[j]==want,"double bytes");}
    }
    ck(ext2fs_file_llseek(f,size,EXT2_SEEK_SET,NULL),"double EOF seek");ck(ext2fs_file_read(f,buf,sizeof(buf),&got),"double EOF");req(got==0,"double EOF size");ck(ext2fs_file_close(f),"close double");printf("PASS: double.bin logical=4294967313 allocated=5, 64-bit ranges and EOF\n");
}
int main(int argc,char **argv){
    req(argc==2,"image argument");initialize_ext2_error_table();ext2_filsys fs;ck(ext2fs_open(argv[1],0,0,0,unix_io_manager,&fs),"open RO");ck(ext2fs_check_desc(fs),"descriptors");ck(ext2fs_read_bitmaps(fs),"bitmaps");
    ext2_ino_t dir;struct ext2_inode in;ck(ext2fs_namei(fs,2,2,"games/data",&dir),"directory lookup");req(dir==13,"directory inode");ck(ext2fs_read_inode(fs,dir,&in),"directory read");req(in.i_size==8192 && in.i_block[0]==37 && in.i_block[1]==38,"directory size/layout");
    file(fs,"hello.bin",11,5000,0);file(fs,"indirect.bin",33,53265,1);file(fs,"games/data/groups.bin",34,53265,1);file(fs,"games/data/bulk.bin",35,782353,1);file(fs,"games/data/sparse.bin",36,4239377,2);file(fs,"games/data/zero.bin",37,70001,3);double_file(fs);ck(ext2fs_close(fs),"close RO");return 0;
}
