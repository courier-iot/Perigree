// The network: addresses, lines that keep bytes in order, and loose packets. lwIP does the work.
// Nothing here waits, because the Perigree program does other things in the meantime.
#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include "doors.h"
#include "esp_event.h"
#include "esp_heap_caps.h"
#include "esp_netif.h"
#include "freertos/FreeRTOS.h"
#include "lwip/dns.h"
#include "lwip/sockets.h"
#include "lwip/api.h"
#include "lwip/priv/sockets_priv.h"
#include "lwip/tcp.h"
#include "lwip/tcpip.h"
#if CONFIG_SPIRAM
#include "esp_psram.h"
#endif

volatile int32_t state, hosting, guests;
static volatile uint32_t own;
static wish_t wish, host;
static portMUX_TYPE gate = portMUX_INITIALIZER_UNLOCKED;

// What each number stands for. Kind 1 is a line, 2 loose packets and 3 a door for guests.
static struct {
  int socket;
  uint8_t kind;
  bool begun;
} slots[12];

static void got(void *a, esp_event_base_t b, int32_t what, void *data) {
  (void)a, (void)b;
  if (what == IP_EVENT_STA_GOT_IP || what == IP_EVENT_ETH_GOT_IP) {
    own = ntohl(((ip_event_got_ip_t *)data)->ip_info.ip.addr);
    state = 2;
  } else if (what == IP_EVENT_STA_LOST_IP) {
    own = 0;
  }
}

void net_begin(void) {
  esp_netif_init();
  esp_event_loop_create_default();
  esp_event_handler_register(IP_EVENT, ESP_EVENT_ANY_ID, got, NULL);
}

void net_lost(void) {
  own = 0;
}

wish_t wished(void) {
  portENTER_CRITICAL(&gate);
  wish_t now = wish;
  portEXIT_CRITICAL(&gate);
  return now;
}

wish_t hosted(void) {
  portENTER_CRITICAL(&gate);
  wish_t now = host;
  portEXIT_CRITICAL(&gate);
  return now;
}

static void keep(char *to, size_t room, const uint8_t *from, uint32_t size) {
  size = size < room - 1 ? size : room - 1;
  memcpy(to, from, size);
  memset(to + size, 0, room - size);
}

void d_join(const uint8_t *name, uint32_t size, const uint8_t *password, uint32_t password_size) {
  state = 1;
  portENTER_CRITICAL(&gate);
  wish.on = true;
  keep(wish.name, sizeof wish.name, name, size);
  keep(wish.password, sizeof wish.password, password, password_size);
  wish.number++;
  portEXIT_CRITICAL(&gate);
}

void d_leave(void) {
  portENTER_CRITICAL(&gate);
  wish.on = false;
  wish.number++;
  if (host.on) {
    host.on = false;
    host.number++;
  }
  portEXIT_CRITICAL(&gate);
  state = 0;
  hosting = 0;
}

void d_host(const uint8_t *name, uint32_t size, const uint8_t *password, uint32_t password_size) {
  hosting = size > 0;
  portENTER_CRITICAL(&gate);
  host.on = size > 0;
  keep(host.name, sizeof host.name, name, size);
  keep(host.password, sizeof host.password, password, password_size);
  host.number++;
  portEXIT_CRITICAL(&gate);
}

int32_t d_hosting(void) {
  return hosting;
}

int32_t d_guests(void) {
  return hosting == 2 ? guests : 0;
}

static volatile int32_t tries, trouble[4];

void one_try(bool first) {
  if (first) {
    tries = 0;
    for (int i = 0; i < 4; i++) {
      trouble[i] = 0;
    }
  }
  tries = tries + 1;
}

void try_failed(int why) {
  for (int i = 3; i > 0; i--) {
    trouble[i] = trouble[i - 1];
  }
  trouble[0] = why;
}

int32_t d_tries(void) {
  return tries;
}

int32_t d_trouble(uint32_t which) {
  return which < 4 ? trouble[which] : 0;
}

int32_t d_state(void) {
  return state;
}

uint32_t d_address(void) {
  return state == 2 ? own : hosting == 2 ? OWN_ADDRESS : 0;
}

static int at_socket(int32_t at) {
  return at >= 0 && at < 12 && slots[at].kind ? slots[at].socket : -1;
}

#if CONFIG_SPIRAM
// Boards with memory beside the chip can have much on the way at once, which makes pictures faster:
// a phone may take a tenth of a second to say that it has something. Others can't.
#define LITTLE 8640
static void less(int socket) {
  if (esp_psram_is_initialized()) {
    return;
  }
  LOCK_TCPIP_CORE();
  struct lwip_sock *s = lwip_socket_dbg_get_socket(socket);
  if (s && s->conn && s->conn->pcb.tcp && s->conn->pcb.tcp->snd_buf > TCP_SND_BUF - LITTLE) {
    s->conn->pcb.tcp->snd_buf -= TCP_SND_BUF - LITTLE;
  }
  UNLOCK_TCPIP_CORE();
}
#endif

static int32_t put(int socket, uint8_t kind, bool begun) {
  if (socket < 0) {
    return -1;
  }
  fcntl(socket, F_SETFL, O_NONBLOCK);
  int yes = 1;
  if (kind == 1) {
#if CONFIG_SPIRAM
    less(socket);
#endif
    int idle = 10, between = 5, count = 4;
    setsockopt(socket, IPPROTO_TCP, TCP_NODELAY, &yes, sizeof yes);
    setsockopt(socket, SOL_SOCKET, SO_KEEPALIVE, &yes, sizeof yes);
    setsockopt(socket, IPPROTO_TCP, TCP_KEEPIDLE, &idle, sizeof idle);
    setsockopt(socket, IPPROTO_TCP, TCP_KEEPINTVL, &between, sizeof between);
    setsockopt(socket, IPPROTO_TCP, TCP_KEEPCNT, &count, sizeof count);
  } else {
    setsockopt(socket, SOL_SOCKET, SO_BROADCAST, &yes, sizeof yes);
  }
  for (int i = 0; i < 12; i++) {
    if (!slots[i].kind) {
      slots[i].socket = socket;
      slots[i].kind = kind;
      slots[i].begun = begun;
      return i;
    }
  }
  close(socket);
  return -1;
}

int32_t d_socket(uint32_t kind) {
  return put(socket(AF_INET, kind == 1 ? SOCK_STREAM : SOCK_DGRAM, 0), kind, false);
}

void d_close(int32_t at) {
  int s = at_socket(at);
  if (s >= 0) {
    slots[at].kind = 0;
    close(s);
  }
}

static struct sockaddr_in place(uint32_t address, uint32_t port) {
  struct sockaddr_in a = {.sin_len = sizeof a, .sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(address)};
  return a;
}

// 1 once there is a connection, 0 while it takes, or -1 if it failed.
int32_t d_connect(int32_t at, uint32_t address, uint32_t port) {
  int s = at_socket(at);
  if (s < 0) {
    return -1;
  }
  if (!slots[at].begun) {
    slots[at].begun = true;
    struct sockaddr_in there = place(address, port);
    if (own == 0 || (connect(s, (struct sockaddr *)&there, sizeof there) < 0 && errno != EINPROGRESS)) {
      return -1;
    }
    return 0;
  }
  fd_set can;
  FD_ZERO(&can);
  FD_SET(s, &can);
  struct timeval none = {0, 0};
  if (select(s + 1, NULL, &can, NULL, &none) <= 0) {
    return 0;
  }
  int problem = 0;
  socklen_t size = sizeof problem;
  getsockopt(s, SOL_SOCKET, SO_ERROR, &problem, &size);
  return problem ? -1 : 1;
}

// Wait at a port: for others who connect, or for loose packets. Gives the port, or -1.
int32_t d_listen(int32_t at, uint32_t port) {
  int s = at_socket(at);
  if (s < 0) {
    return -1;
  }
  int yes = 1;
  setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes);
  struct sockaddr_in here = place(0, port);
  if (bind(s, (struct sockaddr *)&here, sizeof here) < 0) {
    return -1;
  }
  if (slots[at].kind == 1) {
    if (listen(s, 2) < 0) {
      return -1;
    }
    slots[at].kind = 3;
  }
  socklen_t size = sizeof here;
  getsockname(s, (struct sockaddr *)&here, &size);
  return ntohs(here.sin_port);
}

// Someone who has connected, or -1.
int32_t d_accept(int32_t at) {
  int s = at_socket(at);
  if (s < 0 || slots[at].kind != 3) {
    return -1;
  }
  int guest = accept(s, NULL, NULL);
  if (guest < 0) {
    return -1;
  }
  // The radio itself needs memory too. Rather send one more guest away.
  if (heap_caps_get_free_size(MALLOC_CAP_8BIT) < 24 * 1024) {
    close(guest);
    return -1;
  }
  return put(guest, 1, true);
}

// How many bytes went, 0 if none can go right now, or -1 if the line is broken.
int32_t d_send(int32_t at, const uint8_t *p, uint32_t size) {
  int s = at_socket(at);
  if (s < 0) {
    return -1;
  }
  int n = send(s, p, size, 0);
  return n >= 0 ? n : errno == EWOULDBLOCK || errno == ENOMEM || errno == EINPROGRESS ? 0 : -1;
}

int32_t d_take(int32_t at, uint8_t *p, uint32_t room) {
  int s = at_socket(at);
  if (s < 0) {
    return -1;
  }
  int n = recv(s, p, room, 0);
  return n > 0 ? n : n < 0 && errno == EWOULDBLOCK ? 0 : -1;
}

int32_t d_throw(int32_t at, const uint8_t *p, uint32_t size, uint32_t address, uint32_t port) {
  struct sockaddr_in there = place(address, port);
  return at_socket(at) < 0 ? -1 : sendto(slots[at].socket, p, size, 0, (struct sockaddr *)&there, sizeof there);
}

// A loose packet: its size, or 0 if there is none. Its address and port go to 'from'.
int32_t d_catch(int32_t at, uint8_t *p, uint32_t room, uint32_t *from) {
  int s = at_socket(at);
  if (s < 0) {
    return -1;
  }
  struct sockaddr_in there;
  socklen_t size = sizeof there;
  int n = recvfrom(s, p, room, 0, (struct sockaddr *)&there, &size);
  if (n <= 0) {
    return 0;
  }
  from[0] = ntohl(there.sin_addr.s_addr);
  from[1] = ntohs(there.sin_port);
  return n;
}

// The answer, and which question it is for: only the last one counts.
static volatile uint32_t answer, question;

static void answered(const char *name, const ip_addr_t *a, void *which) {
  (void)name;
  if ((uint32_t)which == question) {
    answer = a ? ntohl(ip4_addr_get_u32(ip_2_ip4(a))) : 1;
  }
}

// Begin to look for the address of a name.
int32_t d_find(const uint8_t *name, uint32_t size) {
  char text[256];
  if (size > 255) {
    return -1;
  }
  keep(text, sizeof text, name, size);
  ip_addr_t a;
  LOCK_TCPIP_CORE();
  answer = 0;
  question++;
  err_t e = dns_gethostbyname(text, &a, answered, (void *)question);
  UNLOCK_TCPIP_CORE();
  if (e == ERR_OK) {
    answer = ntohl(ip4_addr_get_u32(ip_2_ip4(&a)));
  }
  return e == ERR_OK || e == ERR_INPROGRESS ? 1 : -1;
}

// 0 while it takes, 1 if nobody knows it, or the address.
uint32_t d_found(void) {
  return answer;
}
