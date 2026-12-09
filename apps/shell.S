.intel_syntax noprefix
.text
.globl _start
# Independent native shell. Stack: request [0,32), bounce [32,160), line [160,224).
# No kernel command execution or inherited privileges. Input is blocking.
.macro write_msg fd, name
    lea rsi,[rip+\name]
    lea rcx,[rip+\name\()_end]
    sub rcx,rsi
    mov edi,\fd
    call output
.endm
_start:
    sub rsp,256
    mov rbx,rsp
    xor r12d,r12d
    xor r14d,r14d
prompt:
    write_msg 1,prompt_msg
read_key:
    mov qword ptr [rbx],1
    mov qword ptr [rbx+8],0
    lea rdx,[rbx+32]
    mov [rbx+16],rdx
    mov qword ptr [rbx+24],1
    call request
    cmp rax,1
    jne fail
    mov al,[rbx+32]
    cmp al,10
    jne not_lf
    test r14d,r14d
    jnz skip_lf
    jmp submit
skip_lf:
    xor r14d,r14d
    jmp read_key
not_lf:
    xor r14d,r14d
    cmp al,13
    jne not_cr
    mov r14d,1
    jmp submit
not_cr:
    cmp al,8
    je backspace
    cmp al,127
    je backspace
    cmp al,32
    jb read_key
    cmp al,126
    ja read_key
    cmp r12d,63
    jae read_key
    mov [rbx+r12+160],al
    inc r12d
    lea rsi,[rbx+32]
    mov ecx,1
    mov edi,1
    call output
    jmp read_key
backspace:
    test r12d,r12d
    jz read_key
    dec r12d
    write_msg 1,erase_msg
    jmp read_key
submit:
    write_msg 1,newline
    test r12d,r12d
    jz prompt
    cmp r12d,4
    jne check_echo
    cmp dword ptr [rbx+160],0x74697865 # exit
    je done
    cmp dword ptr [rbx+160],0x706c6568 # help
    jne unknown
    write_msg 1,help_msg
    jmp next
check_echo:
    cmp r12d,5
    jb unknown
    cmp dword ptr [rbx+160],0x6f686365 # echo
    jne unknown
    cmp byte ptr [rbx+164],32
    jne unknown
    lea rsi,[rbx+165]
    mov ecx,r12d
    sub ecx,5
    mov edi,1
    call output
    write_msg 1,newline
    jmp next
unknown:
    write_msg 2,error_msg
next:
    xor r12d,r12d
    jmp prompt
# Copy immutable or line data into the checked stack bounce.
output:
    mov r13,rcx
    mov [rbx+8],rdi
    lea rdi,[rbx+32]
    rep movsb
    mov qword ptr [rbx],2
    lea rdx,[rbx+32]
    mov [rbx+16],rdx
    mov [rbx+24],r13
    call request
    cmp rax,r13
    jne fail
    ret
request:
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b04
    int 0x80
    ret
done:
    xor edx,edx
    jmp exit
fail:
    mov edx,1
exit:
    mov eax,60
    int 0x80
    ud2
prompt_msg: .ascii "zsh> "
prompt_msg_end:
newline: .ascii "\r\n"
newline_end:
erase_msg: .byte 8
erase_msg_end:
help_msg: .ascii "help | echo TEXT | exit\r\n"
help_msg_end:
error_msg: .ascii "Unknown command\r\n"
error_msg_end:
