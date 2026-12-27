// The kit stopped the chip. It says why at the USB cable, where nobody may be, so write the place down
// where it stays while the chip starts again. src/chip.peri reads it, and clock.cause() tells it.
//
// Nothing in the flash may be used here, not even a word: it may be out of sight just now.
#include "esp_attr.h"
#include "esp_private/panic_internal.h"
#include "xtensa_context.h"

// ch_words and ch_note in src/chip.peri and esp32.peri.
#define WORDS ((volatile uint32_t *)0x50001E00)
#define NOTE ((volatile uint32_t *)0x3FF4804C)

static DRAM_ATTR const char begin[] = "the part for Wi-Fi stopped at 0x", then[] = ", kind ", digits[] = "0123456789abcdef";

void __real_esp_panic_handler(panic_info_t *about);

void IRAM_ATTR __wrap_esp_panic_handler(panic_info_t *about) {
  const XtExcFrame *f = about->frame;
  volatile uint8_t *to = (volatile uint8_t *)(WORDS + 1);
  uint32_t n = 0;
  for (int i = 0; begin[i]; i++) {
    to[n++] = begin[i];
  }
  for (int i = 28; i >= 0; i -= 4) {
    to[n++] = digits[(uint32_t)about->addr >> i & 15];
  }
  for (int i = 0; then[i]; i++) {
    to[n++] = then[i];
  }
  uint32_t kind = f ? f->exccause : 99;
  to[n++] = digits[kind / 10 % 10];
  to[n++] = digits[kind % 10];
  WORDS[0] = n;
  // "GV" is for a crash, and the number after it has to stay.
  uint32_t kept = *NOTE;
  *NOTE = 0x47560000 | (kept >> 16 == 0x4756 || kept >> 16 == 0x4755 ? kept & 0xFFFF : 0);
  __real_esp_panic_handler(about);
}
