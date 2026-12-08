.intel_syntax noprefix
.text
.globl _start
# Single-use, explicitly authorized fixture transaction. All valid syscall
# arguments are copied into the private RW stack, not read from RX memory.
_start:
    sub rsp,256
    mov rbx,rsp
    lea r12,[rbx+128]
    mov rdi,rbx
    xor eax,eax
    mov ecx,32
    cld
    rep stosq
    mov qword ptr [rbx],7
    mov [rbx+16],r12
    mov qword ptr [rbx+24],24
    mov qword ptr [rbx+32],20
    lea rdi,[rbx+40]
    lea rsi,[rip+path]
    mov ecx,20
    rep movsb
    mov rdi,r12
    lea rsi,[rip+payload]
    mov ecx,24
    rep movsb
    # 1. Request pointer not in private stack.
    lea rdx,[rip+_start]
    mov r13,-14
    call invoke
    # 2. Invalid path.
    xor byte ptr [rbx+40],1
    mov r13,-22
    call request
    xor byte ptr [rbx+40],1
    # 3. Source pointer not in private stack.
    lea rax,[rip+payload]
    mov [rbx+16],rax
    mov r13,-14
    call request
    mov [rbx+16],r12
    # 4. Invalid payload.
    xor byte ptr [r12],1
    mov r13,-22
    call request
    xor byte ptr [r12],1
    # 5. Real data passed through syscall, returns actual length only after flush/readback.
    mov r13,24
    call request
    # 6. Capability consumed; no second disk write.
    mov r13,-1
    call request
    mov edx,77
    jmp done
fail:
    mov edx,1
done:
    mov eax,60
    int 0x80
    ud2
request:
    mov rdx,rbx
invoke:
    mov eax,0x5b02
    int 0x80
    cmp rax,r13
    jne fail
    ret
path: .ascii "/ext2/work/saved.bin"
payload: .ascii "ZeroOS lifecycle payload"
