# Perigee

Perigee is a statically typed, general-purpose programming language. Programs are made
of independent objects, called bodies, that share no data and communicate only by sending
messages, called signals.

```
dock screen

mission {
  screen.show("Hello, universe!")
}
```

**What it does now (v0.10.0)**

- Checks types and names before a program runs
- Compiles programs to machine code for 64-bit Linux (Intel, AMD and ARM chips) and
  Windows, without using C, an assembler or a linker
- Makes Android apps: complete, signed APK files, without Android Studio, Java or Gradle
- Builds for any of those systems from any other
- Runs programs directly with an interpreter on Linux and Windows
- Gets the source back from a finished program, if it was built to allow that
- Reads, saves and lists files
- Draws shapes, glows, letters and pictures and follows touch in Android apps
- Makes sounds, plays the music on your phone, and shakes it
- Formats all code in one standard style
- Frees memory in groups, called orbits, without a garbage collector
- Reports all mistakes at once, in plain English or as JSON for editors and AI tools

**What it doesn't do yet**

- Match optimized C++ or Rust: in our tests, calculations and small functions take 1 to 3
  times as long as optimized C, and very large lists and deep recursion take 5 to 12 times
- Run on ESP32 or the web
- Draw or play sound on Linux or Windows
- Go on to the next song while an app is out of sight for long, or show media buttons
- Show letters like Japanese or emoji on the canvas
- Use the network

**The space terms**

| Perigee | Meaning |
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
perigee run examples/probe.peri      run a program
perigee build <file>                 make a program that runs by itself
perigee build --for windows <file>   make it for windows, linux or linux-arm, wherever you are
perigee build --for android <file>   make an app to install on a phone
perigee build --open <file>          the same, with the source packed inside
perigee decompile <program>          get the source back from an open build
perigee check <file>                 look for mistakes without running
perigee format <file>                tidy a file in place
perigee core <file>                  show the program's Core
perigee check --json <file>          get problems as JSON
perigee spec                         print the language reference, to paste into an AI chat
```

The full language is in [SPEC.md](SPEC.md).

## Build it

Install Rust from https://rustup.rs, then:

```
cargo build --release
cargo test
```

Pushing to `main` tests it on Linux and Windows. If the version in `Cargo.toml` hasn't
been released yet, GitHub Actions also publishes both programs as a release.

## How it works

source → `lexer.rs` → `parser.rs` → `check.rs` → Core (`core.rs`), and then either:

- `run.rs` runs the Core directly, or
- `inline.rs` writes small functions out where they are used, and `native.rs` turns the
  result into machine code. `asm.rs` writes each instruction for Intel and
  AMD (x86-64) or ARM chips, and `program.rs` writes the program file: ELF for Linux and
  Android, PE for Windows. For Android, `apk.rs` then makes and signs the app

`runtime.peri` is the support code inside every compiled program: memory, text, number
formatting, signals and orbits. `linux.peri` and `windows.peri` are the only parts that know
which system they run on, and `arm.peri` adds what ARM chips lack. All are written in
Perigee and compiled by our own compiler. So are `android.peri` and `canvas.peri`, which draw
everything in an app, and `services.peri`, which reaches Android's sound and music.

On 64-bit Linux and Windows, the tests run programs both ways and require identical results.

To test programs for another system, name it in `PERIGEE_FOR` and set `PERIGEE_RUNNER` to
something that can run them:

```
PERIGEE_FOR=linux-arm PERIGEE_RUNNER=qemu-aarch64 cargo test
PERIGEE_FOR=windows PERIGEE_RUNNER=wine cargo test
```

GitHub Actions runs the ARM tests this way, and checks an app with Android's own signing tool.
To see an app run on a PC, in a pretend Android that takes pictures, use `tests/phone/run.sh`.
 Releases hold Perigee itself for x86-64 Linux and
Windows; to use Perigee on an ARM computer, build it there with the steps above.

Windows may warn about programs you build, because they are new and not signed.

### Open and sealed builds

`pack.rs` adds the source to an open build, comments included, in a compact form with a
checksum. `perigee decompile` unpacks it. Anyone who has the program can do that too.

Builds are sealed by default. A sealed build contains no source, comments, file name, or
names of variables, functions and signals. It does still contain:

- the text values in your program, so never put a password in one
- the names of shapes and bodies that the program shows on screen
- the machine code, which a determined expert can study


`format.rs` prints the parsed program back out in the one standard style.

## Plan

- **v0.11.0** music that keeps going in the background, with media buttons
- **Later** ESP32, then a compiler written in Perigee

## Made with

Signing Android apps uses the open-source Rust libraries `p256`, `sha2` and `getrandom`. The
letters in apps come from [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono), under
the license in `font/OFL.txt`, which is also included in every app.
