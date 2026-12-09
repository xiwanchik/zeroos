.intel_syntax noprefix
.text
.globl _start
# Read-only peer; same public BSP file request ABI as ordinary admitted ELF.
_start:
    sub rsp,512
    mov rbx,rsp
    lea r12,[rbx+128]
    mov rdi,rbx
    xor eax,eax
    mov ecx,64
    cld
    rep stosq
    lea rdi,[rbx+40]
    lea rsi,[rip+name]
    mov ecx,15
    rep movsb
    mov qword ptr [rbx+32],15
    mov r13d,5000
    call request
    # Writer owns namespace mutations; pathname handles on ext2 are busy.
    mov qword ptr [rbx],3
    mov r13,-16
    call request
    mov qword ptr [rbx],1
    mov [rbx+16],r12
    mov qword ptr [rbx+24],16
    mov r13d,16
    call request
    xor ecx,ecx
check:
    imul eax,ecx,37
    add eax,19
    cmp [r12+rcx],al
    jne fail
    inc ecx
    cmp ecx,16
    jb check
    # A read-only process never gains the writer's mutation capability.
    mov qword ptr [rbx],17
    mov r13,-38
    call request
    mov qword ptr [rbx],0
    mov qword ptr [rbx+16],0
    mov qword ptr [rbx+24],0
    mov r13d,5000
    call request
    # The same typed metadata contract is available without a writer grant.
    mov rdi,rbx
    xor eax,eax
    mov ecx,8
    rep stosq
    mov qword ptr [rbx],23
    mov [rbx+16],r12
    mov qword ptr [rbx+24],5
    mov rdi,r12
    lea rsi,[rip+root]
    mov ecx,5
    rep movsb
    mov r13d,1
    call request
    cmp qword ptr [r12],4096
    jne fail
    cmp qword ptr [r12+8],2
    jne fail
    mov rdi,r12
    lea rsi,[rip+dir]
    mov ecx,10
    rep movsb
    mov qword ptr [rbx],24
    mov qword ptr [rbx+24],10
    mov r13d,1
    call request
    cmp qword ptr [r12],404
    jne fail
    cmp qword ptr [r12+8],0x901
    jne fail
    lea rdi,[r12+16]
    lea rsi,[rip+renamed]
    mov ecx,9
    repe cmpsb
    jne fail
    xor eax,eax
    mov ecx,55
    repe scasb
    jne fail
    mov rdi,r12
    lea rsi,[rip+old]
    mov ecx,20
    rep movsb
    mov qword ptr [r12+72],-1
    mov qword ptr [rbx],23
    mov qword ptr [rbx+24],20
    mov r13,-2
    call request
    cmp qword ptr [r12+72],-1
    jne fail
    mov qword ptr [rbx+16],0
    mov r13,-14
    call request
    # Writer's tenth return is the durable cross-block write; read it now.
    mov rdi,rbx
    xor eax,eax
    mov ecx,8
    rep stosq
    mov qword ptr [rbx],1
    mov qword ptr [rbx+8],4090
    mov [rbx+16],r12
    mov qword ptr [rbx+24],12
    mov qword ptr [rbx+32],15
    lea rdi,[rbx+40]
    lea rsi,[rip+name]
    mov ecx,15
    rep movsb
    mov r13d,12
    call request
    mov rdi,r12
    mov al,0x5a
    mov ecx,12
    repe scasb
    jne fail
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
    mov eax,0x5b02
    int 0x80
    cmp rax,r13
    jne fail
    ret
name: .ascii "/ext2/hello.bin"
root: .ascii "/ext2"
dir: .ascii "/ext2/work"
renamed: .ascii "other.bin"
old: .ascii "/ext2/work/saved.bin"
