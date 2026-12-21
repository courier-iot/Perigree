//! The perigee command.

mod asm;
mod ast;
mod check;
mod core;
mod error;
mod format;
mod lexer;
mod native;
mod pack;
mod parser;
mod run;
mod program;

use error::Error;
use native::System;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "\
Usage: perigee <command> <file.peri>

  run <file>              run a program
  build <file>            make a program that runs by itself on this kind of computer
                          add --for and linux, linux-arm or windows to choose which kind
                          add -o <name> to choose the program's name
                          add --open to pack the source inside
  decompile <program>     show the source packed in an open build
                          add -o <name> to save it as a new file
  check <file>            look for mistakes without running
  format <file>           tidy a file in place
  format --check <file>   say whether a file is tidy, without changing it
  core <file>             show the program's Core
  spec                    print the language reference (handy for an AI chat)
  version                 show the version

Add --json to get problems as data. 'check' prints it as normal output;
the others print it as error output, and only when something is wrong.
";

const SPEC: &str = include_str!("../SPEC.md");

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Programs run on their own thread so deep recursion has room.
    std::thread::Builder::new()
        .stack_size(run::STACK_BYTES)
        .spawn(move || command(&args))
        .expect("could not start")
        .join()
        .unwrap_or(ExitCode::from(3))
}

/// The options that go with a command.
struct How<'a> {
    json: bool,
    open: bool,
    system: System,
    out: Option<&'a str>,
}

fn command(args: &[String]) -> ExitCode {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let mut how = How { json: has("--json"), open: has("--open"), out: None, system: System::here() };
    let mut args: Vec<&str> = args.iter().map(|s| s.as_str()).filter(|a| !["--json", "--open"].contains(a)).collect();
    if let Some(at) = args.iter().position(|a| *a == "--for") {
        how.system = match args.get(at + 1) {
            Some(&"linux") => System::Linux,
            Some(&"linux-arm") => System::LinuxArm,
            Some(&"windows") => System::Windows,
            _ => {
                eprintln!("Problem: --for needs linux, linux-arm or windows after it");
                return ExitCode::from(2);
            }
        };
        args.drain(at..at + 2);
        if args.first() != Some(&"build") {
            eprintln!("Problem: --for only works with build");
            return ExitCode::from(2);
        }
    }
    if how.open && args.first() != Some(&"build") {
        eprintln!("Problem: --open only works with build");
        return ExitCode::from(2);
    }
    match args[..] {
        ["version" | "--version"] => {
            println!("perigee v{}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["spec"] => {
            print!("{SPEC}");
            ExitCode::SUCCESS
        }
        [] | ["help" | "--help" | "-h"] => {
            println!("Perigee v{}\n\n{HELP}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["build", file, "-o", out] | ["build", "-o", out, file] => {
            how.out = Some(out);
            with_file("build", file, &how)
        }
        ["decompile", program] => decompile(program, None),
        ["decompile", program, "-o", out] | ["decompile", "-o", out, program] => decompile(program, Some(out)),
        ["format", "--check", file] => with_file("format-check", file, &how),
        [cmd @ ("run" | "build" | "check" | "format" | "core"), file] => with_file(cmd, file, &how),
        _ => {
            eprintln!("I don't understand that command.\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}

fn with_file(cmd: &str, file: &str, how: &How) -> ExitCode {
    let source = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Problem: I can't read {file}: {e}");
            return ExitCode::from(2);
        }
    };
    match work(cmd, file, &source, how) {
        Ok(code) => code,
        Err(problems) => {
            if how.json && cmd == "check" {
                print!("{}", error::to_json(file, &source, &problems));
            } else if how.json {
                eprint!("{}", error::to_json(file, &source, &problems));
            } else {
                show(file, &source, &problems);
            }
            ExitCode::FAILURE
        }
    }
}

fn show(file: &str, source: &str, problems: &[Error]) {
    const MOST: usize = 10;
    let shown: Vec<String> = problems.iter().take(MOST).map(|e| e.render(file, source)).collect();
    eprint!("{}", shown.join("\n"));
    match problems.len() {
        1 => {}
        n if n > MOST => eprintln!("\n{n} problems found; these are the first {MOST}"),
        n => eprintln!("\n{n} problems found"),
    }
}

fn work(cmd: &str, file: &str, source: &str, how: &How) -> Result<ExitCode, Vec<Error>> {
    let items = parser::parse(source).map_err(|e| vec![*e.or_kind("syntax")])?;
    if cmd.starts_with("format") {
        let tidy = format::format(&items);
        if tidy == source {
            println!("{file} is tidy");
        } else if cmd == "format-check" {
            println!("{file} is not tidy; run: perigee format {file}");
            return Ok(ExitCode::FAILURE);
        } else if let Err(e) = std::fs::write(file, tidy) {
            eprintln!("Problem: I can't write {file}: {e}");
            return Ok(ExitCode::from(2));
        } else {
            println!("tidied {file}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let program = check::check(&items)?;
    match cmd {
        "check" if how.json => print!("{}", error::to_json(file, source, &[])),
        "check" => println!("{file} looks good"),
        "build" => return Ok(build(&program, &items, file, source, how)),
        "core" => print!("{}", program.listing()),
        _ => run::run(&program).map_err(|e| vec![*e.or_kind("running")])?,
    }
    Ok(ExitCode::SUCCESS)
}

fn build(program: &core::Program, items: &[ast::Item], file: &str, source: &str, how: &How) -> ExitCode {
    let mut out = how.out.map_or_else(|| Path::new(file).with_extension(""), PathBuf::from);
    let windows = how.system == System::Windows;
    if windows && !out.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        // Add to the name, so that game.v2 becomes game.v2.exe.
        out.as_mut_os_string().push(".exe");
    }
    if out == Path::new(file) {
        eprintln!("Problem: the program would replace {file}; choose a name with -o");
        return ExitCode::from(2);
    }
    let mut bytes = native::build(program, how.system, how.open.then_some((file, source)));
    let tidy = how.open.then(|| format::format(items));
    pack::finish(&mut bytes, tidy.as_deref());
    if let Err(e) = save_program(&out, &bytes) {
        eprintln!("Problem: I can't write {}: {e}", out.display());
        return ExitCode::from(2);
    }
    let kind = if how.open { "open, with its source inside" } else { "sealed" };
    println!("built {} ({} KB) for {}; {kind}", out.display(), bytes.len().div_ceil(1024), how.system.describe());
    ExitCode::SUCCESS
}

fn save_program(out: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(out, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(out, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn decompile(program: &str, out: Option<&str>) -> ExitCode {
    let bytes = match std::fs::read(program) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Problem: I can't read {program}: {e}");
            return ExitCode::from(2);
        }
    };
    let why = match pack::find(&bytes) {
        pack::Found::Source(source) => return save_source(&source, program, out),
        pack::Found::Sealed => "is a sealed build, so its source isn't inside",
        pack::Found::Damaged => "has source inside, but it is damaged or was changed",
        pack::Found::Nothing => "isn't a program built by Perigee v0.4.0 or later",
    };
    eprintln!("Problem: {program} {why}");
    ExitCode::FAILURE
}

fn save_source(source: &str, program: &str, out: Option<&str>) -> ExitCode {
    use std::io::Write;
    let Some(out) = out else {
        let _ = std::io::stdout().write_all(source.as_bytes());
        return ExitCode::SUCCESS;
    };
    // Never replace a file: it could be the original source.
    let saved = std::fs::File::create_new(out).and_then(|mut f| f.write_all(source.as_bytes()));
    match saved {
        Ok(()) => {
            println!("saved the source of {program} as {out}");
            ExitCode::SUCCESS
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            eprintln!("Problem: {out} already exists; choose another name");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("Problem: I can't write {out}: {e}");
            ExitCode::from(2)
        }
    }
}
