; Pieces of machine code that programs for an Arduino Uno share. Each begins with @ and its name, and only
; those that are used go into a program. avr.rs has the assembler for this, and tells which registers do what:
; a value is in r18 to r25, lowest first, and a second one in r10 to r17. r2 is always 0.

@ push8
  pop r31
  pop r30
  push r25
  push r24
  push r23
  push r22
  push r21
  push r20
  push r19
  push r18
  ijmp

@ pop8
  pop r31
  pop r30
  pop r18
  pop r19
  pop r20
  pop r21
  pop r22
  pop r23
  pop r24
  pop r25
  ijmp

; Load or store 8 bytes at X.
@ load8
  ld r18,X+
  ld r19,X+
  ld r20,X+
  ld r21,X+
  ld r22,X+
  ld r23,X+
  ld r24,X+
  ld r25,X+
  ret

@ store8
  st X+,r18
  st X+,r19
  st X+,r20
  st X+,r21
  st X+,r22
  st X+,r23
  st X+,r24
  st X+,r25
  ret

; The byte, or two, at X. Addresses from 32768 on are in the flash.
@ byte
  sbrs r27,7
  rjmp .ram
  movw r30,r26
  andi r31,127
  lpm r18,Z
  ret
.ram:
  ld r18,X
  ret

@ two
  sbrs r27,7
  rjmp .ram
  movw r30,r26
  andi r31,127
  lpm r18,Z+
  lpm r19,Z
  ret
.ram:
  ld r18,X+
  ld r19,X
  ret

; Begin a routine that has r26 bytes of variables, all 0. Y is just below them. From below to above:
; variables, the Y from before (2), where to go back to (2), values given to the routine.
@ enter
  pop r31
  pop r30
  push r28
  push r29
  in r28,61
  in r29,62
  sub r28,r26
  sbc r29,r2
  lds r0,260
  lds r1,261
  movw r24,r28
  subi r24,70
  sbci r25,0
  cp r24,r0
  cpc r25,r1
  brlo .full
  in r0,63
  cli
  out 62,r29
  out 63,r0
  out 61,r28
  tst r26
  breq .done
  mov r24,r26
  movw r26,r28
  adiw r26,1
.more:
  st X+,r2
  dec r24
  brne .more
.done:
  ijmp
.full:
  ; Saying so needs some room, and nothing goes on after that.
  ldi r26,8
  out 62,r26
  ldi r26,255
  out 61,r26
  jmp fn:rt_full

; End it: r26 bytes of variables, and r27 bytes of values that go too.
@ leave
  add r28,r26
  adc r29,r2
  in r0,63
  cli
  out 62,r29
  out 63,r0
  out 61,r28
  pop r29
  pop r28
  pop r31
  pop r30
  tst r27
  breq .done
  in r0,61
  in r1,62
  add r0,r27
  adc r1,r2
  in r26,63
  cli
  out 62,r1
  out 63,r26
  out 61,r0
.done:
  ijmp

; Take r26 bytes off the stack.
@ unstack
  pop r31
  pop r30
  in r0,61
  in r1,62
  add r0,r26
  adc r1,r2
  in r26,63
  cli
  out 62,r1
  out 63,r26
  out 61,r0
  ijmp

; Where the top of the stack is.
@ here
  in r18,61
  in r19,62
  subi r18,253
  sbci r19,255
  ret

; One more use of what r18 points at, unless it is nothing or in the flash.
@ keep
  tst r19
  breq .done
  brmi .done
  movw r26,r18
  ld r0,X
  inc r0
  breq .done
  st X,r0
.done:
  ret

; One less use of what X points at; Z tells what it is. Leaves the value alone.
@ drop
  tst r27
  breq .done
  brmi .done
  ld r0,X
  inc r0
  breq .done
  dec r0
  dec r0
  st X,r0
  brne .done
  push r25
  push r24
  push r23
  push r22
  push r21
  push r20
  push r19
  push r18
  push r27
  push r26
  push r31
  push r30
  call fn:rt_end
  pop r30
  pop r31
  pop r26
  pop r27
  pop r18
  pop r19
  pop r20
  pop r21
  pop r22
  pop r23
  pop r24
  pop r25
.done:
  ret

; X = the place of item r18 (2 bytes) of the list at X, whose items have r30 bytes. With carry if there
; is none, and then X is still the list.
@ item
  tst r19
  brmi .bad
  adiw r26,1
  ld r0,X+
  ld r1,X
  sbiw r26,2
  cp r18,r0
  cpc r19,r1
  brsh .bad
  adiw r26,3
  mul r18,r30
  add r26,r0
  adc r27,r1
  mul r19,r30
  add r27,r0
  clc
  ret
.bad:
  sec
  ret

; The same with an item number of 8 bytes.
@ item8
  mov r0,r20
  or r0,r21
  or r0,r22
  or r0,r23
  or r0,r24
  or r0,r25
  breq .low
  sec
  ret
.low:
  jmp item

; Run code (r22) of a body (r24) with the message at X, which is given back first.
@ run
  pop r31
  pop r30
  pop r26
  pop r27
  pop r24
  pop r25
  pop r22
  pop r23
  push r30
  push r31
  push r8
  push r9
  adiw r26,6
  ld r20,X+
  mov r21,r20
  add r26,r20
  adc r27,r2
.more:
  tst r20
  breq .copied
  ld r0,-X
  push r0
  dec r20
  rjmp .more
.copied:
  sbiw r26,7
  push r23
  push r22
  push r25
  push r24
  push r27
  push r26
  call fn:rt_free
  pop r26
  pop r27
  pop r8
  pop r9
  pop r30
  pop r31
  icall
  pop r9
  pop r8
  pop r31
  pop r30
  ijmp

; A problem: after the call come where its words are, the line, and the column.
@ stop
  pop r31
  pop r30
  add r30,r30
  adc r31,r31
  lpm r18,Z+
  lpm r19,Z+
  push r19
  push r18
  lpm r18,Z+
  lpm r19,Z+
  push r19
  push r18
  lpm r18,Z+
  lpm r19,Z+
  push r19
  push r18
  call fn:rt_stop

; The same for an item that isn't there: r18 to r25 has its number, X the list.
@ stopitem
  pop r31
  pop r30
  add r30,r30
  adc r31,r31
  movw r4,r30
  call push8
  push r27
  push r26
  movw r30,r4
  lpm r18,Z+
  lpm r19,Z+
  push r19
  push r18
  lpm r18,Z+
  lpm r19,Z+
  push r19
  push r18
  call fn:rt_stop_item

; ---- whole numbers ----

@ neg8
  com r25
  com r24
  com r23
  com r22
  com r21
  com r20
  com r19
  neg r18
  sbci r19,255
  sbci r20,255
  sbci r21,255
  sbci r22,255
  sbci r23,255
  sbci r24,255
  sbci r25,255
  ret

@ negb8
  com r10
  com r11
  com r12
  com r13
  com r14
  com r15
  com r16
  com r17
  sec
  adc r10,r2
  adc r11,r2
  adc r12,r2
  adc r13,r2
  adc r14,r2
  adc r15,r2
  adc r16,r2
  adc r17,r2
  ret

@ mul2
  mul r18,r10
  movw r26,r0
  mul r18,r11
  add r27,r0
  mul r19,r10
  add r27,r0
  movw r18,r26
  ret

@ mul4
  clr r26
  clr r27
  clr r30
  clr r31
.more:
  lsr r13
  ror r12
  ror r11
  ror r10
  brcc .no
  add r26,r18
  adc r27,r19
  adc r30,r20
  adc r31,r21
.no:
  add r18,r18
  adc r19,r19
  adc r20,r20
  adc r21,r21
  mov r0,r10
  or r0,r11
  or r0,r12
  or r0,r13
  brne .more
  movw r18,r26
  movw r20,r30
  ret

; Only the lower 64 bits.
@ mul8
  call clear
.more:
  call halfb
  brcc .no
  call sum
.no:
  call twice
  call anyb
  brne .more
  jmp answer

; With carry if it doesn't fit.
@ mulc8
  mov r3,r25
  eor r3,r17
  sbrc r25,7
  call neg8
  sbrc r17,7
  call negb8
  call clear
  clr r0
.more:
  call halfb
  brcc .no
  sbrc r0,0
  rjmp .big
  call sum
  brcs .big
.no:
  call twice
  brcc .fine
  clr r0
  inc r0
.fine:
  mov r1,r10
  or r1,r11
  or r1,r12
  or r1,r13
  or r1,r14
  or r1,r15
  or r1,r16
  or r1,r17
  brne .more
  call answer
  sbrc r3,7
  rjmp .minus
  tst r25
  brmi .big
  clc
  ret
.minus:
  call neg8
  tst r25
  brmi .good
  mov r1,r18
  or r1,r19
  or r1,r20
  or r1,r21
  or r1,r22
  or r1,r23
  or r1,r24
  or r1,r25
  brne .big
.good:
  clc
  ret
.big:
  sec
  ret

; What a calculation gathers is in r26, r27, r30, r31 and r4 to r7.
@ clear
  clr r26
  clr r27
  clr r30
  clr r31
  clr r4
  clr r5
  clr r6
  clr r7
  ret

@ sum
  add r26,r18
  adc r27,r19
  adc r30,r20
  adc r31,r21
  adc r4,r22
  adc r5,r23
  adc r6,r24
  adc r7,r25
  ret

@ answer
  movw r18,r26
  movw r20,r30
  movw r22,r4
  movw r24,r6
  ret

@ twice
  add r18,r18
  adc r19,r19
  adc r20,r20
  adc r21,r21
  adc r22,r22
  adc r23,r23
  adc r24,r24
  adc r25,r25
  ret

@ half
  lsr r25
  ror r24
  ror r23
  ror r22
  ror r21
  ror r20
  ror r19
  ror r18
  ret

@ halfb
  lsr r17
  ror r16
  ror r15
  ror r14
  ror r13
  ror r12
  ror r11
  ror r10
  ret

@ anyb
  mov r0,r10
  or r0,r11
  or r0,r12
  or r0,r13
  or r0,r14
  or r0,r15
  or r0,r16
  or r0,r17
  ret

@ any
  mov r0,r18
  or r0,r19
  or r0,r20
  or r0,r21
  or r0,r22
  or r0,r23
  or r0,r24
  or r0,r25
  ret

@ less
  cp r18,r10
  cpc r19,r11
  cpc r20,r12
  cpc r21,r13
  cpc r22,r14
  cpc r23,r15
  cpc r24,r16
  cpc r25,r17
  ret

@ minus
  sub r18,r10
  sbc r19,r11
  sbc r20,r12
  sbc r21,r13
  sbc r22,r14
  sbc r23,r15
  sbc r24,r16
  sbc r25,r17
  ret

; Divide. What is left goes where a calculation gathers.
@ div2
  mov r0,r19
  mov r1,r19
  eor r1,r11
  sbrs r19,7
  rjmp .one
  com r19
  neg r18
  sbci r19,255
.one:
  sbrs r11,7
  rjmp .two
  com r10
  com r11
  sec
  adc r10,r2
  adc r11,r2
.two:
  clr r26
  clr r27
  ldi r30,16
.more:
  add r18,r18
  adc r19,r19
  adc r26,r26
  adc r27,r27
  cp r26,r10
  cpc r27,r11
  brlo .no
  sub r26,r10
  sbc r27,r11
  inc r18
.no:
  dec r30
  brne .more
  sbrs r1,7
  rjmp .three
  com r19
  neg r18
  sbci r19,255
.three:
  sbrs r0,7
  ret
  com r27
  neg r26
  sbci r27,255
  ret

@ div4
  mov r0,r21
  mov r1,r21
  eor r1,r13
  sbrs r21,7
  rjmp .one
  com r21
  com r20
  com r19
  neg r18
  sbci r19,255
  sbci r20,255
  sbci r21,255
.one:
  sbrs r13,7
  rjmp .two
  com r10
  com r11
  com r12
  com r13
  sec
  adc r10,r2
  adc r11,r2
  adc r12,r2
  adc r13,r2
.two:
  clr r26
  clr r27
  clr r30
  clr r31
  ldi r24,32
.more:
  add r18,r18
  adc r19,r19
  adc r20,r20
  adc r21,r21
  adc r26,r26
  adc r27,r27
  adc r30,r30
  adc r31,r31
  cp r26,r10
  cpc r27,r11
  cpc r30,r12
  cpc r31,r13
  brlo .no
  sub r26,r10
  sbc r27,r11
  sbc r30,r12
  sbc r31,r13
  inc r18
.no:
  dec r24
  brne .more
  sbrs r1,7
  rjmp .three
  com r21
  com r20
  com r19
  neg r18
  sbci r19,255
  sbci r20,255
  sbci r21,255
.three:
  sbrs r0,7
  ret
  com r31
  com r30
  com r27
  neg r26
  sbci r27,255
  sbci r30,255
  sbci r31,255
  ret

; With carry if the answer doesn't fit, which only happens for the smallest number divided by -1.
@ div8
  push r25
  mov r1,r25
  eor r1,r17
  push r1
  sbrc r25,7
  call neg8
  sbrc r17,7
  call negb8
  call clear
  ldi r30,64
  mov r3,r30
  clr r30
.skip:
  tst r25
  brne .more
  mov r25,r24
  mov r24,r23
  mov r23,r22
  mov r22,r21
  mov r21,r20
  mov r20,r19
  mov r19,r18
  clr r18
  push r26
  ldi r26,8
  sub r3,r26
  pop r26
  brne .skip
  rjmp .signs
.more:
  call twice
  adc r26,r26
  adc r27,r27
  adc r30,r30
  adc r31,r31
  adc r4,r4
  adc r5,r5
  adc r6,r6
  adc r7,r7
  cp r26,r10
  cpc r27,r11
  cpc r30,r12
  cpc r31,r13
  cpc r4,r14
  cpc r5,r15
  cpc r6,r16
  cpc r7,r17
  brlo .no
  sub r26,r10
  sbc r27,r11
  sbc r30,r12
  sbc r31,r13
  sbc r4,r14
  sbc r5,r15
  sbc r6,r16
  sbc r7,r17
  inc r18
.no:
  dec r3
  brne .more
.signs:
  pop r1
  pop r0
  sbrs r0,7
  rjmp .three
  com r7
  com r6
  com r5
  com r4
  com r31
  com r30
  com r27
  com r26
  sec
  adc r26,r2
  adc r27,r2
  adc r30,r2
  adc r31,r2
  adc r4,r2
  adc r5,r2
  adc r6,r2
  adc r7,r2
.three:
  sbrs r1,7
  rjmp .plus
  call neg8
  clc
  ret
.plus:
  clc
  sbrc r25,7
  sec
  ret

; Shift by r10 bits; down as if there were no sign.
@ up8
  tst r10
  breq .done
  call twice
  dec r10
  jmp up8
.done:
  ret

@ down8
  tst r10
  breq .done
  call half
  dec r10
  jmp down8
.done:
  ret

; Write a whole number, with the last digit found first.
@ digits
  mov r3,r25
  tst r25
  brpl .plus
  call neg8
.plus:
  clr r1
.next:
  clr r26
  ldi r27,64
.skip:
  tst r25
  brne .more
  mov r25,r24
  mov r24,r23
  mov r23,r22
  mov r22,r21
  mov r21,r20
  mov r20,r19
  mov r19,r18
  clr r18
  subi r27,8
  brne .skip
  rjmp .found
.more:
  call twice
  adc r26,r26
  cpi r26,10
  brlo .no
  subi r26,10
  inc r18
.no:
  dec r27
  brne .more
.found:
  subi r26,208
  push r26
  inc r1
  call any
  brne .next
  sbrs r3,7
  rjmp .write
  ldi r26,45
  push r26
  inc r1
.write:
  pop r18
  push r1
  push r2
  push r18
  call fn:rt_put_byte
  pop r18
  pop r18
  pop r1
  dec r1
  brne .write
  ret

; Ten times the number of r18 bytes at X, lowest first. Gives what goes beyond it.
@ tenfold
  mov r20,r18
  clr r18
  ldi r21,10
.more:
  ld r19,X
  mul r19,r21
  add r0,r18
  adc r1,r2
  st X+,r0
  mov r18,r1
  dec r20
  brne .more
  ret

; ---- real numbers of 64 bits, as all other computers have them ----
;
; Taken apart: the digits go to the top of 8 registers, with 11 more bits for rounding, and the
; exponent in r26 (for the first) and r30 (for the second), the signs in the top bit of r3 and r4.

@ apart
  mov r3,r25
  mov r26,r24
  mov r27,r25
  andi r27,127
  lsr r27
  ror r26
  lsr r27
  ror r26
  lsr r27
  ror r26
  lsr r27
  ror r26
  andi r24,15
  mov r0,r26
  or r0,r27
  breq .small
  ori r24,16
  rjmp .on
.small:
  ldi r26,1
.on:
  ldi r25,3
.more:
  add r18,r18
  adc r19,r19
  adc r20,r20
  adc r21,r21
  adc r22,r22
  adc r23,r23
  adc r24,r24
  dec r25
  brne .more
  mov r25,r24
  mov r24,r23
  mov r23,r22
  mov r22,r21
  mov r21,r20
  mov r20,r19
  mov r19,r18
  clr r18
  ret

@ swap
  mov r0,r18
  mov r18,r10
  mov r10,r0
  mov r0,r19
  mov r19,r11
  mov r11,r0
  mov r0,r20
  mov r20,r12
  mov r12,r0
  mov r0,r21
  mov r21,r13
  mov r13,r0
  mov r0,r22
  mov r22,r14
  mov r14,r0
  mov r0,r23
  mov r23,r15
  mov r15,r0
  mov r0,r24
  mov r24,r16
  mov r16,r0
  mov r0,r25
  mov r25,r17
  mov r17,r0
  mov r0,r26
  mov r26,r30
  mov r30,r0
  mov r0,r27
  mov r27,r31
  mov r31,r0
  mov r0,r3
  mov r3,r4
  mov r4,r0
  ret

; Both. With carry if one of them is endless or no number.
@ both
  call swap
  call apart
  call swap
  call apart
  push r24
  ldi r24,7
  mov r0,r24
  pop r24
  cpi r26,255
  cpc r27,r0
  breq .odd
  cpi r30,255
  cpc r31,r0
  breq .odd
  clc
  ret
.odd:
  sec
  ret

; Put together: digits, exponent r26 and sign r3.
@ together
  call any
  brne .some
  mov r25,r3
  andi r25,128
  ret
.some:
  tst r25
  brmi .high
  call twice
  sbiw r26,1
  rjmp .some
.high:
  tst r27
  brmi .tiny
  mov r0,r26
  or r0,r27
  brne .round
.tiny:
  ; Smaller than usual, so there is room for fewer digits.
  cpi r27,255
  brlt .none
  sbiw r26,1
.shift:
  bst r18,0
  call half
  brtc .even
  ori r18,1
.even:
  adiw r26,1
  brne .shift
  rjmp .round
.none:
  mov r25,r3
  andi r25,128
  clr r24
  clr r23
  clr r22
  clr r21
  clr r20
  movw r18,r20
  ret
.round:
  mov r0,r18
  mov r1,r19
  subi r18,0
  sbci r19,252
  sbci r20,255
  sbci r21,255
  sbci r22,255
  sbci r23,255
  sbci r24,255
  sbci r25,255
  brcs .kept
  ldi r25,128
  adiw r26,1
.kept:
  tst r0
  brne .up
  mov r0,r1
  ldi r31,7
  and r0,r31
  ldi r31,4
  cp r0,r31
  brne .up
  andi r19,247
.up:
  ; Did a small one become a usual one?
  tst r25
  brmi .usual
  clr r26
  clr r27
  rjmp .pack
.usual:
  mov r0,r26
  or r0,r27
  brne .pack
  ldi r26,1
.pack:
  cpi r26,255
  ldi r31,7
  cpc r27,r31
  brsh .endless
  mov r18,r19
  mov r19,r20
  mov r20,r21
  mov r21,r22
  mov r22,r23
  mov r23,r24
  mov r24,r25
  ldi r31,3
.down:
  lsr r24
  ror r23
  ror r22
  ror r21
  ror r20
  ror r19
  ror r18
  dec r31
  brne .down
  andi r24,15
  ldi r31,4
.along:
  add r26,r26
  adc r27,r27
  dec r31
  brne .along
  or r24,r26
  mov r25,r27
  sbrc r3,7
  ori r25,128
  ret
.endless:
  ldi r25,127
  sbrc r3,7
  ldi r25,255
  ldi r24,240
  clr r23
  clr r22
  clr r21
  clr r20
  movw r18,r20
  ret

@ nonumber
  call endless
  ldi r24,248
  ret

@ endless
  ldi r25,127
  sbrc r3,7
  ldi r25,255
  ldi r24,240
  clr r23
  clr r22
  clr r21
  clr r20
  movw r18,r20
  ret

@ rsub
  ldi r26,128
  eor r17,r26
  jmp radd

@ radd
  call both
  brcs .odd
  cp r26,r30
  cpc r27,r31
  brsh .order
  call swap
.order:
  movw r0,r26
  sub r0,r30
  sbc r1,r31
  ; Shift the smaller one down, and remember whether something was lost.
  tst r1
  brne .far
  ldi r31,66
  cp r0,r31
  brsh .far
  clt
.shift:
  tst r0
  breq .there
  sbrc r10,0
  set
  call halfb
  dec r0
  rjmp .shift
.far:
  call anyb
  clt
  breq .zero
  set
.zero:
  clr r10
  clr r11
  clr r12
  clr r13
  clr r14
  clr r15
  clr r16
  clr r17
.there:
  brtc .exact
  ldi r31,1
  or r10,r31
.exact:
  mov r0,r3
  eor r0,r4
  brmi .differ
  add r18,r10
  adc r19,r11
  adc r20,r12
  adc r21,r13
  adc r22,r14
  adc r23,r15
  adc r24,r16
  adc r25,r17
  brcc .done
  bst r18,0
  ror r25
  ror r24
  ror r23
  ror r22
  ror r21
  ror r20
  ror r19
  ror r18
  brtc .grew
  ori r18,1
.grew:
  adiw r26,1
.done:
  jmp together
.differ:
  call minus
  brcc .positive
  call neg8
  com r3
.positive:
  call any
  brne .done
  clr r25
  ret
.odd:
  ; Endless plus something is endless, but endless minus endless is no number.
  ldi r24,7
  cpi r26,255
  cpc r27,r24
  brne .second
  cpi r30,255
  cpc r31,r24
  brne .first
  mov r0,r3
  eor r0,r4
  brpl .first
  jmp nonumber
.first:
  jmp endless
.second:
  mov r3,r4
  jmp endless

@ rmul
  mov r0,r25
  eor r0,r17
  push r0
  call both
  pop r3
  brcs .odd
  call any
  breq .nothing
  call anyb
  breq .nothing
  add r26,r30
  adc r27,r31
  subi r26,254
  sbci r27,3
  push r27
  push r26
  clr r0
  clr r1
  clr r4
  clr r5
  clr r6
  clr r7
  clr r26
  clr r27
  ldi r30,64
.more:
  sbrs r10,0
  rjmp .no
  add r0,r18
  adc r1,r19
  adc r4,r20
  adc r5,r21
  adc r6,r22
  adc r7,r23
  adc r26,r24
  adc r27,r25
  rjmp .shift
.no:
  clc
.shift:
  ror r27
  ror r26
  ror r7
  ror r6
  ror r5
  ror r4
  ror r1
  ror r0
  ror r17
  ror r16
  ror r15
  ror r14
  ror r13
  ror r12
  ror r11
  ror r10
  dec r30
  brne .more
  movw r18,r0
  movw r20,r4
  movw r22,r6
  movw r24,r26
  pop r26
  pop r27
.level:
  tst r25
  brmi .high
  add r10,r10
  adc r11,r11
  adc r12,r12
  adc r13,r13
  adc r14,r14
  adc r15,r15
  adc r16,r16
  adc r17,r17
  adc r18,r18
  adc r19,r19
  adc r20,r20
  adc r21,r21
  adc r22,r22
  adc r23,r23
  adc r24,r24
  adc r25,r25
  sbiw r26,1
  rjmp .level
.high:
  call anyb
  breq .exact
  ori r18,1
.exact:
  jmp together
.nothing:
  clr r18
  clr r19
  movw r20,r18
  movw r22,r18
  clr r24
  mov r25,r3
  andi r25,128
  ret
.odd:
  jmp endless

@ rdiv
  mov r0,r25
  eor r0,r17
  push r0
  call both
  pop r3
  brcs .odd
  call any
  breq .nothing
.first:
  tst r25
  brmi .second
  call twice
  sbiw r26,1
  rjmp .first
.second:
  tst r17
  brmi .ready
  add r10,r10
  adc r11,r11
  adc r12,r12
  adc r13,r13
  adc r14,r14
  adc r15,r15
  adc r16,r16
  adc r17,r17
  sbiw r30,1
  rjmp .second
.ready:
  sub r26,r30
  sbc r27,r31
  subi r26,1
  sbci r27,252
  push r27
  push r26
  ldi r30,64
  clt
.more:
  brts .take
  call less
  brcs .no
.take:
  call minus
  sec
  rjmp .next
.no:
  clc
.next:
  adc r0,r0
  adc r1,r1
  adc r4,r4
  adc r5,r5
  adc r6,r6
  adc r7,r7
  adc r26,r26
  adc r27,r27
  clt
  call twice
  brcc .low
  set
.low:
  dec r30
  brne .more
  mov r30,r18
  or r30,r19
  or r30,r20
  or r30,r21
  or r30,r22
  or r30,r23
  or r30,r24
  or r30,r25
  in r31,63
  movw r18,r6
  movw r24,r26
  pop r26
  pop r27
  movw r22,r18
  movw r18,r0
  movw r20,r4
  sbrs r31,1
  ori r18,1
  sbrc r31,6
  ori r18,1
  jmp together
.nothing:
  clr r18
  clr r19
  movw r20,r18
  movw r22,r18
  clr r24
  mov r25,r3
  andi r25,128
  ret
.odd:
  cpi r26,255
  ldi r24,7
  cpc r27,r24
  breq .big
  clr r24
  rjmp .nothing
.big:
  jmp endless

; Compare: r26 is 255 if the first is less, 0 if they are the same, 1 if it is more, and 2 if one of
; them is no number.
@ rcmp
  call key
  brcs .none
  call swap
  call key
  brcs .none
  call swap
  call less
  breq .same
  ldi r26,255
  brlt .done
  ldi r26,1
.done:
  ret
.same:
  clr r26
  ret
.none:
  ldi r26,2
  ret

; Make a whole number that is larger for larger reals. With carry if it is no number.
@ key
  mov r0,r25
  andi r25,127
  ldi r26,240
  cp r2,r18
  cpc r2,r19
  cpc r2,r20
  cpc r2,r21
  cpc r2,r22
  cpc r2,r23
  cpc r26,r24
  ldi r26,127
  cpc r26,r25
  brcs .none
  sbrc r0,7
  call neg8
  clc
.none:
  ret

@ fromwhole
  mov r3,r25
  sbrc r25,7
  call neg8
  ldi r26,62
  ldi r27,4
  jmp together

; To a whole number, leaving out what is after the dot. It has to fit.
@ towhole
  call apart
  ldi r30,62
  ldi r31,4
  sub r30,r26
  sbc r31,r27
  tst r31
  brne .far
  cpi r30,64
  brsh .none
.shift:
  tst r30
  breq .there
  call half
  dec r30
  rjmp .shift
.there:
  sbrc r3,7
  jmp neg8
  ret
.far:
.none:
  clr r25
  clr r24
  clr r23
  clr r22
  clr r21
  clr r20
  movw r18,r20
  ret

; What is left after dividing, exactly.
@ rmod
  call apart
  push r3
  call swap
  call apart
  call swap
  pop r3
.first:
  call any
  breq .nothing
  tst r25
  brmi .second
  call twice
  sbiw r26,1
  rjmp .first
.second:
  tst r17
  brmi .order
  add r10,r10
  adc r11,r11
  adc r12,r12
  adc r13,r13
  adc r14,r14
  adc r15,r15
  adc r16,r16
  adc r17,r17
  sbiw r30,1
  rjmp .second
.order:
  cp r26,r30
  cpc r27,r31
  brlt .done
  clt
.more:
  brts .take
  call less
  brcs .no
.take:
  call minus
.no:
  clt
  cp r26,r30
  cpc r27,r31
  breq .done
  call any
  breq .nothing
  sbiw r26,1
  call twice
  brcc .more
  set
  rjmp .more
.done:
  jmp together
.nothing:
  mov r25,r3
  andi r25,128
  ret

; ---- the clock: 250000 steps a second, counted by timer 0 and what happens when it is full ----

@ tick
  push r0
  in r0,63
  push r0
  push r24
  push r26
  push r27
  ldi r26,14
  ldi r27,1
.more:
  ld r24,X
  subi r24,255
  st X+,r24
  brne .done
  cpi r26,19
  brne .more
.done:
  pop r27
  pop r26
  pop r24
  pop r0
  out 63,r0
  pop r0
  reti

@ steps
  in r0,63
  cli
  in r18,38
  lds r19,270
  lds r20,271
  lds r21,272
  lds r22,273
  lds r23,274
  sbis 21,0
  rjmp .fine
  cpi r18,255
  breq .fine
  sec
  adc r19,r2
  adc r20,r2
  adc r21,r2
  adc r22,r2
  adc r23,r2
.fine:
  out 63,r0
  clr r24
  clr r25
  ret

; ---- a sound: timer 2 turns a pin around each time ----

@ swing
  push r0
  in r0,63
  push r0
  push r26
  push r27
  lds r26,304
  clr r27
  lds r0,305
  st X,r0
  pop r27
  pop r26
  pop r0
  out 63,r0
  pop r0
  reti

; ---- servos: timer 1 ends one pulse and begins the next. At the place in global 44 are: which one it
; is, how many there are, and for each its port, its bit, and how long its pulse lasts ----

@ pulses
  push r0
  in r0,63
  push r0
  push r1
  push r24
  push r25
  push r26
  push r27
  push r30
  push r31
  lds r30,300
  lds r31,301
  ld r24,Z+
  ld r25,Z+
  cpi r24,255
  breq .begin
  ; End the pulse of this one.
  mov r0,r24
  add r0,r0
  add r0,r0
  clr r1
  add r30,r0
  adc r31,r1
  ld r26,Z+
  clr r27
  ld r0,Z+
  com r0
  ld r1,X
  and r1,r0
  st X,r1
  adiw r30,2
  inc r24
  cp r24,r25
  brne .next
  ; That was the last. Wait until 20 milliseconds are over.
  ldi r24,255
  sts 137,r24
  sts 136,r24
  lds r26,132
  lds r27,133
  subi r26,65
  sbci r27,156
  sts 133,r27
  sts 132,r26
  rjmp .keep
.begin:
  clr r24
.next:
  ld r26,Z+
  clr r27
  ld r0,Z+
  ld r1,X
  or r1,r0
  lds r26,132
  lds r27,133
  ld r0,Z+
  add r26,r0
  ld r0,Z
  adc r27,r0
  sts 137,r27
  sts 136,r26
  sbiw r30,3
  ld r26,Z
  clr r27
  st X,r1
.keep:
  lds r30,300
  lds r31,301
  st Z,r24
  pop r31
  pop r30
  pop r27
  pop r26
  pop r25
  pop r24
  pop r1
  pop r0
  out 63,r0
  pop r0
  reti

; Whether the second real is 0.
@ zerob
  mov r0,r17
  add r0,r0
  or r0,r10
  or r0,r11
  or r0,r12
  or r0,r13
  or r0,r14
  or r0,r15
  or r0,r16
  ret

; With carry if a real is too large for a whole number.
@ fits
  mov r26,r24
  mov r27,r25
  andi r27,127
  andi r26,240
  cpi r26,224
  ldi r30,67
  cpc r27,r30
  brsh .large
  clc
  ret
.large:
  brne .no
  ; The smallest whole number has the same size as the first that doesn't fit.
  tst r25
  brpl .no
  mov r0,r24
  andi r24,15
  or r24,r18
  or r24,r19
  or r24,r20
  or r24,r21
  or r24,r22
  or r24,r23
  mov r24,r0
  brne .no
  clc
  ret
.no:
  sec
  ret

; An item's number of 8 bytes in 2, or -1 if it is too large.
@ clip
  mov r0,r20
  or r0,r21
  or r0,r22
  or r0,r23
  or r0,r24
  or r0,r25
  breq .fine
  ldi r19,255
.fine:
  ret

; Copy bytes: where to, where from (also from the flash) and how many are on the stack.
@ copy
  pop r5
  pop r4
  pop r24
  pop r25
  pop r30
  pop r31
  pop r26
  pop r27
  push r4
  push r5
  sbrc r31,7
  rjmp .flash
.more:
  sbiw r24,1
  brlt .done
  ld r0,Z+
  st X+,r0
  rjmp .more
.flash:
  andi r31,127
.next:
  sbiw r24,1
  brlt .done
  lpm r0,Z+
  st X+,r0
  rjmp .next
.done:
  ret

; Nothing left to do, but lights, sounds and servos go on.
@ rest
  ldi r26,1
  out 51,r26
  sei
.again:
  sleep
  rjmp .again

; ---- wires that are pulled down and let go. Memory 312 to 316 has the port and bit of the data wire, the
; same for the beat, and how long to wait in between ----

; Send byte r18 over two wires. Then r18 is 1 if someone has taken it.
@ beam
  lds r26,312
  clr r27
  lds r20,313
  lds r30,314
  clr r31
  lds r21,315
  lds r24,316
  adiw r26,1
  adiw r30,1
  ldi r22,8
.bit:
  ld r0,X
  or r0,r20
  sbrc r18,7
  eor r0,r20
  st X,r0
  call .wait
  ld r0,Z
  eor r0,r21
  st Z,r0
  call .wait
  ld r0,Z
  eor r0,r21
  st Z,r0
  add r18,r18
  dec r22
  brne .bit
  ld r0,X
  or r0,r20
  eor r0,r20
  st X,r0
  call .wait
  ld r0,Z
  eor r0,r21
  st Z,r0
  call .wait
  sbiw r26,1
  ld r19,X
  and r19,r20
  ld r0,Z
  eor r0,r21
  st Z,r0
  ldi r18,1
  cpse r19,r2
  ldi r18,0
  ret
.wait:
  mov r25,r24
.more:
  dec r25
  brne .more
  ret

; Read a byte into r18. If r18 is 1 we want more after it.
@ hear
  mov r23,r18
  lds r26,312
  clr r27
  lds r20,313
  lds r30,314
  clr r31
  lds r21,315
  lds r24,316
  adiw r30,1
  ldi r22,8
.bit:
  call .wait
  ld r0,Z
  eor r0,r21
  st Z,r0
  call .wait
  add r18,r18
  ld r19,X
  and r19,r20
  cpse r19,r2
  inc r18
  ld r0,Z
  eor r0,r21
  st Z,r0
  dec r22
  brne .bit
  adiw r26,1
  ld r0,X
  sbrc r23,0
  or r0,r20
  st X,r0
  call .wait
  ld r0,Z
  eor r0,r21
  st Z,r0
  call .wait
  ld r0,Z
  eor r0,r21
  st Z,r0
  ld r0,X
  or r0,r20
  eor r0,r20
  st X,r0
  ret
.wait:
  mov r25,r24
.more:
  dec r25
  brne .more
  ret

; One bit over one wire: 0 holds it down for 65 millionths of a second. 1 only for a moment, and then r18
; says whether it went up, or someone else holds it.
@ slot
  lds r30,312
  clr r31
  lds r20,313
  in r21,63
  cli
  ldd r0,2
  or r0,r20
  eor r0,r20
  std 2,r0
  ldd r0,1
  or r0,r20
  std 1,r0
  tst r18
  breq .zero
  ldi r25,8
  call .wait
  call .free
  ldi r25,42
  call .wait
  ld r19,Z
  out 63,r21
  and r19,r20
  ldi r25,255
  call .wait
  ldi r18,0
  cpse r19,r2
  ldi r18,1
  ret
.zero:
  out 63,r21
  ldi r25,255
  call .wait
  ldi r25,90
  call .wait
  cli
  call .free
  out 63,r21
  ldi r25,20
.wait:
  dec r25
  brne .wait
  ret
.free:
  ldd r0,1
  eor r0,r20
  std 1,r0
  ldd r0,2
  or r0,r20
  std 2,r0
  ret

; Wait until the data wire is high (r18 is 1) or low, X millionths of a second at most. Gives how many it
; took, or -1. Each round takes 16 steps of the chip.
@ until
  lds r30,312
  clr r31
  lds r20,313
  cpse r18,r2
  mov r18,r20
  clr r22
  clr r23
.more:
  ld r0,Z
  and r0,r20
  cp r0,r18
  breq .there
  subi r22,255
  sbci r23,255
  adiw r30,0
  adiw r30,0
  tst r0
  cp r22,r26
  cpc r23,r27
  brcs .more
  ldi r18,255
  ldi r19,255
  ret
.there:
  mov r18,r22
  mov r19,r23
  ret

; The 5 bytes of a DHT11 or DHT22 go to X. Each bit is the wire going up, for 26 or 70 millionths of a
; second. Gives 1, or 0 if it stopped before.
@ air
  lds r30,312
  clr r31
  lds r20,313
  ldi r22,5
.byte:
  ldi r21,8
.bit:
  ldi r25,200
.low:
  dec r25
  breq .lost
  ld r0,Z
  and r0,r20
  breq .low
  ldi r25,210
.wait:
  dec r25
  brne .wait
  add r19,r19
  ld r0,Z
  and r0,r20
  breq .next
  inc r19
  ldi r25,200
.high:
  dec r25
  breq .lost
  ld r0,Z
  and r0,r20
  brne .high
.next:
  dec r21
  brne .bit
  st X+,r19
  dec r22
  brne .byte
  ldi r18,1
  ret
.lost:
  ldi r18,0
  ret

; Light the dots r18 in the byte at X, or make them dark.
@ paint
  ld r0,X
  or r0,r18
  st X,r0
  ret

@ wipe
  ld r0,X
  or r0,r18
  eor r0,r18
  st X,r0
  ret
