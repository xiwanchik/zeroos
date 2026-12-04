.intel_syntax noprefix
.text
.globl _start
_start:
    mov rbx, 0x11223344
1:  inc qword ptr [rsp-16]
    cmp rbx, 0x11223344
    jne 2f
    jmp 1b
2:  ud2
