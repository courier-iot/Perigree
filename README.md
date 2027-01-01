# Perigree

Perigree is a statically typed, general-purpose programming language. Programs are made
of independent objects, called bodies, that share no data and communicate only by sending
messages, called signals.

```
dock screen

mission {
  screen.show("Hello, universe!")
}
```

**What it does now (v0.68.6)**

- Checks types and names before a program runs
- Compiles programs to machine code for 64-bit Linux (Intel, AMD and ARM chips) and
  Windows, without using C, an assembler or a linker
- Makes Android apps: complete, signed APK files, without Android Studio, Java or Gradle
- Makes programs for an Arduino Uno, with its 2 KB of memory: lights, buttons, knobs, buzzers and servos
- Makes programs for small chips, the ESP32 and the ESP32-C3, that need no operating system and only a few KB with
  lights, buttons, servos, stepper motors, colored lights, sensors, microphones, small screens, cameras and memory cards. They talk with apps over the cable or over Wi-Fi, for which a part of 640 KB
  goes along. Writes them to the board from a Linux computer or a phone
- Builds for any of those systems from any other
- Works on all cores of a computer at once, and calculates with fields of millions of numbers, with the same result on each system
- Offers tools to an AI, with rules, questions to the owner and a log
- Keeps the answers of an AI in the shape that a program asked for, and finds locked memories again by words and by meaning
- Records a run and plays it again exactly, and repairs simple mistakes
- Has tests beside the code, which make up values, cut the power at every moment and try every order of signals, without touching anything real
- Stops at once when something that is pledged to be true isn't, and keeps secrets out of sight
- Says which lines of a program take the time and the memory
- Runs programs directly with an interpreter on Linux and Windows
- Gets the source back from a finished program, if it was built to allow that
- Reads, saves and lists files, and deals with problems where they happen
- Splits programs over several files, and finds things by name in tables
- Saves and reads whole shapes, lists and tables, as JSON
- Uses the web, on phones and computers, while the program goes on
- Is a small web server itself, for pages and other programs at home, with lines that stay open both ways
- Reads files of any size line by line
- Watches printers in the home network, for resin, filament and paper, and pauses or stops them
- Draws shapes, glows, letters and pictures, on a phone or in a window on Linux and Windows,
  and follows fingers, the mouse, keys and typing. The same file works on all of them
- Plays your music on phones, Linux and Windows, with covers, an equalizer, echo, fading and other effects;
  on phones in the background too
- Runs on phones itself: Stellar Forge IDE makes apps with it, without a computer
- Shows notifications and reminders, and lets people pick and save files
- Connects phones, computers and small chips on the same Wi-Fi, without a server, and locks texts, files of any size and backups with a password
- Shows the photos and videos on a phone, takes photos, and makes and reads QR codes
- Plays radio stations
- Formats all code in one standard style
- Frees memory in groups, called orbits, without a garbage collector
- Reports all mistakes at once, in plain English or as JSON for editors and AI tools

**What it doesn't do yet**

- Match optimized C++ or Rust: in our tests, calculations, small functions and loops over lists of numbers take 1 to 3
  times as long as optimized C, and lists of shapes, lists in lists and functions that call themselves take 2 to 7 times
- Run on other small chips than the ESP32, the ESP32-C3 and an Arduino Uno's, or open websites from a chip
- Run on web pages
- Play videos or use the camera on Linux or Windows
- Show letters like Japanese or emoji on the canvas
- Start itself regularly to check for something while the app is closed

**The space terms**

| Perigree | Meaning |
|---|---|
| `mission` | where the program starts, like `main` |
| `body` | an object with private data that runs code when a signal arrives |
| signal | a message sent to or from a body |
| `launch` | create a body |
| `link` | connect a body's outgoing signal to a receiver |
| `orbit` | a block whose variables and bodies are all freed when it ends |
| `dock` | a device feature the program uses, such as the screen |
| `shape` | a group of named values, like a struct |
| Core | the checked, internal form of a program |

## Use it

```
perigree run examples/probe.peri      run a program
perigree build <file>                 make a program that runs by itself
perigree build --for windows <file>   make it for windows, linux or linux-arm, wherever you are
perigree build --for android <file>   make an app to install on a phone
perigree flash <file>                 put a program on an ESP32, ESP32-C3 or Arduino Uno
perigree board                        say which board is connected, without erasing anything
perigree build --open <file>          the same, with the source packed inside
perigree decompile <program>          get the source back from an open build
perigree check <file>                 look for mistakes without running
perigree run --with pictures <file>   pack in a folder of pictures and sounds
perigree format <file>                tidy a file in place
perigree core <file>                  show the program's Core
perigree check --json <file>          get problems as JSON
perigree actions                      list every action and signal, for editors
perigree spec                         print the language reference, to paste into an AI chat
```

The full language is in [SPEC.md](SPEC.md). Where all of this is going is in [MISSION.md](MISSION.md).

## Build it

Install Rust from https://rustup.rs, then:

```
cargo build --release
cargo test
```

Pushing to `main` tests it on Linux and Windows. If the version in `Cargo.toml` hasn't
been released yet, GitHub Actions also publishes both programs as a release.

## How it works

source → `lexer.rs` → `parser.rs` → `load.rs`, which adds the other files → `check.rs` → Core (`core.rs`), and then either:

- `run.rs` runs the Core directly, or
- `holds.rs` decides what a loop keeps in registers.
- `inline.rs` writes small functions out where they are used, and `native.rs` turns the
  result into machine code. `asm.rs` writes each instruction for Intel and
  AMD (x86-64) or ARM chips, with `riscv.rs` for small ones, and `program.rs` writes the program file: ELF for Linux and
  Android, PE for Windows. For Android, `apk.rs` then makes and signs the app

`runtime.peri` is the support code inside every compiled program: memory, text, number
formatting, signals and orbits. `linux.peri` and `windows.peri` are the only parts that know
which system they run on, and `arm.peri` adds what ARM chips lack. All are written in
Perigree and compiled by our own compiler. `chip.peri` has the same place on small chips, where there is
no system at all, and `flash.rs` puts programs on it. So are `android.peri` and `canvas.peri`, which draw
everything, and `services.peri`, which reaches Android's sound and music.

`library.peri` holds functions like `sort` and `read_json`, written in ordinary Perigree. Programs
get only the ones they use. `web.peri` keeps track of requests, `curl.peri` and `process.peri` make them on
computers and `fetch.peri` on Android.

`fields.peri` holds fields, `forge.c` the fast math on them (in C, like `quick.c`; `tools/forge.sh` turns it into `forge.x64` and `forge.arm`, which
are part of the source, so building Perigree doesn't need a C compiler), and `crew.peri` shares work out over the cores. `bridge.peri` speaks with an
AI's app, `guide.peri` keeps the answers of a model in shape, `recall.peri` finds memories again, `tape.peri` records and replays, and `fix.rs` repairs mistakes.

`trial.rs` runs tests, in a world that it only pretends, and `profile.rs` watches a program from outside to see where it spends its time. `race.peri` takes the first of several answers.

`paths.peri` has gradients, curves, letters from font files and layers. Only programs that use those have it.

`ears.peri` evens out loudness and measures tones on computers, `safe.peri` keeps secrets there, and `others.peri` does
both on phones. It also deals with web pages, other apps, the widget and the settings of an app's older self, for programs that use that.
`keyfile.rs` reads signing keys that were made for other tools.

`background.peri` holds what apps do out of sight. Android only allows that through a few classes of
the app's own, so `dex.rs` writes those, instruction by instruction and without Java. Apps that don't need them
don't get them.

`keyboard.peri` connects the phone's own keyboard and clipboard, and `tools.peri` with `child.peri` runs
other programs, also ones that arrived later. `portal.peri` keeps programs running behind a wall, which
`wall.peri` builds on Linux and Android and `portal32.peri` on Windows. `zip.peri` makes and opens zips.

`vault.peri` has the encryption, `near.peri` connects devices with `net.peri` or `winsock.peri` below it, and
`photos.peri` reaches the photos and videos on a phone, `stage.peri` shows videos, and
`frames.peri` takes their pictures for the canvas. `words.peri` finds lyrics in files, and `state.peri` knows the phone's volume, internet and country,
and `manner.peri` is about going back and the signs at the edges. `camera.peri` runs its camera, `fx.peri` has the sound
effects and radio, and `qr.peri` reads and makes QR codes, without any help from Android.

On computers, `tunes.peri` takes songs apart (MP3, AAC, FLAC and WAV), `songs.peri` finds them and reads their
titles, `deck.peri` plays and mixes them and has the effects, `station.peri` is for radio, and `jpeg.peri` reads JPEG
pictures. `ogg.peri` reads Ogg files with Vorbis in them, and `opus.peri` takes Opus apart. The MP3 part follows
[minimp3](https://github.com/lieff/minimp3), the AAC tables come from JAADec and the Vorbis part follows
[stb_vorbis](https://github.com/nothings/stb); all three are in the public domain. The Opus part follows
[libopus](https://opus-codec.org) 1.3.1, under the BSD license in `licenses/libopus.txt`.

A window on a computer uses `window.peri`, with `x11.peri` for Linux and `user32.peri` for
Windows. On Linux it talks to the X server and to PulseAudio or PipeWire through their sockets,
so programs need no libraries at all. `png.peri` reads pictures.

On 64-bit Linux and Windows, the tests run programs both ways and require identical results.

To test programs for another system, name it in `PERIGREE_FOR` and set `PERIGREE_RUNNER` to
something that can run them:

```
PERIGREE_FOR=linux-arm PERIGREE_RUNNER=qemu-aarch64 cargo test
PERIGREE_FOR=windows PERIGREE_RUNNER=wine cargo test
```

GitHub Actions runs the ARM tests this way, and checks an app with Android's own signing tool.
To see an app run on a PC, in a pretend Android that takes pictures, use `tests/phone/run.sh`.
Releases hold Perigree itself for Linux on
Intel, AMD and ARM chips, and for Windows.

Windows may warn about programs you build, because they are new and not signed.

### Open and sealed builds

`pack.rs` adds the source to an open build, comments included, in a compact form with a
checksum. `perigree decompile` unpacks it. Anyone who has the program can do that too.

Builds are sealed by default. A sealed build contains no source, comments, file name, or
names of variables, functions and signals. It does still contain:

- the text values in your program, so never put a password in one
- the names of shapes and bodies that the program shows on screen
- the machine code, which a determined expert can study


`format.rs` prints the parsed program back out in the one standard style.

## Plan

- **Done** the music player Stellar Disc, rebuilt in Perigree from one code for phone and PC
- **Done** the ESP32-C3, a small chip, with its Wi-Fi
- **Done** the older ESP32, with a processor of another family, and its Wi-Fi
- **Done** the Arduino Uno, a chip with 8 bits and 2 KB of memory
- **Now** many devices that work as one, and more and more of the Wi-Fi in Perigree itself
- **Later** a compiler written in Perigree, and an operating system

[MISSION.md](MISSION.md) says where all of this is going.

## License

Perigree is free to use, change and share under the MIT license, in [LICENSE](LICENSE). What you
make with it is yours.

## Made with

Signing Android apps uses the open-source Rust libraries `p256`, `rsa`, `sha2` and `getrandom`, and reading key files of
other tools `aes`, `cbc`, `des`, `hmac`, `rc2` and `sha1`. The
letters in apps and windows come from [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono), under
the license in `font/OFL.txt`, which is also included in every program that draws. Programs on computers that
play music also carry the license of libopus, in `licenses/libopus.txt`; if you share one, share that license
with it.

Programs for the ESP32-C3 that use Wi-Fi contain `src/radio.bin`. It is made from the folder `radio`, which stands on
[esp-hal](https://github.com/esp-rs/esp-hal), [smoltcp](https://github.com/smoltcp-rs/smoltcp) and, for the radio itself, on
libraries that Espressif only gives as finished machine code. `licenses/radio.txt` names them all; share it with such a
program. To make it again: `radio/build.sh air src/radio.bin`.

For the older ESP32 the same is `src/radio-esp32.bin`, from the folder `radio/esp32`. It stands on Espressif's
[ESP-IDF](https://github.com/espressif/esp-idf) v5.5, with FreeRTOS and lwIP, and `licenses/radio-esp32.txt` belongs to it. Programs that use the camera get
`src/radio-esp32-camera.bin` instead, with [esp32-camera](https://github.com/espressif/esp32-camera) in it too.
