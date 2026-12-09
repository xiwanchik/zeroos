.intel_syntax noprefix
.text
.globl _start
# Independent CPL3 probes. All calls use a private 32-byte request.
.macro request op, peer, value, want
    mov qword ptr [rbx], \op
    mov qword ptr [rbx+8], \peer
    mov qword ptr [rbx+16], \value
    mov qword ptr [rbx+24], 0
    mov rdx, rbx
    mov r8d, 32
    mov eax, 0x5b03
    int 0x80
    cmp rax, \want
    jne fail
.endm
.macro receive peer, value
    mov r12d, 128
1:
    mov qword ptr [rbx], 2
    mov qword ptr [rbx+8], 0
    mov qword ptr [rbx+16], 0
    mov qword ptr [rbx+24], 0
    mov rdx, rbx
    mov r8d, 32
    mov eax, 0x5b03
    int 0x80
    test rax, rax
    je 2f
    cmp rax, -11
    jne fail
    dec r12d
    jnz 1b
    jmp fail
2:
    cmp qword ptr [rbx], 2
    jne fail
    cmp qword ptr [rbx+8], \peer
    jne fail
    cmp qword ptr [rbx+16], \value
    jne fail
    cmp qword ptr [rbx+24], 0
    jne fail
.endm
_start:
    sub rsp, 128
    mov rbx, rsp
    mov eax, 39
    int 0x80
    cmp rax, 21002
    je denied
.ifdef RECEIVER
    cmp rax, 21001
    jne fail
    receive 21000, 0x12345678
    request 1, 21000, 0x76543210, 0
    # Leave an unread message for task-owned queue cleanup.
    request 1, 21001, 0x1234, 0
.else
    cmp rax, 21000
    jne fail
    request 1, 21000, 111, 0
    request 1, 21000, 222, 0
    request 1, 21000, 333, -11
    # Invalid request pointer cannot dequeue either pending message.
    xor edx, edx
    mov r8d, 32
    mov eax, 0x5b03
    int 0x80
    cmp rax, -14
    jne fail
    receive 21000, 111
    receive 21000, 222
    request 2, 0, 0, -11
    request 9, 0, 0, -22
    request 1, 99999, 1, -3
    request 1, 21002, 99, -13
    # Explicitly admitted live peer receives only the copied value and PID.
    request 1, 21001, 0x12345678, 0
    receive 21001, 0x76543210
.endif
    mov edx, 77
    jmp done
denied:
    # Stay live until sender exits, but without an IPC grant.
    mov eax, 61
    mov edx, 21000
    int 0x80
    test rax, rax
    jne fail
    request 1, 21000, 99, -38
    mov edx, 77
    jmp done
fail:
    mov edx, 1
done:
    mov eax, 60
    int 0x80
    ud2
