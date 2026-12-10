.intel_syntax noprefix
.text
.globl _start
# Same native ABI, independently linked client variants. No kernel pointers.
# 32-byte request + 768-byte local RGB888 surface (16x12 u32).
_start:
    sub rsp, 896
    mov rbx,rsp
    lea r12,[rbx+32]
    mov qword ptr [rbx],1
    mov [rbx+8],r12
    mov qword ptr [rbx+16],767
    mov qword ptr [rbx+24],0
    call request
    cmp rax,-38
    je denied
    cmp rax,-22
    jne fail
    mov qword ptr [rbx+16],768
    mov qword ptr [rbx+8],0
    call request
    cmp rax,-14
    jne fail
    mov [rbx+8],r12
    mov rdi,r12
    mov ecx,192
    mov eax,COLOR
    rep stosd
    mov dword ptr [r12],0x1000000
    call request
    cmp rax,-22
    jne fail
    mov dword ptr [r12],COLOR
present:
    mov qword ptr [rbx],1
    mov [rbx+8],r12
    mov qword ptr [rbx+16],768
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
    cmp edx,1
    jne pointer
    cmp al,113 # q: normal client exit
    je done
    cmp al,102 # f: deliberate fault used by qualification
    je fault
    movzx eax,al
    jmp change
pointer:
    cmp edx,2
    jne fail
    and eax,0xffffff
change:
    xor eax,COLOR
    mov [r12],eax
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
done:
    xor edx,edx
    jmp exit
fail:
    mov edx,1
exit:
    mov eax,60
    int 0x80
fault:
    ud2
