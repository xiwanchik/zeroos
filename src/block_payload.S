.intel_syntax noprefix
.text
.globl block_payload
block_payload:
    # rdx = older PID to wait on, or zero to sleep 200 ms.
    test rdx, rdx
    jnz wait_pid
    mov edx, 200
    mov eax, 35
    int 0x80
    jmp done
wait_pid:
    mov eax, 61
    int 0x80
done:
    # Exit with syscall result; private data and recorded exit status must match.
    mov [rsp-16], rax
    mov rdx, rax
    mov eax, 60
    int 0x80
    ud2
