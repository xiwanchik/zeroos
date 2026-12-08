/* Independent e2fsprogs library readback of the expected staged image.
 * This does not execute the Rust staging algorithm. */
#define main previous_reader_main
#include "check_ext2_nvme_double_lib.c"
#undef main
int main(int argc,char **argv){
    req(argc==2,"image argument");initialize_ext2_error_table();ext2_filsys fs;
    ck(ext2fs_open(argv[1],0,0,0,unix_io_manager,&fs),"open RO");ck(ext2fs_check_desc(fs),"descriptors");ck(ext2fs_read_bitmaps(fs),"bitmaps");
    ext2_ino_t n;struct ext2_inode in;ext2_file_t f;unsigned char buf[512];unsigned got,pos=0;
    ck(ext2fs_namei(fs,2,2,"hello.bin",&n),"hello namei");req(n==11,"inode");ck(ext2fs_read_inode(fs,n,&in),"inode read");
    req(in.i_size==8490 && in.i_blocks==24 && in.i_block[0]==7 && in.i_block[1]==9 && in.i_block[2]==254,"new file map");
    req(ext2fs_free_blocks_count(fs->super)==1 && ext2fs_test_block_bitmap2(fs->block_map,254) && !ext2fs_test_block_bitmap2(fs->block_map,255),"free block accounting");
    ck(ext2fs_file_open(fs,n,0,&f),"file open");while(pos<8490){ck(ext2fs_file_read(f,buf,sizeof(buf),&got),"read");req(got>0&&got<=8490-pos,"length");for(unsigned j=0;j<got;j++){unsigned k=pos+j,want=k<4990?(k*37+19)&255:((k-4990)*17+3)&255;req(buf[j]==want,"payload");}pos+=got;}
    ck(ext2fs_file_read(f,buf,sizeof(buf),&got),"EOF");req(got==0,"EOF size");ck(ext2fs_file_close(f),"close file");puts("PASS: staged hello.bin, 8490 bytes, exact payload and free blocks");
    file(fs,"indirect.bin",33,53265,1);file(fs,"games/data/groups.bin",34,53265,1);file(fs,"games/data/bulk.bin",35,782353,1);file(fs,"games/data/sparse.bin",36,4239377,2);file(fs,"games/data/zero.bin",37,70001,3);double_file(fs);ck(ext2fs_close(fs),"close RO");return 0;
}
