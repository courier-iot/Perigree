# Perigee

A space-themed programming language built around independent bodies that talk by signals.

```
dock screen

mission {
  screen.show("Hello, universe!")
}
```

## Use it

```
perigee run examples/probe.peri      run a program
perigee check <file>                 look for mistakes without running
perigee format <file>                tidy a file in place
perigee core <file>                  show the program's Core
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

source → `lexer.rs` → `parser.rs` → `check.rs` → Core (`core.rs`) → `run.rs`

`format.rs` prints the parsed program back out in the one standard style.

## Plan

- **v0.2.0** orbits, plus errors as data for AI tools
- **v0.3.0** machine code for 64-bit Linux
- **v0.4.0** the decompiler, with open and sealed builds
- **Later** Windows, Android, ESP32, then a compiler written in Perigee
