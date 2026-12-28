// In place of a camera: four pictures again and again, fifteen in a second, and two small ones. They
// are in pictures.h, which isn't kept here; any JPEG files will do.
#include <stdio.h>
#include <string.h>
#include "doors.h"
#include "eye_auto.h"
#include "esp_heap_caps.h"
#include "esp_timer.h"
#include "pictures.h"

static bool on, held;
static int64_t since, taken;
static int which, wide = 640;
static bool seeing;
static light_t light;

void d_eye_new(void) {
  held = false;
  int64_t now = esp_timer_get_time();
  since = since > now ? since : now;
}

int32_t d_eye_open(void) {
  on = true;
  since = esp_timer_get_time() + 700000;
  return 1;
}

void d_eye_wire(uint32_t wire, int32_t pin) {
  printf("wire %u is at %d\n", (unsigned)wire, (int)pin);
}

// It is always night in there.
int32_t d_eye_dark(void) {
  return on && seeing;
}

void d_eye_close(void) {
  on = held = false;
}

void d_eye_set(uint32_t what, int32_t value) {
  if (what == 4) {
    held = false;
    since = taken + 1;
    return;
  }
  if (what == 10) {
    seeing = value;
    auto_begin(&light);
    return;
  }
  if (what == 0) {
    wide = value;
  } else {
    printf("eye %u is %d\n", (unsigned)what, (int)value);
  }
  d_eye_new();
  since += 300000;
}

// They come like those of a real one: each takes 1/15 of a second, and counts from its beginning.
#define EACH 66667
int32_t d_eye_look(void) {
  int64_t start = (esp_timer_get_time() / EACH - 1) * EACH;
  if (on && !held && start >= since) {
    held = true;
    taken = start;
    which = wide < 320 ? 5 : wide < 640 ? 4 : (which + 1) % 4;
    if (seeing && auto_due()) {
      int64_t before = esp_timer_get_time();
      bool other = auto_look(&light, pictures[which].p, pictures[which].size);
      printf("light: picture %d, middle %d, glaring %d, level %d, night %d, %s, %d ms\n", which, light.middle, light.glaring,
          light.level, light.night, other ? "changed" : "as before", (int)((esp_timer_get_time() - before) / 1000));
    }
  }
  return held ? pictures[which].size : 0;
}

int32_t d_eye_part(uint32_t at, uint8_t *p, uint32_t count) {
  if (!held || at >= pictures[which].size) {
    return 0;
  }
  count = count < pictures[which].size - at ? count : pictures[which].size - at;
  // By way of the memory beside the chip, if there is some, as a real one.
  static uint8_t *room;
  if (!room) {
    room = heap_caps_malloc(200000, MALLOC_CAP_SPIRAM);
  }
  if (room) {
    memcpy(room + at, pictures[which].p + at, count);
    memcpy(p, room + at, count);
  } else {
    memcpy(p, pictures[which].p + at, count);
  }
  return count;
}
