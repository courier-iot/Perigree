// What near.peri needs that would take the program itself too long.
#include "doors.h"
#include "mbedtls/chachapoly.h"
#include "mbedtls/pkcs5.h"

// PBKDF2 with SHA-256, for 32 bytes.
void d_stretch(const uint8_t *password, uint32_t size, const uint8_t *salt, uint32_t salt_size, uint32_t rounds, uint8_t *out) {
  mbedtls_pkcs5_pbkdf2_hmac_ext(MBEDTLS_MD_SHA256, password, size, salt, salt_size, rounds, 32, out);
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
