// The camera measures the light by itself, but it takes all of its picture together. With a bright window in
// it, the room around becomes dark. So look at the pictures as a person would: leave out what glares,
// take the middle of the rest, and ask the camera for more or less.
//
// The chip's ROM can read JPEG files, and is quick if one dot for every 8 by 8 is enough.
#include <string.h>
#include "eye_auto.h"
#include "esp_timer.h"
#include "rom/tjpgd.h"

// Places brighter than this glare.
#define GLARE 232

static struct {
  const uint8_t *p, *end;
  uint32_t many[32], glaring, all;
} look;
// When to look next, and how often in a row it was too dark although it had all it could get.
static int64_t next;
static int dim, tired;

void auto_begin(light_t *l) {
  *l = (light_t){0};
  next = esp_timer_get_time() + 1500000;
  dim = tired = 0;
}

bool auto_due(void) {
  return esp_timer_get_time() >= next;
}

static UINT take(JDEC *d, BYTE *to, UINT count) {
  (void)d;
  UINT left = look.end - look.p;
  count = count < left ? count : left;
  if (to) {
    memcpy(to, look.p, count);
  }
  look.p += count;
  return count;
}

static UINT put(JDEC *d, void *dots, JRECT *where) {
  (void)d;
  const uint8_t *p = dots;
  for (int n = (where->right - where->left + 1) * (where->bottom - where->top + 1); n > 0; n--, p += 3) {
    int bright = (p[0] * 77 + p[1] * 150 + p[2] * 29) >> 8;
    look.many[bright >> 3]++;
    look.glaring += bright >= GLARE;
    look.all++;
  }
  return 1;
}

bool auto_look(light_t *l, const uint8_t *file, uint32_t size) {
  // What the ROM needs to read a file.
  static uint32_t room[3100 / 4];
  static JDEC d;
  int64_t start = esp_timer_get_time();
  memset(&look, 0, sizeof look);
  look.p = file;
  look.end = file + size;
  bool read = jd_prepare(&d, take, room, sizeof room, NULL) == JDR_OK && jd_decomp(&d, put, 3) == JDR_OK;
  int64_t took = esp_timer_get_time() - start;
  // It should never take more than a small part of the time.
  next = start + took + (took * 24 > 1500000 ? took * 24 : 1500000);
  if (!read || look.all < 100) {
    return false;
  }
  l->glaring = look.glaring * 100 / look.all;
  // If nearly all of it glares, that is what counts.
  uint32_t those = look.all - look.glaring < look.all / 8 ? look.all : look.all - look.glaring;
  uint32_t sum = 0;
  int i = 0;
  while (i < 31 && sum + look.many[i] <= those / 2) {
    sum += look.many[i++];
  }
  l->middle = i * 8 + 4;
  int level = l->level;
  bool night = l->night;
  if (l->middle < 72) {
    tired = 0;
    if (level < 2) {
      level++;
    } else if (l->middle < 56 && ++dim >= 2) {
      night = true;
    }
  } else if (l->middle > 148) {
    dim = 0;
    // First give back what makes pictures grainy.
    if (night) {
      night = ++tired < 2;
    } else if (level > -2) {
      level--;
    }
  } else {
    dim = tired = 0;
    // All is well, so go back towards what the camera does by itself if there is room for that.
    if (level > 0 && !night && l->middle > 130) {
      level--;
    } else if (level < 0 && l->middle < 90) {
      level++;
    }
  }
  bool other = level != l->level || night != l->night;
  l->level = level;
  l->night = night;
  return other;
}
