// What near.peri needs that would take the program itself too long.
#include <string.h>
#include "doors.h"
#include "hal/sha_ll.h"
#include "sha/sha_parallel_engine.h"
#include "mbedtls/chachapoly.h"
#include "mbedtls/pkcs5.h"
#include "mbedtls/sha256.h"

typedef struct {
  uint32_t w[16];
} block_t;

static const uint32_t K[64] = {
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
  0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
  0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
  0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
  0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
  0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
};

#define TURN(x, n) ((x) >> (n) | (x) << (32 - (n)))

// SHA-256 of two blocks, by the program.
static void two_slow(const block_t *one, const block_t *two, uint32_t *out) {
  uint32_t h[8] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
  for (int n = 0; n < 2; n++) {
    uint32_t w[64], s[8];
    memcpy(w, n ? two : one, 64);
    memcpy(s, h, 32);
    for (int i = 16; i < 64; i++) {
      uint32_t a = w[i - 15], b = w[i - 2];
      w[i] = w[i - 16] + (TURN(a, 7) ^ TURN(a, 18) ^ a >> 3) + w[i - 7] + (TURN(b, 17) ^ TURN(b, 19) ^ b >> 10);
    }
    for (int i = 0; i < 64; i++) {
      uint32_t e = s[4], a = s[0];
      uint32_t x = s[7] + (TURN(e, 6) ^ TURN(e, 11) ^ TURN(e, 25)) + ((e & s[5]) ^ (~e & s[6])) + K[i] + w[i];
      uint32_t y = (TURN(a, 2) ^ TURN(a, 13) ^ TURN(a, 22)) + ((a & s[1]) ^ (a & s[2]) ^ (s[1] & s[2]));
      memmove(s + 1, s, 28);
      s[4] += x;
      s[0] = x + y;
    }
    for (int i = 0; i < 8; i++) {
      h[i] += s[i];
    }
  }
  memcpy(out, h, 32);
}

static inline void put(const block_t *b) {
  volatile uint32_t *text = (volatile uint32_t *)SHA_TEXT_BASE;
  for (int i = 0; i < 16; i++) {
    text[i] = b->w[i];
  }
}

// The same by the chip's own part for it, which is much faster.
static void two_chip(const block_t *one, const block_t *two, uint32_t *out) {
  put(one);
  sha_ll_start_block(SHA2_256);
  while (sha_ll_busy()) {
  }
  put(two);
  sha_ll_continue_block(SHA2_256);
  while (sha_ll_busy()) {
  }
  sha_ll_load(SHA2_256);
  while (sha_ll_busy()) {
  }
  sha_ll_read_digest(SHA2_256, out, 8);
}

typedef void two_t(const block_t *, const block_t *, uint32_t *);

// PBKDF2 with SHA-256, for 32 bytes. Each round is the SHA-256 of two blocks, twice.
void d_stretch(const uint8_t *password, uint32_t size, const uint8_t *salt, uint32_t salt_size, uint32_t rounds, uint8_t *out) {
  uint8_t key[64] = {0}, first[32];
  // The first round is the only one that depends on how long the salt is.
  mbedtls_pkcs5_pbkdf2_hmac_ext(MBEDTLS_MD_SHA256, password, size, salt, salt_size, 1, 32, first);
  if (size > 64) {
    mbedtls_sha256(password, size, key, 0);
  } else {
    memcpy(key, password, size);
  }
  block_t inner, outer, text = {{0}};
  uint32_t sum[8];
  for (int i = 0; i < 16; i++) {
    uint32_t w;
    memcpy(&w, key + i * 4, 4);
    w = __builtin_bswap32(w);
    inner.w[i] = w ^ 0x36363636;
    outer.w[i] = w ^ 0x5C5C5C5C;
  }
  for (int i = 0; i < 8; i++) {
    memcpy(&text.w[i], first + i * 4, 4);
    sum[i] = text.w[i] = __builtin_bswap32(text.w[i]);
  }
  text.w[8] = 1u << 31;
  text.w[15] = 96 * 8;
  // Only trust the chip's part if it says the same as we do.
  uint32_t a[8], b[8];
  esp_sha_lock_engine(SHA2_256);
  two_chip(&inner, &text, a);
  esp_sha_unlock_engine(SHA2_256);
  two_slow(&inner, &text, b);
  two_t *two = memcmp(a, b, 32) ? two_slow : two_chip;
  uint32_t left = rounds - 1;
  while (left) {
    // Others need the chip's part in between, such as the radio.
    uint32_t now = left < 1000 ? left : 1000;
    left -= now;
    esp_sha_lock_engine(SHA2_256);
    while (now--) {
      two(&inner, &text, text.w);
      two(&outer, &text, text.w);
      for (int i = 0; i < 8; i++) {
        sum[i] ^= text.w[i];
      }
    }
    esp_sha_unlock_engine(SHA2_256);
  }
  for (int i = 0; i < 8; i++) {
    uint32_t w = __builtin_bswap32(sum[i]);
    memcpy(out + i * 4, &w, 4);
  }
}

// Lock a text in its place, and put 16 bytes after it that prove it.
void d_seal(const uint8_t *key, const uint8_t *once, const uint8_t *about, uint32_t about_size, uint8_t *p, uint32_t size) {
  mbedtls_chachapoly_context c;
  mbedtls_chachapoly_init(&c);
  mbedtls_chachapoly_setkey(&c, key);
  mbedtls_chachapoly_encrypt_and_tag(&c, size, once, about, about_size, p, p, p + size);
  mbedtls_chachapoly_free(&c);
}

int32_t d_reveal(const uint8_t *key, const uint8_t *once, const uint8_t *about, uint32_t about_size, uint8_t *p, uint32_t size) {
  mbedtls_chachapoly_context c;
  mbedtls_chachapoly_init(&c);
  mbedtls_chachapoly_setkey(&c, key);
  int problem = mbedtls_chachapoly_auth_decrypt(&c, size, once, about, about_size, p + size, p, p);
  mbedtls_chachapoly_free(&c);
  return problem == 0;
}
