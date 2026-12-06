.intel_syntax noprefix
.text
.globl _start
_start:
    mov eax,39
    int 0x80
    mov rbx,rax
    mov rdx,rbx
    mov eax,61
    int 0x80
    cmp rax,-22
    jne .Lfail
    mov edx,999
    mov eax,61
    int 0x80
    cmp rax,-3
    jne .Lfail
    mov eax,24
    int 0x80
    test rax,rax
    jne .Lfail
    lea rdx,[rbx-1]
    mov eax,61
    int 0x80
    test rax,rax
    jne .Lfail
    mov edx,77
    mov eax,60
    int 0x80
.Lfail:
    ud2
