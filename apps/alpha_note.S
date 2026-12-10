.intel_syntax noprefix
.text
.globl _start
# Independent, append-only scratch editor. 32x6 text cells, row 0 is status.
# User memory owns the document. Kernel receives only a copied screen.
_start:
    sub rsp,256
    mov rbx,rsp
    lea r12,[rbx+32]
    xor r13d,r13d
    mov rdi,r12
    mov ecx,192
    mov al,32
    rep stosb
    lea rsi,[rip+heading]
    mov rdi,r12
    mov ecx,18
    rep movsb
    mov qword ptr [rbx],3
    mov [rbx+8],r12
    mov qword ptr [rbx+16],191
    mov qword ptr [rbx+24],0
    call request
    cmp rax,-38
    je denied
    cmp rax,-22
    jne fail
    mov qword ptr [rbx+16],192
    mov qword ptr [rbx+8],0
    call request
    cmp rax,-14
    jne fail
    mov [rbx+8],rbx
    call request
    cmp rax,-22
    jne fail
    mov [rbx+8],r12
    mov qword ptr [rbx+24],1
    call request
    cmp rax,-22
    jne fail
    mov qword ptr [rbx+24],0
    mov qword ptr [rbx],1
    mov qword ptr [rbx+16],768
    call request
    cmp rax,-22
    jne fail
    mov qword ptr [rbx],3
    mov qword ptr [rbx+16],192
    mov byte ptr [r12+32],0
    call request
    cmp rax,-22
    jne fail
    mov byte ptr [r12+32],32
present:
    mov qword ptr [rbx],3
    mov [rbx+8],r12
    mov qword ptr [rbx+16],192
    mov qword ptr [rbx+24],0
    call request
    test rax,rax
    jne fail
wait_event:
    mov qword ptr [rbx],2
    mov qword ptr [rbx+8],0
    mov qword ptr [rbx+16],0
    mov qword ptr [rbx+24],0
    call request
    mov rdx,rax
    shr rdx,32
    cmp edx,2
    je wait_event
    cmp edx,1
    jne fail
    cmp al,8
    je erase
    cmp al,127
    je erase
    cmp al,13
    je newline
    cmp al,10
    je newline
    cmp al,32
    jb wait_event
    cmp al,126
    ja wait_event
    cmp r13d,160
    jae wait_event
    mov [r12+r13+32],al
    inc r13d
    jmp present
erase:
    test r13d,r13d
    jz wait_event
    dec r13d
    mov byte ptr [r12+r13+32],32
    jmp present
newline:
    cmp r13d,160
    jae wait_event
    add r13d,32
    and r13d,-32
    jmp present
request:
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b06
    int 0x80
    ret
denied:
    mov edx,77
    jmp exit
fail:
    mov edx,1
exit:
    mov eax,60
    int 0x80
    ud2
heading: .ascii "NOTEPAD / VOLATILE"
