.intel_syntax noprefix
.text
.globl _start
# Two independent, bounded ELF fixtures. Only the diagnostic pair syscall
# carries synchronization; no shared user page and no privileged instruction
# other than the intended BSP #UD. All polling has kernel-enforced deadlines.
.macro step n
    mov eax, 0x5a01
    mov edx, \n
    xor r8d, r8d
    int 0x80
.endm
.macro await n, expected
1:
    step \n
    cmp rax, \expected
    je 2f
    test rax, rax
    jne fail
    pause
    jmp 1b
2:
.endm
.macro check_abi
    mov eax, 0x5b00
    xor edx, edx
    xor r8d, r8d
    int 0x80
    cmp rax, 65536
    jne fail
    mov eax, 0x5b00
    mov edx, 1
    int 0x80
    cmp rax, 7
    jne fail
    mov eax, 0x5b00
    mov edx, 2
    int 0x80
    cmp rax, 128
    jne fail
    mov eax, 0x5b00
    mov edx, 3
    int 0x80
    cmp rax, -22
    jne fail
    mov eax, 0x5b00
    xor edx, edx
    mov r8d, 1
    int 0x80
    cmp rax, -22
    jne fail
.endm
_start:
    mov eax, 39
    int 0x80
.ifdef C_AP
    cmp rax, 44
    jne fail
    mov [rsp-16], rax
    check_abi
    step 1
    cmp rax, 1
    jne fail
    await 2, 2
    mov qword ptr [rsp-24], 45
    step 3
    cmp rax, 3
    jne fail
    await 4, 4
    mov qword ptr [rsp-32], 46
    mov edx, 44
    mov eax, 60
    int 0x80
.globl pair_exit_return
pair_exit_return:
    ud2
.else
    cmp rax, 43
    jne fail
    mov [rsp-16], rax
    check_abi
    step 1
    cmp rax, 2
    jne fail
    await 2, 3
    mov qword ptr [rsp-24], 44
.globl pair_fault
pair_fault:
    ud2
.endif
fail:
    mov edx, 1
    mov eax, 60
    int 0x80
    ud2
