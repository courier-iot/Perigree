// The part of a Perigree program on an older ESP32 that uses Wi-Fi.
//
// It starts the chip, shows the Perigree program in the flash to the processor, and starts it
// with a list of what it can ask for. Espressif's own kit does the rest: ESP-IDF, with FreeRTOS
// and lwIP. radio/src has the same for the ESP32-C3. The Perigree side only knows the list, so
// any part can be replaced by our own later.
#include <string.h>
#include "doors.h"
#include "esp_flash.h"
#include "esp_heap_caps.h"
#include "esp_rom_sys.h"
#include "esp_private/cache_utils.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "hal/cache_ll.h"
#include "hal/mmu_hal.h"
#include "heap_memory_layout.h"
#if CONFIG_SPIRAM
#include "esp_psram.h"
#endif

// Where the program lies in its half of the flash; see renew.c. It begins with "PERI", the size of its data, where to
// start, and how far on the data is. Its code comes right after that.
#define PAGE 0x10000
#define PAGES 16
// Where the processor sees it. xtensa.rs has the same numbers.
#define CODE 0x40300000
#define ROOM 0x3FFE4400
#define ROOM_END 0x40000000
// Its stack is elsewhere, because no single piece of memory is large enough for both. FreeRTOS
// has the last KB of it for itself.
#define STACK 0x3FFD8000
#define STACK_END 0x3FFE0000
SOC_RESERVE_MEMORY_REGION(ROOM, ROOM_END, perigree);
SOC_RESERVE_MEMORY_REGION(STACK, STACK_END, perigree_stack);

void enter(uint32_t where, const void *doors) __attribute__((noreturn));

// Some parts at the pins can't wait. Nothing else happens until this is over.
static void quiet(uint32_t yes) {
  if (yes) {
    portDISABLE_INTERRUPTS();
  } else {
    portENABLE_INTERRUPTS();
  }
}

static void rest(uint32_t milliseconds) {
  vTaskDelay(milliseconds < 1 ? 1 : milliseconds);
}

static uint32_t left(void) {
  return heap_caps_get_free_size(MALLOC_CAP_8BIT);
}

// 4 KB of the flash, for what the program wants to keep. Nothing in the flash can run while it
// changes, which the kit sees to.
static int32_t load(uint32_t at, void *p, uint32_t size) {
  return esp_flash_read(NULL, p, at, size) == ESP_OK;
}

static int32_t store(uint32_t at, const void *p, uint32_t size) {
  return at >= 0x3F0000 && esp_flash_erase_region(NULL, at, 4096) == ESP_OK && esp_flash_write(NULL, p, at, size) == ESP_OK;
}

static const void *const doors[] = {
  (void *)1, d_join, d_leave, d_state, d_address, d_strength, d_socket, d_close, d_connect, d_listen,
  d_accept, d_send, d_take, d_throw, d_catch, d_find, d_found, d_stretch, d_seal, d_reveal,
  quiet, rest, left, d_seen, load, store,
#ifdef EYE
  // From 26 on.
  d_eye_open, d_eye_close, d_eye_new, d_eye_look, d_eye_part, d_eye_set,
#else
  NULL, NULL, NULL, NULL, NULL, NULL,
#endif
  // From 32 on.
  d_renew_open, d_renew_put, d_renew_done, d_renew_restart, d_renew_well, d_renew_number,
  // From 38 on.
  d_host, d_hosting, d_guests,
  // From 41 on.
  d_tries, d_trouble,
#ifdef EYE
  d_eye_wire, d_eye_dark,
#else
  NULL, NULL,
#endif
};

// While this happens nothing in the flash can be seen, so it may not become a part of go.
static IRAM_ATTR NOINLINE_ATTR void show(uint32_t program_at) {
  uint32_t seen;
  spi_flash_disable_interrupts_caches_and_other_cpu();
  mmu_hal_map_region(0, MMU_TARGET_FLASH0, CODE, program_at, PAGES * PAGE, &seen);
  spi_flash_enable_interrupts_caches_and_other_cpu();
}

static void go(void *nothing) {
  (void)nothing;
  uint32_t head[4], program_at = renew_begin() + PROGRAM;
  esp_flash_read(NULL, head, program_at, sizeof head);
  if (head[0] != 0x49524550 || head[1] > ROOM_END - ROOM || head[3] + head[1] > PAGES * PAGE) {
    esp_rom_printf("Problem: there is no program after the part for Wi-Fi\n");
    vTaskDelay(portMAX_DELAY);
  }
  memset((void *)ROOM, 0, ROOM_END - ROOM);
  esp_flash_read(NULL, (void *)ROOM, program_at + head[3], head[1]);
  show(program_at);
  enter(head[2], doors);
}

void app_main(void) {
  static StaticTask_t task;
#if CONFIG_SPIRAM
  if (esp_psram_is_initialized()) {
    // What waits to go out takes much room, so it may be in the memory beside the chip.
    heap_caps_malloc_extmem_enable(400);
  }
#endif
  net_begin();
  air_begin();
  xTaskCreateStatic(go, "perigree", STACK_END - STACK, NULL, 2, (StackType_t *)STACK, &task);
}
