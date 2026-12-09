.intel_syntax noprefix
.text
.globl _start
.macro stage op, name, arg, size, result, namelen
    mov qword ptr [rbx],\op
    mov qword ptr [rbx+8],\arg
    mov qword ptr [rbx+16],0
    .if \size
    mov [rbx+16],r12
    .endif
    mov qword ptr [rbx+24],\size
    mov qword ptr [rbx+32],\namelen
    lea rdi,[rbx+40]
    lea rsi,[rip+\name]
    mov ecx,\namelen
    rep movsb
    mov r13,\result
    call request
.endm
# Single-use, explicitly authorized fixture transaction. All valid syscall
# arguments are copied into the private RW stack, not read from RX memory.
_start:
    sub rsp,768
    mov rbx,rsp
    lea r12,[rbx+128]
    mov rdi,rbx
    xor eax,eax
    mov ecx,96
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
    # 5. Commit before the command plan is complete.
    mov r13,-22
    call request
    # 6. Out-of-order rename, then queue mkdir and abort; create must fail again.
    stage 10, draft, 1, 0, -22, 14
    stage 8, work, 0, 0, 0, 4
    stage 13, empty, 0, 0, 0, 0
    stage 9, draft, 0, 24, -22, 14
    # 10-50. Separate user requests queue the namespace operations.
    stage 8, work, 0, 0, 0, 4
    stage 9, draft, 0, 24, 0, 14
    stage 10, draft, 1, 0, 0, 14
    stage 11, renamed, 0, 0, 0, 21
    stage 9, saved, 0, 24, 0, 14
    stage 11, saved, 0, 0, 0, 14
    stage 12, work, 0, 0, 0, 4
    # Copy is a distinct command; source bytes come from the staged file.
    stage 14, temp_source, 3, 0, -22, 10
    stage 9, bad_name, 0, 24, -22, 6
    stage 9, temp_source, 0, 0, -22, 10
    stage 9, temp_source, 0, 513, -22, 10
    lea r12,[rip+payload]
    stage 9, temp_source, 0, 512, -14, 10
    # Non-fixture binary payload; erase the user buffer after queuing.
    lea r12,[rbx+192]
    mov rdi,r12
    mov ecx,512
    mov al,11
fill_copy:
    stosb
    add al,37
    dec ecx
    jnz fill_copy
    stage 9, temp_source, 0, 512, 0, 10
    mov rdi,r12
    xor eax,eax
    mov ecx,512
    rep stosb
    # Append a separate user snapshot, preserving the original 512 bytes.
    stage 16, temp_target, 0, 512, -22, 19
    stage 16, temp_source, 0, 0, -22, 10
    stage 16, temp_source, 0, 513, -22, 10
    lea r12,[rip+payload]
    stage 16, temp_source, 0, 512, -14, 10
    lea r12,[rbx+192]
    mov rdi,r12
    mov ecx,512
    mov al,93
fill_append:
    stosb
    add al,19
    dec ecx
    jnz fill_append
    stage 16, temp_source, 0, 512, 0, 10
    mov rdi,r12
    xor eax,eax
    mov ecx,512
    rep stosb
    lea r12,[rbx+128]
    stage 14, temp_source, 2, 0, -22, 10
    stage 14, temp_source, 3, 24, -22, 10
    stage 14, temp_target, 3, 0, -22, 19
    # Explicit target name comes through a second, checked stack pointer.
    stage 14, temp_source, 3, 0, -22, 10
    lea r12,[rip+temp_target]
    stage 14, temp_source, 3, 19, -14, 10
    lea r12,[rbx+64]
    mov rdi,r12
    lea rsi,[rip+temp_source]
    mov ecx,10
    rep movsb
    stage 14, temp_source, 3, 10, -22, 10
    mov rdi,r12
    lea rsi,[rip+temp_target]
    mov ecx,19
    rep movsb
    stage 14, temp_source, 3, 19, 0, 10
    mov rdi,r12
    xor eax,eax
    mov ecx,19
    rep stosb
    lea r12,[rbx+128]
    stage 11, temp_source, 0, 0, 0, 10
    stage 11, temp_source, 0, 0, -22, 10
    stage 11, temp_target, 0, 0, 0, 19
    # Persist the actual grown file's independent copy.
    stage 9, copy_source, 0, 24, -22, 15
    stage 9, copy_source, 0, 12, 0, 15
    mov rdi,r12
    xor eax,eax
    mov ecx,12
    rep stosb
    add r12,12
    stage 16, copy_source, 0, 13, -22, 15
    lea r12,[rip+payload+12]
    stage 16, copy_source, 0, 12, -14, 15
    lea r12,[rbx+140]
    xor byte ptr [r12],1
    stage 16, copy_source, 0, 12, -22, 15
    xor byte ptr [r12],1
    stage 16, copy_source, 0, 12, 0, 15
    mov rdi,r12
    xor eax,eax
    mov ecx,12
    rep stosb
    lea r12,[rbx+128]
    # Commit still checks the separate original exact 24-byte argument.
    mov rdi,r12
    lea rsi,[rip+payload]
    mov ecx,24
    rep movsb
    stage 14, copy_source, 3, 0, 0, 15
    stage 11, copy_source, 0, 0, 0, 15
    stage 15, copy_target, 4, 0, -22, 15
    stage 8, work, 0, 0, 0, 4
    stage 15, copy_target, 3, 0, -22, 15
    stage 15, copy_source, 4, 0, -22, 15
    stage 15, copy_target, 4, 0, 0, 15
    # 51. Commit uses the original exact fixture path and payload.
    stage 7, path, 0, 24, 24, 20
    # 52. Capability consumed; no second disk write.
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
path_end:
work: .ascii "work"
work_end:
draft: .ascii "work/draft.bin"
draft_end:
renamed: .ascii "work/renamed-long.bin"
renamed_end:
saved: .ascii "work/saved.bin"
saved_end:
copy_source: .ascii "copy-source.bin"
copy_source_end:
copy_target: .ascii "copy-target.bin"
copy_target_end:
temp_source: .ascii "tmp-in.bin"
temp_target: .ascii "tmp-output-long.bin"
bad_name: .ascii "../bad"
empty:
empty_end:
payload: .ascii "ZeroOS lifecycle payload"
