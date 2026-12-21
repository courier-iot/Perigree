//! The perigee command.

mod apk;
mod asm;
mod ast;
mod check;
mod core;
mod error;
mod format;
mod inline;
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
                          add --for and linux, linux-arm, windows or android to choose
                          add -o <name> to choose the program's name
                          add --open to pack the source inside
                          for android, these are also possible:
                          --name <text>     the app's name on the phone
                          --id <id>         its lasting name, like com.example.game
                          --version <1.2.3> its version
                          --key <file>      the key to sign it with
                          --icon <file>     its picture: a square PNG
                          --with <folder>   pictures and sounds to pack in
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
    /// For apps: name, id, version, key file, icon and folder to pack in.
    app: [Option<&'a str>; 6],
}

fn command(args: &[String]) -> ExitCode {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let mut how = How { json: has("--json"), open: has("--open"), out: None, system: System::here(), app: [None; 6] };
    let mut args: Vec<&str> = args.iter().map(|s| s.as_str()).filter(|a| !["--json", "--open"].contains(a)).collect();
    if let Some(at) = args.iter().position(|a| *a == "--for") {
        how.system = match args.get(at + 1) {
            Some(&"linux") => System::Linux,
            Some(&"linux-arm") => System::LinuxArm,
            Some(&"windows") => System::Windows,
            Some(&"android") => System::Android,
            _ => {
                eprintln!("Problem: --for needs linux, linux-arm, windows or android after it");
                return ExitCode::from(2);
            }
        };
        args.drain(at..at + 2);
        if args.first() != Some(&"build") {
            eprintln!("Problem: --for only works with build");
            return ExitCode::from(2);
        }
    }
    for (n, flag) in ["--name", "--id", "--version", "--key", "--icon", "--with"].into_iter().enumerate() {
        // 'perigee --version' alone still shows Perigee's own version.
        let Some(at) = args.iter().skip(1).position(|a| *a == flag).map(|at| at + 1) else { continue };
        if how.system != System::Android || at + 1 == args.len() {
            eprintln!("Problem: {flag} needs something after it, and only works with build --for android");
            return ExitCode::from(2);
        }
        how.app[n] = Some(args[at + 1]);
        args.drain(at..at + 2);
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
    let phone = program.phone.first().filter(|_| cmd == "run" || cmd == "build" && how.system != System::Android);
    if let Some(dock) = phone {
        eprintln!("Problem: {file} uses the {dock} dock, which only works in Android apps for now");
        eprintln!("\nTry: perigee build --for android {file}");
        return Ok(ExitCode::from(2));
    }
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
    let ending = match how.system {
        System::Windows => "exe",
        System::Android => "apk",
        _ => "",
    };
    let mut out = how.out.map_or_else(|| Path::new(file).with_extension(""), PathBuf::from);
    if !ending.is_empty() && !out.extension().is_some_and(|e| e.eq_ignore_ascii_case(ending)) {
        // Add to the name, so that game.v2 becomes game.v2.exe.
        out.as_mut_os_string().push(format!(".{ending}"));
    }
    if out == Path::new(file) {
        eprintln!("Problem: the program would replace {file}; choose a name with -o");
        return ExitCode::from(2);
    }
    let mut bytes = native::build(program, how.system, how.open.then_some((file, source)));
    let tidy = how.open.then(|| format::format(items));
    pack::finish(&mut bytes, tidy.as_deref());
    if how.system == System::Android {
        bytes = match make_app(program, file, &bytes, how) {
            Ok(apk) => apk,
            Err(e) => {
                eprintln!("Problem: {e}");
                return ExitCode::from(2);
            }
        };
    }
    if let Err(e) = save_program(&out, &bytes) {
        eprintln!("Problem: I can't write {}: {e}", out.display());
        return ExitCode::from(2);
    }
    let kind = if how.open { "open, with its source inside" } else { "sealed" };
    println!("built {} ({} KB) for {}; {kind}", out.display(), bytes.len().div_ceil(1024), how.system.describe());
    ExitCode::SUCCESS
}

/// Wrap a compiled program as an Android app.
fn make_app(program: &core::Program, file: &str, library: &[u8], how: &How) -> Result<Vec<u8>, String> {
    let stem = Path::new(file).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let [name, id, version, key, icon, with] = how.app;
    let id = id.map_or_else(|| default_id(&stem), String::from);
    let part = |p: &str| {
        p.starts_with(|c: char| c.is_ascii_alphabetic())
            && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if !id.contains('.') || !id.split('.').all(part) || id.len() > 200 {
        return Err(format!(
            "'{id}' can't be an app's id; use letters, digits and _ in parts joined by dots, like com.example.game"
        ));
    }
    let numbers: Vec<u32> = version.unwrap_or("1.0.0").split('.').filter_map(|n| n.parse().ok()).collect();
    let version = match numbers[..] {
        [a, b, c] if a <= 2000 && b < 1000 && c < 1000 && a + b + c > 0 => (a, b, c),
        _ => return Err("a version is three numbers with dots, like 1.2.3, each below 1000".into()),
    };
    let icon = match icon {
        Some(path) => {
            let png = std::fs::read(path).map_err(|e| format!("I can't read {path}: {e}"))?;
            if let Some(problem) = apk::icon_problem(&png) {
                return Err(format!("{path} can't be the icon, because it {problem}"));
            }
            png
        }
        None => apk::PLAIN_ICON.to_vec(),
    };
    let mut files = vec![];
    if let Some(folder) = with {
        gather(Path::new(folder), "", &mut files)?;
        files.sort();
    }
    let mut needs = vec![];
    if program.phone.contains(&"music") {
        needs.push(apk::Need::Music);
    }
    if program.phone.contains(&"phone") {
        needs.push(apk::Need::Buzz);
    }
    let key_path = match key {
        Some(k) => PathBuf::from(k),
        None => {
            let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .ok_or("I don't know where your home folder is; choose a key file with --key")?;
            Path::new(&home).join(".perigee").join("android.key")
        }
    };
    let key = apk::Key::at(&key_path)?;
    if key.new {
        println!("made a signing key: {}", key_path.display());
        println!("  Keep a copy, and keep it private. Phones only accept an update to an app");
        println!("  if it is signed with the same key as before.");
    }
    println!("app {id}, version {}.{}.{}", version.0, version.1, version.2);
    let app = apk::App { name: name.unwrap_or(&stem), id: &id, version, icon: &icon, needs: &needs, files: &files };
    Ok(apk::make(&app, library, &key))
}

/// Read all files in a folder and the folders in it. Hidden ones stay out.
fn gather(folder: &Path, inside: &str, files: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    const MOST: usize = 500 << 20;
    let sorry = |path: &Path, e: std::io::Error| format!("I can't read {}: {e}", path.display());
    for entry in std::fs::read_dir(folder).map_err(|e| sorry(folder, e))? {
        let path = entry.map_err(|e| sorry(folder, e))?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let name = format!("{inside}{name}");
        if path.is_dir() {
            gather(&path, &format!("{name}/"), files)?;
        } else {
            files.push((name, std::fs::read(&path).map_err(|e| sorry(&path, e))?));
        }
        if files.len() > 5000 || files.iter().map(|f| f.1.len()).sum::<usize>() > MOST {
            return Err("that folder is too large to pack in; the most is 5000 files and 500 MB".into());
        }
    }
    Ok(())
}

/// An id made from the file's name, for when none is given.
fn default_id(stem: &str) -> String {
    let plain: String =
        stem.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("app.perigee.p_{plain}")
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
    // In an app, the program is one of the files inside.
    let why = match pack::find(apk::library_in(&bytes).unwrap_or(&bytes)) {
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
