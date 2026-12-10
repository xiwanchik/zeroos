.intel_syntax noprefix
.text
.globl _start
# Read-only browser: private request, metadata, screen, path, preview.
# q exit; n/p next/previous; Enter open directory or hex preview; b root.
_start:
    sub rsp,512
    mov rbx,rsp
    lea r12,[rbx+160]
    lea r15,[rbx+352]
    mov dword ptr [r15],0x7478652f
    mov byte ptr [r15+4],0x32
    mov r14d,5
    xor r13d,r13d
    # Prove the admitted read-only role is not the workspace writer.
    mov rdi,rbx
    xor eax,eax
    mov ecx,8
    rep stosq
    mov qword ptr [rbx],17
    call file_request
    cmp rax,-38
    jne fail
list:
    call clear_screen
    lea rsi,[rip+heading]
    mov rdi,r12
    mov ecx,17
    rep movsb
    mov rsi,r15
    lea rdi,[r12+32]
    mov ecx,r14d
    rep movsb
    # Typed list request 24: path in output bounce, all reserved zero.
    mov rdi,rbx
    xor eax,eax
    mov ecx,8
    rep stosq
    mov qword ptr [rbx],24
    mov [rbx+8],r13
    lea rax,[rbx+80]
    mov [rbx+16],rax
    mov [rbx+24],r14
    mov rsi,r15
    mov rdi,rax
    mov ecx,r14d
    rep movsb
    call file_request
    cmp rax,-38
    je denied
    cmp rax,1
    jne list_other
    movzx ecx,byte ptr [rbx+89]
    cmp ecx,1
    jb error
    cmp ecx,24
    ja error
    lea rsi,[rbx+96]
    xor edx,edx
ascii_check:
    mov al,[rsi+rdx]
    cmp al,32
    jb error
    cmp al,126
    ja error
    inc edx
    cmp edx,ecx
    jb ascii_check
    mov al,'F'
    cmp byte ptr [rbx+88],1
    je kind
    cmp byte ptr [rbx+88],2
    jne error
    mov al,'D'
kind:
    mov [r12+64],al
    lea rsi,[rbx+96]
    lea rdi,[r12+66]
    rep movsb
    jmp present
list_other:
    test rax,rax
    jne error
    lea rsi,[rip+eof_msg]
    mov ecx,3
    jmp message
error:
    lea rsi,[rip+err_msg]
    mov ecx,5
message:
    mov byte ptr [rbx+88],0
    lea rdi,[r12+64]
    rep movsb
present:
    lea rsi,[rip+controls]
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
    cmp al,'q'
    je done
    cmp al,'n'
    je next
    cmp al,'p'
    je prev
    cmp al,'b'
    je root
    cmp al,13
    je open
    cmp al,10
    jne wait
open:
    movzx ecx,byte ptr [rbx+89]
    movzx eax,byte ptr [rbx+88]
    cmp eax,1
    je preview
    cmp eax,2
    jne wait
    lea edx,[r14+rcx+1]
    cmp edx,31
    ja wait
    mov byte ptr [r15+r14],'/'
    lea rdi,[r15+r14+1]
    lea rsi,[rbx+96]
    rep movsb
    mov r14d,edx
    xor r13d,r13d
    jmp list
preview:
    lea edx,[r14+rcx+1]
    cmp edx,31
    ja wait
    lea rdi,[r12+96]
    push rcx
    mov ecx,32
    mov al,32
    rep stosb
    pop rcx
    # Read eight bytes by path; metadata remains in its independent buffer.
    push rcx
    push rdx
    mov rdi,rbx
    xor eax,eax
    mov ecx,10
    rep stosq
    mov qword ptr [rbx],1
    lea rax,[rbx+432]
    mov [rbx+16],rax
    mov qword ptr [rbx+24],8
    pop rdx
    mov [rbx+32],rdx
    mov rsi,r15
    lea rdi,[rbx+40]
    mov ecx,r14d
    rep movsb
    mov al,'/'
    stosb
    pop rcx
    lea rsi,[rbx+96]
    rep movsb
    call file_request
    cmp rax,0
    jl preview_error
    cmp rax,8
    ja fail
    mov ecx,eax
    lea rsi,[rbx+432]
    lea rdi,[r12+96]
    lea rdx,[rip+hex]
    test ecx,ecx
    jz present
hex_loop:
    lodsb
    movzx r8d,al
    shr eax,4
    and eax,15
    mov al,[rdx+rax]
    stosb
    and r8d,15
    mov al,[rdx+r8]
    stosb
    mov al,32
    stosb
    loop hex_loop
    jmp present
preview_error:
    lea rsi,[rip+err_msg]
    lea rdi,[r12+96]
    mov ecx,5
    rep movsb
    jmp present
next:
    cmp r13d,65535
    jae wait
    inc r13d
    jmp list
prev:
    test r13d,r13d
    jz wait
    dec r13d
    jmp list
root:
    mov r14d,5
    xor r13d,r13d
    jmp list
clear_screen:
    mov rdi,r12
    mov ecx,192
    mov al,32
    rep stosb
    ret
file_request:
    mov rdx,rbx
    mov r8d,80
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
heading: .ascii "FILES / READ ONLY"
controls: .ascii "N/P ENTER B:ROOT Q:EXIT"
eof_msg: .ascii "END"
err_msg: .ascii "ERROR"
hex: .ascii "0123456789ABCDEF"
