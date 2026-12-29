#!/bin/bash
# Builds radio-esp32.bin: Espressif's start-up program, a list of parts, and the part for Wi-Fi
# for the older ESP32.
#   IDF_PATH=<ESP-IDF v5.5> radio/esp32/build.sh [air|pretend|camera|pretend-camera] <where to>
# "pretend" is for trying it in QEMU, which has a network card and no radio. "camera" makes
# radio-esp32-camera.bin, for programs with the camera dock, and also needs
# CAMERA_PATH=<esp32-camera v2.1.9>.
set -e
here=$(cd "$(dirname "$0")" && pwd)
to=$(realpath -m "$2"); work=${WORK:-$here/build}/$1
defaults="$here/sdkconfig.defaults"
export EYE=
case "$1" in
  *camera) defaults="$defaults;$here/sdkconfig.camera"; EYE=real ;;
esac
case "$1" in
  pretend*) defaults="$defaults;$here/sdkconfig.pretend"; EYE=${EYE:+pretend} ;;
esac
if [ "$EYE" = real ]; then
  # Without its functions that turn pictures into other kinds, which need more parts.
  mkdir -p "$work"; rm -rf "$work/parts"; mkdir "$work/parts"
  cp -r "$CAMERA_PATH" "$work/parts/esp32-camera"
  # Each question to the camera takes less than a thousandth of a second, so it needn't wait for a whole one.
  sed -i 's/#define TIMEOUT_MS 1000 /#define TIMEOUT_MS 50 /' "$work/parts/esp32-camera/driver/sccb-ng.c"
  grep -q "TIMEOUT_MS 50 " "$work/parts/esp32-camera/driver/sccb-ng.c"
  sed -i '/conversions\//d' "$work/parts/esp32-camera/CMakeLists.txt"
  sed -i '/img_converters.h/d' "$work/parts/esp32-camera/driver/include/esp_camera.h"
  # The kit waits without an end for the wires to the camera to be free after it didn't answer. A camera that just
  # got its power may hold them, and then the board hung until the guard came. So wait 20 thousandths
  # of a second at most; the next question frees the wires. And a part that got stuck reports the same problem over and
  # over, so that nothing else gets its turn: one report is enough.
  cp -r "$IDF_PATH/components/esp_driver_i2c" "$work/parts/esp_driver_i2c"
  rm -rf "$work/parts/esp_driver_i2c/test_apps"
  python3 - "$work/parts/esp_driver_i2c/i2c_master.c" <<'PY'
import sys
s = open(sys.argv[1]).read()
def change(old, new):
    global s
    assert s.count(old) == 1, (s.count(old), old)
    s = s.replace(old, new)
change('''            while (i2c_ll_is_bus_busy(hal->dev)) {
                __asm__ __volatile__("nop");''', '''            TickType_t since = xTaskGetTickCount();
            while (i2c_ll_is_bus_busy(hal->dev) && xTaskGetTickCount() - since < pdMS_TO_TICKS(20)) {
                __asm__ __volatile__("nop");''')
change('''    if (i2c_master->event != I2C_EVENT_ALIVE) {
        xQueueSendFromISR(''', '''    if (!i2c_master->async_trans && int_mask & (I2C_LL_INTR_NACK | I2C_LL_INTR_TIMEOUT | I2C_LL_INTR_ARBITRATION)) {
        i2c_ll_disable_intr_mask(hal->dev, I2C_LL_MASTER_EVENT_INTR);
    }
    if (i2c_master->event != I2C_EVENT_ALIVE) {
        xQueueSendFromISR(''')
open(sys.argv[1], 'w').write(s)
PY
  export CAMERA_PARTS="$work/parts"
fi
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
