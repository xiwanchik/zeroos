/* Independent libext2fs verification of the expected lifecycle image. */
#define main prior_reader
#include "check_ext2_nvme_double_lib.c"
#undef main
#include <string.h>
int main(int argc,char **argv){
    req(argc==2,"image argument");initialize_ext2_error_table();ext2_filsys fs;
    ck(ext2fs_open(argv[1],0,0,0,unix_io_manager,&fs),"open RO");ck(ext2fs_check_desc(fs),"descriptors");ck(ext2fs_read_bitmaps(fs),"bitmaps");
    struct ext2_inode in;ext2_ino_t n;ext2_file_t f;unsigned char buf[64];unsigned got;
    req(ext2fs_free_blocks_count(fs->super)==0 && fs->super->s_free_inodes_count==43,"free counts");
    req(ext2fs_test_block_bitmap2(fs->block_map,254) && ext2fs_test_block_bitmap2(fs->block_map,255),"allocated blocks");
    req(ext2fs_test_inode_bitmap2(fs->inode_map,14) && ext2fs_test_inode_bitmap2(fs->inode_map,15),"allocated inodes");
    ck(ext2fs_namei(fs,2,2,"work",&n),"directory");req(n==14,"directory inode");ck(ext2fs_read_inode(fs,n,&in),"directory inode read");req(LINUX_S_ISDIR(in.i_mode)&&in.i_size==4096&&in.i_links_count==2&&in.i_block[0]==254,"directory layout");
    ck(ext2fs_namei(fs,2,2,"work/..",&n),"parent");req(n==2,"parent inode");
    ck(ext2fs_namei(fs,2,2,"work/saved.bin",&n),"saved file");req(n==15,"file inode");ck(ext2fs_read_inode(fs,n,&in),"file inode read");
    const char payload[]="ZeroOS lifecycle payload";req(LINUX_S_ISREG(in.i_mode)&&in.i_size==sizeof(payload)-1&&in.i_links_count==1&&in.i_block[0]==255,"file layout");
    ck(ext2fs_file_open(fs,n,0,&f),"open file");ck(ext2fs_file_read(f,buf,sizeof(buf),&got),"read file");req(got==sizeof(payload)-1&&!memcmp(buf,payload,got),"payload");ck(ext2fs_file_close(f),"close file");
    req(ext2fs_namei(fs,2,2,"work/draft.bin",&n)==EXT2_ET_FILE_NOT_FOUND,"old name absent");
    req(ext2fs_namei(fs,2,2,"work/renamed-long.bin",&n)==EXT2_ET_FILE_NOT_FOUND,"deleted name absent");
    puts("PASS: new directory, parent link, renamed file, exact payload, old names absent, allocation counts");
    file(fs,"hello.bin",11,5000,0);file(fs,"indirect.bin",33,53265,1);file(fs,"games/data/groups.bin",34,53265,1);file(fs,"games/data/bulk.bin",35,782353,1);file(fs,"games/data/sparse.bin",36,4239377,2);file(fs,"games/data/zero.bin",37,70001,3);double_file(fs);ck(ext2fs_close(fs),"close RO");return 0;
}
