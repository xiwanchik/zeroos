.intel_syntax noprefix
.text
.globl _start
_start:
    mov eax, 35
    mov edx, 200
    int 0x80
    test rax, rax
    jne 2f
    mov rbx, 0x55667788
1:  add qword ptr [rsp-16], 3
    cmp rbx, 0x55667788
    jne 2f
    jmp 1b
2:  ud2
