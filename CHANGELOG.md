# Changelog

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
- `perigee build --for android`: makes a signed app (APK) with no other tools
- The app's screen: scrolling text, its own keyboard, and support for turning the phone
- `--name`, `--id`, `--version` and `--key` for apps
- `tests/phone`: runs an app in a pretend Android and takes pictures

**Removed**
- Nothing

**Changed**
- `decompile` also works on open apps
- Perigee now uses three open-source Rust libraries, only for signing apps

## v0.7.0

**Added**
- `perigee build --for linux-arm`: programs for 64-bit ARM Linux, such as a Raspberry Pi
- GitHub Actions runs every test on ARM programs too

**Removed**
- Nothing

**Changed**
- Every machine instruction now has a neutral name, with its Intel and ARM forms side by
  side in `asm.rs`; writing program files moved to `program.rs`

## v0.6.0

**Added**
- `perigee build` makes Windows programs
- `--for linux` and `--for windows`, to build for either system from either one
- Tests that run compiled programs on Windows

**Removed**
- Nothing

**Changed**
- On Windows, `perigee build` now makes a Windows program unless you add `--for linux`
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
- `perigee build --open`: packs the source into the program, comments included
- `perigee decompile`: gets the source back from an open build
- Tests that sealed builds contain no source, comments or private names

**Removed**
- Source lines and file names from normal builds, which are now sealed

**Changed**
- Problems in a sealed build show the line and column number instead of the source line

## v0.3.0

**Added**
- `perigee build`: compiles the whole language to machine code for 64-bit Linux
- `runtime.peri`: the support code for compiled programs, written in Perigee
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
- `perigee spec`: prints the language reference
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
