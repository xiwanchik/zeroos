.intel_syntax noprefix
.text
.globl _start, multi_exit_return, multi_ro_fault, multi_nx_target
.rept 8
ud2
.endr
_start:
    mov eax,39
    int 0x80
    cmp rax,44
    je multi_ro_fault
    cmp rax,45
    je nx_test
    cmp rax,43
    jne fail
    cmp qword ptr [rip + initialized],0x12345678
    jne fail
    cmp qword ptr [rip + bss_first],0
    jne fail
    cmp qword ptr [rip + bss_second],0
    jne fail
    mov qword ptr [rip + initialized],0x11223344
    mov qword ptr [rip + bss_first],0x55667788
    mov qword ptr [rip + bss_second],0x13572468
    lea rdx,[rip + message]
    mov r8d,31
    mov eax,1
    int 0x80
    cmp rax,31
    jne fail
    mov edx,43
    mov eax,60
    int 0x80
multi_exit_return:
    ud2
multi_ro_fault:
    mov byte ptr [rip + message],0
    jmp fail
nx_test:
    lea rax,[rip + multi_nx_target]
    jmp rax
fail:
    mov edx,1
    mov eax,60
    int 0x80
    ud2
.section .rodata,"a",@progbits
message: .ascii "Hello from multi-segment ELF!\r\n"
message_end:
.data
.globl initialized, bss_first, bss_second
initialized: .quad 0x12345678
multi_nx_target: .byte 0x0f,0x0b
.bss
.p2align 3
bss_first: .zero 8
.balign 4096
bss_second: .zero 8
