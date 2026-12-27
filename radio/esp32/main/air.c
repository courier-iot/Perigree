// The radio, which Espressif's library runs.
#include <stdlib.h>
#include <string.h>
#include "doors.h"
#include "esp_event.h"
#include "esp_netif.h"
#include "esp_rom_sys.h"
#include "esp_wifi.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "lwip/inet.h"

static volatile int32_t strength;
// 0 nothing new, 1 linked, or 1000 and why not.
static volatile int news;
static volatile bool linked;

// The names of the Wi-Fis around, the strongest first. Only looked for if ours isn't there.
static struct {
  char name[33];
  int8_t strong;
} seen[8];
static volatile int seen_count;

int32_t d_strength(void) {
  return strength;
}

// The name of a Wi-Fi that is around. Gives its length, or -1 after the last.
int32_t d_seen(uint32_t which, uint8_t *p, uint32_t room, int32_t *strong) {
  if (which >= (uint32_t)seen_count) {
    return -1;
  }
  uint32_t size = strlen(seen[which].name);
  size = size < room ? size : room;
  memcpy(p, seen[which].name, size);
  *strong = seen[which].strong;
  return size;
}

static void heard(void *a, esp_event_base_t b, int32_t what, void *data) {
  (void)a, (void)b;
  if (what == WIFI_EVENT_STA_CONNECTED) {
    linked = true;
    news = 1;
  } else if (what == WIFI_EVENT_STA_DISCONNECTED) {
    linked = false;
    net_lost();
    news = 1000 + ((wifi_event_sta_disconnected_t *)data)->reason;
  } else if (what == WIFI_EVENT_AP_STACONNECTED) {
    guests = guests + 1;
  } else if (what == WIFI_EVENT_AP_STADISCONNECTED && guests > 0) {
    guests = guests - 1;
  }
}

static int32_t reason(int why) {
  switch (why - 1000) {
    case WIFI_REASON_NO_AP_FOUND:
    case WIFI_REASON_NO_AP_FOUND_W_COMPATIBLE_SECURITY:
    case WIFI_REASON_NO_AP_FOUND_IN_AUTHMODE_THRESHOLD:
    case WIFI_REASON_NO_AP_FOUND_IN_RSSI_THRESHOLD:
      return -1;
    case WIFI_REASON_4WAY_HANDSHAKE_TIMEOUT:
    case WIFI_REASON_HANDSHAKE_TIMEOUT:
    case WIFI_REASON_MIC_FAILURE:
    case WIFI_REASON_AUTH_FAIL:
      return -2;
    default:
      return -3;
  }
}

// Find out what else is there, so that the program can say it.
static void look_around(void) {
  static wifi_ap_record_t all[16];
  uint16_t count = 16;
  if (esp_wifi_scan_start(NULL, true) != ESP_OK || esp_wifi_scan_get_ap_records(&count, all) != ESP_OK) {
    return;
  }
  seen_count = 0;
  int n = 0;
  // They come with the strongest first.
  for (int i = 0; i < count && n < 8; i++) {
    bool known = all[i].ssid[0] == 0;
    for (int k = 0; k < n; k++) {
      known |= !strcmp(seen[k].name, (char *)all[i].ssid);
    }
    if (!known) {
      strlcpy(seen[n].name, (char *)all[i].ssid, sizeof seen[n].name);
      seen[n++].strong = all[i].rssi;
    }
  }
  seen_count = n;
}

static void stop_here(esp_err_t problem) {
  esp_rom_printf("Problem: the radio didn't start: %d\n", problem);
  state = -3;
  vTaskDelay(portMAX_DELAY);
}

#if CONFIG_ESP_WIFI_SOFTAP_SUPPORT
// The channel with the least going on, of the three that don't disturb each other.
static uint8_t quiet_channel(void) {
  static wifi_ap_record_t all[20];
  uint16_t count = 20;
  int busy[3] = {0};
  if (esp_wifi_scan_start(NULL, true) != ESP_OK || esp_wifi_scan_get_ap_records(&count, all) != ESP_OK) {
    return 1;
  }
  for (int i = 0; i < count; i++) {
    for (int k = 0; k < 3; k++) {
      if (abs(all[i].primary - (1 + k * 5)) < 4) {
        busy[k] += all[i].rssi + 100;
      }
    }
  }
  int best = busy[1] < busy[0] ? 1 : 0;
  return 1 + (busy[2] < busy[best] ? 2 : best) * 5;
}

// Open a Wi-Fi of our own beside the one that we may join. Both have to be on the same channel; if the
// other one has another, ours moves there by itself.
static void open_own(const wish_t *h, bool alone) {
  static esp_netif_t *face;
  if (!face) {
    face = esp_netif_create_default_wifi_ap();
    esp_netif_ip_info_t about = {0};
    about.ip.addr = about.gw.addr = htonl(OWN_ADDRESS);
    about.netmask.addr = htonl(0xFFFFFF00);
    esp_netif_dhcps_stop(face);
    esp_netif_set_ip_info(face, &about);
    esp_netif_dhcps_start(face);
  }
  wifi_config_t c = {0};
  memcpy(c.ap.ssid, h->name, 32);
  c.ap.ssid_len = strlen(h->name);
  memcpy(c.ap.password, h->password, 64);
  c.ap.channel = alone ? quiet_channel() : 1;
  c.ap.authmode = WIFI_AUTH_WPA2_PSK;
  c.ap.max_connection = 10;
  c.ap.beacon_interval = 100;
  c.ap.pmf_cfg.capable = true;
  guests = 0;
  esp_err_t e = esp_wifi_set_mode(WIFI_MODE_APSTA);
  if (e == ESP_OK) {
    e = esp_wifi_set_config(WIFI_IF_AP, &c);
  }
  if (hosted().number == h->number) {
    hosting = e == ESP_OK ? 2 : -3;
  }
}
#endif

static void keep_going(void *nothing) {
  (void)nothing;
  // The radio only starts when the program asks for it, because it needs memory and power.
  while (!wished().on && !hosted().on) {
    vTaskDelay(20);
  }
  esp_netif_create_default_wifi_sta();
  wifi_init_config_t setup = WIFI_INIT_CONFIG_DEFAULT();
  esp_err_t e = esp_wifi_init(&setup);
  if (e == ESP_OK) {
    esp_event_handler_register(WIFI_EVENT, ESP_EVENT_ANY_ID, heard, NULL);
    esp_wifi_set_storage(WIFI_STORAGE_RAM);
    esp_wifi_set_mode(WIFI_MODE_STA);
    esp_wifi_set_country_code("01", true);
    // What comes in has to get here at once, not when the radio wakes up.
    esp_wifi_set_ps(WIFI_PS_NONE);
    e = esp_wifi_start();
  }
  if (e != ESP_OK) {
    stop_here(e);
  }
  uint32_t last = 0, tries = 0, last_own = 0;
  bool there = false, arrived = false;
  for (;;) {
    wish_t w = wished();
#if CONFIG_ESP_WIFI_SOFTAP_SUPPORT
    wish_t h = hosted();
    if (h.number != last_own) {
      last_own = h.number;
      if (h.on) {
        open_own(&h, !w.on);
      } else {
        esp_wifi_set_mode(WIFI_MODE_STA);
      }
    }
#endif
    if (there && (!linked || w.number != last)) {
      there = false;
      if (w.on && w.number == last) {
        // It was lost, so try again by ourselves.
        state = 1;
      }
      esp_wifi_disconnect();
      vTaskDelay(100);
    }
    if (w.on && !there) {
      tries = w.number == last ? tries + 1 : 0;
      one_try(w.number != last || arrived);
      arrived = false;
      last = w.number;
      wifi_config_t c = {0};
      memcpy(c.sta.ssid, w.name, 32);
      memcpy(c.sta.password, w.password, 64);
      c.sta.scan_method = WIFI_ALL_CHANNEL_SCAN;
      c.sta.sort_method = WIFI_CONNECT_AP_BY_SIGNAL;
      c.sta.threshold.authmode = w.password[0] ? WIFI_AUTH_WPA_PSK : WIFI_AUTH_OPEN;
      c.sta.pmf_cfg.capable = true;
      esp_wifi_set_config(WIFI_IF_STA, &c);
      // The antenna of many small boards sends part of its power back, which then disturbs
      // them. So every third try is a quieter one: 8.5 dBm, not 20. It isn't every other one, because
      // it stays that quiet if that works, and then pictures take much longer.
      esp_wifi_set_max_tx_power(tries % 3 == 2 ? 34 : 80);
      news = 0;
      esp_wifi_connect();
      for (int i = 0; i < 1500 && news == 0; i++) {
        vTaskDelay(10);
      }
      if (news == 1) {
        there = true;
        // If it is lost, begin with what worked.
        tries--;
      } else {
        int32_t why = reason(news);
        try_failed(news ? news - 1000 : 9999);
        if (news == 0) {
          esp_wifi_disconnect();
          vTaskDelay(100);
        }
        if (why == -1 && state != -1) {
          look_around();
        }
        // Only complain when a quiet try failed as well.
        if ((tries > 1 || why == -1) && wished().number == last) {
          state = why;
        }
        // Go on trying: the Wi-Fi may come back, or the program asks for another.
        // While others are in our own Wi-Fi, only once a minute: they hear nothing from us while we look.
        int pause = tries < 2 ? 2 : hosting == 2 && guests > 0 ? 600 : tries < 10 ? 10 : 30;
        if (hosting == 2) {
          esp_wifi_set_max_tx_power(80);
        }
        for (int i = 0; i < pause && wished().number == last && hosted().number == last_own; i++) {
          vTaskDelay(100);
        }
      }
    }
    if (!w.on) {
      last = w.number;
    }
    // From here on, losing it begins a new row of tries.
    arrived |= there && state == 2;
    wifi_ap_record_t about;
    if (there && esp_wifi_sta_get_ap_info(&about) == ESP_OK) {
      strength = about.rssi;
    }
    vTaskDelay(100);
  }
}

void air_begin(void) {
  xTaskCreate(keep_going, "air", 4096, NULL, 3, NULL);
}
