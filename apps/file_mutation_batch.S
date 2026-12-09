.intel_syntax noprefix
.text
.globl _start
# ABI: syscall 0x5b02, op 17, private-stack 64-byte envelope.
# Batch: u16 row count, u16 reserved; each row is 16-byte header + bytes.
.macro row op, src, dst, size, offset
 .byte \op, 2f-1f, 4f-3f, 0
 .short \size, 0
 .quad \offset
1: .ascii "\src"
2:
3: .ascii "\dst"
4:
.endm
.macro ask result
 mov r13,\result
 call request
.endm
_start:
 sub rsp,1024
 mov rbx,rsp
 mov rdi,rbx
 xor eax,eax
 mov ecx,128
 cld
 rep stosq
 mov qword ptr [rbx],17
 lea r12,[rbx+64]
 mov [rbx+16],r12
 lea rax,[rip+batch_end]
 lea rcx,[rip+batch]
 sub rax,rcx
 mov [rbx+24],rax
 # Reject RX source before any storage I/O.
 lea rax,[rip+batch]
 mov [rbx+16],rax
 ask -14
 mov [rbx+16],r12
 mov rdi,r12
 lea rsi,[rip+batch]
 mov ecx,[rbx+24]
 rep movsb
 # Reject reserved header and invalid relative path.
 mov byte ptr [r12+2],1
 ask -22
 mov byte ptr [r12+2],0
 mov byte ptr [r12+20],47
 ask -22
 mov byte ptr [r12+20],101
 # Reject truncated row even if pointer itself is valid.
 dec qword ptr [rbx+24]
 ask -22
 inc qword ptr [rbx+24]
 # Successful atomic batch, 8 actual namespace operations.
 ask 8
 ask -1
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
batch:
 .short 8,0
 row 1, empty-dir, , 0, 0
 row 7, empty-dir, , 0, 0
 row 2, draft-7.bin, , 193, 0
 .set v,7
 .rept 193
 .byte v & 255
 .set v,v+29
 .endr
 row 3, draft-7.bin, , 211, 193
 .set v,203
 .rept 211
 .byte v & 255
 .set v,v+17
 .endr
 row 4, draft-7.bin, other-9.bin, 0, 0
 row 6, draft-7.bin, , 0, 0
 row 1, work, , 0, 0
 row 5, other-9.bin, work/saved.bin, 0, 0
batch_end:
