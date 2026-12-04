.intel_syntax noprefix
.text
.globl payload_start, payload_exit_return, payload_end
payload_start:
    mov rax,[r8]
    mov byte ptr [r9],0
    mov r12,r8
    mov r10,0x12345678
    movq xmm0,r10
    mov eax,39
    int 0x80
    cmp rax,1
    jne fail
    cmp r10,0x12345678
    jne fail
    mov eax,999
    int 0x80
    cmp rax,-38
    jne fail
    lea rdx,[rip+message]
    mov r8d,20
    mov eax,1
    int 0x80
    cmp rax,20
    jne fail
    push 0x0a214b4f
    mov rdx,rsp
    mov r8d,4
    mov eax,1
    int 0x80
    add rsp,8
    cmp rax,4
    jne fail
    mov rdx,r12
    mov r8d,1
    mov eax,1
    int 0x80
    cmp rax,-14
    jne fail
    lea rdx,[r9+4095]
    mov r8d,2
    mov eax,1
    int 0x80
    cmp rax,-14
    jne fail
    mov rdx,-2
    mov r8d,4
    mov eax,1
    int 0x80
    cmp rax,-14
    jne fail
    mov rdx,r9
    mov r8d,129
    mov eax,1
    int 0x80
    cmp rax,-22
    jne fail
    cmp r10,0x12345678
    jne fail
    movq r11,xmm0
    cmp r11,r10
    jne fail
    movabs rdx,0x5a454f52494e4733
    push rdx
    pop rdx
    mov eax,60
    int 0x80
payload_exit_return:
    ud2
fail:
    mov edx,1
    mov eax,60
    int 0x80
    ud2
message:
    .ascii "Hello from Ring 3!\r\n"
message_end:
payload_end:
