.intel_syntax noprefix
.text
.globl _start
# Explicitly admitted binary-only transaction; independent from legacy ELF.
.macro ask op, size, result
    mov qword ptr [rbx],\op
    mov [rbx+16],r12
    mov qword ptr [rbx+24],\size
    mov r13,\result
    call request
.endm
_start:
    sub rsp,640
    mov rbx,rsp
    mov rdi,rbx
    xor eax,eax
    mov ecx,80
    cld
    rep stosq
    mov qword ptr [rbx+32],20
    lea rdi,[rbx+40]
    lea rsi,[rip+path]
    mov ecx,20
    rep movsb
    xor r12d,r12d
    ask 7,0,-22
    lea r12,[rbx+128]
    ask 16,1,-22
    ask 9,0,-22
    ask 9,512,-22
    lea r12,[rip+path]
    ask 9,193,-14
    lea r12,[rbx+128]
    mov rdi,r12
    mov ecx,193
    mov al,7
first:
    stosb
    add al,29
    dec ecx
    jnz first
    xor byte ptr [rbx+40],1
    ask 9,193,-22
    xor byte ptr [rbx+40],1
    ask 9,193,0
    mov rdi,r12
    xor eax,eax
    mov ecx,193
    rep stosb
    ask 9,1,-22
    xor r12d,r12d
    ask 7,0,-22
    lea r12,[rbx+128]
    ask 16,0,-22
    ask 16,320,-22
    lea r12,[rip+path]
    ask 16,211,-14
    lea r12,[rbx+128]
    mov rdi,r12
    mov ecx,211
    mov al,203
second:
    stosb
    add al,17
    dec ecx
    jnz second
    ask 16,211,0
    mov rdi,r12
    xor eax,eax
    mov ecx,211
    rep stosb
    ask 16,1,-22
    ask 7,0,-22
    xor r12d,r12d
    ask 7,0,404
    ask 7,0,-1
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
path: .ascii "/ext2/work/saved.bin"
