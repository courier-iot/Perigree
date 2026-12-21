#!/bin/bash
# Runs a Perigee Android app on a PC, in a pretend Android, and takes pictures.
# Needs unzip, qemu-user and gcc-aarch64-linux-gnu.
#
#   tests/phone/run.sh game.apk wait=300 type=5 "type=|" shot=/tmp/picture.ppm
#
# Steps: wait=<ms>, tap=x,y, down=x,y, drag=x,y,y2, type=<text> (| is OK and
# < erases), turn, hide, showagain, shot=<full path of a picture to save>.
# back presses the back button, away leaves the app and return comes back, and
# question is how Android asks about the music. Pictures must be PPM files here.
# Put android=<version>, answer=<1 or 0> or size=<width>,<height>,<density> first for another screen.
set -e
here=$(cd "$(dirname "$0")" && pwd)
apk=$(realpath "$1")
shift
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cc=aarch64-linux-gnu-gcc
qemu=$(command -v qemu-aarch64 || command -v qemu-aarch64-static)
$cc -w -O1 -shared -fPIC -ffixed-x18 "$here/android.c" "$here/java.c" -o "$work/libandroid.so" -lm
$cc -w -O1 "$here/host.c" -o "$work/host" -L"$work" -landroid -ldl -lpthread
mkdir "$work/c"
$cc -shared -o "$work/c/libc.so" -x c /dev/null -Wl,-soname,libc.so -Wl,--no-as-needed -lc
unzip -q "$apk" -d "$work"
"$qemu" -L /usr/aarch64-linux-gnu -E "LD_LIBRARY_PATH=$work:$work/c" \
  "$work/host" "$work/lib/arm64-v8a/libmain.so" "$work/assets" "$@"
