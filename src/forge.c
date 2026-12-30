// Fast math on fields of numbers, for x86-64 and ARM64. Everything is added up in the same order whatever the
// processor has, so the results are the same to the last bit everywhere. That is why nothing here uses the
// instructions that multiply and add in one go.
// tools/forge.sh turns this into forge.x64 and forge.arm, which are what gets packed into
// programs. The only way in is forge(a): a[0] says what to do, and the rest are its values.
typedef long long sign;
typedef unsigned long long size;
typedef unsigned char byte;
typedef unsigned short two;
typedef unsigned int four;
typedef float v8 __attribute__((vector_size(32)));
typedef float v8u __attribute__((vector_size(32), aligned(4)));
typedef int i8v __attribute__((vector_size(32)));
typedef double d4 __attribute__((vector_size(32)));
#define IN static inline __attribute__((always_inline))

enum { F32, F16, BF16, I8, U8, U16, I32, F64 };

IN v8 get(const float *p) { return *(const v8u *)p; }
IN void put(float *p, v8 v) { *(v8u *)p = v; }
IN v8 all(float x) { return (v8){x, x, x, x, x, x, x, x}; }
IN float as_float(four n) { union { four n; float f; } u = {n}; return u.f; }
IN four as_four(float f) { union { float f; four n; } u = {f}; return u.n; }
IN double as_double(size n) { union { size n; double f; } u = {n}; return u.f; }
IN size as_size(double f) { union { double f; size n; } u = {f}; return u.n; }

// ---- small numbers ----

IN float half(four h) {
  four s = (h & 0x8000) << 16, e = h >> 10 & 31, m = h & 1023;
  if (e == 31) return as_float(s | 0x7F800000 | m << 13);
  if (e) return as_float(s | (e + 112) << 23 | m << 13);
  float x = (float)(int)m * 5.9604644775390625e-08f;
  return as_float(s | as_four(x));
}

// To the nearest, and to the even one of two that are as near.
IN four to_half(float f) {
  four n = as_four(f), s = n >> 16 & 0x8000, a = n & 0x7FFFFFFF;
  if (a > 0x7F800000) return s | 0x7E00;
  if (a >= 0x477FF000) return s | 0x7C00;
  if (a < 0x38800000) {
    // Adding 0.5 lets the processor do the rounding.
    return s | (as_four(as_float(a) + 0.5f) - 0x3F000000);
  }
  four m = a - 0x38000000;
  four r = m >> 13, rest = m & 0x1FFF;
  return s | (r + (rest > 0x1000 || (rest == 0x1000 && (r & 1))));
}

IN float brain(four h) { return as_float(h << 16); }
IN four to_brain(float f) {
  four n = as_four(f);
  if ((n & 0x7FFFFFFF) > 0x7F800000) return n >> 16 | 0x40;
  four r = n >> 16, rest = n & 0xFFFF;
  return r + (rest > 0x8000 || (rest == 0x8000 && (r & 1)));
}

IN double one(const byte *p, sign kind, sign i) {
  switch (kind) {
    case F32: return ((const float *)p)[i];
    case F16: return half(((const two *)p)[i]);
    case BF16: return brain(((const two *)p)[i]);
    case I8: return ((const signed char *)p)[i];
    case U8: return p[i];
    case U16: return ((const two *)p)[i];
    case I32: return ((const int *)p)[i];
    default: return ((const double *)p)[i];
  }
}

// What doesn't fit becomes the nearest that does.
IN sign inside(double x, sign least, sign most) {
  if (!(x > (double)least)) return x != x ? 0 : least;
  if (x > (double)most) return most;
  return (sign)x;
}

IN void set(byte *p, sign kind, sign i, double x) {
  switch (kind) {
    case F32: ((float *)p)[i] = (float)x; break;
    case F16: ((two *)p)[i] = to_half((float)x); break;
    case BF16: ((two *)p)[i] = to_brain((float)x); break;
    case I8: ((signed char *)p)[i] = inside(x, -128, 127); break;
    case U8: p[i] = inside(x, 0, 255); break;
    case U16: ((two *)p)[i] = inside(x, 0, 65535); break;
    case I32: ((int *)p)[i] = inside(x, -2147483648LL, 2147483647); break;
    default: ((double *)p)[i] = x;
  }
}

// ---- eight at a time, whatever they are stored as ----

IN v8 half8(const two *p) {
#if defined(__aarch64__)
  typedef __fp16 h4 __attribute__((vector_size(8), aligned(2)));
  typedef float f4 __attribute__((vector_size(16)));
  union { f4 h[2]; v8 v; } u;
  u.h[0] = __builtin_convertvector(*(const h4 *)p, f4);
  u.h[1] = __builtin_convertvector(*(const h4 *)(p + 4), f4);
  return u.v;
#else
  // Shift into place, and let a multiplication mend the exponent. Endless and undefined numbers get their own.
  typedef two t8 __attribute__((vector_size(16), aligned(2)));
  i8v h = __builtin_convertvector(*(const t8 *)p, i8v);
  i8v s = (h & 0x8000) << 16, m = (h & 0x7FFF) << 13;
  v8 x = (v8)m * all(as_float(0x77800000));
  i8v big = (h & 0x7C00) == 0x7C00;
  return (v8)(s | (big & (m | 0x7F800000)) | (~big & (i8v)x));
#endif
}
IN v8 brain8(const two *p) {
  typedef two t8 __attribute__((vector_size(16), aligned(2)));
  return (v8)(__builtin_convertvector(*(const t8 *)p, i8v) << 16);
}
IN v8 load8(const byte *p, sign kind, sign i) {
  if (kind == F16) return half8((const two *)p + i);
  if (kind == BF16) return brain8((const two *)p + i);
  return get((const float *)p + i);
}
IN v8 bytes8(const signed char *p) {
  typedef signed char c8 __attribute__((vector_size(8), aligned(1)));
  return __builtin_convertvector(__builtin_convertvector(*(const c8 *)p, i8v), v8);
}

// Always in this order.
IN float sum(v8 a, v8 b, v8 c, v8 d) {
  v8 v = (a + b) + (c + d);
  return ((v[0] + v[4]) + (v[2] + v[6])) + ((v[1] + v[5]) + (v[3] + v[7]));
}

IN float dot(const byte *w, sign kind, const float *x, sign n) {
  v8 a = all(0), b = a, c = a, d = a;
  sign i = 0;
  for (; i + 32 <= n; i += 32) {
    a += load8(w, kind, i) * get(x + i);
    b += load8(w, kind, i + 8) * get(x + i + 8);
    c += load8(w, kind, i + 16) * get(x + i + 16);
    d += load8(w, kind, i + 24) * get(x + i + 24);
  }
  float rest = 0;
  for (; i < n; i++) rest += (float)one(w, kind, i) * x[i];
  return sum(a, b, c, d) + rest;
}

// Pieces of 32 numbers with one scale: 8 bits (34 bytes) or 4 bits (18 bytes), laid out as in GGUF's Q8_0 and Q4_0.
IN float dot8(const byte *w, const float *x, sign n) {
  v8 a = all(0), b = a, c = a, d = a;
  for (sign i = 0; i < n; i += 32, w += 34) {
    v8 s = all(half(*(const two *)w));
    const signed char *q = (const signed char *)w + 2;
    a += s * (bytes8(q) * get(x + i));
    b += s * (bytes8(q + 8) * get(x + i + 8));
    c += s * (bytes8(q + 16) * get(x + i + 16));
    d += s * (bytes8(q + 24) * get(x + i + 24));
  }
  return sum(a, b, c, d);
}
IN float dot4(const byte *w, const float *x, sign n) {
  v8 a = all(0), b = a, c = a, d = a;
  for (sign i = 0; i < n; i += 32, w += 18) {
    typedef byte b8 __attribute__((vector_size(8), aligned(1)));
    v8 s = all(half(*(const two *)w));
    i8v p = __builtin_convertvector(*(const b8 *)(w + 2), i8v), q = __builtin_convertvector(*(const b8 *)(w + 10), i8v);
    a += s * (__builtin_convertvector((p & 15) - 8, v8) * get(x + i));
    b += s * (__builtin_convertvector((q & 15) - 8, v8) * get(x + i + 8));
    c += s * (__builtin_convertvector((p >> 4) - 8, v8) * get(x + i + 16));
    d += s * (__builtin_convertvector((q >> 4) - 8, v8) * get(x + i + 24));
  }
  return sum(a, b, c, d);
}

// ---- e to the power of x, and what follows from it ----

IN v8 exp8(v8 x) {
  i8v low = x < -87.3f, high = x > 88.7f, odd = x != x;
  v8 y = (v8)((~(low | high | odd)) & (i8v)x);
  v8 t = y * all(1.44269504088896341f);
  i8v n = __builtin_convertvector(t + (v8)((i8v)all(0.5f) | ((i8v)t & (int)0x80000000)), i8v);
  v8 k = __builtin_convertvector(n, v8);
  v8 r = (y - k * all(0.693359375f)) - k * all(-2.12194440e-4f);
  v8 p = all(1.9875691500e-4f);
  p = p * r + all(1.3981999507e-3f);
  p = p * r + all(8.3334519073e-3f);
  p = p * r + all(4.1665795894e-2f);
  p = p * r + all(1.6666665459e-1f);
  p = p * r + all(5.0000001201e-1f);
  p = (p * (r * r) + r) + all(1.0f);
  // In two steps, because 2 to the power of 128 is too much for one.
  i8v h = n >> 1;
  p = p * (v8)((h + 127) << 23) * (v8)((n - h + 127) << 23);
  i8v fine = ~(low | high | odd);
  return (v8)((fine & (i8v)p) | (high & 0x7F800000) | (odd & (i8v)x));
}
IN v8 silu8(v8 x) { return x / (all(1.0f) + exp8(-x)); }
IN v8 gelu8(v8 x) {
  v8 y = all(0.7978845608028654f) * (x + all(0.044715f) * (x * x * x));
  v8 t = all(1.0f) - all(2.0f) / (all(1.0f) + exp8(y + y));
  return all(0.5f) * x * (all(1.0f) + t);
}

// The rest that doesn't fill eight goes through the same steps, with zeros behind it.
#define EACH(n, value)                                                     \
  sign i = 0;                                                              \
  for (; i + 8 <= (n); i += 8) {                                           \
    v8 X = get(x + i), Y = y ? get(y + i) : all(0);                        \
    (void)Y;                                                               \
    put(o + i, value);                                                     \
  }                                                                        \
  if (i < (n)) {                                                           \
    float s1[8] = {0}, s2[8] = {0}, t[8];                                  \
    for (sign j = i; j < (n); j++) { s1[j - i] = x[j]; if (y) s2[j - i] = y[j]; } \
    v8 X = get(s1), Y = get(s2);                                           \
    (void)Y;                                                               \
    put(t, value);                                                         \
    for (sign j = i; j < (n); j++) o[j] = t[j - i];                        \
  }

// ln(x) for double: only the basic steps, so it is the same everywhere.
IN double ln(double x) {
  if (!(x > 0)) return x == 0 ? -as_double(0x7FF0000000000000) : as_double(0x7FF8000000000000);
  size n = as_size(x);
  if (n >= 0x7FF0000000000000) return x;
  sign e = 0;
  if (n < 0x0010000000000000) { x *= 18014398509481984.0; n = as_size(x); e = -54; }
  e += (sign)(n >> 52) - 1023;
  double m = as_double((n & 0xFFFFFFFFFFFFF) | 0x3FF0000000000000);
  if (m > 1.4142135623730951) { m *= 0.5; e++; }
  double f = (m - 1) / (m + 1), s = f * f, p = 0;
  for (int k = 27; k >= 3; k -= 2) p = (p + 1.0 / k) * s;
  return (double)e * 1.90821492927058770002e-10 + (2 * f * p + 2 * f) + (double)e * 6.93147180369123816490e-01;
}

IN double power_e(double x) {
  if (x > 709) return as_double(0x7FF0000000000000);
  if (x < -745) return 0;
  double t = x * 1.4426950408889634;
  sign n = (sign)(t + (t < 0 ? -0.5 : 0.5));
  double r = (x - (double)n * 6.93147180369123816490e-01) - (double)n * 1.90821492927058770002e-10, p = 1;
  for (int k = 14; k >= 1; k--) p = 1 + p * r / k;
  sign h = n / 2;
  return p * as_double((size)(h + 1023) << 52) * as_double((size)(n - h + 1023) << 52);
}

// Sine and cosine, for angles up to many millions.
IN void waves(double x, double *s, double *c) {
  double t = x * 0.63661977236758134308;
  sign n = (sign)(t + (t < 0 ? -0.5 : 0.5));
  double k = (double)n;
  double r = ((x - k * 1.57079632673412561417e+00) - k * 6.07710050630396597660e-11) - k * 2.02226624879595063154e-21, q = r * r;
  double a = 1, b = 1;
  for (int i = 20; i >= 2; i -= 2) { a = 1 - a * q / (i * (i + 1)); b = 1 - b * q / (i * (i - 1)); }
  a *= r;
  int g = (int)(n & 3);
  *s = g == 0 ? a : g == 1 ? b : g == 2 ? -a : -b;
  *c = g == 0 ? b : g == 1 ? -a : g == 2 ? -b : a;
}

// ---- the work ----

IN void matmul(float *o, const float *a, const float *b, sign rows, sign mid, sign cols, float *room) {
  for (sign i = 0; i < rows * cols; i++) o[i] = 0;
  // Pieces that fit the caches: 256 of the middle at a time, and columns in packs of 16.
  for (sign k0 = 0; k0 < mid; k0 += 256) {
    sign km = mid - k0 < 256 ? mid - k0 : 256;
    for (sign j = 0; j < cols; j += 16) {
      sign jm = cols - j < 16 ? cols - j : 16;
      for (sign k = 0; k < km; k++)
        for (sign n = 0; n < 16; n++) room[k * 16 + n] = n < jm ? b[(k0 + k) * cols + j + n] : 0;
      for (sign i = 0; i < rows; i += 4) {
        sign im = rows - i < 4 ? rows - i : 4;
        v8 c[4][2];
        for (sign r = 0; r < 4; r++) {
          float t[16] = {0};
          if (r < im) for (sign n = 0; n < jm; n++) t[n] = o[(i + r) * cols + j + n];
          c[r][0] = get(t); c[r][1] = get(t + 8);
        }
        v8 c00 = c[0][0], c01 = c[0][1], c10 = c[1][0], c11 = c[1][1], c20 = c[2][0], c21 = c[2][1], c30 = c[3][0], c31 = c[3][1];
        const float *a0 = a + i * mid + k0, *a1 = im > 1 ? a0 + mid : a0, *a2 = im > 2 ? a0 + 2 * mid : a0, *a3 = im > 3 ? a0 + 3 * mid : a0;
        for (sign k = 0; k < km; k++) {
          v8 l = get(room + k * 16), h = get(room + k * 16 + 8);
          v8 f = all(a0[k]); c00 += f * l; c01 += f * h;
          f = all(a1[k]); c10 += f * l; c11 += f * h;
          f = all(a2[k]); c20 += f * l; c21 += f * h;
          f = all(a3[k]); c30 += f * l; c31 += f * h;
        }
        c[0][0] = c00; c[0][1] = c01; c[1][0] = c10; c[1][1] = c11; c[2][0] = c20; c[2][1] = c21; c[3][0] = c30; c[3][1] = c31;
        for (sign r = 0; r < im; r++) {
          float t[16];
          put(t, c[r][0]); put(t + 8, c[r][1]);
          for (sign n = 0; n < jm; n++) o[(i + r) * cols + j + n] = t[n];
        }
      }
    }
  }
}

IN float largest(const float *x, sign n) {
  float m = -as_float(0x7F800000);
  for (sign i = 0; i < n; i++) if (x[i] > m) m = x[i];
  return m;
}

IN void softmax(float *o, const float *x, sign n) {
  float m = largest(x, n);
  const float *y = 0;
#define SOFT exp8(X - all(m))
  { EACH(n, SOFT) }
  v8 a = all(0);
  sign i = 0;
  for (; i + 8 <= n; i += 8) a += get(o + i);
  float rest = 0;
  for (; i < n; i++) rest += o[i];
  float s = 1.0f / (sum(a, all(0), all(0), all(0)) + rest);
  for (i = 0; i < n; i++) o[i] *= s;
}

IN float root(float x) { return __builtin_sqrtf(x); }

IN void norm(float *o, const float *x, const float *w, sign rows, sign n, float eps) {
  for (sign r = 0; r < rows; r++, x += n, o += n) {
    float s = 1.0f / root(dot((const byte *)x, F32, x, n) / (float)n + eps);
    for (sign i = 0; i < n; i++) o[i] = x[i] * s * w[i];
  }
}

// Turn pairs of numbers by the angles for each place. 'beside' says whether a pair is next to each other or half a head apart.
IN void turn(float *o, const float *x, const float *angles, sign rows, sign heads, sign width, sign beside) {
  sign h = width / 2;
  for (sign r = 0; r < rows; r++) {
    const float *c = angles + r * width, *s = c + h;
    for (sign n = 0; n < heads; n++, x += width, o += width) {
      for (sign i = 0; i < h; i++) {
        sign p = beside ? 2 * i : i, q = beside ? 2 * i + 1 : i + h;
        float a = x[p], b = x[q];
        o[p] = a * c[i] - b * s[i];
        o[q] = a * s[i] + b * c[i];
      }
    }
  }
}

// Each place looks at itself and all before it. 'before' is how many places the keys have before the first of these.
IN void attend(float *o, const float *q, const float *k, const float *v, sign rows, sign heads, sign groups, sign width, sign before, float *room) {
  float s = 1.0f / root((float)width);
  sign each = heads / groups, wide = groups * width;
  for (sign r = 0; r < rows; r++) {
    sign seen = before + r + 1;
    for (sign h = 0; h < heads; h++, q += width, o += width) {
      sign g = h / each * width;
      for (sign t = 0; t < seen; t++) room[t] = dot((const byte *)(k + t * wide + g), F32, q, width) * s;
      softmax(room, room, seen);
      for (sign i = 0; i < width; i++) o[i] = 0;
      for (sign t = 0; t < seen; t++) {
        const float *y = v + t * wide + g;
        v8 f = all(room[t]);
        sign i = 0;
        for (; i + 8 <= width; i += 8) put(o + i, get(o + i) + f * get(y + i));
        for (; i < width; i++) o[i] += room[t] * y[i];
      }
    }
  }
}

IN void pack8(byte *o, const float *x, sign n) {
  for (sign i = 0; i < n; i += 32, o += 34) {
    float m = 0;
    for (int j = 0; j < 32; j++) { float a = __builtin_fabsf(x[i + j]); if (a > m) m = a; }
    four h = to_half(m / 127.0f);
    *(two *)o = h;
    float f = half(h);
    for (int j = 0; j < 32; j++) {
      float y = f > 0 ? x[i + j] / f : 0;
      int k = (int)(y + (y < 0 ? -0.5f : 0.5f));
      ((signed char *)o)[2 + j] = k > 127 ? 127 : k < -127 ? -127 : k;
    }
  }
}
IN void pack4(byte *o, const float *x, sign n) {
  for (sign i = 0; i < n; i += 32, o += 18) {
    // The largest one, with its sign, becomes -8.
    float m = 0, top = 0;
    for (int j = 0; j < 32; j++) { float a = __builtin_fabsf(x[i + j]); if (a > m) { m = a; top = x[i + j]; } }
    four h = top == 0 ? 0 : to_half(top / -8.0f);
    *(two *)o = h;
    float f = half(h);
    for (int j = 0; j < 16; j++) {
      int q[2];
      for (int b = 0; b < 2; b++) {
        float y = f != 0 ? x[i + j + b * 16] / f : 0;
        int k = (int)(y + 8.5f);
        q[b] = k > 15 ? 15 : k < 0 ? 0 : k;
      }
      o[2 + j] = q[0] | q[1] << 4;
    }
  }
}

// Which one to take: the likeliest few, together no more than a share, one of them by chance.
IN sign choose(const float *x, sign n, float heat, sign top, float share, double chance, float *p, int *at) {
  if (!(heat > 0)) {
    sign b = 0;
    for (sign i = 1; i < n; i++) if (x[i] > x[b]) b = i;
    return b;
  }
  for (sign i = 0; i < n; i++) p[i] = x[i] / heat;
  softmax(p, p, n);
  // A heap with the likeliest on top; of two as likely, the first.
  #define BEFORE(a, b) (p[a] > p[b] || (p[a] == p[b] && (a) < (b)))
  for (sign i = 0; i < n; i++) at[i] = (int)i;
  for (sign s = n / 2 - 1; s >= -n; s--) {
    sign end = n, i = s;
    if (s < 0) break;
    int e = at[i];
    for (;;) { sign c = 2 * i + 1; if (c >= end) break; if (c + 1 < end && BEFORE(at[c + 1], at[c])) c++; if (!BEFORE(at[c], e)) break; at[i] = at[c]; i = c; }
    at[i] = e;
  }
  if (top <= 0 || top > n) top = n;
  double total = 0;
  sign end = n, many = 0;
  while (many < top) {
    int best = at[0], e = at[--end];
    total += p[best];
    many++;
    sign i = 0;
    for (;;) { sign c = 2 * i + 1; if (c >= end) break; if (c + 1 < end && BEFORE(at[c + 1], at[c])) c++; if (!BEFORE(at[c], e)) break; at[i] = at[c]; i = c; }
    if (end > 0) at[i] = e;
    at[end] = best;
    if (end == 0 || (share < 1 && total >= share)) break;
  }
  double left = chance * total;
  for (sign i = 0; i < many; i++) {
    left -= p[at[n - 1 - i]];
    if (left < 0) return at[n - 1 - i];
  }
  return at[n - many];
}

IN void work(const sign *a) {
  float *o = (float *)a[1];
  const float *x = (const float *)a[2], *y = (const float *)a[3];
  sign n = a[4], rows = a[5];
  switch (a[0]) {
    case 1: { // from one kind to another: to, from, -, count, kind of to, kind of from
      byte *t = (byte *)o; const byte *f = (const byte *)x;
      sign i = 0;
      if (a[5] == F32 && (a[6] == F16 || a[6] == BF16)) for (; i + 8 <= n; i += 8) put(o + i, load8(f, a[6], i));
      for (; i < n; i++) set(t, a[5], i, one(f, a[6], i));
      break;
    }
    case 2: *(float *)a[1] = dot((const byte *)x, a[6], y, n); break;
#define ADD X + Y
#define MUL X * Y
#define SCALED X + Y * all(f)
#define SCALE X * all(f)
#define SILU silu8(X)
#define GELU gelu8(X)
#define EXP exp8(X)
    case 3: { EACH(n, ADD) break; }
    case 4: { EACH(n, MUL) break; }
    case 5: { float f = (float)as_double(a[5]); EACH(n, SCALED) break; }
    case 6: { float f = (float)as_double(a[5]); y = 0; EACH(n, SCALE) break; }
    case 7: { y = 0; EACH(n, SILU) break; }
    case 8: { y = 0; EACH(n, GELU) break; }
    case 9: { y = 0; EACH(n, EXP) break; }
    case 10: for (sign r = 0; r < rows; r++) softmax(o + r * n, x + r * n, n); break;
    case 11: // rows of x (y) times weights (x): each number is one row of weights times one row of x
      for (sign i = 0; i < a[7]; i++)
        for (sign r = 0; r < rows; r++) {
          const byte *w = (const byte *)x;
          const float *z = y + i * n;
          float s;
          if (a[6] == 100) s = dot8(w + r * (n / 32 * 34), z, n);
          else if (a[6] == 101) s = dot4(w + r * (n / 32 * 18), z, n);
          else if (a[6] == F32) s = dot(w + r * n * 4, F32, z, n);
          else if (a[6] == F16) s = dot(w + r * n * 2, F16, z, n);
          else s = dot(w + r * n * 2, BF16, z, n);
          o[i * rows + r] = s;
        }
      break;
    case 12: matmul(o, x, y, rows, n, a[6], (float *)a[7]); break;
    case 13: norm(o, x, y, rows, n, (float)as_double(a[6])); break;
    case 14: turn(o, x, y, rows, a[6], n, a[7]); break;
    case 15: attend(o, x, y, (const float *)a[8], rows, a[6], a[7], n, a[9], (float *)a[10]); break;
    case 16: pack8((byte *)o, x, n); break;
    case 17: pack4((byte *)o, x, n); break;
    case 18: *(sign *)a[1] = choose(x, n, (float)as_double(a[5]), a[6], (float)as_double(a[7]), as_double(a[8]), (float *)a[9], (int *)a[10]); break;
    case 19: { // how surprising each token was: ln of its share, less than 0
      const byte *t = (const byte *)y;
      double all_ = 0;
      for (sign r = 0; r < rows; r++) {
        const float *z = x + r * n;
        float m = largest(z, n);
        double s = 0;
        for (sign i = 0; i < n; i += 8) {
          float p[8] = {0};
          for (sign j = i; j < n && j < i + 8; j++) p[j - i] = z[j];
          put(p, exp8(get(p) - all(m)));
          for (sign j = i; j < n && j < i + 8; j++) s += p[j - i];
        }
        sign k = (sign)one(t, a[6], r);
        all_ += (double)z[k] - (double)m - ln(s);
      }
      *(double *)a[1] = all_;
      break;
    }
    case 20: // unpack 8 or 4 bits
      for (sign i = 0; i < n; i++) {
        const byte *w = (const byte *)x + i / 32 * (a[5] == 100 ? 34 : 18);
        int j = i % 32;
        int q = a[5] == 100 ? ((const signed char *)w)[2 + j] : (w[2 + j % 16] >> (j < 16 ? 0 : 4) & 15) - 8;
        o[i] = half(*(const two *)w) * (float)q;
      }
      break;
    case 21: { sign b = 0; for (sign i = 1; i < n; i++) if (x[i] > x[b]) b = i; *(sign *)a[1] = b; break; }
    case 24: { // for each place: the cosines of its angles, then the sines
      double b = ln(as_double(a[7]));
      sign h = n / 2;
      for (sign i = 0; i < h; i++) {
        double f = power_e(-b * (double)(2 * i) / (double)n);
        for (sign r = 0; r < rows; r++) {
          double s, c;
          waves((double)(a[6] + r) * f, &s, &c);
          o[r * n + i] = (float)c;
          o[r * n + h + i] = (float)s;
        }
      }
      break;
    }
    case 22: { double t = one((const byte *)x, a[6], n); *(double *)a[1] = t; break; }
    case 23: set((byte *)x, a[6], n, as_double(a[5])); break;
  }
}

// For x86-64 this file is compiled twice: once more with WIDE, for processors that work on eight numbers at once.
#if defined(WIDE)
void wide(const sign *a) { work(a); }
#elif defined(__x86_64__)
void wide(const sign *a);

// Whether the processor and the system can do that.
static __attribute__((noinline)) sign can(void) {
  four a = 1, b, c = 0, d;
  __asm__ volatile("cpuid" : "+a"(a), "=b"(b), "+c"(c), "=d"(d));
  if ((c >> 27 & 3) != 3) return 0;
  four l, h;
  __asm__ volatile("xgetbv" : "=a"(l), "=d"(h) : "c"(0));
  if ((l & 6) != 6) return 0;
  a = 7; c = 0;
  __asm__ volatile("cpuid" : "+a"(a), "=b"(b), "+c"(c), "=d"(d));
  return b >> 5 & 1;
}
static __attribute__((noinline)) void narrow(const sign *a) { work(a); }

__attribute__((section(".text.first"), ms_abi)) void forge(const sign *a) {
  if (a[0] == 0) *(sign *)a[1] = 1 + can();
  else if (a[15] == 2) wide(a);
  else narrow(a);
}
#else
__attribute__((section(".text.first"))) void forge(const sign *a) {
  if (a[0] == 0) *(sign *)a[1] = 1;
  else work(a);
}
#endif
