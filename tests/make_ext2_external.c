/* Independent e2fsprogs libext2fs fixture generator. Host only; never on Windows runtime. */
#include <ext2fs/ext2fs.h>
#include <com_err.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/stat.h>
static void ck(errcode_t err, const char *what) { if(err) { com_err(what,err,NULL); exit(1); } }
static void req(int ok,const char *what){if(!ok){fprintf(stderr,"%s\n",what);exit(1);}}
int main(int argc,char **argv){
    initialize_ext2_error_table();req(argc==2,"usage: make_ext2_external NEW_IMAGE");
    int fd=open(argv[1],O_CREAT|O_EXCL|O_WRONLY,0600);req(fd>=0,"refusing existing image");req(ftruncate(fd,1048576)==0,"truncate");req(close(fd)==0,"close");
    struct ext2_super_block s={0};s.s_blocks_count=256;s.s_inodes_count=32;s.s_log_block_size=2;s.s_rev_level=EXT2_DYNAMIC_REV;s.s_first_ino=11;s.s_inode_size=128;s.s_feature_incompat=EXT2_FEATURE_INCOMPAT_FILETYPE;s.s_feature_ro_compat=EXT2_FEATURE_RO_COMPAT_LARGE_FILE;
    ext2_filsys fs;ck(ext2fs_initialize(argv[1],0,&s,unix_io_manager,&fs),"initialize");
    memcpy(fs->super->s_uuid,"ZeroOS-ext2-test",16);fs->now=1700000000;fs->super->s_mkfs_time=1700000000;fs->super->s_lastcheck=1700000000;fs->super->s_wtime=1700000000;
    ck(ext2fs_allocate_tables(fs),"allocate tables");
    for(ext2_ino_t i=1;i<11;i++)if(i!=EXT2_ROOT_INO)ext2fs_inode_alloc_stats2(fs,i,1,0);
    ck(ext2fs_mkdir(fs,EXT2_ROOT_INO,EXT2_ROOT_INO,NULL),"root");
    ext2_ino_t ino;ck(ext2fs_new_inode(fs,EXT2_ROOT_INO,0100644,0,&ino),"new inode");ext2fs_inode_alloc_stats2(fs,ino,1,0);
    struct ext2_inode in={0};in.i_mode=0100644;in.i_links_count=1;in.i_size=5000;in.i_blocks=16;in.i_atime=in.i_mtime=in.i_ctime=1700000000;
    blk64_t a,b;ck(ext2fs_new_block2(fs,0,0,&a),"first block");ext2fs_block_alloc_stats2(fs,a,1);
    ck(ext2fs_new_block2(fs,a+2,0,&b),"second block");req(b!=a+1 && b!=a,"fragmentation");ext2fs_block_alloc_stats2(fs,b,1);in.i_block[0]=a;in.i_block[1]=b;
    unsigned char buf[4096];for(unsigned j=0;j<4096;j++)buf[j]=(j*37+19)&255;ck(io_channel_write_blk64(fs->io,a,1,buf),"first data");memset(buf,0,sizeof(buf));for(unsigned j=0;j<904;j++)buf[j]=((j+4096)*37+19)&255;ck(io_channel_write_blk64(fs->io,b,1,buf),"second data");
    ck(ext2fs_write_new_inode(fs,ino,&in),"write inode");ck(ext2fs_link(fs,EXT2_ROOT_INO,"hello.bin",ino,EXT2_FT_REG_FILE),"link");
    fs->super->s_state=EXT2_VALID_FS;ext2fs_mark_super_dirty(fs);ck(ext2fs_calculate_summary_stats(fs,0),"summary");
    /* Without GDT_CSUM or METADATA_CSUM, group flags and itable_unused must be zero. */
    ext2fs_bg_flags_clear(fs,0,EXT2_BG_INODE_UNINIT|EXT2_BG_BLOCK_UNINIT|EXT2_BG_INODE_ZEROED);
    ext2fs_bg_itable_unused_set(fs,0,0);
    ext2fs_mark_super_dirty(fs);ck(ext2fs_close(fs),"close fs");
    /* Reopen through independent library reader, verify descriptors, allocation and data. */
    ck(ext2fs_open(argv[1],0,0,0,unix_io_manager,&fs),"reopen");ck(ext2fs_check_desc(fs),"descriptors");ck(ext2fs_read_bitmaps(fs),"bitmaps");ext2_ino_t found;ck(ext2fs_lookup(fs,EXT2_ROOT_INO,"hello.bin",9,0,&found),"lookup");req(found==ino,"inode identity");ck(ext2fs_read_inode(fs,found,&in),"read inode");req(in.i_size==5000 && in.i_blocks==16 && in.i_block[0]==a && in.i_block[1]==b,"inode layout");
    ext2_file_t file;ck(ext2fs_file_open(fs,found,0,&file),"open file");unsigned char data[5001];unsigned got;ck(ext2fs_file_read(file,data,sizeof(data),&got),"read file");req(got==5000,"size");for(unsigned j=0;j<got;j++)req(data[j]==((j*37+19)&255),"payload");ck(ext2fs_file_close(file),"close file");ck(ext2fs_close(fs),"close read-only");printf("libext2fs readback PASS: inode %u, blocks %llu,%llu, bytes %u\n",found,(unsigned long long)a,(unsigned long long)b,got);return 0;
}
