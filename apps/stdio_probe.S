.intel_syntax noprefix
.text
.globl _start
.macro call_fd op, fd, ptr, len, want
    mov qword ptr [rbx],\op
    mov qword ptr [rbx+8],\fd
    mov [rbx+16],\ptr
    mov qword ptr [rbx+24],\len
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b04
    int 0x80
    cmp rax,\want
    jne fail
.endm
_start:
    sub rsp,256
    mov rbx,rsp
    lea r12,[rbx+64]
    mov eax,39
    int 0x80
    cmp rax,22001
    je denied
    xor r13d,r13d
    call_fd 1,1,r12,1,-9
    call_fd 2,0,r12,1,-9
    call_fd 2,3,r12,1,-9
    call_fd 1,0,r13,1,-14
    call_fd 1,0,rbx,1,-22
    call_fd 1,0,r12,129,-22
    mov byte ptr [r12],0x7f
    call_fd 1,0,r12,2,2
    cmp word ptr [r12],0x4241
    jne fail
    call_fd 2,1,r12,2,2
    call_fd 2,2,r12,2,2
    call_fd 3,0,r13,0,0
    call_fd 1,0,r12,1,-9
    call_fd 3,1,r13,0,0
    call_fd 2,1,r12,1,-9
    call_fd 2,2,r12,1,1
    call_fd 3,2,r13,0,0
    call_fd 3,2,r13,0,-9
    jmp done
denied:
    call_fd 1,0,r12,1,-38
done:
    mov edx,77
    jmp exit
fail:
    mov edx,1
exit:
    mov eax,60
    int 0x80
    ud2
