 .intel_syntax noprefix
.text
.globl start, after_yield, exit_gate, after_exit
start:
 mov qword ptr [rsp-24],66
 fnstcw word ptr [rsp-560]
 cmp word ptr [rsp-560],0x037f
 jne .Lfail
 stmxcsr dword ptr [rsp-564]
 cmp dword ptr [rsp-564],0x1f80
 jne .Lfail
 vmovdqu [rsp-544],ymm0
 vmovdqu [rsp-512],ymm1
 vmovdqu [rsp-480],ymm2
 vmovdqu [rsp-448],ymm3
 vmovdqu [rsp-416],ymm4
 vmovdqu [rsp-384],ymm5
 vmovdqu [rsp-352],ymm6
 vmovdqu [rsp-320],ymm7
 vmovdqu [rsp-288],ymm8
 vmovdqu [rsp-256],ymm9
 vmovdqu [rsp-224],ymm10
 vmovdqu [rsp-192],ymm11
 vmovdqu [rsp-160],ymm12
 vmovdqu [rsp-128],ymm13
 vmovdqu [rsp-96],ymm14
 vmovdqu [rsp-64],ymm15
 lea rsi,[rsp-544]
 xor ecx,ecx
.Lcheck:
 cmp qword ptr [rsi+rcx*8],0
 jne .Ldirty
 inc ecx
 cmp ecx,64
 jb .Lcheck
 mov qword ptr [rsp-24],65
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
 .Ldirty:
 inc ecx
 mov [rsp-24],rcx
 ud2
