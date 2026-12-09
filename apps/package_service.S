.intel_syntax noprefix
.text
.globl _start
# Event-driven background service. Waits for kernel-authenticated operator
# messages (sender 0); no spin or periodic polling. Ping=1, shutdown=2.
_start:
    sub rsp,64
    mov rbx,rsp
    # Service-only domain: neither file nor foreground grant, no user send.
    mov rdx,rbx
    xor r8d,r8d
    mov eax,0x5b02
    int 0x80
    cmp rax,-38
    jne fail
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b04
    int 0x80
    cmp rax,-38
    jne fail
    mov eax,39
    int 0x80
    mov qword ptr [rbx],1
    mov [rbx+8],rax
    mov qword ptr [rbx+16],1
    mov qword ptr [rbx+24],0
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b03
    int 0x80
    cmp rax,-13
    jne fail
    lea rdx,[rip+ready]
    lea r8,[rip+ready_end]
    sub r8,rdx
    mov eax,1
    int 0x80
    cmp rax,r8
    jne fail
wait:
    mov qword ptr [rbx],3
    mov qword ptr [rbx+8],0
    mov qword ptr [rbx+16],0
    mov qword ptr [rbx+24],0
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b03
    int 0x80
    test rax,rax
    jne fail
    cmp qword ptr [rbx+8],0
    jne fail
    cmp qword ptr [rbx+16],2
    je done
    cmp qword ptr [rbx+16],1
    jne fail
    lea rdx,[rip+pong]
    lea r8,[rip+pong_end]
    sub r8,rdx
    mov eax,1
    int 0x80
    cmp rax,r8
    jne fail
    jmp wait
done:
    xor edx,edx
    jmp exit
fail:
    mov edx,1
exit:
    mov eax,60
    int 0x80
    ud2
ready: .ascii "\r\nZEROOS_P4_SERVICE_READY\r\n"
ready_end:
pong: .ascii "\r\nZEROOS_P4_SERVICE_PONG\r\n"
pong_end:
