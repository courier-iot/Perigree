// Go to the Perigree program, and never come back. This side turns the window of registers with
// each function, and Perigree doesn't. So make this window the only one that counts, and then
// jump. When Perigree asks for something, xtensa.rs sees to the windows.
//   enter(where, doors)
#include <xtensa/coreasm.h>
  .text
  .align 4
  .global enter
  .type enter, @function
enter:
  entry a1, 32
  rsil a4, XCHAL_EXCM_LEVEL
  rsr.windowbase a5
  ssl a5
  movi a6, 1
  sll a6, a6
  wsr.windowstart a6
  rsync
  mov a7, a2
  mov a2, a3
  movi a0, 0
  rsil a4, 0
  jx a7
