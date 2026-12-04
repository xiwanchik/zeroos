ENTRY(_start)
PHDRS {
    code PT_LOAD FLAGS(5);
    ro PT_LOAD FLAGS(4);
    rw PT_LOAD FLAGS(6);
}
SECTIONS {
    . = 0x400000000000;
    .text : { *(.text) } :code
    . = 0x400000010000;
    .rodata : { *(.rodata) } :ro
    . = 0x400000011000;
    .data : { *(.data) } :rw
    .bss (NOLOAD) : { *(.bss) } :rw
    /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) }
}
