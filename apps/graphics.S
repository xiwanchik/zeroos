.intel_syntax noprefix
.text
.globl _start
.macro draw name, expected
    lea rdx,[rip+\name]
    mov r8d,20
    mov eax,0x100
    int 0x80
    cmp rax,\expected
    jne fail
.endm
_start:
    mov eax,39
    int 0x80
    cmp rax,48
    jne fail
    mov eax,0x100
    xor edx,edx
    mov r8d,20
    int 0x80
    cmp rax,-14
    jne fail
    lea rdx,[rip+bg]
    mov r8d,19
    mov eax,0x100
    int 0x80
    cmp rax,-22
    jne fail
    draw invalid,-22
    draw bg,0
    draw panel,0
    draw green,0
    draw blue,0
    draw bg,-28
    mov edx,74
    mov eax,60
    int 0x80
    ud2
fail:
    mov edx,1
    mov eax,60
    int 0x80
    ud2
.p2align 2
bg: .long 0,0,320,200,0x192a40
panel: .long 16,16,288,168,0x27445a
green: .long 32,32,120,100,0x65efbd
blue: .long 168,32,120,100,0x315b91
invalid: .long 0xffffffff,0,2,1,0xffffff
