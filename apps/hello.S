.intel_syntax noprefix
.text
.globl _start, elf_exit_return
# Deliberately invalid bytes before the actual entry point.
.rept 8
ud2
.endr
_start:
    mov eax,39
    int 0x80
    cmp rax,42
    jne fail
    cmp qword ptr [rip + zero_tail],0
    jne fail
    mov qword ptr [rsp-16],42
    lea rdx,[rip + message]
    mov r8d,19
    mov eax,1
    int 0x80
    cmp rax,19
    jne fail
    mov edx,42
    mov eax,60
    int 0x80
elf_exit_return:
    ud2
fail:
    mov edx,1
    mov eax,60
    int 0x80
    ud2
message:
    .ascii "Hello from ELF64!\r\n"
message_end:
.section .zero,"a",@nobits
.p2align 3
zero_tail:
    .zero 32
