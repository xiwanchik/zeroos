.intel_syntax noprefix
.text
.globl _start
# Real CPL3 principal probe: guest IPC client, isolated service, ordinary guest.
.macro identity arg, reserved, want
    mov edx,\arg
    mov r8d,\reserved
    mov eax,0x5b05
    int 0x80
    cmp rax,\want
    jne fail
.endm
.macro ipc op, peer, value, want
    mov qword ptr [rbx],\op
    mov qword ptr [rbx+8],\peer
    mov qword ptr [rbx+16],\value
    mov qword ptr [rbx+24],0
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b03
    int 0x80
    cmp rax,\want
    jne fail
.endm
_start:
    sub rsp,64
    mov rbx,rsp
    identity 1,0,-22
    identity 0,1,-22
    mov eax,39
    int 0x80
    cmp rax,23001
    je service
    cmp rax,23000
    je client
    cmp rax,23002
    jne fail
    identity 0,0,1000
    ipc 1,23001,99,-38
    jmp done
client:
    identity 0,0,1000
    ipc 1,23001,99,-13
    identity 0,0,1000
    jmp done
service:
    identity 0,0,2000
    ipc 1,23000,99,-13
    mov rdx,rbx
    xor r8d,r8d
    mov eax,0x5b02
    int 0x80
    cmp rax,-38
    jne fail
    mov rdx,rbx
    mov r8d,32
    mov eax,0x5b04
    int 0x80
    cmp rax,-38
    jne fail
    ipc 3,0,0,0
    cmp qword ptr [rbx+8],0
    jne fail
    cmp qword ptr [rbx+16],1
    jne fail
    ipc 3,0,0,0
    cmp qword ptr [rbx+8],0
    jne fail
    cmp qword ptr [rbx+16],2
    jne fail
    identity 0,0,2000
done:
    mov edx,77
    jmp exit
fail:
    mov edx,1
exit:
    mov eax,60
    int 0x80
    ud2
