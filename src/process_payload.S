.intel_syntax noprefix
.text
.globl process_start, process_exit_return, process_end
process_start:
    mov rbx,[rsp-8]          # expected PID provided by kernel
    cmp qword ptr [rsp-16],0 # private zero-initialized data
    jne fail
    mov eax,39
    int 0x80
    cmp rax,rbx
    jne fail
    mov [rsp-16],rax         # private data at the same virtual address in all processes
    mov rdx,rax
    mov eax,60
    int 0x80
process_exit_return:
    ud2
fail:
    xor edx,edx
    mov eax,60
    int 0x80
    ud2
process_end:
