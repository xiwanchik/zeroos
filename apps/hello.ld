ENTRY(_start)
PHDRS { image PT_LOAD FLAGS(5); }
SECTIONS {
    . = 0x400000000000;
    .text : { *(.text) } :image
    .zero (NOLOAD) : { *(.zero) } :image
    /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) }
}
