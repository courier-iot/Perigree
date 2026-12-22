#!/bin/bash
# Gets Python, FFmpeg and yt-dlp for phones, for examples/uplink.peri and apps like it.
#
#   tools/uplink_tools.sh up
#   perigree build examples/uplink.peri --for android --tools up/tools --with up/files --answers share
#
# Python, FFmpeg and QuickJS were built for Android by the youtubedl-android project
# (https://github.com/JunkFood02/youtubedl-android, GPL-3.0), which is on Maven Central.
# yt-dlp comes from its own releases (https://github.com/yt-dlp/yt-dlp, Unlicense). If you
# give the finished app to others, their licenses come along; see those pages.
set -euo pipefail
version=${YOUTUBEDL_ANDROID:-0.18.1}
to=${1:?say which folder to put them in}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$to/tools" "$to/files"
base=https://repo1.maven.org/maven2/io/github/junkfood02/youtubedl-android
for part in library ffmpeg; do
  curl -fsSL --retry 3 -o "$work/$part.aar" "$base/$part/$version/$part-$version.aar"
  # The same project says there what the file should be.
  want=$(curl -fsSL --retry 3 "$base/$part/$version/$part-$version.aar.sha1" | cut -c1-40)
  echo "$want  $work/$part.aar" | sha1sum -c --quiet
  unzip -q "$work/$part.aar" 'jni/arm64-v8a/*' -d "$work/$part"
done
from() { find "$work" -path "*arm64-v8a/$1" | head -1; }
cp "$(from libpython.so)" "$to/tools/python"
cp "$(from libffmpeg.so)" "$to/tools/ffmpeg"
for extra in ffprobe qjs; do
  file=$(from "lib$extra.so")
  if [ -n "$file" ]; then cp "$file" "$to/tools/$extra"; fi
done
cp "$(from libpython.zip.so)" "$to/files/python.zip"
cp "$(from libffmpeg.zip.so)" "$to/files/ffmpeg.zip"
curl -fsSL --retry 3 -o "$to/files/yt-dlp" https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp
curl -fsSL --retry 3 -o "$work/sums" https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS
echo "$(grep -E ' yt-dlp$' "$work/sums" | cut -d ' ' -f 1)  $to/files/yt-dlp" | sha256sum -c --quiet
ls -l "$to/tools" "$to/files"
