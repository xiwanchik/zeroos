.intel_syntax noprefix
.text
.global _start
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
    # Reject pointer overflow, supervisor/null address and unmapped guard.
    mov eax, 1
    mov rdx, -1
    mov r8d, 2
    int 0x80
    cmp rax, -14
    jne fail
    mov eax, 1
    xor edx, edx
    mov r8d, 1
    int 0x80
    cmp rax, -14
    jne fail
    mov eax, 1
    movabs rdx, 0x400000000fff
    mov r8d, 2
    int 0x80
    cmp rax, -14
    jne fail
    mov eax, 1
    xor edx, edx
    mov r8d, 129
    int 0x80
    cmp rax, -22
    jne fail
    mov eax, 1
    xor edx, edx
    xor r8d, r8d
    int 0x80
    test rax, rax
    jne fail
    mov eax, 0x1234
    int 0x80
    cmp rax, -38
    jne fail
    mov eax, 35
    xor edx, edx
    int 0x80
    cmp rax, -22
    jne fail
    mov eax, 61
    mov edx, 19999
    int 0x80
    cmp rax, -3
    jne fail
    mov eax, 39
    int 0x80
    cmp rax, 20008
    jne fail
    check_abi
    mov edx, 77
    jmp done
fail:
    mov edx, 1
done:
    mov eax, 60
    int 0x80
    ud2
