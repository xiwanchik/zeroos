.intel_syntax noprefix
.text
.globl _start
# RDX points to a 64-byte request (up to 80 bytes for extended paths).
# [op, offset, destination, length, path length, up to 40 path bytes].
.macro path label
    lea rsi,[rip+\label]
    lea rax,[rip+\label\()_end]
    sub rax,rsi
    mov ecx,eax
    call copy_path
.endm
.macro sysret result
    mov r13,\result
    call expect_result
.endm
.macro fill
    mov rdi,r12
    mov ecx,256
    mov al,0xa5
    cld
    rep stosb
.endm
# Check actual content and untouched tail using independently known patterns.
.macro patterned offset,mul,add,count
    .if \count > 0
    xor ecx,ecx
.Ldata\@:
    lea eax,[ecx+\offset]
    imul eax,eax,\mul
    add eax,\add
    cmp [r12+rcx],al
    jne fail
    inc ecx
    cmp ecx,\count
    jb .Ldata\@
    .endif
    .if \count < 256
        lea rdi,[r12+\count]
        mov ecx,256-\count
        mov al,0xa5
        cld
        repe scasb
        jne fail
    .endif
.endm
.macro stat_path label,result
    mov qword ptr [rbx],0
    mov qword ptr [rbx+8],0
    mov qword ptr [rbx+16],0
    mov qword ptr [rbx+24],0
    path \label
    sysret \result
.endm
.macro read_path label,offset,result
    fill
    mov qword ptr [rbx],1
    mov qword ptr [rbx+8],\offset
    mov [rbx+16],r12
    mov qword ptr [rbx+24],256
    path \label
    sysret \result
.endm
.macro open_fd label,result
    mov qword ptr [rbx],3
    mov qword ptr [rbx+8],0
    mov qword ptr [rbx+16],0
    mov qword ptr [rbx+24],0
    path \label
    sysret \result
.endm
.macro fd_request op,id,arg,length,result
    mov qword ptr [rbx],\op
    mov qword ptr [rbx+8],\id
    mov qword ptr [rbx+16],\arg
    mov qword ptr [rbx+24],\length
    mov qword ptr [rbx+32],0
    sysret \result
.endm
.macro fd_read id,result
    mov r14,\id
    mov r13,\result
    call read_descriptor
.endm
_start:
    sub rsp,512
    mov rbx,rsp
    lea r12,[rbx+128]
    mov rdi,rbx
    xor eax,eax
    mov ecx,64
    cld
    rep stosb
    path good
    sysret 700
    fill
    mov qword ptr [rbx],1
    mov qword ptr [rbx+8],500
    mov [rbx+16],r12
    mov qword ptr [rbx+24],256
    sysret 200
    xor ecx,ecx
check_data:
    lea eax,[ecx+500]
    imul eax,eax,17
    add eax,31
    cmp [r12+rcx],al
    jne fail
    inc ecx
    cmp ecx,200
    jb check_data
    lea rdi,[r12+200]
    mov ecx,56
    mov al,0xa5
    cld
    repe scasb
    jne fail
    fill
    mov qword ptr [rbx+8],-1
    sysret 0
    mov rdi,r12
    mov ecx,256
    mov al,0xa5
    cld
    repe scasb
    jne fail
    # Missing stat performs actual filesystem lookup.
    mov qword ptr [rbx],0
    mov qword ptr [rbx+8],0
    mov qword ptr [rbx+16],0
    mov qword ptr [rbx+24],0
    path missing
    sysret -2
    # A corrupt chain must not copy a partial bounce buffer into user memory.
    path bad
    mov qword ptr [rbx],1
    mov [rbx+16],r12
    mov qword ptr [rbx+24],16
    sysret -5
    mov rdi,r12
    mov ecx,256
    mov al,0xa5
    cld
    repe scasb
    jne fail
    path good
    lea rax,[rip+_start]
    mov [rbx+16],rax
    sysret -14
    lea rdx,[rbx+500]
    mov eax,0x5b02
    int 0x80
    cmp rax,-14
    jne fail
    mov [rbx+16],r12
    mov qword ptr [rbx+24],257
    sysret -22
    mov qword ptr [rbx+24],16
    mov qword ptr [rbx],2
    sysret -38
    mov qword ptr [rbx],1
    path invalid
    sysret -22
    mov rdi,r12
    mov ecx,256
    mov al,0xa5
    cld
    repe scasb
    jne fail
    # New multi-volume requests, preserving the original ten results above.
    stat_path fat32,900
    read_path fat32,756,144
    patterned 756,29,7,144
    stat_path ntfs_small,18
    read_path ntfs_small,6,12
    lea rsi,[rip+ntfs_expected]
    mov rdi,r12
    mov ecx,12
    cld
    repe cmpsb
    jne fail
    lea rdi,[r12+12]
    mov ecx,244
    mov al,0xa5
    repe scasb
    jne fail
    read_path ntfs_frag,4080,256
    patterned 4080,37,11,256
    stat_path exfat_frag,5000
    read_path exfat_frag,4080,256
    patterned 4080,31,9,256
    read_path exfat_contig,4080,120
    patterned 4080,17,5,120
    read_path exfat_bad,0,-5
    mov rdi,r12
    mov ecx,256
    mov al,0xa5
    repe scasb
    jne fail
    stat_path unknown,-95
    # Header fits, extended path crosses the private stack page: no DMA.
    path exfat_frag
    lea rdi,[rbx+448]
    mov rsi,rbx
    mov ecx,64
    rep movsb
    lea rdx,[rbx+448]
    mov eax,0x5b02
    int 0x80
    cmp rax,-14
    jne fail
    # Four persistent task-local descriptors; a fifth is rejected before I/O.
    open_fd good,1
    open_fd good,2
    open_fd bad,3
    open_fd exfat_frag,4
    open_fd fat32,-24
    fd_request 5,1,500,0,0
    fd_read 1,200
    patterned 500,17,31,200
    fd_read 1,0
    patterned 0,17,31,0
    fd_read 2,256
    patterned 0,17,31,256
    fd_read 3,-5
    patterned 0,17,31,0
    fd_request 5,4,4080,0,0
    fd_read 4,256
    patterned 4080,31,9,256
    # Invalid RX destination cannot consume the next bytes of descriptor 2.
    mov qword ptr [rbx],4
    mov qword ptr [rbx+8],2
    lea rax,[rip+_start]
    mov [rbx+16],rax
    mov qword ptr [rbx+24],256
    mov qword ptr [rbx+32],0
    sysret -14
    fd_read 2,256
    patterned 256,17,31,256
    fd_request 6,1,0,0,0
    fd_read 1,-9
    patterned 0,17,31,0
    open_fd fat32,5
    fd_request 5,5,-1,0,0
    fd_read 5,0
    patterned 0,17,31,0
    fd_request 6,3,0,0,0
    fd_request 6,4,0,0,0
    fd_request 6,5,0,0,0
    fd_request 6,1,0,0,-9
    # User-mode access to the actual ext2 partition, including the 64-bit tail.
    mov qword ptr [rbx],0
    mov qword ptr [rbx+8],0
    mov qword ptr [rbx+16],0
    mov qword ptr [rbx+24],0
    path ext2_double
    mov rdx,rbx
    mov eax,0x5b02
    int 0x80
    movabs rcx,4294967313
    cmp rax,rcx
    jne fail
    open_fd ext2_double,6
    mov qword ptr [rbx],5
    mov qword ptr [rbx+8],6
    movabs rax,4294967296
    mov [rbx+16],rax
    mov qword ptr [rbx+24],0
    mov qword ptr [rbx+32],0
    sysret 0
    fd_read 6,17
    patterned 0,37,19,17
    fd_read 6,0
    patterned 0,0,0,0
    fd_request 5,6,0,0,0
    fd_read 6,256
    patterned 0,0,0,256
    fd_request 6,6,0,0,0
    fd_read 6,-9
    patterned 0,0,0,0
    stat_path ext2_missing,-2
    stat_path ext2_invalid,-22
    # Descriptor 2 is deliberately left open for automatic task cleanup.
    mov edx,77
    jmp done
fail:
    mov edx,1
done:
    mov eax,60
    int 0x80
    ud2
read_descriptor:
    fill
    mov qword ptr [rbx],4
    mov [rbx+8],r14
    mov [rbx+16],r12
    mov qword ptr [rbx+24],256
    mov qword ptr [rbx+32],0
expect_result:
    mov rdx,rbx
    mov eax,0x5b02
    int 0x80
    cmp rax,r13
    jne fail
    ret
copy_path:
    lea rdi,[rbx+40]
    mov [rbx+32],rcx
    cld
    rep movsb
    ret
good: .ascii "/nvme/hello.txt"
good_end:
missing: .ascii "/nvme/missing.txt"
missing_end:
bad: .ascii "/nvme/bad.bin"
bad_end:
invalid: .ascii "/nvme/../hello.txt"
invalid_end:

fat32: .ascii "/fat32/hello.txt"
fat32_end:
ntfs_small: .ascii "/ntfs/small.txt"
ntfs_small_end:
ntfs_frag: .ascii "/ntfs/frag.bin"
ntfs_frag_end:
ntfs_expected: .ascii "from NTFS!\r\n"
exfat_frag: .ascii "/exfat/fragmented data.bin"
exfat_frag_end:
exfat_contig: .ascii "/exfat/contiguous file.bin"
exfat_contig_end:
exfat_bad: .ascii "/exfat/broken.bin"
exfat_bad_end:
unknown: .ascii "/unknown/hello.txt"
unknown_end:

ext2_double: .ascii "/ext2/games/data/double.bin"
ext2_double_end:
ext2_missing: .ascii "/ext2/games/data/absent.bin"
ext2_missing_end:
ext2_invalid: .ascii "/ext2/games/../double.bin"
ext2_invalid_end:
