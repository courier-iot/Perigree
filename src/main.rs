//! The perigee command.

mod ast;
mod check;
mod core;
mod error;
mod format;
mod lexer;
mod parser;
mod run;

use std::process::ExitCode;

const HELP: &str = "\
Usage: perigee <command> <file.peri>

  run <file>              run a program
  check <file>            look for mistakes without running
  format <file>           tidy a file in place
  format --check <file>   say whether a file is tidy, without changing it
  core <file>             show the program's Core
  version                 show the version
";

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

fn command(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    match args[..] {
        ["version" | "--version"] => {
            println!("perigee v{}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [] | ["help" | "--help" | "-h"] => {
            println!("Perigee v{}\n\n{HELP}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["format", "--check", file] => with_file("format-check", file),
        [cmd @ ("run" | "check" | "format" | "core"), file] => with_file(cmd, file),
        _ => {
            eprintln!("I don't understand that command.\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}

fn with_file(cmd: &str, file: &str) -> ExitCode {
    let source = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Problem: I can't read {file}: {e}");
            return ExitCode::from(2);
        }
    };
    match work(cmd, file, &source) {
        Ok(code) => code,
        Err(e) => {
            eprint!("{}", e.render(file, &source));
            ExitCode::FAILURE
        }
    }
}

fn work(cmd: &str, file: &str, source: &str) -> error::Res<ExitCode> {
    let items = parser::parse(source)?;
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
        "check" => println!("{file} looks good"),
        "core" => print!("{}", program.listing()),
        _ => run::run(&program)?,
    }
    Ok(ExitCode::SUCCESS)
}
