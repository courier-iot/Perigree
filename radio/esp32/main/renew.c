// A new program over Wi-Fi or from a card, without a cable.
//
// The flash has two halves for programs. The one that runs stays as it is, and a new one goes to the
// other half. Only when all of it is there and correct does a small record say that the chip starts
// from there. If the new one doesn't say that it is well, because it stops or can't be reached, the
// record is erased, and the chip starts the old one again. radio/src/renew.rs does the same for the
// ESP32-C3.
//
// The records are Espressif's: two places of 4 KB with a number that grows, which also says which half,
// and a sum. Of the 20 bytes between, which are ours, one word becomes 0 with each start and the
// fourth when all is well. The flash can do that without being erased first.
#include <string.h>
#include "doors.h"
#include "esp_flash.h"
#include "esp_ota_ops.h"
#include "esp_rom_crc.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "soc/rtc_cntl_reg.h"

#define RECORDS 0x9000
#define HALF_A 0x10000
#define HALF 0x190000
#define PIECE 4096
#define STARTS 3
// The fifth of our words, when the record is one of ours. The chip's first program makes one itself,
// and that has nothing to go back to.
#define OURS 0x57454E50
// A new program has this long to be reachable, in seconds.
#if CONFIG_PRETEND
#define PATIENCE 40
#else
#define PATIENCE 240
#endif

typedef struct {
  uint32_t number;
  uint32_t marks[5];
  uint32_t state;
  uint32_t sum;
} record_t;

static uint32_t running;
static record_t now;
// Which record holds, or -1.
static int which = -1;
// What is being written.
static uint32_t target, size, at, sum;
static uint8_t room[1024];

static uint32_t sum_of(uint32_t number) {
  return esp_rom_crc32_le(UINT32_MAX, (const uint8_t *)&number, 4);
}

static void read_records(void) {
  which = -1;
  now.number = 0;
  for (int i = 0; i < 2; i++) {
    record_t r;
    if (esp_flash_read(NULL, &r, RECORDS + i * 0x1000, sizeof r) == ESP_OK && r.number != UINT32_MAX && r.sum == sum_of(r.number) &&
        r.number > now.number) {
      now = r;
      which = i;
    }
  }
}

static bool unsure(void) {
  return which >= 0 && now.marks[4] == OURS && now.marks[STARTS];
}

static void mark(int n) {
  static const uint32_t none = 0;
  if (which >= 0) {
    esp_flash_write(NULL, &none, RECORDS + which * 0x1000 + offsetof(record_t, marks) + n * 4, 4);
    now.marks[n] = 0;
  }
}

static void go_back(void) {
  esp_flash_erase_region(NULL, RECORDS + which * 0x1000, 0x1000);
  d_renew_restart();
}

static void too_late(void *nothing) {
  (void)nothing;
  if (unsure()) {
    go_back();
  }
}

// Before the program starts. Gives where its half begins.
uint32_t renew_begin(void) {
  running = esp_ota_get_running_partition()->address;
  read_records();
  if (which >= 0 && HALF_A + (now.number - 1) % 2 * HALF != running) {
    // What the record leads to wasn't whole, so the chip took the other half by itself.
    esp_flash_erase_region(NULL, RECORDS + which * 0x1000, 0x1000);
    read_records();
  }
  if (unsure()) {
    int n = 0;
    while (n < STARTS && !now.marks[n]) {
      n++;
    }
    if (n == STARTS) {
      go_back();
    }
    mark(n);
    esp_timer_handle_t timer;
    const esp_timer_create_args_t how = {.callback = too_late, .name = "renew"};
    if (esp_timer_create(&how, &timer) == ESP_OK) {
      esp_timer_start_once(timer, PATIENCE * 1000000ull);
    }
  }
  return running;
}

// The program works and can be reached.
void d_renew_well(void) {
  if (unsure()) {
    mark(STARTS);
  }
}

// It grows with each new program, and is the old one again when the chip went back.
uint32_t d_renew_number(void) {
  return now.number;
}

// Begin with a new one of this size, without the first 64 KB of a file. 1 if it fits.
int32_t d_renew_open(uint32_t all) {
  target = running == HALF_A ? HALF_A + HALF : HALF_A;
  size = all;
  at = 0;
  sum = 0;
  return all > PROGRAM && all <= HALF;
}

// The next 4 KB, or less for the last. 1 if all is well, -1 if it isn't for this chip, 0 if the flash
// didn't take it.
int32_t d_renew_put(const uint8_t *p, uint32_t count) {
  if (at % PIECE || count > PIECE || at + count > size) {
    return 0;
  }
  if (at == 0 && (count < 16 || p[0] != 0xE9 || p[12] != 0 || p[13] != 0)) {
    return -1;
  }
  if (at == PROGRAM && (count < 4 || memcmp(p, "PERI", 4))) {
    return -1;
  }
  if (esp_flash_erase_region(NULL, target + at, PIECE) != ESP_OK || esp_flash_write(NULL, p, target + at, count) != ESP_OK) {
    return 0;
  }
  sum = esp_rom_crc32_le(sum, p, count);
  at += count;
  return 1;
}

// All of it is there. Look whether the flash has it right, and start from it the next time.
int32_t d_renew_done(void) {
  if (at != size) {
    return 0;
  }
  uint32_t found = 0;
  for (uint32_t from = 0; from < size; from += sizeof room) {
    uint32_t count = size - from < sizeof room ? size - from : sizeof room;
    if (esp_flash_read(NULL, room, target + from, count) != ESP_OK) {
      return 0;
    }
    found = esp_rom_crc32_le(found, room, count);
  }
  if (found != sum) {
    return 0;
  }
  record_t r;
  memset(&r, 0xFF, sizeof r);
  r.number = now.number + 1;
  while (HALF_A + (r.number - 1) % 2 * HALF != target) {
    r.number++;
  }
  r.marks[4] = OURS;
  r.sum = sum_of(r.number);
  uint32_t place = RECORDS + (which == 0) * 0x1000;
  return esp_flash_erase_region(NULL, place, 0x1000) == ESP_OK && esp_flash_write(NULL, &r, place, sizeof r) == ESP_OK;
}

// All of the chip, not only the processor as Espressif's own does: a camera and the radio were busy.
void d_renew_restart(void) {
  REG_SET_BIT(RTC_CNTL_OPTIONS0_REG, RTC_CNTL_SW_SYS_RST);
  vTaskDelay(portMAX_DELAY);
}
