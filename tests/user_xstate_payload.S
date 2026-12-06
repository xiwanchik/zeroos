.intel_syntax noprefix
.text
.globl start
start:
 mov rbx,[rsp-8]
 vmovq xmm15,rbx
 vinsertf128 ymm15,ymm15,xmm15,1
 mov eax,39
 int 0x80
 cmp rax,rbx
 jne fail
 call check
 mov eax,24
 int 0x80
 call check
 mov rdx,rbx
 mov eax,60
 int 0x80
fail:
 ud2
check:
 vmovq rax,xmm15
 cmp rax,rbx
 jne fail
 vextractf128 xmm0,ymm15,1
 vmovq rax,xmm0
 cmp rax,rbx
 jne fail
 ret
