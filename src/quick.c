// The busiest loops of the canvas and the vault. Everything else in Perigree's runtime is written in
// Perigree; these work on four or eight numbers at a time, which its compiler can't do yet.
// tools/quick.sh turns this into quick.x64 and quick.arm, which are what gets packed into
// programs, so a C compiler isn't needed to build or use Perigree. They give
// exactly the same dots as the plain versions they replaced.
typedef unsigned char byte;
typedef unsigned int four;
typedef unsigned long long whole;
typedef long long sign;
typedef unsigned short part8 __attribute__((vector_size(16)));
typedef byte dot16 __attribute__((vector_size(16)));
typedef int int4 __attribute__((vector_size(16)));
#define ever static inline __attribute__((always_inline))

ever four mix(four under, four over, four much) {
  four rest = 256 - much;
  four sides = (((over & 0xFF00FF) * much + (under & 0xFF00FF) * rest) >> 8) & 0xFF00FF;
  four middle = (((over & 0xFF00) * much + (under & 0xFF00) * rest) >> 8) & 0xFF00;
  return 0xFF000000 + sides + middle;
}

#ifdef __aarch64__
#include <arm_neon.h>
ever four narrow(part8 x) { return vget_lane_u32(vreinterpret_u32_u8(vmovn_u16((uint16x8_t)x)), 0); }
ever part8 wide8(const byte *p) { return (part8)vmovl_u8(vld1_u8(p)); }
#else
#include <emmintrin.h>
ever four narrow(part8 x) { return _mm_cvtsi128_si32(_mm_packus_epi16((__m128i)x, (__m128i)x)); }
ever part8 wide8(const byte *p) { return (part8)_mm_unpacklo_epi8(_mm_loadl_epi64((const __m128i *)p), _mm_setzero_si128()); }
#endif

// Dots from a picture along a line, blending the four nearest. Places count 2 to the 24th
// for each dot.
ever void turned(const sign *a) {
  four *p = (four *)a[1];
  four *end = p + a[2];
  const byte *dots = (const byte *)a[3];
  sign step = a[4], u = a[5], v = a[6], right = a[7], down = a[8];
  const part8 turn = {65535, 65535, 65535, 65535, 0, 0, 0, 0}, more = {257, 257, 257, 257, 0, 0, 0, 0};
  for (; p < end; p++) {
    const byte *q = dots + (v >> 24) * step + (u >> 24) * 4;
    part8 i = (part8){0} + (unsigned short)((u >> 16) & 255), k = (part8){0} + (unsigned short)((v >> 16) & 255);
    // 256 - i for the dots on the left, and i for those on the right.
    part8 across = (i ^ turn) + more;
    part8 one = wide8(q) * across, two = wide8(q + step) * across;
    part8 low = __builtin_shuffle(one, two, (part8){0, 1, 2, 3, 8, 9, 10, 11});
    part8 high = __builtin_shuffle(one, two, (part8){4, 5, 6, 7, 12, 13, 14, 15});
    part8 sum = ((low + high) >> 8) * ((k ^ turn) + more);
    sum = (sum + __builtin_shuffle(sum, (part8){4, 5, 6, 7, 0, 1, 2, 3})) >> 8;
    four dot = narrow(sum);
    if (dot >= 0xFF000000) {
      *p = dot;
    } else {
      four s = dot >> 24;
      *p = mix(*p, dot, s + (s >> 7));
    }
    u += right;
    v += down;
  }
}

// Four dots at a time over what is there, each with a strength of its own.
ever void lay(four *p, dot16 over, four m0, four m1, four m2, four m3) {
  dot16 under;
  __builtin_memcpy(&under, p, 16);
  const dot16 none = {0};
#define LOW(x) (part8) __builtin_shuffle(x, none, (dot16){0, 16, 1, 17, 2, 18, 3, 19, 4, 20, 5, 21, 6, 22, 7, 23})
#define HIGH(x) (part8) __builtin_shuffle(x, none, (dot16){8, 24, 9, 25, 10, 26, 11, 27, 12, 28, 13, 29, 14, 30, 15, 31})
  part8 a = {m0, m0, m0, m0, m1, m1, m1, m1}, b = {m2, m2, m2, m2, m3, m3, m3, m3};
  part8 x = (LOW(over) * a + LOW(under) * (256 - a)) >> 8;
  part8 y = (HIGH(over) * b + HIGH(under) * (256 - b)) >> 8;
  dot16 out = __builtin_shuffle((dot16)x, (dot16)y, (dot16){0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30});
  out |= (dot16)(int4){-16777216, -16777216, -16777216, -16777216};
  __builtin_memcpy(p, &out, 16);
}

// A row of soft light.
ever void glow(const sign *a) {
  four *p = (four *)a[1];
  sign n = a[2];
  four color = a[3];
  const whole *table = (const whole *)a[4];
  sign away = a[5], move = a[6], bend = a[7];
  dot16 over = (dot16)(int4){color, color, color, color};
#define NEXT(m) four m = table[away >> 32]; away += move; move += bend;
  for (; n >= 4; n -= 4, p += 4) {
    NEXT(m0) NEXT(m1) NEXT(m2) NEXT(m3)
    lay(p, over, m0, m1, m2, m3);
  }
  for (; n > 0; n--, p++) {
    NEXT(m)
    *p = mix(*p, color, m);
  }
}

// A row with a color for each dot: from a table of 256, with how much it covers next to it.
ever void put(four *p, whole c) {
  four much = c >> 32;
  if (much == 256) *p = (four)c;
  else if (much) *p = mix(*p, (four)c, much);
}
ever void four_colors(four *p, whole c0, whole c1, whole c2, whole c3) {
  lay(p, (dot16)(int4){(four)c0, (four)c1, (four)c2, (four)c3}, c0 >> 32, c1 >> 32, c2 >> 32, c3 >> 32);
}

ever sign held(sign at) {
  at = at < 0 ? 0 : at > 16711680 ? 16711680 : at;
  return at >> 16;
}

ever void straight(const sign *a) {
  four *p = (four *)a[1];
  sign n = a[2];
  const whole *colors = (const whole *)a[3];
  sign at = a[4], step = a[5];
  for (; n >= 4; n -= 4, p += 4, at += step * 4)
    four_colors(p, colors[held(at)], colors[held(at + step)], colors[held(at + step * 2)], colors[held(at + step * 3)]);
  for (; n > 0; n--, p++, at += step) put(p, colors[held(at)]);
}

ever double root(double x) {
#ifdef __aarch64__
  __asm__("fsqrt %d0, %d1" : "=w"(x) : "w"(x));
#else
  __asm__("sqrtsd %1, %0" : "=x"(x) : "x"(x));
#endif
  return x;
}

ever void round_(const sign *a) {
  four *p = (four *)a[1];
  sign n = a[2];
  const whole *colors = (const whole *)a[3];
  double dx, square, scale;
  __builtin_memcpy(&dx, a + 4, 8);
  __builtin_memcpy(&square, a + 5, 8);
  __builtin_memcpy(&scale, a + 6, 8);
#define AT(c) double c##_ = root(dx * dx + square) * scale + 0.5; whole c = colors[(sign)(c##_ > 255.0 ? 255.0 : c##_)]; dx += 1.0;
  for (; n >= 4; n -= 4, p += 4) {
    AT(c0) AT(c1) AT(c2) AT(c3)
    if ((c0 | c1 | c2 | c3) >> 32) four_colors(p, c0, c1, c2, c3);
  }
  for (; n > 0; n--, p++) {
    AT(c)
    put(p, c);
  }
}

// Letters: how much each dot is covered, from 0 to 3840 in two bytes, in one color.
ever void ink(const sign *a) {
  byte *line = (byte *)a[1];
  sign stride = a[2];
  const unsigned short *bits = (const unsigned short *)a[3];
  sign wide = a[4], first = a[5], last = a[6], rows = a[7];
  four color = a[8], much = a[9];
  for (; rows > 0; rows--, line += stride, bits += wide) {
    four *p = (four *)line;
    for (sign i = first; i <= last; i++) {
      four m = bits[i];
      if (m) p[i] = mix(p[i], color, ((m * much) >> 8) / 15);
    }
  }
}

// The slow part of scrypt (RFC 7914) with r = 8, for the vault: fill much memory with blocks of 1 KB that come from
// each other, then mix them in an order that only comes out on the way.
ever four round32(four x, int n) { return x << n | x >> (32 - n); }
ever void salsa(four *b) {
  four x[16];
  for (int i = 0; i < 16; i++) x[i] = b[i];
#define Q(a, b, c, d) x[b] ^= round32(x[a] + x[d], 7); x[c] ^= round32(x[b] + x[a], 9); x[d] ^= round32(x[c] + x[b], 13); x[a] ^= round32(x[d] + x[c], 18);
  for (int i = 0; i < 4; i++) {
    Q(0, 4, 8, 12) Q(5, 9, 13, 1) Q(10, 14, 2, 6) Q(15, 3, 7, 11)
    Q(0, 1, 2, 3) Q(5, 6, 7, 4) Q(10, 11, 8, 9) Q(15, 12, 13, 14)
  }
  for (int i = 0; i < 16; i++) b[i] += x[i];
}
// From one block of 1 KB to the next: the even parts go to the first half and the odd ones to the second.
__attribute__((noinline)) static void next_block(const four *from, four *to) {
  four x[16];
  for (int i = 0; i < 16; i++) x[i] = from[240 + i];
  for (int k = 0; k < 16; k++) {
    for (int i = 0; i < 16; i++) x[i] ^= from[k * 16 + i];
    salsa(x);
    four *q = to + (k / 2 + (k & 1) * 8) * 16;
    for (int i = 0; i < 16; i++) q[i] = x[i];
  }
}
ever void memory_hard(const sign *a) {
  four *x = (four *)a[1], *much = (four *)a[2], *y = (four *)a[4];
  whole count = a[3];
  for (whole n = 0; n < count; n += 2) {
    whole *v = (whole *)(much + n * 256), *p = (whole *)x, *q = (whole *)y;
    for (int i = 0; i < 128; i++) v[i] = p[i];
    next_block(x, y);
    for (int i = 0; i < 128; i++) v[128 + i] = q[i];
    next_block(y, x);
  }
  for (whole n = 0; n < count; n += 2) {
    whole *p = (whole *)x, *q = (whole *)y;
    const whole *v = (const whole *)(much + (p[120] & (count - 1)) * 256);
    for (int i = 0; i < 128; i++) p[i] ^= v[i];
    next_block(x, y);
    v = (const whole *)(much + (q[120] & (count - 1)) * 256);
    for (int i = 0; i < 128; i++) q[i] ^= v[i];
    next_block(y, x);
  }
}

#ifdef __aarch64__
__attribute__((section(".text.first"))) void quick(const sign *a) {
#else
__attribute__((section(".text.first"), ms_abi)) void quick(const sign *a) {
#endif
  if (a[0] == 1) turned(a);
  else if (a[0] == 2) glow(a);
  else if (a[0] == 3) straight(a);
  else if (a[0] == 4) round_(a);
  else if (a[0] == 6) memory_hard(a);
  else ink(a);
}
