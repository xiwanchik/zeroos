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
int main(int argc,char **argv){
    req(argc==2,"image argument");initialize_ext2_error_table();ext2_filsys fs;ck(ext2fs_open(argv[1],0,0,0,unix_io_manager,&fs),"open RO");ck(ext2fs_check_desc(fs),"descriptors");ck(ext2fs_read_bitmaps(fs),"bitmaps");
    ext2_ino_t dir;struct ext2_inode in;ck(ext2fs_namei(fs,2,2,"games/data",&dir),"directory lookup");req(dir==13,"directory inode");ck(ext2fs_read_inode(fs,dir,&in),"directory read");req(in.i_size==8192 && in.i_block[0]==37 && in.i_block[1]==38,"directory size/layout");
    file(fs,"hello.bin",11,5000,0);file(fs,"indirect.bin",33,53265,1);file(fs,"games/data/groups.bin",34,53265,1);file(fs,"games/data/bulk.bin",35,782353,1);file(fs,"games/data/sparse.bin",36,4239377,2);file(fs,"games/data/zero.bin",37,70001,3);ck(ext2fs_close(fs),"close RO");return 0;
}
