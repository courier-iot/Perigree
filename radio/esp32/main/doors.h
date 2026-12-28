// What the Perigree program can ask for. radio/src/main.rs has the same list for the ESP32-C3,
// in the same order, and says more about each. Only add at the end.
#pragma once
#include <stdbool.h>
#include <stdint.h>

void d_join(const uint8_t *name, uint32_t size, const uint8_t *password, uint32_t password_size);
void d_leave(void);
int32_t d_state(void);
uint32_t d_address(void);
int32_t d_strength(void);
int32_t d_socket(uint32_t kind);
void d_close(int32_t at);
int32_t d_connect(int32_t at, uint32_t address, uint32_t port);
int32_t d_listen(int32_t at, uint32_t port);
int32_t d_accept(int32_t at);
int32_t d_send(int32_t at, const uint8_t *p, uint32_t size);
int32_t d_take(int32_t at, uint8_t *p, uint32_t room);
int32_t d_throw(int32_t at, const uint8_t *p, uint32_t size, uint32_t address, uint32_t port);
int32_t d_catch(int32_t at, uint8_t *p, uint32_t room, uint32_t *from);
int32_t d_find(const uint8_t *name, uint32_t size);
uint32_t d_found(void);
void d_stretch(const uint8_t *password, uint32_t size, const uint8_t *salt, uint32_t salt_size, uint32_t rounds, uint8_t *out);
void d_seal(const uint8_t *key, const uint8_t *once, const uint8_t *about, uint32_t about_size, uint8_t *p, uint32_t size);
int32_t d_reveal(const uint8_t *key, const uint8_t *once, const uint8_t *about, uint32_t about_size, uint8_t *p, uint32_t size);
int32_t d_seen(uint32_t which, uint8_t *p, uint32_t room, int32_t *strength);

// A new program without a cable; see renew.c. How far the Perigree program is in its half of the flash.
#define PROGRAM 0x90000
uint32_t renew_begin(void);
int32_t d_renew_open(uint32_t all);
int32_t d_renew_put(const uint8_t *p, uint32_t count);
int32_t d_renew_done(void);
void d_renew_restart(void);
void d_renew_well(void);
uint32_t d_renew_number(void);

// A Wi-Fi of our own. Its state is 0 for none, 1 on the way, 2 open or -3 when that failed.
void d_host(const uint8_t *name, uint32_t size, const uint8_t *password, uint32_t password_size);
int32_t d_hosting(void);
int32_t d_guests(void);

// How many tries it took to get into the Wi-Fi, or were made so far, and why the last four failed, the
// newest first; see radio/src/net.rs.
int32_t d_tries(void);
int32_t d_trouble(uint32_t which);
void one_try(bool first);
void try_failed(int why);

// The camera, only in radio-esp32-camera.bin; see eye.c.
int32_t d_eye_open(void);
void d_eye_close(void);
void d_eye_new(void);
int32_t d_eye_look(void);
int32_t d_eye_part(uint32_t at, uint8_t *p, uint32_t count);
void d_eye_set(uint32_t what, int32_t value);
void d_eye_wire(uint32_t which, int32_t pin);
// Whether there is so little light that only the night setting helps. It knows that while it sees to the light.
int32_t d_eye_dark(void);

// Not asked for (0), on the way (1), and there (2). Less than 0 is why it failed: -1 no such
// Wi-Fi, -2 the password, -3 something else.
extern volatile int32_t state;
// What the program wants. The number changes each time.
typedef struct {
  bool on;
  char name[33], password[65];
  uint32_t number;
} wish_t;
wish_t wished(void);
// The same for our own.
wish_t hosted(void);
extern volatile int32_t hosting, guests;
// Its address, 10.77.77.1, which home networks seldom have. wifi.peri has the same.
#define OWN_ADDRESS 0x0A4D4D01u

void net_begin(void);
void net_lost(void);
void air_begin(void);
