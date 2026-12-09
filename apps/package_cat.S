.intel_syntax noprefix
.text
.globl _start
# General bounded read-only utility. Read a path from stdin, open, stream,
# close. File and stdio requests occupy distinct private stack ranges.
_start:
    sub rsp,512
    mov rbx,rsp
    xor r12d,r12d
    # Explicit file/foreground grant cannot acquire IPC or mutate files.
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b03
    int 0x80
    cmp rax,-38
    jne fail
    mov qword ptr [rbx+32],7
    call file
    cmp rax,-38
    jne fail
    lea rsi,[rip+prompt]
    lea rcx,[rip+prompt_end]
    sub rcx,rsi
    mov edi,1
    call msg
key:
    mov qword ptr [rbx],1
    mov qword ptr [rbx+8],0
    lea rax,[rbx+128]
    mov [rbx+16],rax
    mov qword ptr [rbx+24],1
    call stdio
    cmp rax,1
    jne fail
    mov al,[rbx+128]
    cmp al,13
    je open
    cmp al,10
    je open
    cmp al,8
    jne printable
    test r12d,r12d
    jz key
    dec r12d
    jmp key
printable:
    cmp al,32
    jb key
    cmp al,126
    ja key
    cmp r12d,40
    jae fail
    mov [rbx+r12+72],al
    inc r12d
    jmp key
open:
    test r12d,r12d
    jz fail
    mov qword ptr [rbx+32],3
    mov qword ptr [rbx+40],0
    mov qword ptr [rbx+48],0
    mov qword ptr [rbx+56],0
    mov [rbx+64],r12
    call file
    test rax,rax
    jle fail
    mov r13,rax
    # Bound utility to 64 KiB, never endless output. Close on error.
    mov r14d,512
read:
    mov qword ptr [rbx+32],4
    mov [rbx+40],r13
    lea rax,[rbx+128]
    mov [rbx+48],rax
    mov qword ptr [rbx+56],128
    mov qword ptr [rbx+64],0
    call file
    test rax,rax
    js close_fail
    jz close_ok
    cmp rax,128
    ja close_fail
    mov [rbx+24],rax
    mov r15,rax
    mov qword ptr [rbx],2
    mov qword ptr [rbx+8],1
    lea rax,[rbx+128]
    mov [rbx+16],rax
    call stdio
    cmp rax,r15
    jne close_fail
    dec r14d
    jnz read
    # Exact 64KiB is allowed only if next read returns EOF.
    call file
    test rax,rax
    jnz close_fail
close_ok:
    xor r15d,r15d
    jmp close
close_fail:
    mov r15d,1
close:
    mov qword ptr [rbx+32],6
    mov [rbx+40],r13
    mov qword ptr [rbx+48],0
    mov qword ptr [rbx+56],0
    mov qword ptr [rbx+64],0
    call file
    test rax,rax
    jne fail
    test r15d,r15d
    jnz fail
    xor edx,edx
    jmp exit
fail:
    lea rsi,[rip+error]
    lea rcx,[rip+error_end]
    sub rcx,rsi
    mov edi,2
    call msg
    mov edx,1
exit:
    mov eax,60
    int 0x80
    ud2
msg:
    mov qword ptr [rbx],2
    mov [rbx+8],rdi
    lea rdi,[rbx+128]
    mov [rbx+16],rdi
    mov [rbx+24],rcx
    rep movsb
    call stdio
    ret
stdio:
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b04
    int 0x80
    ret
file:
    lea rdx,[rbx+32]
    xor r8d,r8d
    mov eax,0x5b02
    int 0x80
    ret
prompt: .ascii "cat path> "
prompt_end:
error: .ascii "cat: read failed\r\n"
error_end:
