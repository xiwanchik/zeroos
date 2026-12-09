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
