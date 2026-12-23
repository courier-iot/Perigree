#!/bin/bash
# Runs a Perigree Android app on a PC, in a pretend Android, and takes pictures.
# Needs unzip, qemu-user and gcc-aarch64-linux-gnu.
#
#   tests/phone/run.sh game.apk wait=300 type=5 "type=|" shot=/tmp/picture.ppm
#
# Steps: wait=<ms>, tap=x,y, down=x,y, drag=x,y,y2, type=<text> (| is OK and
# < erases), turn, hide, showagain, shot=<full path of a picture to save>.
# swipeback goes back with a finger, from Android 14 on.
# back presses the back button, away leaves the app and return comes back, and
# question is how Android asks about the music. Pictures must be PPM files here.
# button=<number> is a button on headphones or a notification: 1 play, 2 pause,
# 3 next, 4 previous. picked=20,<file> answers a question for a file; picked=20 says no.
# The phone's own keyboard: keys=<text>, word=<text> for one that isn't finished,
# worddone, erase=<count> and key=<Android's number>; room=<y> is where it begins.
# plug=<number> is a key on a real keyboard, and news=<status> is about installing.
# looked=77 says that a preview couldn't be shown, and looked=0 that it was.
# deleted=1 allows deleting a song and deleted=0 doesn't.
# "asks=<action>|name=value|name=value" is another app that wants something, and with
# the same in ASKED it opened the app. widget=0 says that the widget changed and
# widget=<number> touches a part of it; press=<name> is a button for music.
# page=<address> is a page that has come, and pagegone closes it. connects=<kind>
# is something plugged in, 8 for Bluetooth; Android first tells what is there already.
# radio=1 says that a station is ready and radio=0 that it isn't, sees=<PGM file> is
# what the camera sees, snapped is a photo, and watched closes a video.
# stage=<what> is about a video on the whole screen: open:<width>,<height>, ready:<width>,<height>,<ms>, end, fails, hide,
# show, home, small:<1 or 0>, gone, down:<x>,<y>, move, up, and draw or draw:<file>; stage.py makes a picture of that file.
# swiped closes the app like someone who swipes it away, opened opens it again in the same
# process, and remade is Android making a new screen for it.
# gap says how long the longest time without a new picture was since the last gap. With SLOW
# songs take that many milliseconds to get ready.
# What came out of a live stream is in /tmp/tuned.aac or /tmp/tuned.mp3, to be played or compared.
# With WOKEN="app.perigree.PART|do=3" the app begins without a screen, because someone touched a
# button of the widget, and wakes=... is the same while it may run; then opened gives it a screen.
# ENDED="6 why" is how the app ended last time, in Android's numbers.
# WIDGET=<width>,<height> is its size. With GRANTED it was allowed to see the music and to notify before.
# With APPDIR=<folder> files stay there, and with LOOK=<path of a preview in it>
# this is the app's other process, which shows previews.
# BOARD=<terminal> is a small chip at the USB cable, and with BOARDTOOL=<program> the app's tools are that one
# instead, because a terminal needs a translation of what a USB device is told.
# Put android=<version>, answer=<1 or 0> or size=<width>,<height>,<density> first for another screen.
set -e
here=$(cd "$(dirname "$0")" && pwd)
apk=$(realpath "$1")
shift
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cc=aarch64-linux-gnu-gcc
qemu=$(command -v qemu-aarch64 || command -v qemu-aarch64-static)
unzip -q "$apk" -d "$work/x"
$cc -w -O1 -shared -fPIC -ffixed-x18 "$here/android.c" "$here/java.c" -o "$work/libandroid.so" -lm
$cc -w -O1 "$here/host.c" -o "$work/host" -L"$work" -landroid -ldl -lpthread
for tool in "$work"/x/lib/arm64-v8a/lib*.so; do
  # This PC can't run the app's tools by itself.
  case "$tool" in */libmain.so | *'*'*) continue ;; esac
  mv "$tool" "$tool.arm"
  printf '#!/bin/sh\nl=$LD_LIBRARY_PATH\nunset LD_LIBRARY_PATH\nexec "%s" -E "LD_LIBRARY_PATH=$l" "%s" "$@"\n' "$qemu" "$tool.arm" > "$tool"
  if [ -n "$BOARDTOOL" ]; then
    printf '#!/bin/sh\nunset LD_LIBRARY_PATH\nexec "%s" "$@"\n' "$BOARDTOOL" > "$tool"
  fi
  chmod +x "$tool" "$tool.arm"
done
$cc -w -O1 -shared -fPIC "$here/media.c" -o "$work/libmediandk.so"
mkdir "$work/c"
$cc -shared -o "$work/c/libc.so" -x c /dev/null -Wl,-soname,libc.so -Wl,--no-as-needed -lc
$cc -shared -o "$work/c/libdl.so" -x c /dev/null -Wl,-soname,libdl.so -Wl,--no-as-needed -lc
"$qemu" -L /usr/aarch64-linux-gnu ${LOOK:+-0 com.example.app:look} -E "LD_LIBRARY_PATH=$work:$work/c" \
  "$work/host" "$work/x/lib/arm64-v8a/libmain.so" "$work/x/assets" "$@"
