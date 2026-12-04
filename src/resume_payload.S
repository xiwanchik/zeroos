.intel_syntax noprefix
.text
.global resume_payload
resume_payload:
    mov rax, [rsp-8]     # seed PID; distinct per address space
    push rax
    lea r15, [rax+1]
    lea r14, [rax+2]
    lea r13, [rax+3]
    lea r12, [rax+4]
    lea r11, [rax+5]
    lea r10, [rax+6]
    lea r9,  [rax+7]
    lea r8,  [rax+8]
    lea rdi, [rax+9]
    lea rsi, [rax+10]
    lea rbp, [rax+11]
    lea rbx, [rax+12]
    lea rdx, [rax+13]
    lea rcx, [rax+14]
    movq xmm0, rax
    movq xmm15, r15
    fld1
    xor eax, eax
    mov eax, 24
    stc
    int 0x80
.global resume_after_yield
resume_after_yield:
    jnc fail
    jnz fail
    test rax, rax
    jnz fail
    mov rax, [rsp]
    inc rax
    cmp r15, rax
    jne fail
    inc rax
    cmp r14, rax
    jne fail
    inc rax
    cmp r13, rax
    jne fail
    inc rax
    cmp r12, rax
    jne fail
    inc rax
    cmp r11, rax
    jne fail
    inc rax
    cmp r10, rax
    jne fail
    inc rax
    cmp r9, rax
    jne fail
    inc rax
    cmp r8, rax
    jne fail
    inc rax
    cmp rdi, rax
    jne fail
    inc rax
    cmp rsi, rax
    jne fail
    inc rax
    cmp rbp, rax
    jne fail
    inc rax
    cmp rbx, rax
    jne fail
    inc rax
    cmp rdx, rax
    jne fail
    inc rax
    cmp rcx, rax
    jne fail
    movq rax, xmm0
    cmp rax, [rsp]
    jne fail
    movq rax, xmm15
    cmp rax, r15
    jne fail
    fstp qword ptr [rsp-16]
    movabs rax, 0x3ff0000000000000
    cmp [rsp-16], rax
    jne fail
    pop rdx
    mov [rsp-16], rdx
    mov eax, 60
    int 0x80
.global resume_after_exit
resume_after_exit:
    ud2
fail:
    xor edx, edx
    mov eax, 60
    int 0x80
    ud2
