//! The perigree command.

mod apk;
mod asm;
mod ast;
mod avr;
mod check;
mod connector;
mod core;
mod deflate;
mod dex;
mod error;
mod flash;
mod format;
mod holds;
mod inline;
mod kept;
mod keyfile;
mod lexer;
mod load;
mod bridge;
mod fix;
mod native;
mod pack;
mod parser;
mod profile;
mod program;
mod riscv;
mod xtensa;
mod run;
mod steps;

use error::Error;
use native::System;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "\
Usage: perigree <command> <file.peri>

  run <file>              run a program
                          add --record <flight> to write down all that comes in from
                          outside, also what you type; --replay <flight> then runs it
                          again with exactly that, without touching anything outside
  build <file>            make a program that runs by itself on this kind of computer
                          add --for and linux, linux-arm, windows, android or
                          esp32-c3, esp32 or uno to choose
                          add -o <name> to choose the program's name
                          add --open to pack the source inside
                          for apps and programs with a window:
                          --name <text>     the name people see
                          --with <folder>   pictures and sounds to pack in
                          for android, these are also possible:
                          --id <id>         its lasting name, like com.example.game
                          --version <1.2.3> its version
                          --key <file>      the key to sign it with
                          --icon <file>     its picture: a square PNG
                          --launch <color>  what is behind it while it starts, like 05040D
                          --backup          let the phone back up what it saves, to Google
                          --tools <folder>  programs for ARM Linux that it can run
                          --preview <folder>  for phone.preview instead of installing;
                                            it can only use files in that folder
  flash <file>            put a program on an ESP32, an ESP32-C3 or an Uno that is connected
                          with a USB cable, start it and show what it says
                          add --port <port> if there is more than one
                          add --steps, here or to build, for lines with a number from 0 to
                          100 and what is being done, for programs that show it
  board                   say which board is connected: its chip, memory, flash, USB, what is
                          on it now, and which pins to use. Nothing gets erased.
                          add --closer to also look for a camera, a memory card and more
                          memory; best with nothing else connected to its pins
  listen                  show what the program on a chip says, and send what you type
  connector               let an AI app use the boards at this computer, over MCP: it can look at
                          them, run programs on them and read what those say, nothing else.
                          It gets a public address from Tailscale and ends after 2 hours
                          add --hours <n> for another time, --new-key to lock out all who
                          have the old address, --no-tunnel to use a tunnel of your own
  lend <address> <code>   lend the board at this computer or phone to a connector elsewhere
  decompile <program>     show the source packed in an open build
                          add -o <name> to save it as a new file
  profile <file>          run a program and say which lines take most time and memory
                          add --keep to compare the next version with this one, --times <n>
                          to count the quickest of so many runs, --seconds <n> to stop it then
  check <file>            look for mistakes without running
  test <file>             run the tests in a program and in the files it uses, with pretended
                          files, time, dice, web and pins, so nothing real is touched
                          add --only <words> for those with these words in their name,
                          --tries <n> for more or fewer made-up values, --seed <n> for others
  test --keep <flight> <file>  add a test that plays this recording, so that what went
                          wrong in it can't come back unnoticed
  fix <file>              show simple repairs for mistakes; each was tried and helps
                          add --write to keep them
  format <file>           tidy a file in place
  format --check <file>   say whether a file is tidy, without changing it
  core <file>             show the program's Core
  actions                 list all actions and signals, with what they take
  spec                    print the language reference (handy for an AI chat)
                          add --json for docks, actions, signals and chapters as data
  version                 show the version

Add --json to get problems as data. 'check' prints it as normal output;
the others print it as error output, and only when something is wrong.
";

const ACTIONS: &str = include_str!("actions.txt");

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
    backup: bool,
    /// Whether to say nothing about a finished program.
    quiet: bool,
    system: System,
    out: Option<&'a str>,
    /// For apps: name, id, version, key file, icon, folder to pack in and
    /// folder with tools, and the folder that a preview stays in.
    app: [Option<&'a str>; 15],
    tries: run::trial::Tries,
    look: profile::How,
}

fn no_look() -> profile::How {
    profile::How { seconds: None, times: 1, keep: false, json: false }
}

fn no_tries() -> run::trial::Tries {
    run::trial::Tries { seed: None, count: None, only: None }
}

fn command(args: &[String]) -> ExitCode {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let mut how = How { json: has("--json"), open: has("--open"), backup: has("--backup"), quiet: false, out: None, system: System::here(), app: [None; 15], tries: no_tries(), look: no_look() };
    if has("--steps") {
        steps::begin();
    }
    let mut args: Vec<&str> = args.iter().map(|s| s.as_str()).filter(|a| !["--json", "--open", "--backup", "--steps"].contains(a)).collect();
    if let Some(at) = args.iter().position(|a| *a == "--for") {
        how.system = match args.get(at + 1) {
            Some(&"linux") => System::Linux,
            Some(&"linux-arm") => System::LinuxArm,
            Some(&"windows") => System::Windows,
            Some(&"android") => System::Android,
            Some(&"esp32-c3") => System::Esp32C3,
            Some(&"esp32") => System::Esp32,
            Some(&"uno") => System::Uno,
            _ => {
                eprintln!("Problem: --for needs linux, linux-arm, windows, android, esp32-c3, esp32 or uno after it");
                return ExitCode::from(2);
            }
        };
        args.drain(at..at + 2);
        if ![Some(&"build"), Some(&"check")].contains(&args.first()) {
            eprintln!("Problem: --for only works with build and check");
            return ExitCode::from(2);
        }
    }
    for (n, flag) in ["--name", "--id", "--version", "--key", "--icon", "--with", "--tools", "--preview", "--alias", "--answers", "--knows", "--widget", "--launch", "--record", "--replay"].into_iter().enumerate() {
        // 'perigree --version' alone still shows Perigree's own version.
        let Some(at) = args.iter().skip(1).position(|a| *a == flag).map(|at| at + 1) else { continue };
        // The name and packed files also mean something for a window.
        let anywhere = ["--name", "--with", "--record", "--replay"].contains(&flag);
        if at + 1 == args.len() || !anywhere && how.system != System::Android {
            let only = if anywhere { "" } else { ", and only works with build --for android" };
            eprintln!("Problem: {flag} needs something after it{only}");
            return ExitCode::from(2);
        }
        how.app[n] = Some(args[at + 1]);
        args.drain(at..at + 2);
    }
    if args.first() == Some(&"profile") {
        how.look.json = how.json;
        if let Some(at) = args.iter().position(|a| *a == "--keep") {
            how.look.keep = true;
            args.remove(at);
        }
        for flag in ["--seconds", "--times"] {
            let Some(at) = args.iter().position(|a| *a == flag) else { continue };
            let number = args.get(at + 1).and_then(|n| n.parse::<f64>().ok()).filter(|n| (0.01..=86400.0).contains(n));
            let Some(number) = number else {
                eprintln!("Problem: {flag} needs a number after it");
                return ExitCode::from(2);
            };
            if flag == "--times" {
                how.look.times = (number as usize).clamp(1, 100);
            } else {
                how.look.seconds = Some(number);
            }
            args.drain(at..at + 2);
        }
    }
    if args.first() == Some(&"test") {
        for flag in ["--seed", "--tries", "--only"] {
            let Some(at) = args.iter().position(|a| *a == flag) else { continue };
            let value = args.get(at + 1).copied().unwrap_or("");
            let number = value.parse::<u64>().ok().filter(|n| *n > 0 || flag == "--seed");
            match flag {
                "--only" if !value.is_empty() => how.tries.only = Some(value.into()),
                "--seed" if number.is_some() => how.tries.seed = number,
                "--tries" if number.is_some() => how.tries.count = number.map(|n| n.min(1_000_000) as usize),
                _ => {
                    eprintln!("Problem: {flag} needs {} after it", if flag == "--only" { "a part of a test's name" } else { "a number" });
                    return ExitCode::from(2);
                }
            }
            args.drain(at..at + 2);
        }
    }
    let mut port = None;
    if let Some(at) = args.iter().position(|a| *a == "--port") {
        if at + 1 == args.len() || !["flash", "listen", "board", "lend"].contains(&args[0]) {
            eprintln!("Problem: --port needs a port after it, like /dev/ttyACM0, and only works with flash, listen, board and lend");
            return ExitCode::from(2);
        }
        port = Some(args[at + 1]);
        args.drain(at..at + 2);
    }
    if how.open && args.first() != Some(&"build") {
        eprintln!("Problem: --open only works with build");
        return ExitCode::from(2);
    }
    match args[..] {
        ["version" | "--version"] => {
            println!("perigree v{}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["actions"] => {
            print!("{ACTIONS}");
            ExitCode::SUCCESS
        }
        ["spec"] if how.json => {
            print!("{}", fix::facts());
            ExitCode::SUCCESS
        }
        ["spec"] => {
            print!("{}", kept::text("SPEC.md"));
            ExitCode::SUCCESS
        }
        [] | ["help" | "--help" | "-h"] => {
            println!("Perigree v{}\n\n{HELP}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["build", file, "-o", out] | ["build", "-o", out, file] => {
            how.out = Some(out);
            with_file("build", file, &how)
        }
        ["board"] => chip_done(flash::find(port).and_then(|port| flash::look::look(&port, None))),
        ["board", "--closer"] => chip_done(flash::find(port).and_then(|port| flash::look::look(&port, Some(&closer_program)))),
        ["connector", ..] => chip_done(connect(&args[1..])),
        ["lend", address, code] => chip_done(flash::find(port).and_then(|port| connector::lend(address, code, "phone", &port))),
        ["listen"] => chip_done(flash::find(port).and_then(|port| flash::listen(&port, None))),
        ["flash", file] => put_on_chip(file, port, match how.system {
            System::Esp32C3 => Some(flash::Kind::Esp32C3),
            System::Esp32 => Some(flash::Kind::Esp32),
            System::Uno => Some(flash::Kind::Uno),
            _ => None,
        }),
        ["decompile", program] => decompile(program, None),
        ["decompile", program, "-o", out] | ["decompile", "-o", out, program] => decompile(program, Some(out)),
        ["format", "--check", file] => with_file("format-check", file, &how),
        ["fix", file] => with_file("fix", file, &how),
        ["fix", "--write", file] | ["fix", file, "--write"] => with_file("fix-write", file, &how),
        ["test", "--keep", flight, file] => chip_done(keep_flight(flight, file)),
        [cmd @ ("run" | "build" | "check" | "format" | "core" | "test" | "profile"), file] => with_file(cmd, file, &how),
        _ => {
            eprintln!("I don't understand that command.\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}

/// Read the options of the connector, and start it.
fn connect(args: &[&str]) -> Result<(), String> {
    let mut how = connector::How { hours: 2.0, new_key: false, tunnel: true, number: None, lend_at: None };
    let mut args = args.iter();
    while let Some(one) = args.next() {
        let mut more = || args.next().copied().ok_or(format!("{one} needs something after it"));
        match *one {
            "--hours" => how.hours = more()?.parse().ok().filter(|h| (0.01..=24.0).contains(h)).ok_or("--hours needs a number up to 24")?,
            "--new-key" => how.new_key = true,
            "--no-tunnel" => how.tunnel = false,
            "--at" => how.number = Some(more()?.parse().ok().filter(|n| (1024..65535).contains(n)).ok_or("--at needs a number from 1024 to 65534")?),
            "--lend-at" => how.lend_at = Some(more()?),
            other => return Err(format!("the connector doesn't know {other}\n\nIt knows: --hours, --new-key, --no-tunnel, --at and --lend-at")),
        }
    }
    connector::connector(&how)
}

fn chip_done(done: Result<(), String>) -> ExitCode {
    if let Err(e) = done {
        eprintln!("Problem: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// The program that looks at what is beside an ESP32.
fn closer_program() -> Result<Vec<u8>, String> {
    let made = parser::parse(flash::look::CLOSER).ok().and_then(|items| check::check(&items).ok());
    let bytes = made.map(|program| steps::quietly(|| native::build(&program, System::Esp32, None, &native::Extras::default())));
    bytes.filter(|b| !b.is_empty()).ok_or_else(|| "the program for the closer look can't be made".into())
}

/// Build a program for the chip unless that is done, write it, and listen.
fn put_on_chip(file: &str, port: Option<&str>, system: Option<flash::Kind>) -> ExitCode {
    let ready = Path::new(file).extension().is_some_and(|e| e == "bin" || e == "hex");
    let mut made = PathBuf::from(file);
    if !ready {
        made = std::env::temp_dir().join(format!("perigree-{}.bin", std::process::id()));
        // Build it for the chip that is there.
        let kind = match system.map_or_else(|| flash::find(port).and_then(|port| flash::kind(&port)), Ok) {
            Ok(kind) => kind,
            Err(e) => return chip_done(Err(e)),
        };
        let system = match kind {
            flash::Kind::Esp32 => System::Esp32,
            flash::Kind::Esp32C3 => System::Esp32C3,
            flash::Kind::Uno => {
                made.set_extension("hex");
                System::Uno
            }
        };
        let how = How { json: false, open: false, backup: false, quiet: true, out: made.to_str(), system, app: [None; 15], tries: no_tries(), look: no_look() };
        let code = with_file("build", file, &how);
        if code != ExitCode::SUCCESS {
            return code;
        }
    }
    let program = std::fs::read(&made);
    if !ready {
        let _ = std::fs::remove_file(&made);
    }
    chip_done(program.map_err(|e| format!("I can't read {file}: {e}")).and_then(|program| {
        if flash::Kind::of(&program).is_none() {
            return Err(format!("{file} isn't a program for a chip"));
        }
        let port = flash::find(port)?;
        if !steps::wanted() {
            println!("found the chip at {port}");
        }
        let line = flash::write(&port, &program)?;
        if !steps::wanted() {
            println!("It's on the chip and running. This is what it says; Ctrl+C stops listening, not the chip.\n");
        }
        flash::listen(&port, Some(line))
    }))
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
    if cmd.starts_with("fix") {
        let (new, fixes, left) = fix::mend(file, source);
        if cmd == "fix-write" && !fixes.is_empty() {
            if let Err(e) = std::fs::write(file, &new) {
                eprintln!("Problem: I can't write {file}: {e}");
                return Ok(ExitCode::from(2));
            }
        }
        if how.json {
            print!("{}", fix::to_json(file, &new, &fixes, &left));
        } else {
            for f in &fixes {
                println!("line {}: {}\n  {}\n  - {}\n  + {}\n", f.line, f.problem, f.what, f.before.trim(), f.after.trim());
            }
            match (fixes.len(), left.len()) {
                (0, 0) => println!("{file} looks good; there is nothing to repair"),
                (n, 0) => println!("{n} repaired, and then it looks good{}", if cmd == "fix-write" { "" } else { ". To keep this, add --write" }),
                (n, m) => println!("{n} repaired and {m} left, which need someone who knows what the program is for:"),
            }
            if !left.is_empty() {
                show(file, &new, &left);
            }
        }
        return Ok(if left.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    if cmd.starts_with("format") {
        let items = parser::parse(source).map_err(|e| vec![*e.or_kind("syntax")])?;
        let tidy = format::format(&items);
        if tidy == source {
            println!("{file} is tidy");
        } else if cmd == "format-check" {
            println!("{file} is not tidy; run: perigree format {file}");
            return Ok(ExitCode::FAILURE);
        } else if let Err(e) = std::fs::write(file, tidy) {
            eprintln!("Problem: I can't write {file}: {e}");
            return Ok(ExitCode::from(2));
        } else {
            println!("tidied {file}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    steps::say(2, &format!("reading {file}, {} lines", source.lines().count()));
    let (mut items, own) = load::load(file, source, cmd == "check" || cmd == "test")?;
    steps::say(6, &format!("checking {} parts", items.len()));
    // A file that others use has no mission, but can still be checked.
    let useful = |i: &ast::Item| {
        matches!(i.kind, ast::ItemKind::Test(_) | ast::ItemKind::Fn(..) | ast::ItemKind::Shape(..) | ast::ItemKind::Body(..))
    };
    let part = matches!(cmd, "check" | "test")
        && items.iter().any(useful)
        && !items.iter().any(|i| matches!(i.kind, ast::ItemKind::Mission(_)));
    if part {
        let kind = ast::ItemKind::Mission(vec![]);
        items.push(ast::Item { pos: error::Pos::default(), blank_before: true, kind, trailing: None });
    }
    if cmd == "profile" {
        let program = check::check_lines(&items)?;
        let done = extras(file, how).and_then(|extras| profile::profile(&program, file, source, &extras, &how.look));
        return Ok(done.map_or_else(
            |e| {
                eprintln!("Problem: {e}");
                ExitCode::from(2)
            },
            ExitCode::from,
        ));
    }
    let mut program = check::check(&items)?;
    if cmd == "test" {
        return Ok(test(&program, file, source, how));
    }
    if !program.tests.is_empty() {
        // What tests use isn't part of the program.
        items.retain(|i| !matches!(i.kind, ast::ItemKind::Test(_)));
        program = check::check(&items)?;
    }
    let app = how.system == System::Android;
    let only_phones = ["photos", "videos", "camera"].into_iter().find(|d| program.phone.contains(d));
    if let (Some(dock), true) = (only_phones, cmd == "run" || cmd == "build" && !app && !how.system.small()) {
        eprintln!("Note: the {dock} dock only works in Android apps; on computers it's never allowed, and empty");
    }
    if let (true, Some(problem)) = (cmd == "run" || cmd == "build", chip_problem(&program, how.system)) {
        eprintln!("Problem: {problem}");
        return Ok(ExitCode::from(4));
    }
    // Whether it fits an Uno only shows when it is made.
    let in_the_way = |p: &core::Program| {
        chip_problem(p, how.system).or_else(|| (how.system == System::Uno && !part).then(|| avr::build(p).err()).flatten())
    };
    if let (true, Some(problem)) = (cmd == "check" && how.system.small(), in_the_way(&program)) {
        // Point at the docks, which is where such a program differs.
        let line = source.lines().position(|l| l.starts_with("dock ")).map_or(1, |n| n as u32 + 1);
        let (message, hint) = problem.split_once("\n\n").unwrap_or((&problem, ""));
        let hint = hint.strip_prefix("Try: ").unwrap_or(hint);
        return Err(vec![*error::err_hint::<()>(error::Pos { line, col: 1, file: 0 }, message, hint).unwrap_err().or_kind("rule")]);
    }
    match cmd {
        "check" if how.json => print!("{}", error::to_json(file, source, &[])),
        "check" if part => println!("{file} looks good; it has no mission, so it's for other programs to use"),
        "check" => println!("{file} looks good"),
        "build" if how.open => {
            // Its tests belong to the source, though not to the program.
            let (mut all, own) = load::load(file, source, true)?;
            all.truncate(own);
            return Ok(build(&program, &all, file, source, how));
        }
        "build" => return Ok(build(&program, &items[..own], file, source, how)),
        "core" => print!("{}", program.listing()),
        _ if program.native || how.app[13].is_some() || how.app[14].is_some() => return Ok(run_built(&program, file, source, how)),
        _ => run::run(&program).map_err(|e| vec![*e.or_kind("running")])?,
    }
    Ok(ExitCode::SUCCESS)
}

/// Run the tests of a program, and say how they went.
fn test(program: &core::Program, file: &str, source: &str, how: &How) -> ExitCode {
    let tries = &how.tries;
    if program.tests.is_empty() {
        eprintln!("Problem: {file} has no tests\n\nTry: add one like this, beside what it is about: test \"two and two\" {{ expect plus(2, 2) == 4 }}");
        return ExitCode::from(2);
    }
    let replay = |t: &core::Test| {
        let flight = t.from.as_ref()?;
        let path = Path::new(file).parent().unwrap_or(Path::new("")).join(flight);
        let mut out = run::trial::Outcome { name: t.name.clone(), pos: t.pos, bad: None, note: "a recording".into() };
        if let Err(why) = replayed(program, file, source, &path) {
            out.bad = Some((*error::err::<()>(t.pos, why).unwrap_err().or_kind("running"), vec![]));
        }
        Some(out)
    };
    let done = run::trial::all(program, tries, &mut { replay });
    if done.is_empty() {
        eprintln!("Problem: no test has '{}' in its name", tries.only.as_deref().unwrap_or(""));
        return ExitCode::from(2);
    }
    let bad = done.iter().filter(|o| o.bad.is_some()).count();
    if how.json {
        let list: Vec<String> = done
            .iter()
            .map(|o| {
                let (mut line, mut why, mut more): (u32, String, Vec<String>) = (o.pos.line, String::new(), vec![]);
                if let Some((e, extra)) = &o.bad {
                    line = if e.pos.line > 0 && e.pos.file == o.pos.file { e.pos.line } else { line };
                    why = e.message.clone();
                    more = extra.clone();
                }
                let more: Vec<String> = more.iter().map(|m| error::json_text(m)).collect();
                format!(
                    "\n    {{\"name\": {}, \"good\": {}, \"line\": {line}, \"why\": {}, \"more\": [{}], \"note\": {}}}",
                    error::json_text(&o.name), o.bad.is_none(), error::json_text(&why), more.join(", "), error::json_text(&o.note)
                )
            })
            .collect();
        println!("{{\n  \"perigree\": {},\n  \"file\": {},\n  \"ok\": {},\n  \"tests\": [{}\n  ]\n}}", error::json_text(env!("CARGO_PKG_VERSION")), error::json_text(file), bad == 0, list.join(","));
    } else {
        for o in &done {
            match &o.bad {
                None if o.note.is_empty() => println!("good  {}", o.name),
                None => println!("good  {}  ({})", o.name, o.note),
                Some((e, more)) => {
                    println!("BAD   {}", o.name);
                    let mut text = e.render(file, source);
                    for m in more {
                        text += &format!("  {m}\n");
                    }
                    println!("{}", text.lines().map(|l| if l.is_empty() { String::new() } else { format!("      {l}") }).collect::<Vec<_>>().join("\n"));
                }
            }
        }
        match (done.len(), bad) {
            (n, 0) => println!("\nall {n} good"),
            (n, m) => println!("\n{m} of {n} BAD"),
        }
    }
    if bad == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Play a recording to a program. It is well if the program gets past where it stopped then.
fn replayed(program: &core::Program, file: &str, source: &str, flight: &Path) -> Result<(), String> {
    if !flight.is_file() {
        return Err(format!("there is no recording at {}", flight.display()));
    }
    let extras = native::Extras { title: name_of(file), files: vec![], fence: None, tape: Some((flight.to_string_lossy().into_owned(), true)) };
    let bytes = native::build(program, System::here(), Some((file, source)), &extras);
    let ending = if cfg!(windows) { ".exe" } else { "" };
    let out = std::env::temp_dir().join(format!("perigree-test-{}{ending}", std::process::id()));
    let done = save_program(&out, &bytes).and_then(|_| std::process::Command::new(&out).stdin(std::process::Stdio::null()).output());
    let _ = std::fs::remove_file(&out);
    let done = done.map_err(|e| format!("I can't run it: {e}"))?;
    if done.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    let why = said.trim().trim_start_matches("Problem: ");
    if why.contains("does something else than in the recording") {
        return Err(format!("the program changed too much for this recording, so it needs a new one: {why}"));
    }
    Err(format!("it still goes wrong like in the recording: {why}"))
}

/// Add a test to a program that plays a recording.
fn keep_flight(flight: &str, file: &str) -> Result<(), String> {
    let mut source = std::fs::read_to_string(file).map_err(|e| format!("I can't read {file}: {e}"))?;
    let bytes = std::fs::read(flight).map_err(|e| format!("I can't read {flight}: {e}"))?;
    if !bytes.starts_with(b"perigree-flight ") {
        return Err(format!("{flight} isn't a recording; make one with: perigree run --record {flight} {file}"));
    }
    let name = Path::new(flight).file_name().unwrap_or_default().to_string_lossy().into_owned();
    let folder = Path::new(file).parent().unwrap_or(Path::new(""));
    let beside = folder.join(&name);
    if beside.canonicalize().ok() != Path::new(flight).canonicalize().ok() {
        if beside.exists() {
            return Err(format!("{} exists already", beside.display()));
        }
        std::fs::copy(flight, &beside).map_err(|e| format!("I can't copy it beside the program: {e}"))?;
    }
    let line = format!("test \"what happened in {}\" from \"{}\"\n", format::escape(&name_of(&name)), format::escape(&name));
    if source.contains(&line) {
        return Err(format!("{file} has this test already"));
    }
    if !source.ends_with('\n') {
        source.push('\n');
    }
    std::fs::write(file, format!("{source}\n{line}")).map_err(|e| format!("I can't write {file}: {e}"))?;
    println!("{file} has a new test at its end: {}", line.trim());
    println!("The recording holds what the program read, so look for passwords in it before you share it.");
    Ok(())
}

fn build(program: &core::Program, items: &[ast::Item], file: &str, source: &str, how: &How) -> ExitCode {
    let ending = match how.system {
        System::Windows => "exe",
        System::Android if how.app[7].is_some() => "so",
        System::Android => "apk",
        System::Esp32C3 | System::Esp32 => "bin",
        System::Uno => "hex",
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
    if let Some(problem) = preview_problem(program, how) {
        eprintln!("Problem: {file} uses {problem}, which a preview can't do\n\nTry: install the app instead");
        return ExitCode::from(4);
    }
    let extras = match extras(file, how) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("Problem: {e}");
            return ExitCode::from(2);
        }
    };
    if how.system == System::Uno {
        return build_uno(program, file, &out, how);
    }
    let mut bytes = native::build(program, how.system, how.open.then_some((file, source)), &extras);
    if bytes.is_empty() {
        eprintln!("Problem: {file} makes a program that is too big for {}", how.system.describe());
        return ExitCode::from(4);
    }
    steps::say(90, &format!("{} KB for {}", bytes.len().div_ceil(1024), how.system.describe()));
    let tidy = how.open.then(|| format::format(items));
    pack::finish(&mut bytes, tidy.as_deref());
    if how.system == System::Android && how.app[7].is_none() {
        steps::say(92, "packing the app and signing it");
        bytes = match make_app(program, file, &bytes, &extras.files, how) {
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
    steps::say(100, &format!("{} is ready", out.display()));
    if how.quiet {
        return ExitCode::SUCCESS;
    }
    let kind = if how.open { "open, with its source inside" } else { "sealed" };
    println!("built {} ({} KB) for {}; {kind}", out.display(), bytes.len().div_ceil(1024), how.system.describe());
    ExitCode::SUCCESS
}

/// The same for an Arduino Uno, whose programs are files that other tools for it know too.
fn build_uno(program: &core::Program, file: &str, out: &Path, how: &How) -> ExitCode {
    if how.open {
        eprintln!("Problem: a program for an Uno has no room for its source\n\nTry: build it without --open");
        return ExitCode::from(2);
    }
    let made = match avr::build(program) {
        Ok(bytes) => bytes,
        Err(e) => {
            // What is in the way comes first; if it isn't a sentence of its own, it is about the size.
            let what = if e.starts_with("it needs") { format!("{file} is too big: {e}") } else { e };
            eprintln!("Problem: {what}");
            return ExitCode::from(4);
        }
    };
    if let Err(e) = std::fs::write(out, avr::hex(&made)) {
        eprintln!("Problem: I can't write {}: {e}", out.display());
        return ExitCode::from(2);
    }
    let size = format!("{} of {} bytes for an Arduino Uno", made.len(), avr::ROOM);
    steps::say(90, &size);
    steps::say(100, &format!("{} is ready", out.display()));
    if !how.quiet {
        println!("built {} ({size}); sealed", out.display());
    }
    ExitCode::SUCCESS
}

/// What is in the way of a program running on a small chip, or anywhere else.
fn chip_problem(program: &core::Program, system: System) -> Option<String> {
    let card = program.uses.contains("fl_card") || program.uses.contains("fl_format");
    if program.uses.contains("cm_show") && !program.docks.iter().any(|d| d == "near") {
        return Some("camera.show sends over the near dock\n\nTry: add near to its docks".into());
    }
    if !system.small() {
        if let Some(what) = [("cm_show", "show"), ("cm_wide", "wide"), ("cm_flip", "flip"), ("cm_mirror", "mirror"), ("cm_tune", "tune"), ("cm_wire", "wire"), ("cm_dark", "dark")].into_iter().find(|w| program.uses.contains(w.0)) {
            return Some(format!("only an ESP32 with a camera has camera.{}\n\nTry: perigree build <file> --for esp32", what.1));
        }
        let dock = ["pins", "sensors", "motors", "lights", "display", "wifi"].into_iter().find(|p| program.docks.iter().any(|d| d == p));
        let memory = program.uses.contains("tm_memory").then_some("clock.memory");
        return dock.or(card.then_some("files.card")).or(memory).map(|what| {
            format!("only a small chip has {what}\n\nTry: perigree build <file> --for esp32-c3, or --for esp32")
        });
    }
    if system == System::Uno {
        let can = ["screen", "clock", "dice", "pins", "sensors", "display"];
        if program.uses.iter().any(|u| u.starts_with("fd_")) {
            return Some("an Uno has too little memory for fields".into());
        }
        return program.docks.iter().find(|d| !can.contains(&d.as_str())).map(|dock| {
            format!("an Arduino Uno has no {dock} dock yet\n\nIt has: {}", can.join(", "))
        }).or_else(|| program.uses.contains("clock.local").then(|| "an Uno doesn't know the date\n\nTry: clock.now(), which gives the milliseconds since it started".into()));
    }
    if program.uses.iter().any(|u| u.starts_with("fd_")) {
        return Some("a small chip has too little memory for fields\n\nTry: a list, or do this part on a computer".into());
    }
    let can = ["screen", "keyboard", "clock", "dice", "pins", "cable", "sensors", "motors", "lights", "display", "files", "wifi", "near", "camera"];
    if let Some(dock) = program.docks.iter().find(|d| !can.contains(&d.as_str()) && (*d != "files" || program.uses.contains("files"))) {
        return Some(format!("a small chip has no {dock} dock\n\nIt has: {}", can.join(", ")));
    }
    let more = ["fl_", "ln_", "files.move"];
    if program.uses.iter().any(|u| !["fl_card", "fl_format"].contains(u) && more.iter().any(|m| u.starts_with(m))) {
        return Some("on a small chip the files dock only has card, format_card, exists, read, save, append, remove, list and make_folder\n\nTry: leave the others out".into());
    }
    if program.docks.iter().any(|d| d == "near") && !program.uses.contains("wf_join") && !program.uses.contains("wf_host") {
        return Some("a small chip has to join a Wi-Fi before it can use near\n\nTry: add wifi to its docks, and begin with wifi.join(name, password)".into());
    }
    if program.docks.iter().any(|d| d == "camera") {
        if system != System::Esp32 {
            return Some("an ESP32-C3 has no place for a camera\n\nTry: an ESP32-CAM, with --for esp32".into());
        }
        if program.uses.contains("cm_picture") {
            return Some("camera.picture is for a canvas, which a small chip doesn't have\n\nTry: camera.show(who), and near.picture(who) on the other side".into());
        }
    }
    if program.uses.contains("wf_host") {
        if system != System::Esp32 {
            return Some("only an ESP32 can open a Wi-Fi of its own\n\nTry: --for esp32. An ESP32-C3 can join it, with wifi.join".into());
        }
        if program.docks.iter().any(|d| d == "camera") {
            return Some("beside a camera there is no room left for a Wi-Fi of its own\n\nTry: wifi.host on another ESP32, and wifi.join on this one".into());
        }
    }
    if program.uses.contains("nr_update") {
        return Some("near.update is for the other side, a phone or computer\n\nTry: wifi.updates(name, code) on the board".into());
    }
    if program.uses.contains("wf_update") && !card {
        return Some("wifi.update takes a program from a memory card\n\nTry: files.card first, or wifi.updates to get it over the Wi-Fi".into());
    }
    if program.uses.contains("pn_beside") {
        if system != System::Esp32 {
            return Some("only an ESP32 has usual places for what is beside it\n\nTry: --for esp32".into());
        }
        if native::needs_radio(program, system) {
            return Some("pins.beside needs the wires that a program with Wi-Fi, a camera or a microphone runs from\n\nTry: a program of its own for it".into());
        }
    }
    if system == System::Esp32 {
        if program.uses.contains("pn_heat") {
            return Some("an ESP32 can't tell how warm it is, as an ESP32-C3 can\n\nTry: a sensor, like sensors.probe_heat(pin)".into());
        }
    }
    program.uses.contains("clock.local").then(|| "a small chip doesn't know the date\n\nTry: clock.now(), which gives the milliseconds since it started".into())
}

/// What a program uses that needs an app of its own, if this is for a preview.
fn preview_problem(program: &core::Program, how: &How) -> Option<&'static str> {
    how.app[7]?;
    let docks = [("music", "the music dock"), ("tools", "the tools dock"), ("portal", "the portal dock"), ("photos", "the photos dock"), ("fx", "the fx dock"), ("videos", "the videos dock"), ("camera", "the camera dock"), ("widget", "the widget dock"), ("page", "the page dock")];
    let actions = [
        ("ph_notify", "phone.notify"),
        ("ph_remind", "phone.remind"),
        ("ph_work", "phone.work"),
        ("ph_install", "phone.install"),
        ("phone.asked", "phone.asked"),
        ("ph_old_settings", "phone.old_settings"),
        ("ph_old_secret", "phone.old_secret"),
        ("ph_last_end", "phone.last_end"),
        ("ph_small", "phone.small"),
        ("ph_preview", "phone.preview"),
        ("sd_play", "sound.play"),
    ];
    let dock = docks.into_iter().find(|d| program.phone.contains(&d.0));
    dock.or(actions.into_iter().find(|a| program.uses.contains(a.0))).map(|found| found.1)
}

/// The title and the files to pack in.
fn extras(file: &str, how: &How) -> Result<native::Extras, String> {
    if let Some(fence) = how.app[7] {
        let fine = |p: &str| !["", ".", ".."].contains(&p) && !p.contains(['\\', '\0']);
        if fence.len() > 500 || !fence.split('/').all(fine) {
            return Err(format!("'{fence}' can't be the folder of a preview; use one like try/game"));
        }
    }
    let title = how.app[0].map_or_else(|| name_of(file), String::from);
    let mut files = vec![];
    if let Some(folder) = how.app[5] {
        gather(Path::new(folder), "", &mut files)?;
        files.sort();
    }
    let tape = how.app[13].map(|p| (p.to_string(), false)).or(how.app[14].map(|p| (p.to_string(), true)));
    Ok(native::Extras { title, files, fence: how.app[7].map(String::from), tape })
}

/// A file's name without its folder and ending.
fn name_of(file: &str) -> String {
    Path::new(file).file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Run a program with a window or sounds, by building it somewhere out of the way.
fn run_built(program: &core::Program, file: &str, source: &str, how: &How) -> ExitCode {
    let done = extras(file, how).and_then(|extras| {
        let bytes = native::build(program, System::here(), Some((file, source)), &extras);
        let ending = if cfg!(windows) { ".exe" } else { "" };
        let out = std::env::temp_dir().join(format!("perigree-{}{ending}", std::process::id()));
        let done = save_program(&out, &bytes).and_then(|_| std::process::Command::new(&out).status());
        let _ = std::fs::remove_file(&out);
        done.map_err(|e| format!("I can't run it: {e}"))
    });
    match done {
        Ok(status) => ExitCode::from(status.code().map_or(3, |c| c as u8)),
        Err(e) => {
            eprintln!("Problem: {e}");
            ExitCode::from(2)
        }
    }
}

/// Wrap a compiled program as an Android app.
fn make_app(
    program: &core::Program,
    file: &str,
    library: &[u8],
    files: &[(String, Vec<u8>)],
    how: &How,
) -> Result<Vec<u8>, String> {
    let stem = name_of(file);
    let [name, id, version, key, icon, _, tools_in, _, alias, answers, knows, widget, launch, _, _] = how.app;
    let mut tools = vec![];
    if let Some(folder) = tools_in {
        gather(Path::new(folder), "", &mut tools)?;
        tools.sort();
        for (name, program) in &tools {
            // An ELF file for 64-bit ARM.
            if !program.starts_with(b"\x7fELF\x02") || program.get(18..20) != Some(&[183, 0]) || name.contains('/') {
                return Err(format!("{name} can't be a tool, because it isn't a program for 64-bit ARM"));
            }
        }
    }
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
    let mut needs = vec![];
    if program.phone.contains(&"music") {
        needs.push(apk::Need::Music);
    }
    if program.phone.contains(&"phone") {
        needs.push(apk::Need::Buzz);
    }
    if program.phone.contains(&"web") || program.phone.contains(&"harbor") || program.phone.contains(&"near") || ["mu_radio", "vd_open", "pt_internet"].iter().any(|n| program.uses.contains(n)) {
        needs.push(apk::Need::Web);
    }
    if program.phone.contains(&"near") {
        needs.push(apk::Need::Near);
    }
    for (dock, need) in [("photos", apk::Need::Photos), ("videos", apk::Need::Videos), ("camera", apk::Need::Camera), ("fx", apk::Need::Fx)] {
        if program.phone.contains(&dock) {
            needs.push(need);
        }
    }
    let uses = |names: &[&str]| names.iter().any(|n| program.uses.contains(n));
    for (names, need) in [
        (&["mu_background"][..], apk::Need::MusicGoesOn),
        (&["ph_work"], apk::Need::WorkGoesOn),
        (&["ph_notify", "ph_remind"], apk::Need::Notify),
        (&["mu_background", "ph_work", "ph_notify", "ph_remind", "ph_forget", "ph_pick", "ph_export", "ph_keyboard", "ph_dark_signs", "ph_back_leaves", "ph_install", "ph_preview", "mu_radio", "mu_remove", "mu_remove_all", "mu_buttons", "wg_show", "wg_buttons", "wg_width", "wg_height", "phone.asked", "music.plugged", "pg_open", "vd_watch", "vd_open", "cm_open"], apk::Need::Classes),
        (&["ph_metered"], apk::Need::Network),
        (&["ph_back_leaves"], apk::Need::Back),
        (&["ph_install"], apk::Need::Install),
        (&["vd_watch", "vd_open"], apk::Need::Theater),
        (&["ph_preview"], apk::Need::Look),
    ] {
        if uses(names) {
            needs.push(need);
        }
    }
    if program.phone.contains(&"page") {
        needs.extend([apk::Need::Pages, apk::Need::Web]);
    }
    if uses(&["fx_listen"]) {
        needs.push(apk::Need::Ears);
    }
    if uses(&["ph_small"]) {
        needs.push(apk::Need::Small);
    }
    if uses(&["mu_buttons"]) {
        needs.push(apk::Need::Buttons);
    }
    if program.phone.contains(&"widget") {
        needs.push(apk::Need::Widget);
        needs.push(apk::Need::Classes);
    }
    let list = |t: Option<&'_ str>| -> Vec<String> { t.map_or(vec![], |t| t.split(',').map(|p| p.trim().to_string()).collect()) };
    let (answers, knows) = (list(answers), list(knows));
    let whole = |name: &str| name.contains('.') && name.split('.').all(part) && name.len() < 200;
    if let Some(bad) = answers.iter().find(|a| !["share", "play"].contains(&a.as_str()) && !whole(a)) {
        return Err(format!("--answers can't have '{bad}'; use share, play, or whole names like com.example.game.START"));
    }
    if let Some(bad) = knows.iter().find(|a| !whole(a)) {
        return Err(format!("--knows can't have '{bad}'; use ids of apps, like com.example.game"));
    }
    if answers.is_empty() == uses(&["phone.asked"]) {
        return Err("--answers and the signal phone.asked need each other: one says what others may ask, the other hears it".into());
    }
    let size: Vec<u32> = widget.unwrap_or("4x1").split('x').filter_map(|n| n.parse().ok()).collect();
    let widget = match size[..] {
        [a, b] if (1..=6).contains(&a) && (1..=6).contains(&b) => (a, b),
        _ => return Err("--widget is how many places it takes on the home screen, like 4x2, each up to 6".into()),
    };
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    let knows: Vec<&str> = knows.iter().map(String::as_str).collect();
    let launch = match launch {
        Some(c) => match u32::from_str_radix(c.trim_start_matches('#'), 16) {
            Ok(n) if c.trim_start_matches('#').len() == 6 => Some(0xFF000000 | n),
            _ => return Err(format!("--launch needs a color with six digits, like 05040D, not '{c}'")),
        },
        None => None,
    };
    let key_path = match key {
        Some(k) => PathBuf::from(k),
        None => {
            let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .ok_or("I don't know where your home folder is; choose a key file with --key")?;
            // Keys made before v0.13.0 are in a folder with the old spelling. Apps
            // signed with one of those can only be updated with the same key.
            let old = Path::new(&home).join(".perigee").join("android.key");
            let now = Path::new(&home).join(".perigree").join("android.key");
            if old.exists() && !now.exists() {
                old
            } else {
                now
            }
        }
    };
    let password = std::env::var("PERIGREE_KEY_PASSWORD").ok();
    // A file may have one of its own, which is rare.
    let store = std::env::var("PERIGREE_STORE_PASSWORD").ok().or(password.clone());
    let opener = apk::Opener { alias, passwords: password.or(store.clone()).map(|p| (store.unwrap(), p)) };
    let key = apk::Key::at(&key_path, &opener)?;
    if key.new {
        println!("made a signing key: {}", key_path.display());
        println!("  Keep a copy, and keep it private. Phones only accept an update to an app");
        println!("  if it is signed with the same key as before.");
    }
    println!("app {id}, version {}.{}.{}", version.0, version.1, version.2);
    if how.backup {
        needs.push(apk::Need::Backup);
    }
    let app = apk::App { name: name.unwrap_or(&stem), id: &id, version, icon: &icon, needs: &needs, files, tools: &tools, answers: &answers, knows: &knows, widget, launch };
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
    format!("app.perigree.p_{plain}")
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
    let why = match pack::find(&apk::library_in(&bytes).unwrap_or(bytes)) {
        pack::Found::Source(source) => return save_source(&source, program, out),
        pack::Found::Sealed => "is a sealed build, so its source isn't inside",
        pack::Found::Damaged => "has source inside, but it is damaged or was changed",
        pack::Found::Nothing => "isn't a program built by Perigree v0.4.0 or later",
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
