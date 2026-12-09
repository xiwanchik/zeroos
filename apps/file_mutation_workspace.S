.intel_syntax noprefix
.text
.globl _start
.macro send op,arg,n,want
 mov edi,\op
 mov esi,\arg
 mov ecx,\n
 mov r13,\want
 call send_request
.endm
.macro load label
 lea rsi,[rip+\label]
 lea rcx,[rip+\label\()_end]
 sub rcx,rsi
 call load_data
.endm
.macro check_meta size,kind,n,label
 cmp qword ptr [r12],\size
 jne fail
 cmp qword ptr [r12+8],(\kind | (\n << 8))
 jne fail
 lea rdi,[r12+16]
 .if \n > 0
 lea rsi,[rip+\label]
 mov ecx,\n
 repe cmpsb
 jne fail
 .endif
 xor eax,eax
 mov ecx,64-\n
 repe scasb
 jne fail
.endm
.macro check_unchanged
 cmp byte ptr [r12],'/'
 jne fail
 cmp qword ptr [r12+72],-1
 jne fail
.endm
_start:
 sub rsp,1024
 mov rbx,rsp
 mov rdi,rbx
 xor eax,eax
 mov ecx,128
 cld
 rep stosq
 # The mixed interrupted image must have rolled back before admission.
 load old_path
 send 18,0,20,1
 xor r12d,r12d
 send 21,1,0,0
 load rename
 send 17,1,48,1
 send 17,1,48,-1
 load old_path
 send 18,0,20,-2
 load path
 send 18,0,15,2
 mov r12d,4090
 send 20,2,0,0
 lea r12,[rbx+128]
 send 22,2,12,12
 # Original byte sequence at 4090..4101 must survive recovery.
 cmp dword ptr [r12],0xa47f5a35
 jne fail
 cmp dword ptr [r12+4],0x3813eec9
 jne fail
 cmp dword ptr [r12+8],0xcca7825d
 jne fail
 mov r12d,4090
 send 20,2,0,0
 lea r12,[rbx+128]
 mov dword ptr [r12],0x5a5a5a5a
 mov dword ptr [r12+4],0x5a5a5a5a
 mov dword ptr [r12+8],0x5a5a5a5a
 send 19,2,12,12
 mov r12d,4090
 send 20,2,0,0
 lea r12,[rbx+128]
 mov dword ptr [r12],0
 mov dword ptr [r12+4],0
 mov dword ptr [r12+8],0
 send 22,2,12,12
 cmp dword ptr [r12],0x5a5a5a5a
 jne fail
 cmp dword ptr [r12+4],0x5a5a5a5a
 jne fail
 cmp dword ptr [r12+8],0x5a5a5a5a
 jne fail
 xor r12d,r12d
 send 21,2,0,0
 lea r12,[rbx+128]
 send 22,2,12,-9
 load new_path
 send 18,0,20,3
 xor r12d,r12d
 send 21,3,0,0
 # Typed metadata from the actual admitted workspace; no disk writes.
 load root_path
 send 23,0,5,1
 check_meta 4096,2,0,empty_name
 load dir_path
 send 23,0,10,1
 check_meta 4096,2,4,dir_name
 load path
 send 23,0,15,1
 check_meta 5000,1,9,file_name
 load new_path
 send 23,0,20,1
 check_meta 404,1,9,new_name
 load dir_path
 send 24,0,10,1
 check_meta 404,1,9,new_name
 load dir_path
 mov qword ptr [r12+72],-1
 send 24,1,10,0
 check_unchanged
 load old_path
 send 23,0,20,-2
 check_unchanged
 load path
 send 24,0,15,-95
 check_unchanged
 load traversal_path
 send 23,0,13,-22
 check_unchanged
 load foreign_path
 send 23,0,10,-95
 check_unchanged
 xor r12d,r12d
 send 23,0,5,-14
 load root_path
 send 23,1,5,-22
 check_unchanged
 send 23,0,71,-22
 check_unchanged
 # Valid rename followed by impossible allocation must discard the whole
 # scratch transaction, consume its sequence and preserve the endpoint.
 load reject_batch
 send 17,2,80,-28
 send 17,2,80,-1
 load new_path
 send 23,0,20,1
 check_meta 404,1,9,new_name
 load old_path
 mov qword ptr [r12+72],-1
 send 23,0,20,-2
 check_unchanged
 load denied_path
 send 23,0,21,-2
 check_unchanged
 # Two durable namespace transactions: reuse the two occupied blocks,
 # create a nested directory and empty file, then rebuild the original
 # file with real growth, nonempty copy, delete and cross-directory move.
 load nested_batch
 send 17,3,120,5
 load nested_path
 send 23,0,12,1
 check_meta 4096,2,1,nested_name
 load nested_path
 send 24,0,12,1
 check_meta 0,1,1,empty_leaf
 load rebuild_batch
 send 17,4,626,10
 load nested_path
 mov qword ptr [r12+72],-1
 send 23,0,12,-2
 check_unchanged
 load new_path
 send 23,0,20,1
 check_meta 404,1,9,new_name
 mov edx,77
 jmp done
fail:
 mov edx,1
done:
 mov eax,60
 int 0x80
 ud2
load_data:
 lea r12,[rbx+128]
 mov rdi,r12
 rep movsb
 ret
send_request:
 mov [rbx],rdi
 mov [rbx+8],rsi
 mov [rbx+16],r12
 mov [rbx+24],rcx
request:
 mov rdx,rbx
 mov eax,0x5b02
 int 0x80
 cmp rax,r13
 jne fail
 ret
old_path: .ascii "/ext2/work/saved.bin"
old_path_end:
new_path: .ascii "/ext2/work/other.bin"
new_path_end:
path: .ascii "/ext2/hello.bin"
path_end:
rename:
 .short 1,0
 .byte 5,14,14,0
 .short 0,0
 .quad 0
 .ascii "work/saved.binwork/other.bin"
rename_end:
root_path: .ascii "/ext2"
root_path_end:
dir_path: .ascii "/ext2/work"
dir_path_end:
traversal_path: .ascii "/ext2/../work"
traversal_path_end:
foreign_path: .ascii "/fat32/foo"
foreign_path_end:
empty_name:
dir_name: .ascii "work"
file_name: .ascii "hello.bin"
new_name: .ascii "other.bin"
reject_batch:
 .short 2,0
 .byte 5,14,14,0
 .short 0,0
 .quad 0
 .ascii "work/other.binwork/saved.bin"
 .byte 2,15,0,0
 .short 1,0
 .quad 0
 .ascii "work/denied.bin"
 .byte 0x7f
reject_batch_end:
denied_path: .ascii "/ext2/work/denied.bin"
denied_path_end:
nested_batch:
 .short 5,0
 .byte 6,14,0,0
 .short 0,0
 .quad 0
 .ascii "work/other.bin"
 .byte 7,4,0,0
 .short 0,0
 .quad 0
 .ascii "work"
 .byte 1,4,0,0
 .short 0,0
 .quad 0
 .ascii "work"
 .byte 1,6,0,0
 .short 0,0
 .quad 0
 .ascii "work/s"
 .byte 2,8,0,0
 .short 0,0
 .quad 0
 .ascii "work/s/x"
nested_batch_end:
 .equ NESTED_BYTES,120
rebuild_batch:
 .short 10,0
 .byte 5,8,8,0
 .short 0,0
 .quad 0
 .ascii "work/s/xwork/s/y"
 .byte 6,8,0,0
 .short 0,0
 .quad 0
 .ascii "work/s/y"
 .byte 7,6,0,0
 .short 0,0
 .quad 0
 .ascii "work/s"
 .byte 7,4,0,0
 .short 0,0
 .quad 0
 .ascii "work"
 .byte 2,1,0,0
 .short 193,0
 .quad 0
 .ascii "a"
 .set value,7
 .rept 193
 .byte value & 255
 .set value,value+29
 .endr
 .byte 3,1,0,0
 .short 211,0
 .quad 193
 .ascii "a"
 .set value,203
 .rept 211
 .byte value & 255
 .set value,value+17
 .endr
 .byte 4,1,1,0
 .short 0,0
 .quad 0
 .ascii "ab"
 .byte 6,1,0,0
 .short 0,0
 .quad 0
 .ascii "a"
 .byte 1,4,0,0
 .short 0,0
 .quad 0
 .ascii "work"
 .byte 5,1,14,0
 .short 0,0
 .quad 0
 .ascii "bwork/other.bin"
rebuild_batch_end:
 .equ REBUILD_BYTES,626
nested_path: .ascii "/ext2/work/s"
nested_path_end:
nested_name: .ascii "s"
empty_leaf: .ascii "x"
