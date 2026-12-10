.intel_syntax noprefix
.text
.globl _start
# Independent command-based Files window. 64-byte request, 192-byte screen.
# User types c/p/r/d/o/l; Enter submits, Backspace edits. No direct disk access.
_start:
    sub rsp,352
    mov rbx,rsp
    lea r12,[rbx+64]
    lea r15,[rbx+256]
    xor r13d,r13d
    mov rdi,rbx
    xor eax,eax
    mov ecx,8
    rep stosq
    mov qword ptr [rbx],27
    call file_request
    cmp rax,-38
    je denied
    cmp rax,-22
    jne fail
    lea rsi,[rip+ready]
    mov ecx,5
    call status
    jmp present
present:
    mov rdi,r12
    mov al,32
    mov ecx,192
    rep stosb
    lea rsi,[rip+title]
    mov rdi,r12
    mov ecx,17
    rep movsb
    lea rsi,[rip+help1]
    lea rdi,[r12+32]
    mov ecx,24
    rep movsb
    lea rsi,[rip+help2]
    lea rdi,[r12+64]
    mov ecx,22
    rep movsb
    mov rsi,r15
    lea rdi,[r12+96]
    mov ecx,r13d
    rep movsb
    lea rsi,[rbx+288]
    lea rdi,[r12+128]
    mov ecx,32
    rep movsb
    lea rsi,[rip+help3]
    lea rdi,[r12+160]
    mov ecx,23
    rep movsb
    mov qword ptr [rbx],3
    mov [rbx+8],r12
    mov qword ptr [rbx+16],192
    mov qword ptr [rbx+24],0
    call gui_request
    test rax,rax
    jne fail
wait:
    mov qword ptr [rbx],2
    mov qword ptr [rbx+8],0
    mov qword ptr [rbx+16],0
    mov qword ptr [rbx+24],0
    call gui_request
    mov rdx,rax
    shr rdx,32
    cmp edx,1
    jne wait
    cmp al,13
    je submit
    cmp al,10
    je submit
    cmp al,8
    je back
    cmp al,127
    je back
    cmp al,32
    jb wait
    cmp al,126
    ja wait
    cmp r13d,32
    jae wait
    mov [r15+r13],al
    inc r13d
    jmp present
back:
    test r13d,r13d
    jz wait
    dec r13d
    jmp present
submit:
    test r13d,r13d
    jz wait
    cmp r13d,1
    jne request
    cmp byte ptr [r15],'q'
    je done
request:
    mov rdi,rbx
    xor eax,eax
    mov ecx,8
    rep stosq
    mov qword ptr [rbx],27
    mov [rbx+8],r13
    lea rdi,[rbx+16]
    mov rsi,r15
    mov ecx,r13d
    rep movsb
    call file_request
    xor r13d,r13d
    test rax,rax
    js error
    cmp rax,32
    ja fail
    cmp byte ptr [r15],'o'
    je display
    cmp byte ptr [r15],'l'
    je display
    test rax,rax
    jne fail
    lea rsi,[rip+ok]
    mov ecx,2
    jmp result
display:
    test rax,rax
    jz empty
    mov ecx,eax
    lea rsi,[rbx+16]
    jmp result
empty:
    lea rsi,[rip+empty_msg]
    mov ecx,5
    jmp result
error:
    lea rsi,[rip+err]
    mov ecx,10
    cmp rax,-2
    je missing
    cmp rax,-28
    je full
    cmp rax,-95
    je unsupported
    cmp rax,-22
    jne result
    lea rsi,[rip+invalid]
    mov ecx,7
    jmp result
missing:
    lea rsi,[rip+not_found]
    mov ecx,9
    jmp result
full:
    lea rsi,[rip+no_space]
    mov ecx,8
    jmp result
unsupported:
    lea rsi,[rip+refused]
    mov ecx,7
result:
    call status
    jmp present
status:
    push rcx
    lea rdi,[rbx+288]
    mov al,32
    mov ecx,32
    rep stosb
    pop rcx
    lea rdi,[rbx+288]
    rep movsb
    ret
file_request:
    mov rdx,rbx
    mov r8d,64
    mov eax,0x5b02
    int 0x80
    ret
gui_request:
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b06
    int 0x80
    ret
denied:
    mov edx,77
    jmp exit
done:
    xor edx,edx
    jmp exit
fail:
    mov edx,1
exit:
    mov eax,60
    int 0x80
    ud2
title: .ascii "FILES / USER DATA"
help1: .ascii "C CREATE P COPY R RENAME"
help2: .ascii "D DELETE O OPEN L LIST"
help3: .ascii "USER-...  ENTER  Q EXIT"
ready: .ascii "READY"
ok: .ascii "OK"
empty_msg: .ascii "EMPTY"
err: .ascii "DISK ERROR"
not_found: .ascii "NOT FOUND"
no_space: .ascii "NO SPACE"
refused: .ascii "REFUSED"
invalid: .ascii "INVALID"
