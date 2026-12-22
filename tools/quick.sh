#!/bin/bash
# Turns src/quick.c into the two files that Perigree packs. Needs gcc for both kinds of chip.
set -e
cd "$(dirname "$0")/../src"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
echo 'SECTIONS { . = 0; .all : { *(.text.first) *(.text*) *(.rodata*) } /DISCARD/ : { *(*) } }' > "$work/all.ld"
flags="-O3 -ffreestanding -fno-pic -fno-stack-protector -fno-asynchronous-unwind-tables -fcf-protection=none -fno-jump-tables -fno-tree-loop-distribute-patterns -Wall -Wno-unused-function -c quick.c"
gcc $flags -fpie -mno-red-zone -mno-avx -march=x86-64 -o "$work/x64.o"
ld -T "$work/all.ld" "$work/x64.o" -o "$work/x64"
objcopy -O binary -j .all "$work/x64" quick.x64
aarch64-linux-gnu-gcc ${flags/-fcf-protection=none/} -mcmodel=tiny -march=armv8-a -ffixed-x18 -mno-outline-atomics -o "$work/arm.o"
aarch64-linux-gnu-ld -T "$work/all.ld" "$work/arm.o" -o "$work/arm"
aarch64-linux-gnu-objcopy -O binary -j .all "$work/arm" quick.arm
for f in "$work/x64.o" "$work/arm.o"; do
  readelf -r "$f" | grep -v "text\|rodata\|LC\|There are\|Offset\|Relocation\|^$" && echo "$f needs something from outside" && exit 1
done
ls -l quick.x64 quick.arm
