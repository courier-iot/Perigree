#!/bin/bash
# Builds radio.bin: Espressif's start-up program, a list of parts, and the part for Wi-Fi.
#   radio/build.sh [air|pretend] <where to>
# "pretend" is for trying it in QEMU, which has no radio. That also needs small changes in esp-hal and
# esp-sync, because QEMU handles interrupts a little differently.
# Needs Rust with the source of its core library, and esptool.
set -e
here=$(cd "$(dirname "$0")" && pwd); cd "$here"
export RUSTC_BOOTSTRAP=1
cargo build --release --features "$1"
elf=target/riscv32imc-unknown-none-elf/release/perigree-radio
esptool --chip esp32c3 elf2image --flash-mode dio --flash-freq 40m --flash-size 4MB -o target/app.bin $elf > target/image.log
esptool --chip esp32c3 merge-bin --flash-mode dio --flash-freq 40m --flash-size 4MB -o target/start.bin 0 bootloader.bin >> target/image.log
python3 - "$2" <<'PY'
import sys, struct, hashlib
at = int(open('program_at.txt').read(), 16)
start = open('target/start.bin', 'rb').read(); app = open('target/app.bin', 'rb').read()
# Which half to start from, and two halves for programs; see src/renew.rs. Then a sum that proves the list.
part = b''.join(struct.pack('<HBBII16sI', 0x50AA, *one, 0) for one in (
    (1, 0, 0x9000, 0x2000, b'renew'), (0, 0x10, 0x10000, 0x190000, b'one'), (0, 0x11, 0x1A0000, 0x190000, b'two')))
parts = part + b'\xEB\xEB' + b'\xFF' * 14 + hashlib.md5(part).digest()
assert len(start) <= 0x8000 and len(app) <= at - 0x10000, len(app)
out = start.ljust(0x8000, b'\xFF') + parts.ljust(0x8000, b'\xFF') + app
open(sys.argv[1], 'wb').write(out)
print('radio part:', len(out), 'bytes')
PY
