.intel_syntax noprefix
.text
.globl _start
# Repeat-capability ABI: op 17 batch with sequence, 18 open, 19 write,
# 20 seek, 21 close, 22 read. Each request copied from private stack.
.macro send op,arg,n,want
 mov qword ptr [rbx],\op
 mov qword ptr [rbx+8],\arg
 mov [rbx+16],r12
 mov qword ptr [rbx+24],\n
 mov r13,\want
 call request
.endm
.macro load label
 lea r12,[rbx+128]
 mov rdi,r12
 lea rsi,[rip+\label]
 lea rcx,[rip+\label\()_end]
 sub rcx,rsi
 rep movsb
.endm
.macro row op, src, dst, size, offset
 .byte \op,2f-1f,4f-3f,0
 .short \size,0
 .quad \offset
1: .ascii "\src"
2:
3: .ascii "\dst"
4:
.endm
_start:
 sub rsp,1024
 mov rbx,rsp
 mov rdi,rbx
 xor eax,eax
 mov ecx,128
 cld
 rep stosq
 # Whole batch aborts: rename succeeds in scratch, create fails ENOSPC.
 load fail_batch
 send 17,1,76,-28
 load old_path
 send 18,0,20,1
 xor r12d,r12d
 send 21,1,0,0
 load fail_batch
 send 17,1,76,-1
 # Successful rename on the already committed on-disk volume.
 load forward
 send 17,2,48,1
 load old_path
 send 18,0,20,-2
 load new_path
 send 18,0,20,2
 # Namespace mutation forbidden while a writable descriptor is live.
 load backward
 send 17,3,48,-16
 lea r12,[rbx+128]
 mov dword ptr [r12],0x44332211
 send 19,1,4,-9
 lea r12,[rip+old_path]
 send 19,2,4,-14
 mov r12d,405
 send 20,2,0,-22
 lea r12,[rbx+128]
 mov dword ptr [r12],0x44332211
 send 19,2,4,4
 xor r12d,r12d
 send 20,2,0,0
 lea r12,[rbx+128]
 mov dword ptr [r12],0
 send 22,2,4,4
 cmp dword ptr [r12],0x44332211
 jne fail
 # Restore original bytes through a second durable descriptor write.
 xor r12d,r12d
 send 20,2,0,0
 lea r12,[rbx+128]
 mov dword ptr [r12],0x5e412407
 send 19,2,4,4
 xor r12d,r12d
 send 20,2,0,0
 lea r12,[rbx+128]
 mov dword ptr [r12],0
 send 22,2,4,4
 cmp dword ptr [r12],0x5e412407
 jne fail
 xor r12d,r12d
 send 21,2,0,0
 lea r12,[rbx+128]
 send 22,2,4,-9
 load backward
 send 17,3,48,1
 load old_path
 send 18,0,20,3
 xor r12d,r12d
 send 21,3,0,0
 mov edx,77
 jmp done
fail:
 mov edx,1
done:
 mov eax,60
 int 0x80
 ud2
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
fail_batch:
 .short 2,0
 row 5, work/saved.bin, work/other.bin, 0, 0
 row 2, blocked.bin, , 1, 0
 .byte 0x41
fail_batch_end:
forward:
 .short 1,0
 row 5, work/saved.bin, work/other.bin, 0, 0
forward_end:
backward:
 .short 1,0
 row 5, work/other.bin, work/saved.bin, 0, 0
backward_end:
