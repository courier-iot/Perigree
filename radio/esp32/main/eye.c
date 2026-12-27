// The camera of an ESP32-CAM, which Espressif's esp32-camera runs. It takes a picture after
// another; we only pass on one that began after it was asked for, so that nobody gets to see
// what was there some seconds ago.
//
// A camera without JPEG, the OV7670, works too, at the same pins of any board; see eye_small.c.
#include <string.h>
#include "doors.h"
#include "esp_camera.h"
#include "esp_heap_caps.h"
#include "esp_psram.h"
#include "esp_timer.h"
#include "eye_small.h"

static bool on, large;
// Whether the camera only gives dots. Then how much its beat is slowed down, and since when there was
// no whole picture.
static bool small;
static int slow;
static int64_t alone;
int SCCB_Write(uint8_t part, uint8_t place, uint8_t value);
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

// Which pin has which wire: D0 to D7, VSYNC, HREF, PCLK, XCLK, SIOD, SIOC, PWDN and RESET. As they are,
// they fit an ESP32-CAM.
static int8_t wires[16] = {5, 18, 19, 21, 36, 39, 34, 35, 25, 23, 22, 0, 26, 27, 32, -1};
static bool own_wires;

// Another pin for a wire, before the camera is opened. src/eye.peri has checked it.
void d_eye_wire(uint32_t which, int32_t pin) {
  if (which < sizeof wires) {
    if (!own_wires) {
      // Whoever wires a camera also wires this one, or it is always on.
      wires[14] = -1;
      own_wires = true;
    }
    wires[which] = pin;
  }
}

// Give the picture back. The next one may already be there, but has to be newer.
static void next(void) {
  if (held) {
    since = (int64_t)held->timestamp.tv_sec * 1000000 + held->timestamp.tv_usec + 1;
    esp_camera_fb_return(held);
    held = NULL;
  }
  alone = esp_timer_get_time();
}

// Give the picture back, and wait for one from now on.
void d_eye_new(void) {
  if (held) {
    esp_camera_fb_return(held);
    held = NULL;
  }
  int64_t now = esp_timer_get_time();
  since = since > now ? since : now;
  alone = now;
}

// How wide pictures are (0), whether they stand on their head (1), their quality (2), and whether
// left and right are swapped (3). 4 is the next picture of those that go on and on.
void d_eye_set(uint32_t what, int32_t value) {
  sensor_t *s = on ? esp_camera_sensor_get() : NULL;
  if (!s) {
    return;
  }
  if (what == 4) {
    next();
    return;
  }
  if (what == 0) {
    if (small) {
      return;
    }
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
    if (small) {
      small_end();
      small = false;
    }
  }
}

// 1 it works, -1 there is no camera, -2 there is no memory left for it, -3 something else.
int32_t d_eye_open(void) {
  if (on) {
    return 1;
  }
  large = esp_psram_is_initialized();
  camera_config_t c = {
    .pin_pwdn = wires[14], .pin_reset = wires[15], .pin_xclk = wires[11], .pin_sccb_sda = wires[12], .pin_sccb_scl = wires[13],
    .pin_d7 = wires[7], .pin_d6 = wires[6], .pin_d5 = wires[5], .pin_d4 = wires[4],
    .pin_d3 = wires[3], .pin_d2 = wires[2], .pin_d1 = wires[1], .pin_d0 = wires[0],
    .pin_vsync = wires[8], .pin_href = wires[9], .pin_pclk = wires[10],
    .xclk_freq_hz = 20000000,
    .ledc_timer = LEDC_TIMER_0,
    .ledc_channel = LEDC_CHANNEL_0,
    .pixel_format = PIXFORMAT_JPEG,
    // The room for pictures is made for the largest that will come.
    .frame_size = large ? FRAMESIZE_UXGA : FRAMESIZE_QVGA,
    .jpeg_quality = 12,
    // One goes out, one is ready and one is being taken.
    .fb_count = large ? 3 : 1,
    .fb_location = large ? CAMERA_FB_IN_PSRAM : CAMERA_FB_IN_DRAM,
    .grab_mode = large ? CAMERA_GRAB_LATEST : CAMERA_GRAB_WHEN_EMPTY,
  };
  esp_err_t why = esp_camera_init(&c);
  if (why == ESP_ERR_NOT_FOUND && !own_wires) {
    // Some boards have no pin 0 to give it its beat with.
    c.pin_xclk = 33;
    why = esp_camera_init(&c);
  }
  if (why == ESP_ERR_NOT_SUPPORTED && small_begin()) {
    // It is there, but doesn't make JPEG files.
    small = true;
    c.pixel_format = PIXFORMAT_YUV422;
    c.frame_size = FRAMESIZE_QVGA;
    c.fb_location = CAMERA_FB_IN_DRAM;
    c.xclk_freq_hz = 10000000;
    c.grab_mode = CAMERA_GRAB_WHEN_EMPTY;
    c.fb_count = 2;
    why = esp_camera_init(&c);
    if (why != ESP_OK) {
      c.fb_count = 1;
      why = esp_camera_init(&c);
    }
    if (why != ESP_OK) {
      small_end();
      small = false;
    }
  }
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
  if (small) {
    // About 12 pictures in a second. Its own part sets this too, so it has to come after that.
    slow = 1;
    SCCB_Write(s->slv_addr, 0x11, slow);
  }
  d_eye_set(0, 640);
  // It needs a moment until it knows how bright it is.
  since = esp_timer_get_time() + 700000;
  return 1;
}

// How many bytes the picture has, a JPEG file, or 0 while there is none yet.
int32_t d_eye_look(void) {
  bool was = held;
  // Of those that are ready, the newest.
  while (on && !was && esp_camera_available_frames()) {
    camera_fb_t *f = esp_camera_fb_get();
    if (!f) {
      break;
    }
    if (small) {
      uint32_t size;
      small_file(f->buf, &size);
      f->len = size;
    }
    int64_t at = (int64_t)f->timestamp.tv_sec * 1000000 + f->timestamp.tv_usec;
    if (at < since || f->len < 100) {
      esp_camera_fb_return(f);
    } else {
      if (held) {
        esp_camera_fb_return(held);
      }
      held = f;
    }
  }
  int64_t now = esp_timer_get_time();
  if (on && small && !held && now > since + 1500000 && now > alone + 1500000 && slow < 7) {
    // The rows come faster than we can take them, or the wires are too long. So go slower.
    slow++;
    SCCB_Write(esp_camera_sensor_get()->slv_addr, 0x11, slow);
    alone = now;
  }
  return held ? held->len : 0;
}

// Copy a part of it.
int32_t d_eye_part(uint32_t at, uint8_t *p, uint32_t count) {
  if (!held || at >= held->len) {
    return 0;
  }
  count = count < held->len - at ? count : held->len - at;
  uint32_t size;
  memcpy(p, (small ? small_file(held->buf, &size) : held->buf) + at, count);
  return count;
}
