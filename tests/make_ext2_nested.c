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
    initialize_ext2_error_table();req(argc==2,"usage: make_ext2_nested NEW_IMAGE");
    int fd=open(argv[1],O_CREAT|O_EXCL|O_WRONLY,0600);req(fd>=0,"refusing existing image");req(ftruncate(fd,1048576)==0,"truncate");req(close(fd)==0,"close");
    struct ext2_super_block s={0};s.s_blocks_count=256;s.s_inodes_count=64;s.s_blocks_per_group=128;s.s_log_block_size=2;s.s_rev_level=EXT2_DYNAMIC_REV;s.s_first_ino=11;s.s_inode_size=128;s.s_feature_incompat=EXT2_FEATURE_INCOMPAT_FILETYPE;s.s_feature_ro_compat=EXT2_FEATURE_RO_COMPAT_LARGE_FILE;
    ext2_filsys fs;ck(ext2fs_initialize(argv[1],0,&s,unix_io_manager,&fs),"initialize");
    memcpy(fs->super->s_uuid,"ZeroOS-ext2-test",16);fs->now=1700000000;fs->super->s_mkfs_time=1700000000;fs->super->s_lastcheck=1700000000;fs->super->s_wtime=1700000000;
    req(fs->group_desc_count==2 && fs->super->s_inodes_per_group==32,"expected two groups of 32 inodes");
    ck(ext2fs_allocate_tables(fs),"allocate tables");
    for(ext2_ino_t i=1;i<11;i++)if(i!=EXT2_ROOT_INO)ext2fs_inode_alloc_stats2(fs,i,1,0);
    ck(ext2fs_mkdir(fs,EXT2_ROOT_INO,EXT2_ROOT_INO,NULL),"root");
    ext2_ino_t ino=33;req(!ext2fs_test_inode_bitmap2(fs->inode_map,ino),"inode must be free");ext2fs_inode_alloc_stats2(fs,ino,1,0);
    enum { B=4096, SIZE=13*B+17, COUNT=14 };
    struct ext2_inode in={0};in.i_mode=0100644;in.i_links_count=1;in.i_size=SIZE;in.i_blocks=(COUNT+1)*8;in.i_atime=in.i_mtime=in.i_ctime=1700000000;
    unsigned char buf[B]; __u32 pointers[B/4]={0};
    for(unsigned k=0;k<COUNT;k++){
        blk64_t goal=k%2==0?6+k:134+k;blk64_t block;ck(ext2fs_new_block2(fs,goal,0,&block),"allocate fragmented data");req(block==goal,"unexpected data placement");ext2fs_block_alloc_stats2(fs,block,1);
        if(k<12)in.i_block[k]=block;else pointers[k-12]=ext2fs_cpu_to_le32(block);
        memset(buf,0,sizeof(buf));for(unsigned j=0;j<B && k*B+j<SIZE;j++)buf[j]=((k*B+j)*37+k*11+19)&255;
        ck(io_channel_write_blk64(fs->io,block,1,buf),"write data");
    }
    blk64_t ptr;ck(ext2fs_new_block2(fs,163,0,&ptr),"allocate indirect block");req(ptr==163,"unexpected pointer placement");ext2fs_block_alloc_stats2(fs,ptr,1);in.i_block[12]=ptr;
    ck(io_channel_write_blk64(fs->io,ptr,1,pointers),"write indirect table");
    ck(ext2fs_write_new_inode(fs,ino,&in),"write inode");ck(ext2fs_mkdir(fs,EXT2_ROOT_INO,0,"games"),"mkdir games");ext2_ino_t games,data_dir;
    ck(ext2fs_lookup(fs,EXT2_ROOT_INO,"games",5,0,&games),"lookup games");
    ck(ext2fs_mkdir(fs,games,0,"data"),"mkdir data");ck(ext2fs_lookup(fs,games,"data",4,0,&data_dir),"lookup data");
    ck(ext2fs_link(fs,data_dir,"groups.bin",ino,EXT2_FT_REG_FILE),"link");
    fs->super->s_state=EXT2_VALID_FS;ext2fs_mark_super_dirty(fs);ck(ext2fs_calculate_summary_stats(fs,0),"summary");
    /* Without GDT_CSUM or METADATA_CSUM, group flags and itable_unused must be zero. */
    for (unsigned g=0;g<2;g++) {
        ext2fs_bg_flags_clear(fs,g,EXT2_BG_INODE_UNINIT|EXT2_BG_BLOCK_UNINIT|EXT2_BG_INODE_ZEROED);
        ext2fs_bg_itable_unused_set(fs,g,0);
    }
    ext2fs_mark_super_dirty(fs);ck(ext2fs_close(fs),"close fs");
    /* Reopen through independent library reader, verify descriptors, allocation and data. */
    ck(ext2fs_open(argv[1],0,0,0,unix_io_manager,&fs),"reopen");ck(ext2fs_check_desc(fs),"descriptors");ck(ext2fs_read_bitmaps(fs),"bitmaps");ext2_ino_t found;ck(ext2fs_namei(fs,EXT2_ROOT_INO,EXT2_ROOT_INO,"games/data/groups.bin",&found),"lookup nested");req(found==ino,"inode identity");ck(ext2fs_read_inode(fs,found,&in),"read inode");req(in.i_size==SIZE && in.i_blocks==(COUNT+1)*8 && in.i_block[12]==163,"inode layout");
    ext2_file_t file;ck(ext2fs_file_open(fs,found,0,&file),"open file");unsigned char data[SIZE+1];unsigned got;ck(ext2fs_file_read(file,data,sizeof(data),&got),"read file");req(got==SIZE,"size");for(unsigned j=0;j<got;j++)req(data[j]==((j*37+(j/B)*11+19)&255),"payload");ck(ext2fs_file_close(file),"close file");ck(ext2fs_close(fs),"close read-only");printf("libext2fs nested readback PASS: %u bytes\n",got);return 0;
}
