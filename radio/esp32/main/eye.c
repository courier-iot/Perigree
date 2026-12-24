// The camera of an ESP32-CAM, which Espressif's esp32-camera runs. It takes a picture after
// another; we only pass on one that began after it was asked for, so that nobody gets to see
// what was there some seconds ago.
#include <string.h>
#include "doors.h"
#include "esp_camera.h"
#include "esp_heap_caps.h"
#include "esp_psram.h"
#include "esp_timer.h"

static bool on, large;
static camera_fb_t *held;
// Which way the program wants pictures: on their head, and left and right swapped.
static bool down, mirrored;
// A picture has to be from after this moment, in millionths of a second.
static int64_t since;

static const struct {
  uint16_t wide;
  framesize_t size;
} sizes[] = {
  {320, FRAMESIZE_QVGA}, {640, FRAMESIZE_VGA}, {800, FRAMESIZE_SVGA},
  {1024, FRAMESIZE_XGA}, {1280, FRAMESIZE_SXGA}, {1600, FRAMESIZE_UXGA},
};

// The OV3660 sits upside down in its case, so as it is, its pictures can only be read in a mirror.
static void turn(sensor_t *s) {
  s->set_vflip(s, down != (s->id.PID == OV3660_PID));
  s->set_hmirror(s, down != mirrored);
}

// Give the picture back, and wait for one from now on.
void d_eye_new(void) {
  if (held) {
    esp_camera_fb_return(held);
    held = NULL;
  }
  int64_t now = esp_timer_get_time();
  since = since > now ? since : now;
}

// How wide pictures are (0), whether they stand on their head (1), their quality (2), and whether
// left and right are swapped (3).
void d_eye_set(uint32_t what, int32_t value) {
  sensor_t *s = on ? esp_camera_sensor_get() : NULL;
  if (!s) {
    return;
  }
  if (what == 0) {
    framesize_t size = FRAMESIZE_QVGA;
    for (unsigned i = 0; large && i < sizeof sizes / sizeof *sizes; i++) {
      size = value >= sizes[i].wide ? sizes[i].size : size;
    }
    s->set_framesize(s, size);
    turn(s);
  } else if (what == 1) {
    down = value;
    turn(s);
  } else if (what == 3) {
    mirrored = value;
    turn(s);
  } else {
    s->set_quality(s, value);
  }
  // The ones on their way are still the old way, or half of each.
  d_eye_new();
  since += 300000;
}

void d_eye_close(void) {
  if (on) {
    d_eye_new();
    esp_camera_deinit();
    on = false;
  }
}

// 1 it works, -1 there is no camera, -2 there is no memory left for it, -3 something else.
int32_t d_eye_open(void) {
  if (on) {
    return 1;
  }
  large = esp_psram_is_initialized();
  camera_config_t c = {
    .pin_pwdn = 32, .pin_reset = -1, .pin_xclk = 0, .pin_sccb_sda = 26, .pin_sccb_scl = 27,
    .pin_d7 = 35, .pin_d6 = 34, .pin_d5 = 39, .pin_d4 = 36, .pin_d3 = 21, .pin_d2 = 19, .pin_d1 = 18, .pin_d0 = 5,
    .pin_vsync = 25, .pin_href = 23, .pin_pclk = 22,
    .xclk_freq_hz = 20000000,
    .ledc_timer = LEDC_TIMER_0,
    .ledc_channel = LEDC_CHANNEL_0,
    .pixel_format = PIXFORMAT_JPEG,
    // The room for pictures is made for the largest that will come.
    .frame_size = large ? FRAMESIZE_UXGA : FRAMESIZE_QVGA,
    .jpeg_quality = 12,
    .fb_count = large ? 2 : 1,
    .fb_location = large ? CAMERA_FB_IN_PSRAM : CAMERA_FB_IN_DRAM,
    .grab_mode = large ? CAMERA_GRAB_LATEST : CAMERA_GRAB_WHEN_EMPTY,
  };
  esp_err_t why = esp_camera_init(&c);
  if (why != ESP_OK) {
    esp_camera_deinit();
    return why == ESP_ERR_NOT_FOUND || why == ESP_ERR_NOT_SUPPORTED || why == ESP_ERR_CAMERA_NOT_DETECTED ||
        why == ESP_ERR_CAMERA_NOT_SUPPORTED ? -1 : why == ESP_ERR_NO_MEM ? -2 : -3;
  }
  on = true;
  down = mirrored = false;
  sensor_t *s = esp_camera_sensor_get();
  turn(s);
  if (s->id.PID == OV3660_PID) {
    // Its colors are too strong otherwise, and it is a little dark.
    s->set_brightness(s, 1);
    s->set_saturation(s, -2);
  }
  d_eye_set(0, 640);
  // It needs a moment until it knows how bright it is.
  since = esp_timer_get_time() + 700000;
  return 1;
}

// How many bytes the picture has, a JPEG file, or 0 while there is none yet.
int32_t d_eye_look(void) {
  while (on && !held && esp_camera_available_frames()) {
    camera_fb_t *f = esp_camera_fb_get();
    if (!f) {
      return 0;
    }
    int64_t at = (int64_t)f->timestamp.tv_sec * 1000000 + f->timestamp.tv_usec;
    if (at < since || f->len < 100) {
      esp_camera_fb_return(f);
    } else {
      held = f;
    }
  }
  return held ? held->len : 0;
}

// Copy a part of it.
int32_t d_eye_part(uint32_t at, uint8_t *p, uint32_t count) {
  if (!held || at >= held->len) {
    return 0;
  }
  count = count < held->len - at ? count : held->len - at;
  memcpy(p, held->buf + at, count);
  return count;
}
