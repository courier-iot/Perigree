// In place of the radio: the network card that QEMU has. The Wi-Fi is called "Pretend" and its
// password is "pretend1".
#include <string.h>
#include "doors.h"
#include "esp_eth.h"
#include "esp_eth_netif_glue.h"
#include "esp_event.h"
#include "esp_netif.h"
#include "esp_random.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "lwip/inet.h"

int32_t d_strength(void) {
  return -42;
}

int32_t d_seen(uint32_t which, uint8_t *p, uint32_t room, int32_t *strong) {
  (void)room;
  if (which > 0) {
    return -1;
  }
  memcpy(p, "Pretend", 7);
  *strong = -42;
  return 7;
}

static esp_eth_handle_t make_card(void) {
  esp_eth_handle_t card = NULL;
  eth_mac_config_t mac = ETH_MAC_DEFAULT_CONFIG();
  eth_phy_config_t phy = ETH_PHY_DEFAULT_CONFIG();
  phy.phy_addr = 1;
  phy.reset_gpio_num = -1;
  esp_eth_config_t c = ETH_DEFAULT_CONFIG(esp_eth_mac_new_openeth(&mac), esp_eth_phy_new_dp83848(&phy));
  esp_eth_driver_install(&c, &card);
  // Several can be in the same network.
  uint32_t r = esp_random();
  uint8_t own[6] = {2, 0, r, r >> 8, r >> 16, r >> 24};
  esp_eth_ioctl(card, ETH_CMD_S_MAC_ADDR, own);
  return card;
}

static void keep_going(void *nothing) {
  (void)nothing;
  uint32_t last = 0, last_own = 0;
  bool there = false;
  esp_eth_handle_t card = NULL;
  for (;;) {
    wish_t w = wished(), h = hosted();
    if (h.number != last_own) {
      last_own = h.number;
      if (h.on && !w.on) {
        // Alone: the card gives addresses to whoever is at the other end of the cable.
        esp_netif_inherent_config_t base = ESP_NETIF_INHERENT_DEFAULT_ETH();
        esp_netif_ip_info_t own = {.ip.addr = htonl(OWN_ADDRESS), .gw.addr = htonl(OWN_ADDRESS), .netmask.addr = htonl(0xFFFFFF00)};
        base.flags = ESP_NETIF_DHCP_SERVER | ESP_NETIF_FLAG_AUTOUP;
        base.ip_info = &own;
        base.get_ip_event = base.lost_ip_event = 0;
        esp_netif_config_t about = {.base = &base, .stack = ESP_NETIF_NETSTACK_DEFAULT_ETH};
        esp_netif_t *face = esp_netif_new(&about);
        card = make_card();
        esp_netif_attach(face, esp_eth_new_netif_glue(card));
        esp_eth_start(card);
      }
      hosting = h.on ? 2 : 0;
    }
    if (w.number != last) {
      last = w.number;
      one_try(true);
      if (there) {
        esp_eth_stop(card);
        net_lost();
        there = false;
      }
      if (w.on && strcmp(w.name, "Pretend")) {
        try_failed(201);
        state = -1;
      } else if (w.on && strcmp(w.password, "pretend1")) {
        try_failed(15);
        state = -2;
      } else if (w.on) {
        if (!card) {
          esp_netif_config_t about = ESP_NETIF_DEFAULT_ETH();
          esp_netif_t *face = esp_netif_new(&about);
          card = make_card();
          esp_netif_attach(face, esp_eth_new_netif_glue(card));
        }
        esp_eth_start(card);
        there = true;
      }
    }
    vTaskDelay(20);
  }
}

void air_begin(void) {
  xTaskCreate(keep_going, "air", 4096, NULL, 3, NULL);
}
