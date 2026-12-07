#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
python3 tests/prepare_ext2_nvme_fixture.py
./build.sh
firmware="${OVMF_CODE:-}"
if [[ -z "$firmware" ]]; then
  for path in /usr/share/OVMF/OVMF_CODE.fd /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/edk2/x64/OVMF_CODE.fd /usr/share/qemu/edk2-x86_64-code.fd; do
    if [[ -f "$path" ]]; then firmware="$path"; break; fi
  done
fi
[[ -n "$firmware" && -f "$firmware" ]] || { echo 'Set OVMF_CODE to the non-Secure-Boot x64 firmware path.' >&2; exit 1; }
exec qemu-system-x86_64 -machine q35 -m 512M -smp 2 -bios "$firmware" -drive "format=raw,file=fat:$PWD/esp" -drive "if=none,id=zero_fixture,format=raw,snapshot=on,file=$PWD/fixtures/read-test.img" -device ide-hd,drive=zero_fixture,bus=ide.1 -drive "if=none,id=zero_nvme,format=raw,snapshot=on,file=$PWD/fixtures/nvme-ext2-test.img" -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial stdio -monitor none -no-reboot -no-shutdown "$@"
