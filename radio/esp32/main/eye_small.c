// A camera that only gives dots, like the OV7670, on a board without memory beside its chip. A
// picture of 320 x 240 dots would take 150 KB, which isn't there. So it never exists: Espressif's
// part gives us a few rows at a time, and we make a piece of a JPEG file of every eight right away. That
// takes about 10 KB for a whole picture.
//
// Its part thinks that it fills a large picture. The linker leads two of its calls to here (see
// CMakeLists.txt): the one that gets memory for that, and the one that copies rows into it.
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include "eye_small.h"

#ifdef TRY_ON_PC
#include <stdlib.h>
#define heap_caps_malloc(size, kind) malloc(size)
#define heap_caps_free free
#else
#include "esp_heap_caps.h"
#endif

#define WIDE 320
#define HIGH 240
#define ROWS 8
#define DOTS (WIDE * HIGH * 2)
#define ROOM 14000

typedef struct {
  // 0 while it isn't finished, or was broken off.
  uint32_t size;
  uint32_t spare[3];
  uint8_t file[ROOM];
} small_t;

// How often codes of 1 to 16 bits are used, and what they stand for: the ones from the JPEG
// standard (ITU T.81, annex K). First those for brightness, then for color.
static const uint8_t first_bits[2][16] = {
  {0, 1, 5, 1, 1, 1, 1, 1, 1}, {0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1},
};
static const uint8_t rest_bits[2][16] = {
  {0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125}, {0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119},
};
static const uint8_t rest_words[2][162] = {
  {
    1, 2, 3, 0, 4, 17, 5, 18, 33, 49, 65, 6, 19, 81, 97, 7, 34, 113, 20, 50, 129, 145, 161, 8, 35, 66, 177, 193, 21,
    82, 209, 240, 36, 51, 98, 114, 130, 9, 10, 22, 23, 24, 25, 26, 37, 38, 39, 40, 41, 42, 52, 53, 54, 55, 56, 57, 58,
    67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116,
    117, 118, 119, 120, 121, 122, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154,
    162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198,
    199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234,
    241, 242, 243, 244, 245, 246, 247, 248, 249, 250,
  },
  {
    0, 1, 2, 3, 17, 4, 5, 33, 49, 6, 18, 65, 81, 7, 97, 113, 19, 34, 50, 129, 8, 20, 66, 145, 161, 177, 193, 9, 35,
    51, 82, 240, 21, 98, 114, 209, 10, 22, 36, 52, 225, 37, 241, 23, 24, 25, 26, 38, 39, 40, 41, 42, 53, 54, 55, 56,
    57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106,
    115, 116, 117, 118, 119, 120, 121, 122, 130, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150, 151,
    152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195,
    196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 226, 227, 228, 229, 230, 231, 232,
    233, 234, 242, 243, 244, 245, 246, 247, 248, 249, 250,
  },
};
static const uint8_t steps[2][64] = {
  {16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62,
   18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99},
  {17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99,
   99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99},
};
static const uint8_t slant[64] = {
  0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28,
  35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
};

// The codes: the upper half how many bits, the lower half which.
static struct tables {
  uint32_t first[2][12];
  uint32_t rest[2][256];
  // What each part is multiplied with, and the step that the file tells.
  float by[2][64];
  uint8_t step[2][64];
  // Rows wait here until there are eight.
  uint8_t rows[WIDE * ROWS * 2];
} *t;

static bool wanted;
// How coarse it is, in percent of the steps above. Pictures that don't fit make it coarser.
static int coarse = 60, asked = 60;
static bool changed;

// The picture that is being made.
static struct {
  uint8_t *p, *end;
  uint32_t bits;
  int count;
  int before[3];
  bool full;
} now;

static void codes(const uint8_t *bits, const uint8_t *words, uint32_t *to) {
  uint32_t code = 0;
  int n = 0;
  for (int size = 1; size <= 16; size++) {
    for (int i = 0; i < bits[size - 1]; i++) {
      to[words ? words[n] : n] = (uint32_t)size << 16 | code++;
      n++;
    }
    code <<= 1;
  }
}

static void set_steps(void) {
  static const float turn[8] = {1.0f, 1.387039845f, 1.306562965f, 1.175875602f, 1.0f, 0.785694958f, 0.541196100f, 0.275899379f};
  for (int k = 0; k < 2; k++) {
    for (int i = 0; i < 64; i++) {
      int s = (steps[k][i] * coarse + 50) / 100;
      s = s < 1 ? 1 : s > 255 ? 255 : s;
      t->step[k][i] = s;
      t->by[k][i] = 1.0f / (8.0f * s * turn[i / 8] * turn[i % 8]);
    }
  }
}

bool small_begin(void) {
  if (!t) {
    t = heap_caps_malloc(sizeof *t, MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT);
    if (!t) {
      return false;
    }
    memset(t, 0, sizeof *t);
    for (int k = 0; k < 2; k++) {
      codes(first_bits[k], NULL, t->first[k]);
      codes(rest_bits[k], rest_words[k], t->rest[k]);
    }
  }
  coarse = asked;
  set_steps();
  wanted = true;
  return true;
}

void small_end(void) {
  wanted = false;
  heap_caps_free(t);
  t = NULL;
}

const uint8_t *small_file(const uint8_t *picture, uint32_t *size) {
  const small_t *s = (const small_t *)picture;
  *size = s->size;
  return s->file;
}

static void byte(int value) {
  if (now.p < now.end) {
    *now.p++ = value;
  } else {
    now.full = true;
  }
}

static void put(uint32_t code) {
  int size = code >> 16;
  now.bits = now.bits << size | (code & 0xFFFF);
  now.count += size;
  while (now.count >= 8) {
    now.count -= 8;
    int one = now.bits >> now.count & 0xFF;
    byte(one);
    if (one == 0xFF) {
      byte(0);
    }
  }
}

static inline int length(int value) {
  return value ? 32 - __builtin_clz(value < 0 ? -value : value) : 0;
}

static inline uint32_t number(int value, int size) {
  return (uint32_t)size << 16 | (uint32_t)((value < 0 ? value - 1 : value) & ((1 << size) - 1));
}

// One way of turning 8 values into waves, by Arai, Agui and Nakajima. The steps contain the rest.
static inline void waves(float *d, int s) {
  float a0 = d[0] + d[7 * s], a7 = d[0] - d[7 * s], a1 = d[s] + d[6 * s], a6 = d[s] - d[6 * s];
  float a2 = d[2 * s] + d[5 * s], a5 = d[2 * s] - d[5 * s], a3 = d[3 * s] + d[4 * s], a4 = d[3 * s] - d[4 * s];
  float b0 = a0 + a3, b3 = a0 - a3, b1 = a1 + a2, b2 = a1 - a2;
  d[0] = b0 + b1;
  d[4 * s] = b0 - b1;
  float c = (b2 + b3) * 0.707106781f;
  d[2 * s] = b3 + c;
  d[6 * s] = b3 - c;
  b0 = a4 + a5;
  b1 = a5 + a6;
  b2 = a6 + a7;
  float e = (b0 - b2) * 0.382683433f, f = 0.541196100f * b0 + e, g = 1.306562965f * b2 + e, h = b1 * 0.707106781f;
  float u = a7 + h, v = a7 - h;
  d[5 * s] = v + f;
  d[3 * s] = v - f;
  d[s] = u + g;
  d[7 * s] = u - g;
}

// Eight times eight values, which lie so far apart in a row.
static void block(const uint8_t *from, int apart, int which) {
  int k = which > 0;
  float d[64];
  for (int y = 0; y < 8; y++) {
    for (int x = 0; x < 8; x++) {
      d[y * 8 + x] = (int)from[y * WIDE * 2 + x * apart] - 128;
    }
    waves(d + y * 8, 1);
  }
  for (int x = 0; x < 8; x++) {
    waves(d + x, 8);
  }
  const float *by = t->by[k];
  // Positive numbers are cut off the right way, so make them that for a moment.
  int one = (int)(d[0] * by[0] + 16384.5f) - 16384;
  int more = one - now.before[which];
  now.before[which] = one;
  int size = length(more);
  put(t->first[k][size]);
  if (size) {
    put(number(more, size));
  }
  int none = 0;
  for (int i = 1; i < 64; i++) {
    int at = slant[i];
    one = (int)(d[at] * by[at] + 16384.5f) - 16384;
    if (one == 0) {
      none++;
      continue;
    }
    while (none > 15) {
      put(t->rest[k][0xF0]);
      none -= 16;
    }
    size = length(one);
    put(t->rest[k][none << 4 | size]);
    put(number(one, size));
    none = 0;
  }
  if (none) {
    put(t->rest[k][0]);
  }
}

static void many(const uint8_t *from, int count) {
  while (count-- > 0) {
    byte(*from++);
  }
}

static void begin(small_t *s) {
  if (changed) {
    set_steps();
    changed = false;
  }
  s->size = 0;
  memset(&now, 0, sizeof now);
  now.p = s->file;
  now.end = s->file + ROOM;
  static const uint8_t start[] = {0xFF, 0xD8, 0xFF, 0xE0, 0, 16, 'J', 'F', 'I', 'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0};
  many(start, sizeof start);
  for (int k = 0; k < 2; k++) {
    many((const uint8_t[]){0xFF, 0xDB, 0, 67, k}, 5);
    for (int i = 0; i < 64; i++) {
      byte(t->step[k][slant[i]]);
    }
  }
  // Two dots side by side share their color.
  static const uint8_t frame[] = {0xFF, 0xC0, 0, 17, 8, HIGH >> 8, HIGH & 255, WIDE >> 8, WIDE & 255, 3, 1, 0x21, 0, 2, 0x11, 1, 3, 0x11, 1};
  many(frame, sizeof frame);
  for (int k = 0; k < 2; k++) {
    many((const uint8_t[]){0xFF, 0xC4, 0, 31, k}, 5);
    many(first_bits[k], 16);
    for (int i = 0; i < 12; i++) {
      byte(i);
    }
    many((const uint8_t[]){0xFF, 0xC4, 0, 181, 16 + k}, 5);
    many(rest_bits[k], 16);
    many(rest_words[k], 162);
  }
  static const uint8_t scan[] = {0xFF, 0xDA, 0, 12, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0};
  many(scan, sizeof scan);
}

// The next 8 rows: brightness, bluer, brightness, redder for each two dots.
static void rows(small_t *s, uint32_t at, const uint8_t *from) {
  for (int x = 0; x < WIDE && !now.full; x += 16) {
    const uint8_t *p = from + x * 2;
    block(p, 2, 0);
    block(p + 16, 2, 0);
    block(p + 1, 4, 1);
    block(p + 3, 4, 2);
  }
  if (at + WIDE * ROWS * 2 < DOTS) {
    return;
  }
  put(7 << 16 | 0x7F);
  byte(0xFF);
  byte(0xD9);
  uint32_t size = now.p - s->file;
  s->size = now.full ? 0 : size;
  // Stay well below the room that there is, and go back to what was asked for when that fits.
  if (now.full || size > ROOM * 9 / 10) {
    coarse = coarse * 5 / 4 < 400 ? coarse * 5 / 4 : 400;
    changed = true;
  } else if (coarse > asked && size < ROOM * 6 / 10) {
    coarse = coarse * 9 / 10 > asked ? coarse * 9 / 10 : asked;
    changed = true;
  }
}

// ---- in the place of two functions ----

struct cam_obj;
// Where pictures begin.
static uint8_t *begins[2];

void *__real_heap_caps_aligned_alloc(size_t to, size_t size, uint32_t kind);
void *__wrap_heap_caps_aligned_alloc(size_t to, size_t size, uint32_t kind) {
  if (!wanted || size != DOTS) {
    return __real_heap_caps_aligned_alloc(to, size, kind);
  }
  small_t *s = __real_heap_caps_aligned_alloc(to, sizeof *s, kind);
  if (s) {
    s->size = 0;
    // There are two at most.
    begins[1] = begins[0];
    begins[0] = (uint8_t *)s;
  }
  return s;
}

size_t __real_ll_cam_memcpy(struct cam_obj *cam, uint8_t *out, const uint8_t *in, size_t size);
size_t __wrap_ll_cam_memcpy(struct cam_obj *cam, uint8_t *out, const uint8_t *in, size_t size) {
  if (!wanted) {
    return __real_ll_cam_memcpy(cam, out, in, size);
  }
  // What came in has twice the size and isn't needed any more, so the dots go right there.
  static uint8_t *picture;
  static uint32_t done;
  size_t n = __real_ll_cam_memcpy(cam, (uint8_t *)in, in, size);
  // It goes on where it was, or begins anew.
  if ((done == 0 || out != picture + done) && (out == begins[0] || out == begins[1])) {
    picture = out;
    done = 0;
  }
  if (!picture || out != picture + done || done + n > DOTS) {
    return n;
  }
  small_t *s = (small_t *)picture;
  if (done == 0) {
    begin(s);
  }
  for (size_t from = 0; from < n;) {
    size_t have = done % sizeof t->rows, some = sizeof t->rows - have;
    some = some < n - from ? some : n - from;
    memcpy(t->rows + have, in + from, some);
    from += some;
    done += some;
    if (have + some == sizeof t->rows) {
      rows(s, done - sizeof t->rows, t->rows);
    }
  }
  if (done == DOTS) {
    // The next one may come to the same place.
    done = 0;
  }
  return n;
}
