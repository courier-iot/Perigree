//! The perigee command.

mod ast;
mod check;
mod core;
mod error;
mod format;
mod lexer;
mod parser;
mod run;

use error::Error;
use std::process::ExitCode;

const HELP: &str = "\
Usage: perigee <command> <file.peri>

  run <file>              run a program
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

fn command(args: &[String]) -> ExitCode {
    let json = args.iter().any(|a| a == "--json");
    let args: Vec<&str> = args.iter().map(|s| s.as_str()).filter(|a| *a != "--json").collect();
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
        ["format", "--check", file] => with_file("format-check", file, json),
        [cmd @ ("run" | "check" | "format" | "core"), file] => with_file(cmd, file, json),
        _ => {
            eprintln!("I don't understand that command.\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}

fn with_file(cmd: &str, file: &str, json: bool) -> ExitCode {
    let source = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Problem: I can't read {file}: {e}");
            return ExitCode::from(2);
        }
    };
    match work(cmd, file, &source, json) {
        Ok(code) => code,
        Err(problems) => {
            if json && cmd == "check" {
                print!("{}", error::to_json(file, &source, &problems));
            } else if json {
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

fn work(cmd: &str, file: &str, source: &str, json: bool) -> Result<ExitCode, Vec<Error>> {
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
        "check" if json => print!("{}", error::to_json(file, source, &[])),
        "check" => println!("{file} looks good"),
        "core" => print!("{}", program.listing()),
        _ => run::run(&program).map_err(|e| vec![*e.or_kind("running")])?,
    }
    Ok(ExitCode::SUCCESS)
}
