ENTRY(_start)
PHDRS {
    code PT_LOAD FLAGS(5);
    ro PT_LOAD FLAGS(4);
    rw PT_LOAD FLAGS(6);
}
SECTIONS {
    . = 0x400000000000;
    .text : { KEEP(*(.text.entry)) *(.text .text.* .ltext .ltext.*) } :code
    . = 0x400000010000;
    .rodata : { KEEP(*(.rodata.message)) *(.rodata .rodata.* .lrodata .lrodata.* .lrodata1) } :ro
    . = 0x400000011000;
    .data : { KEEP(*(.data.probe)) *(.data .data.* .ldata .ldata.* .ldata1) *(.got .got.* .lgot .lgot.*) } :rw
    . = 0x400000012000;
    .bss (NOLOAD) : { KEEP(*(.bss.probe)) *(.bss .bss.* .lbss .lbss.*) *(COMMON) } :rw
    /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) *(.gcc_except_table*) }
    ASSERT(SIZEOF(.text) <= 4096, "native app code exceeds one page")
    ASSERT(SIZEOF(.rodata) <= 4096, "native app rodata exceeds one page")
    ASSERT(SIZEOF(.data) <= 4096, "native app data exceeds one page")
    ASSERT(SIZEOF(.bss) <= 4096, "native app bss exceeds one page")
}
