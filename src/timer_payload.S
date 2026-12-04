.intel_syntax noprefix
.text
.global timer_payload
timer_payload:
    mov rax, [rsp-8]
    lea rcx, [rax+1]
    lea rdx, [rax+2]
    lea rbx, [rax+3]
    lea rbp, [rax+4]
    lea rsi, [rax+5]
    lea rdi, [rax+6]
    lea r8, [rax+7]
    lea r9, [rax+8]
    lea r10, [rax+9]
    lea r11, [rax+10]
    lea r12, [rax+11]
    lea r13, [rax+12]
    lea r14, [rax+13]
    lea r15, [rax+14]
    movq xmm0, rax
    movq xmm15, r15
    fld1
check:
    mov rax, [rsp-8]
    inc rax
    cmp rcx, rax
    jne fail
    inc rax
    cmp rdx, rax
    jne fail
    inc rax
    cmp rbx, rax
    jne fail
    inc rax
    cmp rbp, rax
    jne fail
    inc rax
    cmp rsi, rax
    jne fail
    inc rax
    cmp rdi, rax
    jne fail
    inc rax
    cmp r8, rax
    jne fail
    inc rax
    cmp r9, rax
    jne fail
    inc rax
    cmp r10, rax
    jne fail
    inc rax
    cmp r11, rax
    jne fail
    inc rax
    cmp r12, rax
    jne fail
    inc rax
    cmp r13, rax
    jne fail
    inc rax
    cmp r14, rax
    jne fail
    inc rax
    cmp r15, rax
    jne fail
    movq rax, xmm0
    cmp rax, [rsp-8]
    jne fail
    movq rax, xmm15
    cmp rax, r15
    jne fail
    fst qword ptr [rsp-24]
    movabs rax, 0x3ff0000000000000
    cmp [rsp-24], rax
    jne fail
    stc
    inc qword ptr [rsp-16]
    jnc fail
    jmp check
fail:
    ud2
