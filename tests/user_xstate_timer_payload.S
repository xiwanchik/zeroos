.intel_syntax noprefix
.text
.globl start, timer_loop, timer_fail
start:
 mov rbx,[rsp-8]
 mov rdx,rbx
 not rdx
 vmovq xmm15,rbx
 vmovq xmm0,rdx
 vinsertf128 ymm15,ymm15,xmm0,1
timer_loop:
.Ltimer_loop:
 vmovq rax,xmm15
 cmp rax,rbx
 jne .Ltimer_fail
 vextractf128 xmm0,ymm15,1
 vmovq rax,xmm0
 cmp rax,rdx
 jne .Ltimer_fail
 inc qword ptr [rsp-16]
 jmp .Ltimer_loop
timer_fail:
.Ltimer_fail:
 ud2
