#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
rustup target add x86_64-unknown-uefi
rustup target add x86_64-unknown-none
rustc --edition=2021 --crate-name zeroos_native --target x86_64-unknown-none -C panic=abort -C opt-level=s -C relocation-model=static -C code-model=large -C no-redzone=yes -C link-arg=-Tapps/native.ld -C link-arg=-no-pie -C link-arg=-static -C link-arg=--build-id=none -C link-arg=-z -C link-arg=max-page-size=4096 apps/native.rs -o apps/native.elf
mkdir -p logs
cp apps/native.elf logs/native.elf
cargo build --release --locked
mkdir -p esp/EFI/BOOT
cp target/x86_64-unknown-uefi/release/zeroos.efi esp/EFI/BOOT/BOOTX64.EFI
