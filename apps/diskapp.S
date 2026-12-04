.intel_syntax noprefix
.text
.globl _start
.rept 8
ud2
.endr
_start:
    mov eax,39
    int 0x80
    cmp rax,47
    jne fail
    lea rdx,[rip + message]
    mov r8d,24
    mov eax,1
    int 0x80
    cmp rax,24
    jne fail
    mov edx,73
    mov eax,60
    int 0x80
    ud2
fail:
    mov edx,1
    mov eax,60
    int 0x80
    ud2
message:
    .ascii "Hello from NVMe FAT16!\r\n"
message_end:
.section .zero,"a",@nobits
.p2align 3
.zero 32
