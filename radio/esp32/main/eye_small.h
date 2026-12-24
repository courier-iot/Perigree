// Pictures from a camera without JPEG, for boards with little memory; see eye_small.c.
#include <stdbool.h>
#include <stdint.h>

// Before and after such a camera is used.
bool small_begin(void);
void small_end(void);
// The JPEG file of what Espressif's part calls a picture. Its size is 0 if it was broken off.
const uint8_t *small_file(const uint8_t *picture, uint32_t *size);
