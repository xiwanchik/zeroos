.intel_syntax noprefix
.text
.globl start, after_yield, after_exit, loop_end
start:
 mov rbx,[rsp-8]
 mov rdx,rbx
 not rdx
 vmovq xmm15,rbx
 vmovq xmm0,rdx
 vinsertf128 ymm15,ymm15,xmm0,1
 mov eax,24
 int 0x80
after_yield:
.Lloop:
 vmovq rax,xmm15
 cmp rax,rbx
 jne .Lfail
 vextractf128 xmm0,ymm15,1
 vmovq rax,xmm0
 cmp rax,rdx
 jne .Lfail
 inc qword ptr [rsp-24]
 cmp qword ptr [rsp-32],0
 je .Lloop
loop_end:
 inc qword ptr [rsp-24]
 mov [rsp-16],rbx
 mov rdx,rbx
 mov eax,60
 int 0x80
after_exit:
.Lfail:
 ud2
