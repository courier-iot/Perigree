//! The perigee command.

mod ast;
mod check;
mod core;
mod error;
mod format;
mod lexer;
mod native;
mod parser;
mod run;
mod x64;

use error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "\
Usage: perigee <command> <file.peri>

  run <file>              run a program
  build <file>            make a program for 64-bit Linux that runs by itself
  build <file> -o <name>  the same, choosing the program's name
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
        ["build", file, "-o", out] => with_file("build", file, json, Some(out)),
        ["format", "--check", file] => with_file("format-check", file, json, None),
        [cmd @ ("run" | "build" | "check" | "format" | "core"), file] => with_file(cmd, file, json, None),
        _ => {
            eprintln!("I don't understand that command.\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}

fn with_file(cmd: &str, file: &str, json: bool, out: Option<&str>) -> ExitCode {
    let source = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Problem: I can't read {file}: {e}");
            return ExitCode::from(2);
        }
    };
    match work(cmd, file, &source, json, out) {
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

fn work(cmd: &str, file: &str, source: &str, json: bool, out: Option<&str>) -> Result<ExitCode, Vec<Error>> {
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
        "build" => return Ok(build(&program, file, source, out)),
        "core" => print!("{}", program.listing()),
        _ => run::run(&program).map_err(|e| vec![*e.or_kind("running")])?,
    }
    Ok(ExitCode::SUCCESS)
}

fn build(program: &core::Program, file: &str, source: &str, out: Option<&str>) -> ExitCode {
    let out = out.map_or_else(|| Path::new(file).with_extension(""), PathBuf::from);
    if out == Path::new(file) {
        eprintln!("Problem: the program would replace {file}; choose a name with -o");
        return ExitCode::from(2);
    }
    let bytes = native::build(program, file, source);
    if let Err(e) = save_program(&out, &bytes) {
        eprintln!("Problem: I can't write {}: {e}", out.display());
        return ExitCode::from(2);
    }
    println!("built {} ({} KB) for 64-bit Linux", out.display(), bytes.len().div_ceil(1024));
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
