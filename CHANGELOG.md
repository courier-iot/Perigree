# Changelog

## v0.68.6

**Added**
- Loops hold the row or the shape that they work on in a register, instead of finding it again at every step

**Removed**
- Nothing

**Changed**
- Lists in lists and lists of shapes are about twice as fast as in v0.68.5 in the Speed test, and 25 to 30 percent faster in a second test of ours
- Small functions that call themselves are about a seventh faster. Very deep calls are as fast as before
- Loops with real numbers need fewer instructions on phones and other ARM devices
- Copying a list or shape before changing it is out of the way of the usual case, where nothing else uses it

## v0.68.5

**Added**
- `perigree test`: tests beside the code, where files, time, dice, pins and the web are only pretended. Examples: `examples/trust.peri` and `examples/race.peri`
- Tests can make up values (`for any`) and find the simplest one that goes wrong, cut the power at every change to a file (`cut`), and try every order of signals (`in any order`)
- `perigree test --keep` makes a test of a recorded crash
- `pledge`: something that is always true, in a body, a function or an `on`. If it isn't, the program stops and says what broke it
- `secret` and `reveal`: passwords and keys show as `<hidden>` and stay out of recordings
- `save_safely` saves a file so that the power can go at any moment
- `dock race` takes the first of several answers, and doesn't wait longer than you say
- `perigree profile` says which lines take the time and the memory, and when a program got slower than before (Linux only)

**Removed**
- Nothing

**Changed**
- Loops over lists are faster, by up to a third. Where a loop makes sure that a position is in the list, it isn't checked again
- A program built with `--open` has the tests of its source in it too, but only as text

## v0.68.0

**If a board is an ESP32-C3 and uses `pins.servo` or `pins.tone`, build its program again with this version.** See Changed.

**Added**
- `dock lights`: colored lights with a chip of their own (WS2812B), on an ESP32-C3 and an ESP32. Example: `examples/lights.peri`
- Answers that keep their shape: a guide allows a model only what fits a JSON schema, so that what comes out can always be read. `schema_of(Shape)` gives the schema of a shape,
  and `calls_of` one for tools
- `dock recall`: a memory that is searched by words and by meaning, and stays locked. Example: `examples/recall.peri`

**Removed**
- Nothing

**Changed**
- `pins.servo` and `pins.tone` on an ESP32-C3 counted with a clock twice as fast as it is, so by the chip's manual tones were an octave too low and servos got wrong pulses. The older ESP32 was right
- Small chips copy large pieces of memory about twice as fast

## v0.67.2

**Added**
- `dock motors` turns stepper motors with an ESP32-C3 or an ESP32: small ones through a ULN2003, and larger ones like a NEMA 17 through a driver
  board such as the A4988, DRV8825 or TMC2209. They get faster and slower gently, and up to six move together in a straight line
- `motors.home` finds the switch at the end, and `motors.guard` stops all motors when a switch opens

**Removed**
- Nothing

**Changed**
- Nothing

## v0.67.1

**If a program uses `dock forge` on a PC, build it again with this version.** With v0.67.0, about half of them crashed.

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- Programs with `dock forge` no longer crash on PCs with Intel and AMD processors, depending on how large the program is
- `forge.surprise` gives the average, as the reference says. It gave the sum, below zero
- A recording of a program with a window plays again also if the program listens for `canvas.sized`

## v0.67.0

Five steps of the mission at once: v0.63 to v0.67.

**Added**
- The bridge: `dock bridge` and `tool` offer what a program can do to an AI (MCP). Each tool only tells something, runs freely, or asks the owner each
  time. Every use goes into a log that shows if somebody changed it. Example: `examples/bridge.peri`
- The flight recorder: `perigree run --record` writes down all that comes into a program, and `--replay` runs it again with exactly that
- `perigree fix` repairs simple mistakes, and `perigree spec --json` gives the language as data
- Fields: `field of f32`, `f16`, `bf16`, `i8`, `u8`, `u16` and `i32` hold many small numbers, and are handed over without copying.
  `files.map` opens a file of any size at once; `files.save_field` and `files.append_field` save fields
- The forge: `dock forge` has 22 kinds of fast math on fields, up to what a language model needs, and weights with 8 or 4 bits. The results are the same
  to the last bit on each system. Example: `examples/small_mind.peri` runs a model without Python
- The crew: `crew of f(k) for k in a to b` works on all cores. What could get in each other's way is refused before the program runs
- `exp`, `log` and `raise`

**Removed**
- Nothing

**Changed**
- `canvas.dots`, `canvas.colors` and `canvas.forget` no longer end drawing on another layer
- On a computer, what a program with a window says with `screen.show` appears at once. When it drew all the time, it waited until the window closed
- `field`, `crew` and `tool` now start something in some places. They still work as names

## v0.62.7

Programs can paint dot by dot. Stellar Chart needs this.

**Added**
- `canvas.dots` makes a picture out of a list of colors, or puts new dots into one, fast enough for every frame
- `canvas.colors` gives the colors of all dots of a picture

**Removed**
- Nothing

**Changed**
- Nothing

## v0.62.6

A night of tests found a rare freeze of the camera.

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- An ESP32-CAM no longer waits without an end when the wires to its camera stay busy while it opens. It goes on after 20 thousandths
  of a second and tries once more. The guard had to restart the board for that about once in 250 openings

## v0.62.5

Boards that can be repaired from afar.

**Added**
- A board with `wifi.updates` answers three more words from those who know its code: `about` says whether its program is whole and how it does, `copy`
  sends a copy of it, and `restart` starts it again
- Programs for boards with Wi-Fi carry a sum, so a board can tell whether its program got damaged
- `examples/drones.peri` uses this: it keeps sealed copies of what runs on the boards, and brings a program back if a board lost it
- The mission plan has the way to a second core on another computer

**Removed**
- `examples/parts/guardian.peri`; `runner.peri`, `doctor.peri` and `notes.peri` take its place

**Changed**
- The Core runs all programs side by side, and Doctor Moon only repairs. When he goes down, the rest goes on. Before, he had started them. If you use these examples,
  stop the Core, replace all of them at once, and remove the folders `moon` and `core_keeps`
- Doctor Moon wakes the Core if it hangs, and the Core asks Linux to watch it

## v0.62.0

The vault, made to last.

**Added**
- `vault.lock_age` makes backups that the free tool age opens as well, and `vault.unlock_file` opens what age locked with a password
- `vault.codes` gives three recovery codes for a password, and `vault.recover` gives it back from any two of them
- `vault.new_password` changes the password of a locked file without locking everything again
- `vault.lock_twice` and `vault.unlock_twice`: our lock inside and that of age outside, with two passwords
- `tools/open_vault.py` opens all of these with nothing but Python, in case Perigree is gone one day
- The example `examples/strongbox.peri`, for phones and computers: lock and unlock files, make backups, codes and good passwords

**Removed**
- Nothing

**Changed**
- What `vault.lock` and `vault.lock_file` make with a password is much harder to guess: each guess takes 128 MB of memory (scrypt). **Programs made
  with older versions can't open it.** What they locked still opens here, and what is locked with a `vault.key` stays the same up to 16 MB
- Files are locked, unlocked and hashed in pieces, so they can have any size: 1.2 GB take 128 MB of memory instead of more than 2 GB
- If a file is damaged, the vault says where. Until a file is complete it is called `.part`, and nothing of it stays if something is wrong

## v0.61.6

**Added**
- When a board runs out of memory, it says how much it wanted, how much was left, and how large the largest piece was

**Removed**
- Nothing

**Changed**
- Small chips give out memory in exactly the sizes that are asked for. Before, everything above 1 KB was rounded up to 2, 4, 8 or 16 KB, so a
  camera board could run out with more than 20 KB free
- Sending a picture takes one piece of memory instead of three, and waits when there is no room instead of ending the program. What a board
  hears takes half as much
- `portal.graphics`: programs that calculate with a card from NVIDIA should get past problem 304. Their driver needs a socket of its own,
  which it may have now, but it still can't connect to anything. Together with `portal.internet` it doesn't get one
- `examples/card_check.peri` also tries the card without a wall, and says what stays shut

## v0.61.5

The second half of the harbor: machines in the house.

**Added**
- `portal.graphics(name, truth)`: a program behind the wall may use the graphics card, for calculations with NVIDIA, AMD and Intel. The
  devices that belong to the screen stay shut
- The example `examples/card_check.peri` finds out whether that works on a computer with a card from NVIDIA
- The example `examples/printers.peri`, for phones and computers: how far your printers are, and buttons to pause, go on and stop. It knows
  resin printers of the Creality Halot kind, filament printers with Klipper, and paper printers, to which it can send a page. It
  never starts a print by itself. `examples/parts/printers.peri` does the work, for programs of your own

**Removed**
- Nothing

**Changed**
- `portal.wall()` also says `graphics` where the wall holds the graphics card back, which is on Linux
- Doctor Moon tries a new program once more if it went down itself in the meantime. It took the new one for a damaged one before

## v0.61.0

The harbor, its first half. Printers and the graphics card behind a portal are in v0.61.5.

**Added**
- The dock `harbor`: a program can be a web server for this device, for the home network or for everyone. It answers at once, in
  pieces or with a file of any size, for up to 64 visitors at the same time
- Lines that stay open (WebSocket), both ways: a page can hold one to a program, and `harbor.call` opens one to a device such as a printer
- `files.more`, `files.line` and `files.close` read a file of any size line by line. One with 2.1 GB takes 13 MB of memory
- `camera.dark()`: whether it is so dark that a camera board had to turn its night setting on
- The example `examples/harbor.peri`: a page on which everyone at home can write to each other

**Removed**
- Nothing

**Changed**
- Reading JSON takes about a quarter of the memory it took, and is 4 times as fast. A `\u` without four proper signs after it is now a
  problem instead of an odd letter

## v0.60.2

**Added**
- `camera.tune(name, level)` for the camera of an ESP32: `exposure`, `brightness`, `contrast`, `color`, `night`, and `auto`, which keeps
  a room from getting dark when a bright window is in the picture
- `clock.memory()`: how much of a board's memory is left
- `clock.cause()` says after a crash what the problem was, on both ESP32s, like `crash: this chip has run out of memory`

**Removed**
- Nothing

**Changed**
- Boards need much less memory for each phone or computer that is connected: one that is quiet needs next to nothing. A camera board
  ran out of it with three of them and started again
- A board turns someone away for now when they wouldn't fit in any more
- A board that has run out of memory starts again after 10 seconds. It could hang until the guard restarted it
- A camera that doesn't answer no longer makes the board hang while it opens. It is switched off and on and tried once more

## v0.60.1

**Added**
- `canvas.hovered` says where a computer's mouse is while its button is up
- The keys `f1` to `f12` and `alt`

**Removed**
- Nothing

**Changed**
- `phone.copy` and `phone.paste` use the clipboard on Linux and Windows. Before, what was copied stayed inside the program
- When someone closes a window, `phone.hidden` comes first, so the program can still save
- Windows on Linux say which program they belong to, so the panel shows the right picture
- `page_up` and `page_down` go on while they are held down

## v0.60.0

**Added**
- The planetary shield, `examples/shield.peri`, its first step: a program for Linux that learns what is normal in the home network and
  warns about new devices, a changed or false router, programs that open a door, and wrong passwords. It only warns
- Every board with `wifi.updates` can be watched over the Wi-Fi: whoever has its code can see what it shows with `screen.show`
- `near.visit` joins one more room and stays in the others
- `wifi.tries()` and `wifi.trouble()`: how many tries it took to get into the Wi-Fi, and why the last ones failed
- `camera.wire(name, pin)` for the pins of a camera that you wire yourself
- `dice.seed`, `dice.share` and `dice.place`: random numbers that are the same each time, on every system
- `clock.ticks()`, a clock in billionths of a second

**Removed**
- Nothing

**Changed**
- An ESP32-C3 gets into the Wi-Fi much faster when a packet gets lost. It waited 10 seconds before it asked for its address again, and
  now asks every second. If it gets none in 20 seconds, it joins anew
- After a failed try the next one comes after 1 second and not after 3, for the first ten
- Someone who sends a new program gets in, even if a connection that broke off still holds the place
- `near.failed` tells a wrong code from a room that is full or was closed

## v0.59.1

**Added**
- The way to the ship's mind in `MISSION.md`: what comes in which update until goalpost 8, and how each step gets proven

**Removed**
- Nothing

**Changed**
- An ESP32-C3 doesn't crash anymore when a Wi-Fi doesn't answer in time and it tries again. It crashed with "Unknown error
  code: 12294", because the radio was still busy with the try before. The repair in v0.59.0 wasn't enough: the library
  only ends connections that were made, not tries
- If its radio doesn't get free by itself, only the radio gets switched off and on, and the program goes on

## v0.59.0

**Added**
- Names at the top of a file, like `light = 8`, for the whole program. All examples for boards have their pins there
- `clock.cause()` says why a board started: power, a freeze, a crash, low power, the cable or the program itself. After a
  crash in the part for Wi-Fi of an ESP32-C3 it also says what went wrong
- Sensors, clocks and the little screen notice a wire that stays low, and say which one, instead of giving zeros
- Doctor Moon and the Core write down each step: what went wrong, what they looked at, what they did, and when the program
  was up again

**Removed**
- Nothing

**Changed**
- An ESP32-C3 switches its radio off and on when it starts, so that it doesn't begin with what a freeze or a crash left behind
- When a Wi-Fi doesn't answer in time, an ESP32-C3 ends that try properly before the next one
- "the password is wrong" now also says that the Wi-Fi may not have answered in time
- A part that was interrupted and holds its wire gets freed before it is asked again

## v0.58.1

**Added**
- After an upload to an ESP32 or ESP32-C3 the whole program gets checked, not only what was new

**Removed**
- Nothing

**Changed**
- An upload that only had to write a part of a program could leave the part after it blank, since v0.56.0. The board then
  restarted all the time. Uploading once more with this version repairs such a board

## v0.58.0

**Added**
- An ESP32 or ESP32-C3 whose program hangs restarts by itself after 30 seconds and says so. Nothing has to be switched on
- `clock.frozen()` says how often that happened since the board got power
- `examples/guard.peri`, which hangs on purpose when BOOT is pressed

**Removed**
- Nothing

**Changed**
- A new program from the Wi-Fi that hangs three times before the board can be reached makes room for the one before
- A program for a small chip that only calculates for more than 30 seconds needs `clock.wait(0.0)` in between

## v0.57.0

**Added**
- Doctor Moon, `examples/doctor_moon.peri`: a guardian for programs on a Linux computer. It restarts what crashes or hangs, repairs
  what is damaged from sealed copies, tries new versions before they stay, and writes down what it did
- The Core, `examples/core.peri`, which does the same for Doctor Moon
- `tools.silent(name)` says how long ago a program gave its last sign of life
- `files.allow(path)` lets a file run as a program

**Removed**
- Nothing

**Changed**
- On Linux, programs started with the tools dock end together with the one that started them
- What a program without a window shows gets to a file or another program at once, and no longer only at the end

## v0.56.0

**Added**
- `src/deflate.rs`, our own way to make data smaller, as zips do it
- `tools/house.py`, which makes the house examples and some templates of Stellar Forge from one text

**Removed**
- Nothing

**Changed**
- Android apps are packed: a small one takes 193 KB instead of 771, and one with music and pictures about a third less
- Perigree itself is 4.7 MB instead of 6.5. What it brings along is packed until it is needed
- An ESP32 or ESP32-C3 gets its program packed over the cable and unpacks it by itself, so the first time with Wi-Fi takes a
  little more than half as long. If that fails, it gets it as before
- What Perigree builds is the same as before, apart from the packing

## v0.55.1

**Added**
- After writing to an Arduino Uno it says if something got lost on the way, and what the cable complained about

**Removed**
- Nothing

**Changed**
- If something gets lost on the way to an Uno, only that page is sent again. If the board has to restart, writing goes on at the
  same page instead of beginning again, for as long as it gets any further

## v0.55.0

**Added**
- Sensors on an Arduino Uno: DHT11, DHT22, DS18B20, HC-SR04, MPU6050, DS1302, DS3231, DS1307, infrared remotes and dials
- The little screen on an Arduino Uno, with an SSD1306 or an SH1106, at any two pins
- Ten examples for it, from `examples/uno_air.peri` to `examples/uno_station.peri`

**Removed**
- Nothing

**Changed**
- Programs for an Uno take 28 bytes more

## v0.54.0

**Added**
- `perigree connector`: lets an AI app use the boards at a computer, over the open standard MCP. It can look at a board, run a
  program on it, read what that says and send it a line, and read this guide; nothing else on the computer. Tailscale gives it
  a public address, everyone needs its key, all that is done shows on the screen, and it ends by itself after 2 hours
- `perigree lend`: a phone or another computer lends the board at its cable to a connector, over the Tailscale network

**Removed**
- Nothing

**Changed**
- Nothing

## v0.53.1

**Added**
- `perigree flash` begins again by itself if an Uno loses track, and says when to press the red button

**Removed**
- Nothing

**Changed**
- An Uno is spoken to only once its loader listens. Before, it got too much at once and started its old program, so
  `perigree flash` said that the board stopped answering

## v0.53.0

**Added**
- `--for uno`: programs for an Arduino Uno and boards built like it, with `pins`, `clock`, `dice` and `screen`. All of it is
  Perigree's own, down to the calculations with reals; no Arduino libraries and no other compiler
- `perigree flash` writes them to the board, from Linux and from Stellar Forge IDE, and `perigree board` tells an Uno
- Ten examples, from `examples/uno_blink.peri` to `examples/uno_servo.peri`

**Removed**
- Nothing

**Changed**
- `perigree flash` and `perigree board` first ask a board with a CH340 whether it is an Uno, because both kinds can have one

## v0.52.3

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- `sensors.claps` counts claps close to the microphone. How much high sound a clap has differs more than the rules of v0.52.2
  allowed, so they left out about half of them

## v0.52.2

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- `sensors.claps` has new rules, tried with recordings of real claps and of voices, dogs, doors, steps and dishes. It no longer
  counts too many, and knocks, steps and barking count as claps much less often
- Numbers from the microphone that are wrong because its wires disturb each other are left out, also from `sensors.loud`
- A display changes the signals on its wires less abruptly, which disturbs wires beside them less
- In `examples/sound_screen.peri` the line sweeps over the old ones, so much less has to be sent to the display

## v0.52.1

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- `sensors.claps` counts right beside a display. Drawing took so long that parts of the sound got lost; now the chip goes on
  listening while it draws
- It also hears claps better in a loud room, because it listens for their sharp part, and a wire that disturbs its neighbor
  no longer confuses it
- `display.box` is many times faster
- In `examples/little_screen.peri` the moon takes 60 seconds to go around, and the planet counts how often it did

## v0.52.0

**Added**
- `dock display`: small screens of 128 x 64 dots with four pins, for the ESP32 and the ESP32-C3. It has letters in four sizes,
  lines, boxes and dots, and finds out by itself whether the screen has an SSD1306 or an SH1106
- `examples/little_screen.peri` tries one out, and `examples/sound_screen.peri` shows on it what a microphone hears

**Removed**
- Nothing

**Changed**
- Calling many small functions takes about a fifth less time in our test on a PC, because a function no longer clears room
  that it doesn't need to. Programs for small chips are up to 4 KB smaller for the same reason

## v0.51.0

**Added**
- `wifi.host(name, password)`: an ESP32 opens a Wi-Fi of its own, which up to 10 boards can join without a router. It can be
  in another Wi-Fi at the same time
- `wifi.opened(address)` says when it's open, and `wifi.guests()` how many are in it
- `examples/servo_limits.peri`: mark how far two servos can go, then both swing between those places

**Removed**
- Nothing

**Changed**
- `examples/house_hub.peri` can open its own Wi-Fi for the lights and plugs: write a password for it at the top. A backup
  opens the same one if the first controller is gone
- `examples/camera_neck.peri` keeps to the places marked with `examples/servo_limits.peri`
- Programs with Wi-Fi for the ESP32 are 40 KB larger, except those with a camera

## v0.50.0

**Added**
- `pins.servo(pin, degrees)`: turns a servo like the SG90 to a place from 0 to 180 degrees
- `sensors.loud(beat, side, data)`: how loud it is in decibels, with an INMP441 microphone
- `sensors.claps(beat, side, data)` and the signal `sensors.clapped(times)`: counts claps
- `examples/servo.peri` and `examples/ears.peri` try those out
- `examples/camera_neck.peri`: a second board with two servos turns the camera, from the app
- `examples/house_ears.peri`: clap twice, and the lights of the house go on or off

**Removed**
- Nothing

**Changed**
- `examples/camera_board.peri` and `examples/camera_view.peri` know the neck: hold a finger at an edge of the picture to look
  that way. Update both together for that
- Two dials and a sound at the same time no longer get in each other's way

## v0.49.0

**Added**
- `wifi.updates(name, code)`: a board takes a new program over the Wi-Fi from whoever knows the code, without a cable.
  Stellar Forge IDE and `examples/update_boards.peri` can send one
- `wifi.update(path)`: the same from a file on the board's memory card
- `near.update(who, path)` sends a program to such a board from a phone or computer
- A board goes back to its old program by itself if the new one stops, or can't be reached within 4 minutes

**Removed**
- Nothing

**Changed**
- Programs with Wi-Fi have two halves of the flash for that, so each board needs the cable once more to get this version
- Phones keep their Wi-Fi awake while a `near` room is open or joined. Before, what came could wait for a tenth of a second
- A camera board with memory beside its chip has more of a picture on the way at once, which makes large ones faster
- An ESP32 tries twice with all its strength to join a Wi-Fi before it tries a quiet way, which it then keeps
- A `near` room on a small chip takes 4 KB less memory, and long messages up to 18 KB less
- `examples/camera_view.peri` leaves the camera while it's out of sight, comes back at once, and shows how strong the
  board's Wi-Fi is and how long it has been running

## v0.48.0

**Added**
- The camera dock works with an OV7670 that is wired to an ESP32 board, without memory beside its chip: 320 x 240 dots, live
  over Wi-Fi, with the same programs. SPEC.md has the wiring
- `perigree board --closer` and `pins.beside()` find such a camera too

**Removed**
- Nothing

**Changed**
- Live pictures come faster: the next one is on its way while the last one arrives, and the camera takes another meanwhile. Update
  `examples/camera_board.peri` and `examples/camera_view.peri` together for that; each also works with the older other one
- `perigree board --closer` finds the memory beside an ESP32. It looked at the wrong pin before and never saw it

## v0.47.0

**Added**
- `perigree board` says which board is connected: the chip and its revision, cores, memory, size and maker of its flash, address,
  USB chip, what is on it now, and which pins to use. Nothing on it gets erased
- `perigree board --closer` and `pins.beside()` also find a camera, a memory card and more memory beside an ESP32

**Removed**
- Nothing

**Changed**
- `examples/camera_view.peri`: more taps on DELETE than there are photos no longer turn the camera's picture. TURN is at the
  same place, and took them
- A camera keeps the way its picture is turned when its size changes

## v0.46.2

**Added**
- `camera.mirror`, which swaps left and right in what a camera board shows

**Removed**
- Nothing

**Changed**
- Pictures from an OV3660 camera are the right way around now, instead of mirrored, and their colors are calmer
- Small chips use freed memory for anything again, not only for pieces of the same size. Before, a board could run out of
  memory and start anew after building long texts or lists
- `examples/camera_board.peri` and `examples/camera_view.peri`: turning the picture goes through all four ways it can be, and a
  memory card can have any number of photos, in folders of a hundred. The newest 250 can be looked at. Update both together

## v0.46.1

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- A device no longer hangs up on one that sends a large picture or text in the very moment it joins with `near`
- On Windows, a program that yours started no longer keeps your place for `near` rooms after yours has ended

## v0.46.0

**Added**
- The `camera` dock on the ESP32-CAM: it sends what it sees over Wi-Fi with `camera.show`, and saves photos to a memory card.
  `camera.wide`, `camera.flip` and `camera.problem` belong to it
- `near.show`, `near.picture`, `near.keep` and `near.showed`: devices show each other pictures, on every system
- `examples/camera_board.peri` and `examples/camera_view.peri`: a camera board, live on phones and computers, whose photos can
  be looked at, saved and deleted from there

**Removed**
- Nothing

**Changed**
- Memory cards at small chips are read and written about four times faster

## v0.45.1

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- `near.search` finds rooms from a computer with a firewall too, and in every network that the computer is in, by cable or
  Wi-Fi. On phones and computers it asks each address by itself if nobody answers within 2 seconds
- `examples/house_server.peri` says so when a firewall may keep the lights out

## v0.45.0

**Added**
- Small chips keep files in their own flash, without a memory card: `files.save`, `read` and the others just work, up to
  4 KB in all, and a power cut never damages what was there
- `examples/house_server.peri`, a controller for the house on a computer or server, and ranks: a backup takes over within
  about 15 seconds when the controller is gone, and hands back when it's there again

**Removed**
- Nothing

**Changed**
- The lights, the controller and the app of the house examples remember everything through a power cut
- Programs for the ESP32-C3 without Wi-Fi have 6 KB less memory, which its own functions need

## v0.44.0

**Added**
- `examples/house_hub.peri`, `house_part.peri` and `house.peri`: one board runs all lights and plugs of a house, and phones
  and computers see them in one list. Each goes on alone when the others drop out, and catches up when they are back

**Removed**
- Nothing

**Changed**
- Joining a `near` room again with the same code no longer works out the key again, which took small chips seconds
- The older ESP32 works out that key several times faster

## v0.43.0

**Added**
- The `wifi` and `near` docks for the older ESP32, as on ESP-32U and ESP-32S boards and camera boards. All small chips can
  now talk with each other, with phones and with computers, without a cable

**Removed**
- The trial app `uplink-trial`, which GitHub made with each build. `examples/uplink.peri` stays

**Changed**
- A program with Wi-Fi runs the older ESP32 at 240 MHz. Without it, that stays at 40

## v0.42.2

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- An app on a phone no longer freezes when a tool that it runs, such as the one that talks with a chip, takes long to end
- An app on a phone no longer freezes while its next `clock.ring` is a second or more away
- `perigree flash` lets go of a chip at a phone's cable by itself, instead of being stopped in the middle of something

## v0.42.1

**Added**
- `files.format_card` erases a memory card and makes it FAT32, whatever was on it and also above 32 GB
- When an ESP32 can't take a new program because something holds its pin 2 high, `perigree flash` says so, and goes on by
  itself when that ends. On a camera board, a memory card that was in use does this

**Removed**
- Nothing

**Changed**
- The problem with a card that isn't FAT names `files.format_card`

## v0.42.0

**Added**
- `--for esp32`: programs for the older ESP32, as on ESP-32U, ESP-32S and ESP32-CAM boards, with pins, sensors, memory cards
  and the cable dock. Its processor is of another family, Xtensa, and speaks another language
- `perigree flash` and the cable dock work through the USB parts of other boards: CP210x, CH340 and CH9102, also on phones

**Removed**
- Nothing

**Changed**
- `perigree flash file.peri` looks which chip is there, and builds for that

## v0.41.3

**Added**
- When a chip can't find its Wi-Fi, `wifi.failed` says which names it does see and how strong they are

**Removed**
- Nothing

**Changed**
- Goalpost 2, Orbit, is reached: a light on a real ESP32-C3, moved from a phone over Wi-Fi

## v0.41.2

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- When an answer of a chip gets lost while a program is written to it, Perigree connects again by itself, up to three
  times, and only writes what is still missing

## v0.41.1

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- Programs with Wi-Fi don't stop with "Stack overflow detected" on a real ESP32-C3 any more. The part for the radio took
  the program's own stack for a mistake

## v0.41.0

**Added**
- The `wifi` dock: an ESP32-C3 joins a Wi-Fi, and joins it again by itself when it was lost
- The `near` dock on small chips: a chip opens a room or joins one, and talks with phones, computers and other chips
  without a cable. It is locked with a code, as everywhere
- `near.family`: programs with different names find each other
- The examples `house_light.peri` and `house_remote.peri`
- The folder `radio`, with the source of the part for Wi-Fi

**Removed**
- Nothing

**Changed**
- `perigree flash` compares first, and only writes the pieces of 64 KB that are new
- A chip with Wi-Fi starts again by itself 10 seconds after a problem

## v0.40.0

**Added**
- The `cable` dock: a chip and an app on a phone or a Linux computer send each other texts over the USB cable
- The `sensors` dock for small chips: DHT11 and DHT22, DS18B20, HC-SR04, MPU6050, the clocks DS1302, DS3231 and DS1307,
  infrared remote controls, and rotary encoders
- `pins.tone` for a passive buzzer
- `files.card`: the `files` dock works on a small chip, with a FAT16 or FAT32 memory card
- `tools.open` and `tools.say`: tell a tool more while it runs
- The examples `board_talk.peri`, `board_remote.peri` and `heat_card.peri`

**Removed**
- Nothing

**Changed**
- `perigree listen` and `flash` show the messages of a chip to an app with a » in front
- After a tool has used a chip, an app lets go of it, so that others can use it

## v0.39.1

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- `tools.board` notices when a chip was unplugged and plugged in again. Many phones give it the same name again, so an
  app went on with a connection that led nowhere. Apps have to be built again for this
- The first words of a program on a chip aren't lost any more while `perigree flash` starts it

## v0.39.0

**Added**
- Small chips sense: `pins.watch` with the signal `pins.changed`, `pins.volts`, `pins.pulse`, and `pins.heat`, the
  thermometer inside the chip
- `pins.glow` lets a light shine a little, without flicker and without keeping the program busy
- The example `sense.peri`

**Removed**
- Nothing

**Changed**
- A program on a chip goes on after its mission while it watches a pin

## v0.38.1

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- `perigree flash` restarts an ESP32-C3 before it speaks to it. A board whose program was already running didn't
  listen, so only the first program could be written

## v0.38.0

**Added**
- Phones can write programs to an ESP32-C3 at their USB cable: `tools.board` opens it, and `perigree flash` with the
  port that it gives does the rest
- `tools.wrote`: what a tool writes arrives while it still runs
- `--steps`, for `build` and `flash`: lines with a number from 0 to 100 and what is being done
- `perigree check --for esp32-c3` says when a program uses what a small chip doesn't have

**Removed**
- Nothing

**Changed**
- Nothing in programs that were there before

## v0.37.0

**Added**
- Programs for the ESP32-C3, a small chip, with no operating system below them: `--for esp32-c3`. A program that
  shows a line of text takes 8 KB
- `perigree flash` puts a program on a chip over USB, checks that it arrived, and shows what it says. It needs Linux
  and no other tools
- `perigree listen` shows what a chip says and sends what you type
- The `pins` dock: `pins.turn` and `pins.read`
- `clock.wait`, on every system
- An example: `blink.peri`

**Removed**
- Nothing

**Changed**
- Nothing in programs that were there before

## v0.36.0

**Added**
- `phone.back_leaves`: when going back would leave the app, Android shows what is behind it while a finger still moves
- `phone.dark_signs`: a dark clock and dark signs at the edges, for apps with a light page
- `--launch`: the color behind an app while it starts

**Removed**
- Nothing

**Changed**
- Nothing in programs that were there before

## v0.35.0

**Added**
- `videos.picture`: a video that the music dock plays moves on the canvas, in any place and size
- `music.words`, `music.genre` and `music.size`: the lyrics inside a song's file, its genre, and how large it is
- `music.remove_all`: deletes several songs with one question
- `phone.volume` and `phone.set_volume`, `phone.metered` and `phone.country`
- `files.room`: how much space is free

**Removed**
- Nothing

**Changed**
- Nothing in programs that were there before

## v0.34.0

**Added**
- Videos have a player of their own: buttons in your app's colors, two taps to skip or pause, moving a finger for
  brightness and volume, whole or filled screen, a small window, and the way the video is turned
- `videos.title`, `videos.colors`, `videos.subtitles` (`.vtt` and `.srt`), `videos.begin_at`, `videos.neighbors` with the
  signal `videos.turned`, `videos.place`, `videos.playing` and `videos.close`
- `videos.song`: lets the music dock play only the sound of a video, with a picture from it as the cover

**Removed**
- The standard buttons of Android on videos

**Changed**
- `videos.all` has the videos that the app itself kept without any permission, from Android 10 on
- `videos.watch` and `videos.open` show another video on the same screen if one is open

## v0.33.0

**Added**
- `canvas.save`: saves a picture, or what you drew on a layer, as a JPEG file
- `music.picture`: the picture that the notification and the lock screen show with the music

**Removed**
- Nothing

**Changed**
- `music.label` also counts for a song that is still getting ready, until the next one plays

## v0.32.0

**Added**
- Photos from cameras are turned the right way up: `canvas.load` and `canvas.open` follow the note that a JPEG has
  about how it was held

**Removed**
- Nothing

**Changed**
- Nothing

## v0.31.1

**Added**
- Nothing

**Removed**
- Nothing

**Changed**
- Android: MP3 stations are played by Perigree's own player from the start too, so changing between AAC and MP3 is as
  quick as between two of the same. Android's player gets the other kinds, and is the reserve
- Stations begin after less waiting: 0.7 seconds of music instead of 1.5
- When a station sends two titles quickly, the newer one isn't lost

## v0.31.0

**Added**
- Android: Perigree's own radio player. It plays AAC and MP3 streams that Android's player doesn't get to play

**Removed**
- Nothing

**Changed**
- An AAC station begins as soon as it sends music. An MP3 station that Android's player hasn't started within a few
  seconds is played by ours
- If a station hangs up while it plays, it's tuned in again by itself
- A station that refuses says with which code, like 403

## v0.30.0

**Added**
- `phone.last_end`: why Android ended the app last time

**Removed**
- Nothing

**Changed**
- A radio station that can't be reached says so, and why: before, Android's player could keep the app waiting for good
- Tuning in to another station doesn't hold up the app anymore while the last one still tries to connect
- After asking a station for its title, the line is closed again

## v0.29.0

**Added**
- `widget.buttons`: parts of the widget that work without opening the app, even if it isn't running. The program then
  begins without a screen, and gets one when someone opens the app

**Removed**
- Nothing

**Changed**
- A widget with buttons gets a new picture after the phone was restarted
- What `music.label` says about a radio station stays when the station begins to play

## v0.28.0

**Added**
- `files.part` and `files.add_base64`: send and put together files of any size, piece by piece
- `files.size`
- `music.copy`: a song as a file of your own, wherever the phone keeps it

**Removed**
- Nothing

**Changed**
- Programs with a camera, photos or videos in them now also run on computers. There, these docks are never allowed and
  have nothing, so one program works everywhere
- `near.address` gives the address in the Wi-Fi, also on a phone that shares its mobile internet as a hotspot
- A test that gets stuck is stopped after two minutes and says which program it was, so a build on GitHub no longer
  waits for hours

## v0.27.0

**Added**
- Pictures come in step with the phone's screen, and Android is told how long each one takes, so that it runs the
  processor fast enough for them

**Removed**
- Nothing

**Changed**
- On phones, `music.play` no longer holds up the program: the song gets ready in the background. Until then
  `music.playing` is true, `music.position` is where it will begin, and `music.length` is 0
- `music.playing`, `music.position` and `music.length` cost next to nothing now, also when asked for every picture
- What others show about the music follows half a second after it while the app is in sight
- A picture is only shown if something was drawn

## v0.26.0

**Added**
- `music.ready`: phones get covers in the background, so that lists don't stop while they scroll
- Music goes on when someone swipes the app away while it plays, and opening the app comes back to it. If it's
  paused then, the app ends after ten minutes

**Removed**
- Nothing

**Changed**
- Drawing is much faster: soft light, gradients, turned and stretched pictures, big outlines and the built-in letters.
  Everything looks exactly the same
- A fast finger no longer piles up work: `canvas.moved` comes once for each picture, with the newest place
- An app no longer closes when Android makes a new screen for it, for example after the wallpaper's colors changed
- The picture for the notification comes a moment after the song, instead of holding it up
- Computers with more than about 800 songs no longer crash

## v0.25.0

**Added**
- `portal.setting` and `portal.tool`, `files.unpack` and `files.full`: large programs like Python with all their files
  now run inside an app, behind the wall
- `examples/uplink.peri` downloads with yt-dlp on phones and computers, and `tools/uplink_tools.sh` gets what it needs.
  GitHub makes a trial app of it, called `uplink-trial`
- `dock page`: web pages inside an app, for signing in, with `page.cookies`
- `vault.keep`, `vault.kept` and `vault.drop`: secrets locked by the phone's own safe place for keys
- `phone.old_secret`, so that a rebuilt app can open what its older self had locked
- `fx.even` for even loudness, and `fx.listen` and `fx.levels` to draw the sound
- `music.plugged`: headphones, a speaker or a car was connected
- `phone.small`, and videos go on in a small window when someone leaves them
- `files.unzip` makes the links that are in a zip, if they stay inside the folder, and lets programs in it run

**Removed**
- Nothing

**Changed**
- `portal.open` and `portal.tool` look in the same places

## v0.24.0

**Added**
- Apps can be signed with keys made by `keytool`, Android Studio or a phone (`.jks`, `.keystore`, `.p12`), with `--alias`
  and the password in `PERIGREE_KEY_PASSWORD`
- `phone.old_settings`, so that a rebuilt app keeps the settings of its older self
- `phone.asked` with `--answers`: texts and links shared from other apps, "play this" from assistants, and requests of
  your own apps
- `phone.has`, `phone.tell` and `phone.share`, with `--knows`, to deal with other apps
- `dock widget`: a picture on the home screen with parts to touch, with `--widget` for its size
- `music.buttons` and `music.pressed`: heart, shuffle and repeat in the notification and on the locked screen
- `examples/beacon_board.peri`

**Removed**
- Nothing

**Changed**
- A missing `.jks`, `.keystore`, `.p12` or `.pfx` file is a problem now, instead of making a new key with that name

## v0.23.0

**Added**
- Gradients: `canvas.linear`, `canvas.radial` and `canvas.sweep`, for every shape and for letters
- Curves: `canvas.new_path`, `move_to`, `line_to`, `curve_to`, `bend_to`, `arc_to`, `close_path`, `fill` and `stroke`
- Bold letters with `canvas.bold`, and fonts of your own with `canvas.font` and `canvas.use_font`
- Layers, to draw something once and use it often: `canvas.layer` and `canvas.draw_on`
- `music.file`, `music.added` and `music.track`, which tell more about songs
- `music.remove`, `music.keep` and `videos.keep`, to delete songs and to save downloads for all apps
- `examples/nebula.peri`, which shows the new drawing

**Removed**
- Nothing

**Changed**
- The plan in the README lists what the new Stellar Disc needs first

## v0.22.0

**Added**
- `examples/speed.peri`, which measures how fast a device is
- The planetary shield, a goalpost in `MISSION.md`, and rules for how it learns

**Removed**
- Nothing

**Changed**
- Real numbers stay in the processor's own registers for them: calculations are up to three times faster
- Intel and AMD programs keep twice as many whole numbers in registers
- See-through shapes are drawn four dots at a time, about ten times faster
- Long lists grow without being copied on Linux and Android
- Changing items in lists and shapes, and the support code in every program, takes fewer steps

## v0.21.0

**Added**
- `dock portal`: run programs in any language next to yours, behind a wall, and talk to them line by line
- Crash recovery: `portal.mend` starts a failed program again, waiting longer each time
- Rules for each portal: internet, folders, memory and time, with `portal.wall` to ask what holds here
- Portals on other devices: `portal.offer` and `portal.reach`, over the encrypted connection of `near`
- `examples/fetcher.peri`, which fetches songs with yt-dlp in a portal

**Removed**
- Nothing

**Changed**
- The plan in the README follows the mission

## v0.20.0

**Added**
- Ogg files with Vorbis or Opus in them play on Linux and Windows: `.ogg`, `.oga` and `.opus`
- Their titles, artists, albums, lengths and covers in song lists
- Ogg radio streams, following each new song in the stream
- `licenses/libopus.txt`, carried by programs on computers that play music

**Removed**
- Nothing

**Changed**
- `music.folder` also finds `.ogg`, `.oga` and `.opus` files, and `music.radio` also takes Ogg streams
- The SPEC says which Opus doesn't play yet: speech or low-bitrate Opus (SILK), whose moments are silent

## v0.19.0

**Added**
- The `music` dock on Linux and Windows: song lists, titles, covers, playing, seeking and radio
- The `fx` dock on Linux and Windows, with every effect that phones have
- Our own code for MP3, AAC, FLAC and WAV, so nothing has to be installed
- JPEG pictures on Linux and Windows
- `music.folder` and `music.save_wav`

**Removed**
- Nothing

**Changed**
- Music programs for phones, such as `examples/star_player.peri`, run on computers without changes

## v0.18.0

**Added**
- `music.radio`: plays stations from the web, and says what is on
- `dock fx`: equalizer, bass, width, loudness, echo, speed, pitch, balance and fading between songs
- `dock videos`: the videos on a phone, shown on the whole screen, also from the web
- `dock camera`: what the camera sees, photos, the light, and QR codes
- `dock codes`: reads and makes QR codes on every system
- Examples: a radio and a code scanner

**Removed**
- Nothing

**Changed**
- Songs play without `fx` as before; programs that have something called `fx`, `videos`, `camera` or `codes`
  keep working, unless they use that dock

## v0.17.0

**Added**
- `dock vault`: locks texts and files with a password, and makes keys and SHA-256 sums
- `dock photos`: the photos on a phone, small and large
- `dock near`: phones and computers on the same Wi-Fi talk to each other, encrypted and without a server
- `canvas.picture_width`, `canvas.picture_height` and `files.save_base64`
- An example with a wall of photos

**Removed**
- Nothing

**Changed**
- Programs that already have something called `vault`, `photos` or `near` keep working, unless they use that dock

## v0.16.0

**Added**
- `files.zip` and `files.unzip`
- `web.fetch`, which gets a file with headers of your own
- `phone.preview` and `--preview`: an app can show another program without installing it, kept inside one folder
- `tools.run` with a downloaded program, also in apps
- `perigree actions`, a list of all actions and signals for editors

**Removed**
- Nothing

**Changed**
- `files.remove` also deletes a folder, if nothing is in it

## v0.15.0

**Added**
- `web.upload`, which sends any file
- `files.read_base64`, for websites that want files as text
- `--backup`, for apps whose data may go into the phone's Google backup

**Removed**
- Nothing

**Changed**
- What an app saves stays on the phone, unless it is built with `--backup`

## v0.14.0

**Added**
- `phone.keyboard`: the phone's own keyboard, and keyboards connected to a phone
- `phone.copy` and `phone.paste`
- The `tools` dock, which runs other programs, and `--tools` to pack them into an app
- `phone.install`, which hands a finished app to Android
- `files.packed`, for texts from the `--with` folder
- The keys `home`, `end`, `page_up`, `page_down` and `delete`
- Perigree itself for ARM Linux, which also runs inside Android apps
- A license: MIT

**Removed**
- Nothing

**Changed**
- `read Shape from files.read(path) else ...` now also covers a missing file, as the reference said
- Arrow keys and `delete` repeat while they are held down

## v0.13.0

**Added**
- `music.background`: music goes on out of sight, with buttons in the notifications, on the locked screen and on headphones
- `music.next`, `music.previous` and `music.label`; music pauses for calls and when headphones are pulled out
- `phone.notify`, `phone.remind` and `phone.forget`
- `phone.work` and `phone.rest`, to finish other work out of sight, and `phone.hide`
- `phone.pick` and `phone.export`, to choose files on phones and computers
- `clock.ring`, `clock.forget` and the signal `clock.rang`

**Removed**
- Nothing

**Changed**
- The language is now spelled Perigree, and so is its command. Keys and open builds from before still work
- An app without an `--id` gets one that starts with `app.perigree`, so phones see it as a new app
- Empty answers from the web are now really empty on Windows
- Star Player keeps playing in the background
- Opening an app from a notification never starts it twice

## v0.12.0

**Added**
- The `web` dock: `get`, `ask`, `save` and `read`, on Linux, Windows and Android
- `to_json(value)` and `read Shape from text`, to save and load shapes, lists and tables
- `read_json` and `json_text` and others, for data from websites
- `fail` in your own functions, which `else` can catch
- Typing on the canvas, with a keyboard on phones: `canvas.typing` and `canvas.typed`
- `canvas.triangle`, `canvas.only`, `canvas.everywhere`, `canvas.open` and `canvas.forget`
- Text tools: `part`, `find`, `starts`, `ends`, `replace`, `trim`, `upper`, `lower`, `code`, `letter`, and `has` for text
- `sort`, `floor`, `power` and `angle`
- Dates: `date_of`, `time_of`, `read_time` and `clock.local`
- `files.make_folder`, `files.move` and `phone.open`
- `examples/release_radar.peri`, which shows the newest releases of GitHub projects

**Removed**
- Nothing

**Changed**
- Holding down backspace on a computer sends `canvas.pressed` again and again
- `part`, `find`, `sort`, `trim`, `starts`, `ends`, `code`, `letter` and `to_json` are now built in, so functions can't have those names

## v0.11.0

**Added**
- The canvas works in a window on Linux and Windows, from the same file as on phones
- Keyboard and mouse wheel signals, and `canvas.window` to choose a size
- Sound on Linux and Windows
- Tables: `["Ana" to 31]`, with `has`, `keys` and `remove`
- `else` after something that can fail, with another value or steps
- `use "other.peri"` for programs in several files
- `examples/word_count.peri`

**Removed**
- The rule that text couldn't be used inside `{ }` in text

**Changed**
- `perigree run` also runs programs that draw or make sounds
- Star Catch can be played with the arrow keys
- Pictures drawn at their own size are exact
- `has` and `keys` are now built in, so functions can't have those names
- Problems as JSON say which file they are in

## v0.10.0

**Added**
- The `sound` dock: tones, slides, noise and sound files
- The `music` dock: the songs on a phone, their covers, and playing them
- The `phone` dock: shaking, staying awake, the back button, and going out of sight
- Pictures on the canvas, also round and turning, and `--with` to pack files into an app
- `examples/star_player.peri`, a music player

**Removed**
- Nothing

**Changed**
- Star Catch has sounds, shows lives as ships and remembers the best score
- Apps draw nothing while out of sight, and never show a half-finished picture on return

## v0.9.0

**Added**
- The `canvas` dock for Android apps: shapes, glows, letters, touch and animation
- The `dice` dock, and `sin` and `cos`
- App icons: `--icon`, and a planet for apps without one
- `examples/star_catch.peri`, a small game

**Removed**
- Nothing

**Changed**
- Compiled programs call functions faster, because small ones are written out in place
- ARM programs keep more variables in registers

## v0.8.1

**Added**
- A clear message when the program that runs the tests is missing

**Removed**
- Nothing

**Changed**
- The GitHub build works on Ubuntu 26.04, where QEMU's program has a different name
- The GitHub build uses newer versions of GitHub's own actions

## v0.8.0

**Added**
- `perigree build --for android`: makes a signed app (APK) with no other tools
- The app's screen: scrolling text, its own keyboard, and support for turning the phone
- `--name`, `--id`, `--version` and `--key` for apps
- `tests/phone`: runs an app in a pretend Android and takes pictures

**Removed**
- Nothing

**Changed**
- `decompile` also works on open apps
- Perigree now uses three open-source Rust libraries, only for signing apps

## v0.7.0

**Added**
- `perigree build --for linux-arm`: programs for 64-bit ARM Linux, such as a Raspberry Pi
- GitHub Actions runs every test on ARM programs too

**Removed**
- Nothing

**Changed**
- Every machine instruction now has a neutral name, with its Intel and ARM forms side by
  side in `asm.rs`; writing program files moved to `program.rs`

## v0.6.0

**Added**
- `perigree build` makes Windows programs
- `--for linux` and `--for windows`, to build for either system from either one
- Tests that run compiled programs on Windows

**Removed**
- Nothing

**Changed**
- On Windows, `perigree build` now makes a Windows program unless you add `--for linux`
- Everything that depends on the system is now in `linux.peri` and `windows.peri`

## v0.5.0

**Added**
- The `files` dock: `exists`, `read`, `save`, `append`, `remove` and `list`
- `examples/log_book.peri`

**Removed**
- Nothing

**Changed**
- Compiled programs are faster: busy number variables stay in processor registers, dividing
  by known numbers uses multiplication, loops jump less, and small texts copy quicker

## v0.4.0

**Added**
- `perigree build --open`: packs the source into the program, comments included
- `perigree decompile`: gets the source back from an open build
- Tests that sealed builds contain no source, comments or private names

**Removed**
- Source lines and file names from normal builds, which are now sealed

**Changed**
- Problems in a sealed build show the line and column number instead of the source line

## v0.3.0

**Added**
- `perigree build`: compiles the whole language to machine code for 64-bit Linux
- `runtime.peri`: the support code for compiled programs, written in Perigree
- Tests that run programs both interpreted and compiled, and compare the results

**Removed**
- Nothing

**Changed**
- Links to freed bodies are now cleaned up in batches, which fixes a slowdown when many
  bodies come and go
- `min` and `max` give predictable results for `0.0` and `-0.0`

## v0.2.0

**Added**
- `orbit { }`: frees the variables and bodies made inside it when it ends
- `--json`: problems as data for editors and AI tools
- `perigree spec`: prints the language reference
- `examples/survey.peri`

**Removed**
- Nothing

**Changed**
- `check` and `run` now report every mistake at once instead of only the first
- The Core format is now version 2, because of orbits

## v0.1.1

**Added**
- README: what works now, what doesn't yet, and a table explaining the space terms

**Removed**
- The "space-themed" tagline

**Changed**
- Rewrote the language description and tightened the wording of the language reference

## v0.1.0

**Added**
- The language: types, variables, loops, functions, shapes, lists, bodies and signals
- Docks: screen, keyboard and clock
- The `run`, `check`, `format` and `core` commands
- Plain-English errors with the line, a pointer and a suggestion
- Four example programs, a language reference and tests

**Removed**
- Nothing

**Changed**
- Nothing
