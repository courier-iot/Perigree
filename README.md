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

**What it does now (v0.4.0)**

- Checks types and names before a program runs
- Compiles programs to machine code for 64-bit Linux, without using C, an assembler or a linker
- Runs programs directly with an interpreter on Linux and Windows
- Gets the source back from a finished program, if it was built to allow that
- Formats all code in one standard style
- Frees memory in groups, called orbits, without a garbage collector
- Reports all mistakes at once, in plain English or as JSON for editors and AI tools

**What it doesn't do yet**

- Optimize much: compiled programs are far faster than interpreted ones, but slower than
  optimized C++ or Rust
- Compile for Windows, or run on Android, ESP32 or the web
- Read or write files, use the network, or draw graphics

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
perigee build <file>                 make a Linux program that runs by itself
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
- `native.rs` turns it into machine code, and `x64.rs` writes the instructions and the
  program file

`runtime.peri` is the support code inside every compiled program: memory, text, number
formatting, signals and orbits. It is written in Perigee and compiled by our own compiler.

On 64-bit Linux, the tests run programs both ways and require identical results.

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

- **v0.4.x** faster machine code
- **Later** Windows, Android, ESP32, then a compiler written in Perigee
