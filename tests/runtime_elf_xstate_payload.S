.intel_syntax noprefix
.text
.globl start, after_yield, exit_gate, after_exit
start:
 vptest ymm0,ymm0
 jne .Lfail
 vptest ymm1,ymm1
 jne .Lfail
 vptest ymm2,ymm2
 jne .Lfail
 vptest ymm3,ymm3
 jne .Lfail
 vptest ymm4,ymm4
 jne .Lfail
 vptest ymm5,ymm5
 jne .Lfail
 vptest ymm6,ymm6
 jne .Lfail
 vptest ymm7,ymm7
 jne .Lfail
 vptest ymm8,ymm8
 jne .Lfail
 vptest ymm9,ymm9
 jne .Lfail
 vptest ymm10,ymm10
 jne .Lfail
 vptest ymm11,ymm11
 jne .Lfail
 vptest ymm12,ymm12
 jne .Lfail
 vptest ymm13,ymm13
 jne .Lfail
 vptest ymm14,ymm14
 jne .Lfail
 vptest ymm15,ymm15
 jne .Lfail
 mov eax,39
 int 0x80
 mov rbx,rax
 mov rdx,rbx
 not rdx
 vmovq xmm15,rbx
 vmovq xmm0,rdx
 vinsertf128 ymm15,ymm15,xmm0,1
 mov eax,39
 int 0x80
 cmp rax,rbx
 jne .Lfail
 mov eax,24
 int 0x80
after_yield:
 vmovq rax,xmm15
 cmp rax,rbx
 jne .Lfail
 vextractf128 xmm0,ymm15,1
 vmovq rax,xmm0
 cmp rax,rdx
 jne .Lfail
 mov [rsp-16],rbx
 mov rdx,rbx
 mov eax,60
exit_gate:
 int 0x80
after_exit:
.Lfail:
 ud2
