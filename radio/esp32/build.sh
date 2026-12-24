#!/bin/bash
# Builds radio-esp32.bin: Espressif's start-up program, a list of parts, and the part for Wi-Fi
# for the older ESP32.
#   IDF_PATH=<ESP-IDF v5.5> radio/esp32/build.sh [air|pretend] <where to>
# "pretend" is for trying it in QEMU, which has a network card and no radio.
set -e
here=$(cd "$(dirname "$0")" && pwd)
to=$(realpath -m "$2"); work=${WORK:-$here/build}/$1
defaults="$here/sdkconfig.defaults"
if [ "$1" = pretend ]; then defaults="$defaults;$here/sdkconfig.pretend"; fi
export IDF_TARGET=esp32 IDF_PYTHON_CHECK_CONSTRAINTS=no IDF_COMPONENT_MANAGER=0
cmake -S "$here" -B "$work" -G Ninja -DPYTHON="$(command -v python3)" -DIDF_TARGET=esp32 -DPYTHON_DEPS_CHECKED=1 \
  -DSDKCONFIG="$work/sdkconfig" -DSDKCONFIG_DEFAULTS="$defaults" > "$here/cmake.log" 2>&1 || { tail -40 "$here/cmake.log"; exit 1; }
ninja -C "$work" > "$here/ninja.log" 2>&1 || { grep -A12 "error\|FAILED" "$here/ninja.log" | head -${LINES_:-60}; exit 1; }
python3 - "$work" "$to" <<'PY'
import sys
work, to = sys.argv[1:]
out = b'\xFF' * 0x1000
for at, name in ((0x1000, 'bootloader/bootloader.bin'), (0x8000, 'partition_table/partition-table.bin'), (0x10000, 'radio.bin')):
    part = open(f'{work}/{name}', 'rb').read()
    assert len(out) <= at
    out = out.ljust(at, b'\xFF') + part
assert len(out) <= 0xA0000, len(out)
open(to, 'wb').write(out)
print('radio part:', len(out), 'bytes')
PY
