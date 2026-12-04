/* Copy this exact position-independent blob to a reserved 4 KiB SIPI page.
 * Fixed parameter offsets are shared with smp.rs. Assembled offline; no
 * assembler dependency on the user's Windows machine. */
.intel_syntax noprefix
.section .text
.code16
.global ap_start
ap_start:
    cli
    cld
    mov ax, cs
    mov ds, ax
    mov es, ax
    mov ss, ax
    lgdt [0x108]
    mov eax, cr4
    or eax, 0x20
    mov cr4, eax
    mov eax, dword ptr [0x110]
    mov cr3, eax
    mov ecx, 0xc0000080
    rdmsr
    or eax, 0x100
    wrmsr
    mov eax, cr0
    and eax, 0x9fffffff
    or eax, 0x80000001
    .org 0x5d, 0x90
    mov cr0, eax
    /* 32-bit absolute far jump to patched physical address, selector 8. */
    .org 0x60, 0x90
    .byte 0x66, 0xea
    .long 0 /* patched at 0x62 */
    .word 8
.code64
.org 0x70, 0x90
ap_long:
    mov ax, 16
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov rsp, qword ptr [rip + ap_stack]
    mov rdi, qword ptr [rip + ap_slot]
    mov rsi, qword ptr [rip + ap_shared]
    mov eax, 1
    cpuid
    shr ebx, 24
    mov qword ptr [rdi + 8], rbx
    mov rax, 0x5a45524f53534d50
    push rax
    pop rcx
    cmp rax, rcx
    jne park
    mov qword ptr [rdi + 16], rsp
    /* Publish ID and stack before BSP reuses the parameter block. */
    mov eax, 1
    xchg qword ptr [rdi], rax
wait_go:
    pause
    cmp qword ptr [rsi], 1
    jne wait_go
    mov ecx, 4096
work:
    lock inc qword ptr [rsi + 8]
    dec ecx
    jne work
    mov eax, 4096
    xchg qword ptr [rdi + 24], rax
    call .Lrust_probe
    call .Lworker
park:
    cli
    hlt
    jmp park
.org 0x108, 0
    .word 23
    .long 0 /* patched GDT base at 0x10a */
.org 0x110, 0
    .long 0 /* temporary CR3 */
.org 0x118, 0
ap_stack: .quad 0
ap_slot: .quad 0
ap_shared: .quad 0
.org 0x130, 0
    .quad 0, 0x00af9b000000ffff, 0x00cf93000000ffff

/* Reusable single-producer mailbox, offsets verified in Rust and C.
 * x86 TSO: command load observes payload; locked completion publishes result.
 * Only caller-saved SysV registers; IF stays clear on the AP. */
.global ap_mailbox_worker
ap_mailbox_worker:
.Lworker:
    xor r8d, r8d
.Lpoll:
    pause
    mov r9, qword ptr [rdi + 32]
    cmp r9, r8
    je .Lpoll
    cmp r9, -1
    je .Lstop
    mov rdx, qword ptr [rdi + 40]
    mov rcx, qword ptr [rdi + 48]
    xor eax, eax
    test rcx, rcx
    jz .Lpublish
.Lsum:
    mov r10, rdx
    imul r10, r10
    add rax, r10
    inc rdx
    dec rcx
    jne .Lsum
.Lpublish:
    mov qword ptr [rdi + 56], rax
    mov r8, r9
    xchg qword ptr [rdi + 64], r9
    jmp .Lpoll
.Lstop:
    xchg qword ptr [rdi + 64], r9
    ret
/* The AP enters normal Rust using the Microsoft x64 / EFI ABI. */
.org 0x200, 0
ap_rust_entry: .quad 0
.Lrust_probe:
    mov rax, cr0
    and eax, 0xfffffff3 /* clear EM and TS */
    or eax, 0x22      /* MP and NE */
    mov cr0, rax
    mov rax, cr4
    or eax, 0x600    /* OSFXSR and OSXMMEXCPT */
    mov cr4, rax
    fninit
    sub rsp, 40      /* align stack and reserve 32-byte EFI home area */
    mov dword ptr [rsp], 0x1f80
    ldmxcsr [rsp]
    mov rcx, rdi
    call qword ptr [rip + ap_rust_entry]
    add rsp, 40
    ret
.section .note.GNU-stack,"",@progbits
