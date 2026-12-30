#!/bin/bash
# Turns src/forge.c into the two files that Perigree packs. Needs gcc for both kinds of chip.
set -e
cd "$(dirname "$0")/../src"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
echo 'SECTIONS { . = 0; .all : { *(.text.first) *(.text*) *(.rodata*) } /DISCARD/ : { *(*) } }' > "$work/all.ld"
flags="-O3 -ffreestanding -ffp-contract=off -fno-math-errno -fno-pic -fno-stack-protector -fno-asynchronous-unwind-tables -fcf-protection=none -fno-jump-tables -fno-tree-loop-distribute-patterns -Wall -Wno-unused-function -Wno-psabi -c forge.c"
gcc $flags -fpie -mno-red-zone -mno-avx -march=x86-64 -o "$work/x64.o"
gcc $flags -fpie -mno-red-zone -mavx2 -march=x86-64 -DWIDE -o "$work/wide.o"
ld -T "$work/all.ld" "$work/x64.o" "$work/wide.o" -o "$work/x64"
objcopy -O binary -j .all "$work/x64" forge.x64
aarch64-linux-gnu-gcc ${flags/-fcf-protection=none/} -mcmodel=tiny -march=armv8-a -ffixed-x18 -mno-outline-atomics -o "$work/arm.o"
aarch64-linux-gnu-ld -T "$work/all.ld" "$work/arm.o" -o "$work/arm"
aarch64-linux-gnu-objcopy -O binary -j .all "$work/arm" forge.arm
for f in "$work/x64.o" "$work/wide.o" "$work/arm.o"; do
  readelf -r "$f" | grep -v "wide\|text\|rodata\|LC\|There are\|Offset\|Relocation\|^$" && echo "$f needs something from outside" && exit 1
done
ls -l forge.x64 forge.arm
