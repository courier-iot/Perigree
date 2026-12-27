// How bright the camera should make its pictures; see eye_auto.c.
#pragma once
#include <stdbool.h>
#include <stdint.h>

// What it wants after a look at a picture: a level from -2 to 2, and whether it needs all the light it can get.
typedef struct {
  int level;
  bool night;
  // What it saw: how bright the middle one of all places is that aren't glaring, from 0 to 255, and how
  // many of 100 are.
  int middle, glaring;
} light_t;

void auto_begin(light_t *l);
// Whether it is time to look again.
bool auto_due(void);
// Look at this JPEG file. True if something has to change.
bool auto_look(light_t *l, const uint8_t *file, uint32_t size);
