.intel_syntax noprefix
.text
.globl _start
# Explicit data editor. The document remains in user memory; only the
# 162-byte payload is transferred to the narrowly scoped storage capability.
_start:
    sub rsp,480
    mov rbx,rsp
    lea r12,[rbx+64]
    lea r15,[rbx+256]
    xor r13d,r13d
    mov rdi,r12
    mov ecx,192
    mov al,32
    rep stosb
    # Malformed request, invalid pointer, overlap, unknown operation and
    # invalid record are all rejected before any transport session.
    mov rdi,rbx
    xor eax,eax
    mov ecx,8
    rep stosq
    mov qword ptr [rbx],25
    mov [rbx+16],r15
    mov qword ptr [rbx+24],161
    call file_request
    cmp rax,-38
    je denied
    cmp rax,-22
    jne fail
    mov qword ptr [rbx+24],162
    mov qword ptr [rbx+16],0
    call file_request
    cmp rax,-14
    jne fail
    mov [rbx+16],rbx
    call file_request
    cmp rax,-22
    jne fail
    mov [rbx+16],r15
    mov qword ptr [rbx],17
    call file_request
    cmp rax,-38
    jne fail
    mov qword ptr [rbx],26
    mov word ptr [r15],161
    call file_request
    cmp rax,-22
    jne fail
    call load
    cmp rax,162
    jne disk_error
    lea rsi,[rip+ready]
    jmp status
open:
    call load
    cmp rax,162
    jne disk_error
    lea rsi,[rip+opened]
    jmp status
save:
    mov [r15],r13w
    lea rsi,[r12+32]
    lea rdi,[r15+2]
    mov ecx,160
    rep movsb
    mov qword ptr [rbx],26
    call data_request
    cmp rax,162
    jne disk_error
    lea rsi,[rip+saved]
    jmp status
load:
    mov qword ptr [rbx],25
    call data_request
    cmp rax,162
    jne load_done
    movzx r13d,word ptr [r15]
    cmp r13d,160
    ja fail
    lea rsi,[r15+2]
    lea rdi,[r12+32]
    mov ecx,160
    rep movsb
load_done:
    ret
data_request:
    mov qword ptr [rbx+8],0
    mov [rbx+16],r15
    mov qword ptr [rbx+24],162
    mov qword ptr [rbx+32],0
    mov qword ptr [rbx+40],0
    mov qword ptr [rbx+48],0
    mov qword ptr [rbx+56],0
    # GUI uses only first 32 bytes, but 64-byte file request must be zeroed.
    jmp file_request
disk_error:
    lea rsi,[rip+error_msg]
    jmp status
edited:
    lea rsi,[rip+dirty]
status:
    mov rdi,r12
    mov ecx,32
    rep movsb
    mov qword ptr [rbx],3
    mov [rbx+8],r12
    mov qword ptr [rbx+16],192
    mov qword ptr [rbx+24],0
    call gui_request
    test rax,rax
    jne fail
wait_event:
    mov qword ptr [rbx],2
    mov qword ptr [rbx+8],0
    mov qword ptr [rbx+16],0
    mov qword ptr [rbx+24],0
    call gui_request
    mov rdx,rax
    shr rdx,32
    cmp edx,1
    jne wait_event
    cmp al,0x81
    je save
    cmp al,0x82
    je open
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
    jmp edited
erase:
    test r13d,r13d
    jz wait_event
    dec r13d
    mov byte ptr [r12+r13+32],32
    jmp edited
newline:
    cmp r13d,160
    jae wait_event
    add r13d,32
    and r13d,-32
    jmp edited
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
fail:
    mov edx,1
exit:
    mov eax,60
    int 0x80
    ud2
ready:     .ascii "READY F2 SAVE F3 OPEN           "
opened:    .ascii "OPENED F2 SAVE F3 OPEN          "
saved:     .ascii "SAVED F2 SAVE F3 OPEN           "
dirty:     .ascii "EDITED F2 SAVE F3 OPEN          "
error_msg: .ascii "DISK ERROR F2 SAVE F3 OPEN      "
