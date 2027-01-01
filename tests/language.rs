//! Runs the real perigree command on small programs.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[path = "../src/deflate.rs"]
#[allow(dead_code)]
mod deflate;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// The names in an app and what is in those files, unpacked.
fn inside(app: &str) -> Vec<u8> {
    let app = std::fs::read(app).unwrap();
    let two = |at: usize| u16::from_le_bytes(app[at..at + 2].try_into().unwrap()) as usize;
    let four = |at: usize| u32::from_le_bytes(app[at..at + 4].try_into().unwrap()) as usize;
    let (mut at, mut out) = (0, vec![]);
    while app[at..].starts_with(b"PK\x03\x04") {
        let name = at + 30;
        let start = name + two(at + 26) + two(at + 28);
        let end = start + four(at + 18);
        out.extend(&app[name..name + two(at + 26)]);
        match two(at + 8) {
            0 => out.extend(&app[start..end]),
            _ => out.extend(deflate::inflate(&app[start..end], four(at + 22)).unwrap()),
        }
        at = end;
    }
    out
}

fn perigree(args: &[&str], input: &str) -> (i32, String, String) {
    let done = start(env!("CARGO_BIN_EXE_perigree"), args, input.as_bytes());
    // What is made for a chip always ends in .bin, but the tests look for the name they gave.
    if let (0, "build", Some(at)) = (done.0, args[0], args.iter().position(|a| *a == "-o")) {
        let _ = std::fs::rename(format!("{}.bin", args[at + 1]), args[at + 1]);
    }
    done
}

/// Build a program, run it, and make sure it does exactly what the interpreter does.
fn same_when_built(path: &str, input: &[u8]) {
    sealed_acts_the_same(path, input);
    if !can_build() {
        return;
    }
    let out = format!("{path}.{}.exe", NEXT.fetch_add(1, Ordering::SeqCst));
    // Building in a separate process keeps the new file closed before it runs.
    let (code, _, errors) = perigree(&["build", "--open", "--for", system(), path, "-o", &out], "");
    assert_eq!(code, 0, "{errors}");
    gives_source_back(path, &out);
    let built = run_new(&out, input);
    settle(|| std::fs::remove_file(&out));
    let run = start(env!("CARGO_BIN_EXE_perigree"), &["run", path], input);
    assert_eq!(built, run, "built and interpreted programs differ:\n{}", std::fs::read_to_string(path).unwrap());
}

/// Decompiling an open build must give exactly the tidy source.
fn gives_source_back(path: &str, program: &str) {
    let copy = temp(&std::fs::read_to_string(path).unwrap());
    assert_eq!(perigree(&["format", copy.to_str().unwrap()], "").0, 0);
    let tidy = std::fs::read_to_string(&copy).unwrap();
    std::fs::remove_file(copy).unwrap();
    assert_eq!(perigree(&["decompile", program], ""), (0, tidy, String::new()));
}

/// A sealed build behaves the same, apart from saying less about problems.
fn sealed_acts_the_same(path: &str, input: &[u8]) {
    if !can_build() {
        return;
    }
    let out = format!("{path}.{}.sealed.exe", NEXT.fetch_add(1, Ordering::SeqCst));
    assert_eq!(perigree(&["build", "--for", system(), path, "-o", &out], "").0, 0);
    let sealed = run_new(&out, input);
    settle(|| std::fs::remove_file(&out));
    let run = start(env!("CARGO_BIN_EXE_perigree"), &["run", path], input);
    assert_eq!((sealed.0, &sealed.1), (run.0, &run.1), "{}", sealed.2);
    assert_eq!(sealed.2.starts_with("Problem: "), run.2.starts_with("Problem: "));
    assert!(!sealed.2.contains(path));
}

/// Run a program that was only just written.
fn run_new(program: &str, input: &[u8]) -> (i32, String, String) {
    settle(|| built_command(program).stdin(Stdio::null()).finish());
    let runner = runner();
    let Some((first, rest)) = runner.split_first() else { return start(program, &[], input) };
    let mut args: Vec<&str> = rest.iter().map(|s| s.as_str()).collect();
    args.push(program);
    start(first, &args, input)
}

/// Try again while something briefly holds a new file: another test starting a
/// process on Linux, or a virus scanner on Windows.
fn settle<T>(mut f: impl FnMut() -> std::io::Result<T>) -> T {
    let start = std::time::Instant::now();
    loop {
        match f() {
            Ok(v) => return v,
            Err(e) => {
                let busy = if cfg!(windows) { [5, 32] } else { [26, 26] };
                let waited = start.elapsed().as_secs() > 20;
                let missing = e.kind() == std::io::ErrorKind::NotFound && !runner().is_empty();
                assert!(!missing, "PERIGREE_RUNNER is '{}', but there is no such program", runner()[0]);
                assert!(e.raw_os_error().is_some_and(|c| busy.contains(&c)) && !waited, "{e}");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }
}

/// To test programs for another system, set PERIGREE_FOR to its name and
/// PERIGREE_RUNNER to a program that can run them, like Wine or QEMU.
fn runner() -> Vec<String> {
    let r = std::env::var("PERIGREE_RUNNER").unwrap_or_default();
    r.split_whitespace().map(String::from).collect()
}

fn system() -> &'static str {
    match std::env::var("PERIGREE_FOR").as_deref() {
        Ok("windows") => "windows",
        Ok("linux-arm") => "linux-arm",
        Ok("esp32-c3") => "esp32-c3",
        Ok("esp32") => "esp32",
        _ if cfg!(windows) => "windows",
        _ if cfg!(target_arch = "aarch64") => "linux-arm",
        _ => "linux",
    }
}

fn can_build() -> bool {
    cfg!(any(
        all(any(target_os = "linux", windows), target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64")
    ))
}

fn built_command(program: &str) -> Command {
    let runner = runner();
    let Some((first, rest)) = runner.split_first() else { return Command::new(program) };
    let mut c = Command::new(first);
    c.args(rest).arg(program);
    c
}

/// A program that a test has started. It ends with the test, also when that fails: GitHub waits
/// for everything that still runs. One that gets stuck is stopped, and the test says which it was.
struct Running {
    child: Child,
    name: String,
    heard: [Heard; 2],
}

/// What a program says, and whether it has finished saying it.
type Heard = Arc<Mutex<(Vec<u8>, bool)>>;

fn listen(mut end: impl Read + Send + 'static) -> Heard {
    let heard = Heard::default();
    let ours = heard.clone();
    std::thread::spawn(move || {
        let mut part = [0; 8192];
        while let Ok(n @ 1..) = end.read(&mut part) {
            ours.lock().unwrap().0.extend(&part[..n]);
        }
        ours.lock().unwrap().1 = true;
    });
    heard
}

impl Running {
    /// Both ends of the program have to be pipes.
    fn new(mut child: Child, name: String) -> Running {
        let heard = [listen(child.stdout.take().unwrap()), listen(child.stderr.take().unwrap())];
        Running { child, name, heard }
    }

    fn finish(mut self) -> Output {
        // Other systems than our own are slower to imitate.
        let most = Duration::from_secs(if runner().is_empty() { 120 } else { 900 });
        let began = Instant::now();
        let mut ended = None;
        loop {
            ended = ended.or(self.child.try_wait().unwrap());
            if let Some(status) = ended {
                if self.heard.iter().all(|h| h.lock().unwrap().1) {
                    let [stdout, stderr] = self.heard.each_ref().map(|h| std::mem::take(&mut h.lock().unwrap().0));
                    return Output { status, stdout, stderr };
                }
            }
            if began.elapsed() > most {
                let [said, errors] = self.heard.each_ref().map(|h| {
                    let all = h.lock().unwrap().0.clone();
                    String::from_utf8_lossy(&all[all.len().saturating_sub(2000)..]).into_owned()
                });
                panic!("stuck: {} (ended: {ended:?})\nIt said: {said}\nIts problems: {errors}", self.name);
            }
            std::thread::sleep(Duration::from_millis(if began.elapsed().as_millis() < 200 { 1 } else { 10 }));
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Run a command to its end, but not forever.
trait Finish {
    fn begin(&mut self) -> std::io::Result<Running>;
    fn finish(&mut self) -> std::io::Result<Output> {
        Ok(self.begin()?.finish())
    }
}

impl Finish for Command {
    fn begin(&mut self) -> std::io::Result<Running> {
        let child = self.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        Ok(Running::new(child, format!("{self:?}")))
    }
}

fn start(program: &str, args: &[&str], input: &[u8]) -> (i32, String, String) {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let running = Running::new(child, format!("{program} {args:?}"));
    let _ = stdin.write_all(input);
    drop(stdin);
    let o = running.finish();
    let s = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (o.status.code().unwrap_or(-1), s(o.stdout), s(o.stderr))
}

fn temp(source: &str) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let p = std::env::temp_dir().join(format!("perigree-{}-{n}.peri", std::process::id()));
    std::fs::write(&p, source).unwrap();
    p
}

fn command(cmd: &str, source: &str) -> (i32, String, String) {
    let p = temp(source);
    let r = perigree(&[cmd, p.to_str().unwrap()], "");
    if cmd == "run" && perigree(&["check", p.to_str().unwrap()], "").0 == 0 {
        same_when_built(p.to_str().unwrap(), b"");
    }
    std::fs::remove_file(p).unwrap();
    r
}

/// Run steps inside a mission and compare what the screen shows.
fn shows(steps: &str, want: &str) {
    program(&format!("dock screen\nmission {{\n{steps}\n}}\n"), want);
}

fn program(source: &str, want: &str) {
    let (code, out, errors) = command("run", source);
    assert_eq!((code, out.trim_end()), (0, want), "{source}\n{errors}");
    keeps_meaning(source);
}

/// Formatting must settle after one pass and never change the Core.
fn keeps_meaning(source: &str) {
    let p = temp(source);
    let path = p.to_str().unwrap();
    let before = perigree(&["core", path], "").1;
    assert_eq!(perigree(&["format", path], "").0, 0);
    let after = perigree(&["core", path], "").1;
    let check = perigree(&["format", "--check", path], "");
    let tidy = std::fs::read_to_string(&p).unwrap();
    std::fs::remove_file(&p).unwrap();
    assert_eq!(before, after, "formatting changed the program:\n{tidy}");
    assert_eq!(check.0, 0, "formatting didn't settle:\n{tidy}");
}

fn fails(source: &str, want: &str) {
    let (code, _, errors) = command("run", source);
    assert_eq!(code, 1, "{source}\n{errors}");
    assert!(errors.contains(want), "wanted: {want}\ngot: {errors}");
}

fn step_fails(steps: &str, want: &str) {
    fails(&format!("dock screen\nmission {{\n{steps}\n}}\n"), want);
}

/// Memory that was given back serves for anything again, which matters on small chips.
#[test]
fn memory_goes_around() {
    let p = temp("dock screen
mission {
  // Sixty texts of one length, then of another. On a small chip all of them wouldn't fit, so the
  // next have to go where the last ones were.
  sum = 0
  for step in 1 to 16 {
    words = \"+\"
    for i in 1 to 300 + step * 32 {
      set words = \"{words}+\"
    }
    many = [] of text
    for i in 1 to 60 {
      add \"{i}{words}\" to many
    }
    for one in many {
      set sum = sum + length(one)
    }
  }
  screen.show(sum)
}
");
    let path = p.to_str().unwrap();
    assert_eq!(perigree(&["run", path], ""), (0, "551856\n".to_string(), String::new()));
    same_when_built(path, b"");
    std::fs::remove_file(p).unwrap();
}

#[test]
fn numbers() {
    shows("screen.show(2 + 3 * 4)", "14");
    shows("screen.show((2 + 3) * 4)", "20");
    shows("screen.show(10 - 3 - 2)", "5");
    shows("screen.show(10 - (3 - 2))", "9");
    shows("screen.show(-7 / 2)", "-3");
    shows("screen.show(-7 mod 3)", "-1");
    shows("screen.show(--5)", "5");
    shows("screen.show(-(2 + 3))", "-5");
    shows("screen.show(7.0 / 2.0)", "3.5");
    shows("screen.show(1_000_000)", "1000000");
    shows("screen.show(4.0)", "4.0");
    shows("screen.show(min(3, 2) + max(4, 9) + abs(-1))", "12");
    shows("screen.show(round(2.5) + to_whole(9.9))", "12");
    shows("screen.show(sqrt(to_real(16)))", "4.0");
    shows("screen.show(1 +\n 2)", "3");
}

#[test]
fn logic() {
    shows("screen.show(not true or true)", "true");
    shows("screen.show(not (true or true))", "false");
    shows("screen.show((1 < 2) == (3 < 4))", "true");
    shows("screen.show(1 < 2 and not 2 < 1)", "true");
    shows("screen.show((not true) == false)", "true");
    // The right side is only worked out when it matters.
    shows("screen.show(false and 1 / 0 == 1)", "false");
}

#[test]
fn text_values() {
    shows("n = 3\nscreen.show(\"{n} + {n} = {n + n}\")", "3 + 3 = 6");
    shows(r#"screen.show("\{ \} \"hi\" \\ é")"#, "{ } \"hi\" \\ é");
    shows("screen.show(length(\"héllo\"))", "5");
    shows("screen.show(split(\"a,b\", \",\"))", "[\"a\", \"b\"]");
    shows("screen.show(join(letters(\"abc\"), \"-\"))", "a-b-c");
    shows("screen.show(to_whole(\" 42 \") + 1)", "43");
    shows("screen.show(is_whole(\"4x\"))", "false");
    shows("screen.write(\"a\")\nscreen.write(\"b\")", "ab");
}

#[test]
fn loops() {
    shows("for i in 1 to 3 {\nscreen.write(i)\n}", "123");
    shows("for i in 3 to 1 {\nscreen.write(i)\n}", "");
    shows("for i in 1 to 9 {\nif i == 2 { skip }\nif i == 5 { stop }\nscreen.write(i)\n}", "134");
    shows("n = 0\nwhile n < 5 {\nset n = n + 2\n}\nscreen.show(n)", "6");
}

#[test]
fn lists_and_shapes_are_copied() {
    shows("a = [1, 2]\nb = a\nset b[0] = 9\nadd 3 to b\nscreen.show(\"{a} {b}\")", "[1, 2] [9, 2, 3]");
    // A loop goes through the list as it was at the start.
    shows("a = [1, 2]\nfor x in a {\nadd x to a\n}\nscreen.show(a)", "[1, 2, 1, 2]");
    program(
        "dock screen\nshape P { x: whole\n tags: list of text }\nmission {\na = P { tags = [\"t\"], x = 1 }\nb = a\nset b.x = 2\nadd \"u\" to b.tags\nscreen.show(a)\nscreen.show(b)\nscreen.show(a == b)\n}\n",
        "P { x = 1, tags = [\"t\"] }\nP { x = 2, tags = [\"t\", \"u\"] }\nfalse",
    );
}

#[test]
fn functions() {
    program(
        "dock screen\nfn fact(n: whole) -> whole {\nif n < 2 { return 1 } else { return n * fact(n - 1) }\n}\nmission { screen.show(fact(20)) }\n",
        "2432902008176640000",
    );
}

#[test]
fn signals_arrive_in_order() {
    program(
        "dock screen\nbody A {\nn = 0\nemits out(n: whole)\non go(by: whole) {\nset n = n + by\nemit out(n)\n}\n}\nmission {\na = launch A\nb = launch A { n = 100 }\nlink a.out -> screen.show\nlink a.out -> b.go\nlink b.out -> screen.show\nsend a.go(1)\nsend a.go(2)\nscreen.show(\"first\")\n}\n",
        "first\n1\n3\n101\n104",
    );
    // Bodies can keep other bodies.
    program(
        "dock screen\nbody Leaf {\non hi(n: whole) { screen.write(n) }\n}\nbody Tree {\nleaves = [] of Leaf\non grow() {\nadd launch Leaf to leaves\nfor l in leaves { send l.hi(length(leaves)) }\n}\n}\nmission {\nt = launch Tree\nsend t.grow()\nsend t.grow()\n}\n",
        "122",
    );
}

#[test]
fn formatter() {
    let messy = "dock   screen\nmission{\n//note\n\n\n  if  1<2{screen.show( \"hi\" )}   //why\n   else_ok=1\n}\n";
    let p = temp(messy);
    perigree(&["format", p.to_str().unwrap()], "");
    let tidy = std::fs::read_to_string(&p).unwrap();
    std::fs::remove_file(p).unwrap();
    assert_eq!(
        tidy,
        "dock screen\n\nmission {\n  // note\n\n  if 1 < 2 {\n    screen.show(\"hi\")\n  }  // why\n  else_ok = 1\n}\n"
    );
    let long = "word".repeat(8);
    keeps_meaning(&format!(
        "dock screen\nshape P {{ a: text\n b: list of text }}\nmission {{\nscreen.show(P {{ a = \"{long}\", b = [\"{long}\", \"{long}\", \"{long}\"] }})\n}}\n"
    ));
}

#[test]
fn examples_work() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    for (name, input, want) in [
        ("hello", "", "Hello, universe!"),
        ("primes", "", "9592 primes below 100000"),
        ("probe", "", "Contact lost near Sun"),
        ("launch_pad", "2\n", "Liftoff!"),
        ("survey", "", "5000 readings, total 39995"),
    ] {
        let path = dir.join(format!("{name}.peri"));
        let path = path.to_str().unwrap();
        assert_eq!(perigree(&["format", "--check", path], "").0, 0, "{name} isn't tidy");
        let (code, out, errors) = perigree(&["run", path], input);
        assert_eq!(code, 0, "{name}: {errors}");
        assert_eq!(out.lines().last(), Some(want), "{name}");
        let copy = temp(&std::fs::read_to_string(path).unwrap());
        same_when_built(copy.to_str().unwrap(), input.as_bytes());
        std::fs::remove_file(copy).unwrap();
    }
}

#[test]
fn mistakes_found_before_running() {
    step_fails("x = 1\nx = 2", "'x' already exists");
    step_fails("set y = 2", "nothing called 'y' to change");
    step_fails("count = 1\nscreen.show(cuont)", "did you mean 'count'?");
    step_fails("x = 1 + 2.0", "can't mix whole and real");
    step_fails("x = \"a\" + \"b\"", "'+' is only for numbers");
    step_fails("x = 1 < 2 < 3", "comparisons can't be chained");
    step_fails("if 1 { }", "must be truth");
    step_fails("x = []", "an empty list needs a type");
    step_fails("x = [1, \"a\"]", "every item in this list must be whole");
    step_fails("stop", "only works inside a loop");
    step_fails("x = 1;", "';' is not used");
    step_fails("screen.show(\"oops)", "never closed");
    step_fails("print(1)", "screen.show");
    step_fails("x = screen.show(1)", "doesn't give back a value");
    step_fails("list = 1", "a statement");
    step_fails("clock.now()", "add this at the top: dock clock");
    fails("dock screen\n", "no mission");
    fails("mission {\n", "never closed");
    fails("dock warp\nmission { }", "no dock called 'warp'");
    fails("shape A { a: A }\nmission { }", "contains itself");
    fails("shape A { b: list of B }\nshape B { a: A }\nfn f(n: int) { }\nmission { }", "whole numbers are 'whole'");
    fails("fn f() -> whole {\nif true { return 1 }\n}\nmission { }", "can finish without returning");
    fails("body A { }\nfn f() { a = launch A }\nmission { }", "can't be used in a function");
    fails("body A {\non x() { }\n}\nmission {\na = launch A\na.x()\n}", "can't be called directly");
    fails(
        "body A {\nemits e(n: whole)\non x(t: text) { }\n}\nmission {\na = launch A\nlink a.e -> a.x\n}",
        "these don't fit",
    );
}

#[test]
fn problems_while_running() {
    step_fails("x = 0\nscreen.show(1 / x)", "divide by zero");
    step_fails("a = [1]\nscreen.show(a[1])", "numbered 0 to 0");
    step_fails("a = [1]\nset a[-1] = 2", "no item -1");
    step_fails("x = 9223372036854775807\nscreen.show(x + 1)", "too large to hold");
    step_fails("x = to_whole(\"four\")", "isn't a whole number");
    fails("fn f(n: whole) -> whole {\nreturn f(n + 1)\n}\nmission { x = f(1) }", "never finishes");
}

const ECHO: &str = "dock screen
body Echo {
  emits heard(n: whole)
  on say(n: whole) {
    emit heard(n)
  }
}
body Ear {
  friend = [] of Echo
  on hear(n: whole) {
    screen.write(n)
  }
  on meet(e: Echo) {
    add e to friend
  }
  on greet() {
    send friend[0].say(9)
  }
}
";

#[test]
fn orbits() {
    // Inner bodies finish at the closing brace; outer ones wait their turn.
    program(
        &format!("{ECHO}mission {{\near = launch Ear\norbit {{\ne = launch Echo\nlink e.heard -> screen.write\nlink e.heard -> ear.hear\nsend e.say(1)\nscreen.write(\"a\")\n}}\nscreen.write(\"b\")\n}}\n"),
        "a1b1",
    );
    // Values that leave an orbit are kept.
    shows("best = [0]\norbit {\nx = [1, 2]\nadd 3 to x\nset best = x\n}\nx = \"new\"\nscreen.show(\"{best} {x}\")", "[1, 2, 3] new");
    program("dock screen\nfn f() -> whole {\norbit {\nreturn 5\n}\n}\nmission { screen.show(f()) }\n", "5");
    shows("for i in 1 to 5 {\norbit {\nif i == 2 { skip }\nif i == 4 { stop }\nscreen.write(i)\n}\n}", "13");
    // A body launched while an orbit finishes belongs to that orbit too.
    program(
        "dock screen\nbody B {\non go(n: whole) {\nscreen.write(n)\nif n > 0 {\nnext = launch B\nsend next.go(n - 1)\norbit {\ninner = launch B\nsend inner.go(0)\n}\n}\n}\n}\nmission {\norbit {\nb = launch B\nsend b.go(2)\n}\nscreen.write(\"end\")\n}\n",
        "20100end",
    );
    // Links to a body that is gone are dropped, even when its spot is reused.
    program(
        &format!("{ECHO}mission {{\ne = launch Echo\nlink e.heard -> screen.write\norbit {{\near = launch Ear\nlink e.heard -> ear.hear\n}}\nother = launch Ear\nsend other.hear(7)\nsend e.say(1)\n}}\n"),
        "71",
    );
    // Many links to bodies that come and go, with a live one in between.
    program(
        &format!("{ECHO}mission {{\ne = launch Echo\near = launch Ear\nlink e.heard -> ear.hear\nfor i in 1 to 1000 {{\norbit {{\nx = launch Ear\nlink e.heard -> x.hear\nif i mod 400 == 0 {{\nlink e.heard -> ear.hear\n}}\n}}\n}}\nlink e.heard -> screen.write\nsend e.say(5)\n}}\n"),
        "5555",
    );
    let gone = "this Echo is gone";
    fails(&format!("{ECHO}mission {{\nall = [] of Echo\norbit {{\nadd launch Echo to all\n}}\nx = launch Echo\nsend all[0].say(1)\n}}\n"), gone);
    fails(&format!("{ECHO}mission {{\near = launch Ear\norbit {{\ne = launch Echo\nsend ear.meet(e)\n}}\nsend ear.greet()\n}}\n"), gone);
    fails("mission {\norbit {\nx = 1\n}\ny = x\n}", "nothing called 'x'");
}

#[test]
fn every_mistake_is_reported_once() {
    let source = "dock screen\nmission {\n  a = 1 + 2.0\n  screen.show(a)\n  b = a\n  set b = 2\n  screen.show(cuont)\n  if 5 { }\n}\n";
    let (code, _, errors) = command("check", source);
    assert_eq!(code, 1);
    assert_eq!(errors.matches("Problem:").count(), 3, "{errors}");
    assert!(errors.contains("3 problems found"));
}

#[test]
fn problems_as_data() {
    let p = temp("dock screen\nmission {\n\tx = \"a\" + 1\n\tset y = 1\n}\n");
    let path = p.to_str().unwrap();
    let (code, out, errors) = perigree(&["check", "--json", path], "");
    assert_eq!((code, errors.as_str()), (1, ""));
    for part in [
        "\"ok\": false",
        "{\"kind\": \"rule\", \"line\": 3, \"column\": 10,",
        "\"kind\": \"name\", \"line\": 4",
        "\"source\": \"\\tx = \\\"a\\\" + 1\"",
    ] {
        assert!(out.contains(part), "missing {part} in {out}");
    }
    std::fs::write(&p, "dock screen\nmission {\nscreen.show(1)\nx = 0\nscreen.show(1 / x)\n}\n").unwrap();
    let (code, out, errors) = perigree(&["run", path, "--json"], "");
    assert_eq!((code, out.as_str()), (1, "1\n"));
    assert!(errors.contains("\"kind\": \"running\", \"line\": 5"), "{errors}");
    std::fs::write(&p, "mission { }").unwrap();
    let (code, out, _) = perigree(&["check", "--json", path], "");
    assert!(code == 0 && out.contains("\"ok\": true") && out.contains("\"problems\": []"));
    std::fs::remove_file(p).unwrap();
}

/// Things that are easy to get wrong in machine code.
#[test]
fn compiled_details() {
    let min = "(-9223372036854775807 - 1)";
    for bad in ["{m} - 1", "-{m}", "abs({m})", "{m} / minus", "{m} * minus", "zero / zero", "1 mod zero"] {
        let e = bad.replace("{m}", min);
        assert_eq!(command("run", &format!("dock screen\nmission {{\nminus = -1\nzero = 0\nscreen.show({e})\n}}\n")).0, 1, "{e}");
    }
    shows(&format!("m = -1\nscreen.show({min} mod m)\nscreen.show({min})"), "0\n-9223372036854775808");
    shows("for i in 9223372036854775806 to 9223372036854775807 {\nscreen.show(i)\n}", "9223372036854775806\n9223372036854775807");
    shows(
        "big = to_real(\"1e308\") * 10.0\nscreen.show([big, -big, big - big])\nn = big - big\nscreen.show([n == n, n != n, n < n, n >= n, min(n, 1.0) == 1.0])",
        "[inf, -inf, NaN]\n[false, true, false, false, true]",
    );
    shows("screen.show([7.5 mod 2.0, -7.5 mod 2.0, -0.0, 0.1 + 0.2, 1.0 / 3.0])", "[1.5, -1.5, -0.0, 0.30000000000000004, 0.3333333333333333]");
    shows("screen.show([round(2.5), round(-2.5), round(0.49999999999999994), to_whole(-1.9)])", "[3, -3, 0, -1]");
    step_fails("screen.show(to_whole(9223372036854775808.0))", "too large");
    step_fails("screen.show(sqrt(-1.0))", "no square root");
    step_fails("screen.show(split(\"a\", \"\"))", "something to split on");
    step_fails("a = [[1], [2, 3]]\nset a[1][2] = 0", "numbered 0 to 1");
    step_fails("a = [] of whole\nscreen.show(a[0])", "this list is empty");
    shows(
        "a = [[\"x\"], [] of text, [\"y\", \"z\"]]\nb = a\nadd \"new\" to b[1]\nset b[2][0] = b[0][0]\nscreen.show(a)\nscreen.show(b)\nscreen.show([] of text == b[1])\nscreen.show([[] of text, [\"x\"]])",
        "[[\"x\"], [], [\"y\", \"z\"]]\n[[\"x\"], [\"new\"], [\"x\", \"z\"]]\nfalse\n[[], [\"x\"]]",
    );
    program(
        "dock screen\nshape Tree {\nname: text\nkids: list of Tree\n}\nshape None { }\nfn grow(n: whole) -> Tree {\nt = Tree { kids = [] of Tree, name = \"n{n}\" }\nfor i in 1 to n {\nadd grow(i - 1) to t.kids\n}\nreturn t\n}\nmission {\nscreen.show(grow(2))\nscreen.show(grow(3) == grow(3))\nscreen.show(grow(2).kids[1].name)\nscreen.show(None { })\n}\n",
        "Tree { name = \"n2\", kids = [Tree { name = \"n0\", kids = [] }, Tree { name = \"n1\", kids = [Tree { name = \"n0\", kids = [] }] }] }\ntrue\nn1\nNone { }",
    );
    // Leaving through orbits and loops at once.
    program(
        "dock screen\nbody B {\non hi(t: text) { screen.write(t) }\n}\nmission {\nfor w in [\"a\", \"b\", \"c\"] {\norbit {\nb = launch B\nsend b.hi(\"{w}1\")\norbit {\nc = launch B\nsend c.hi(\"{w}2\")\nif w == \"b\" { return }\nskip\n}\n}\n}\n}\n",
        "a2a1b2b1",
    );
}

#[test]
fn keyboard_when_built() {
    let p = temp("dock screen, keyboard\nmission {\nwhile true {\na = keyboard.ask(\"> \")\nscreen.show([a])\nscreen.show([is_whole(a), is_number(a)])\n}\n}\n");
    let path = p.to_str().unwrap();
    for input in [
        &b"hello\r\n\xc2\xa0-12\xe2\x80\x83\n1e5\n.5\n5.\n.\n+\ninf\n1e999\n\n9223372036854775808\nlast"[..],
        b"",
        b"ok\n\xff\n",
        b"\xed\xa0\x80\n",
        b"\xf0\x9f\x9a\x80 go\n\xe3\x80\x807\xe2\x81\x9f\n",
    ] {
        same_when_built(path, input);
    }
    std::fs::remove_file(p).unwrap();
}

const SECRETS: &str = "// zqnote here
dock screen

shape Zqshape {
  zqfield: text
  zqkids: list of Zqshape
}

body Zqbody {
  zqstate = [] of Zqshape
  emits zqsignal(zqa: Zqshape)

  on zqhandler(zqb: Zqshape, zqn: whole) {  // zqnote there
    add zqb to zqstate
    emit zqsignal(zqstate[zqn])
  }
}

fn zqdeep(zqm: whole) -> whole {
  if zqm < 0 {
    return zqdeep(zqm - 1)
  }
  return 10 / zqm
}

mission {
  zqx = launch Zqbody
  link zqx.zqsignal -> zqx.zqother
  zqy = Zqshape { zqfield = \"plain\", zqkids = [] of Zqshape }
  zqz = zqy
  screen.show(\"{zqy == zqz} {zqdeep(5)}\")

  send zqx.zqhandler(zqy, 0)
  orbit {
    zqw = launch Zqbody
    send zqw.zqhandler(zqy, 0)
  }
}
";

fn secrets() -> String {
    SECRETS.replace("  on zqhandler", "  on zqother(zqb: Zqshape) { }\n\n  on zqhandler")
}

#[test]
fn sealed_builds_keep_secrets() {
    let p = temp(&secrets());
    let path = p.to_str().unwrap();
    let out = format!("{path}.exe");
    let read = || String::from_utf8_lossy(&std::fs::read(&out).unwrap()).to_lowercase();
    assert_eq!(perigree(&["build", "--for", system(), path, "-o", &out], "").0, 0);
    let sealed = read();
    // Every name starts with zq and goes on with a letter. Two bytes of an address
    // can look like the start of one.
    let name = |rest: &str| rest.starts_with(|c: char| c.is_ascii_lowercase());
    assert!(!sealed.split("zq").skip(1).any(name), "a name got into a sealed build");
    assert!(!sealed.contains("note") && !sealed.contains(".peri"));
    let (code, text, errors) = perigree(&["decompile", &out], "");
    assert_eq!((code, text.as_str()), (1, ""));
    assert!(errors.contains("sealed build"));
    assert_eq!(perigree(&["build", "--open", "--for", system(), path, "-o", &out], "").0, 0);
    assert!(read().contains("zqnote"));
    gives_source_back(path, &out);
    settle(|| std::fs::remove_file(&out));
    same_when_built(path, b"");
    std::fs::remove_file(p).unwrap();
}

#[test]
fn decompiling_is_careful() {
    let p = temp(&secrets());
    let path = p.to_str().unwrap();
    let out = format!("{path}.exe");
    let saved = format!("{path}.saved.peri");
    perigree(&["build", path, "--open", "-o", &out], "");
    assert_eq!(perigree(&["decompile", &out, "-o", &saved], "").0, 0);
    assert_eq!(perigree(&["run", &saved], "").1, "true 2\n");
    // It never writes over a file that exists.
    let (code, _, errors) = perigree(&["decompile", &out, "-o", path], "");
    assert!(code == 2 && errors.contains("already exists"));
    // Changed, cut or unrelated files give an error, never a crash or wrong source.
    let good = std::fs::read(&out).unwrap();
    for n in 1..80 {
        let mut bad = good.clone();
        let at = bad.len() - 8 - n * 5;
        bad[at] ^= 1 << (n % 8);
        std::fs::write(&out, &bad).unwrap();
        let (code, text, errors) = perigree(&["decompile", &out], "");
        assert!(code == 1 && text.is_empty() && errors.contains("damaged"), "{code} {errors}");
    }
    for bad in [&good[..good.len() - 1], b"PERIGREo", b"xPERIGREo", b"", b"hello", &good[good.len() - 24..]] {
        std::fs::write(&out, bad).unwrap();
        assert_eq!(perigree(&["decompile", &out], "").0, 1);
    }
    for f in [&out, &saved] {
        std::fs::remove_file(f).unwrap();
    }
    std::fs::remove_file(p).unwrap();
    assert_eq!(perigree(&["run", "--open", "x.peri"], "").0, 2);
}

/// Run a program in its own folder in all three ways; everything must match.
fn with_files(source: &str, prepare: &dyn Fn(&std::path::Path)) -> (i32, String, String) {
    let base = temp("");
    std::fs::remove_file(&base).unwrap();
    std::fs::create_dir(&base).unwrap();
    let file = base.join("p.peri");
    std::fs::write(&file, source).unwrap();
    let path = file.to_str().unwrap();
    let mut results = vec![];
    for way in ["run", "--open", "sealed"] {
        let folder = base.join(way);
        std::fs::create_dir(&folder).unwrap();
        prepare(&folder);
        let mut command = Command::new(env!("CARGO_BIN_EXE_perigree"));
        command.args(["run", path]);
        if way != "run" && can_build() {
            let out = base.join(format!("{way}.exe"));
            let mut build = vec!["build", "--for", system(), path, "-o", out.to_str().unwrap()];
            if way == "--open" {
                build.push(way);
            }
            assert_eq!(perigree(&build, "").0, 0);
            command = built_command(out.to_str().unwrap());
        }
        command.current_dir(&folder);
        let o = settle(|| command.finish());
        let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|f| f.unwrap())
            .filter(|f| f.file_type().unwrap().is_file())
            .map(|f| (f.file_name().to_string_lossy().into(), std::fs::read(f.path()).unwrap_or_default()))
            .collect();
        files.sort();
        let errors = String::from_utf8(o.stderr).unwrap();
        // Sealed builds say less about where, so compare only what went wrong.
        // Wine, which tests the Windows version on Linux, may say that there is no sound card.
        let what = errors.lines().find(|l| !l.starts_with("ALSA lib")).unwrap_or("").to_string();
        results.push((o.status.code().unwrap(), String::from_utf8(o.stdout).unwrap(), what, files));
    }
    settle(|| std::fs::remove_dir_all(&base));
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0], results[2]);
    let r = results.remove(0);
    (r.0, r.1, r.2)
}

#[test]
fn files() {
    let (code, out, errors) = with_files(
        "dock screen, files
mission {
  screen.show(files.exists(\"notes.txt\"))
  files.save(\"notes.txt\", \"first é\\n\")
  files.append(\"notes.txt\", \"second\")
  files.append(\"new.txt\", \"\")
  screen.show([files.read(\"notes.txt\"), files.read(\"new.txt\")])
  files.save(\"notes.txt\", \"short\")
  screen.show(files.read(\"notes.txt\"))
  big = join(letters(files.read(\"big.txt\")), \"\")
  files.save(\"copy.txt\", big)
  screen.show(length(files.read(\"copy.txt\")))
  for i in 1 to 40 {
    files.save(\"f{i * 7 mod 41}\", \"{i}\")
  }
  names = files.list(\".\")
  screen.show(names)
  files.remove(\"new.txt\")
  screen.show([files.exists(\"new.txt\"), files.exists(\"sub\"), files.exists(\"\")])
  screen.show(files.list(\"sub\"))
}
",
        &|folder| {
            std::fs::write(folder.join("big.txt"), "0123456789".repeat(20_000)).unwrap();
            std::fs::create_dir(folder.join("sub")).unwrap();
        },
    );
    assert_eq!((code, errors.as_str()), (0, ""));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[..4], ["false", "[\"first é\\nsecond\", \"\"]", "short", "200000"]);
    assert!(lines[4].starts_with("[\"big.txt\", \"copy.txt\", \"f1\", \"f10\", \"f11\""), "{}", lines[4]);
    assert_eq!(lines[5..], ["[false, true, false]", "[]"]);
}

#[test]
fn log_book_example() {
    let source = include_str!("../examples/log_book.peri").replace("keyboard.ask(\"New entry, or nothing to leave: \")", "\"landed\"");
    let (code, out, _) = with_files(&source, &|folder| std::fs::write(folder.join("log.txt"), "launched\n").unwrap());
    assert_eq!((code, out.as_str()), (0, "The log has 1 entries.\n- launched\nSaved.\n"));
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/log_book.peri");
    assert_eq!(perigree(&["format", "--check", path], "").0, 0);
}

#[test]
fn file_problems() {
    for (step, want) in [
        ("x = files.read(\"none\")", "\"none\" can't be read: it doesn't exist"),
        ("files.save(\"none/x\", \"a\")", "\"none/x\" can't be saved: it doesn't exist"),
        ("files.append(\"none/x\", \"a\")", "can't be saved: it doesn't exist"),
        ("files.remove(\"none\")", "\"none\" can't be removed: it doesn't exist"),
        ("x = files.list(\"none\")", "\"none\" can't be listed: it doesn't exist"),
        ("x = files.read(\"odd\")", "\"odd\" can't be read: it isn't text"),
        ("files.make_folder(\"n\")\nfiles.make_folder(\"n/m\")\nfiles.remove(\"n\")", "\"n\" can't be removed: the folder isn't empty"),
    ] {
        let (code, out, errors) = with_files(
            &format!("dock screen, files\nmission {{\nscreen.show(1)\n{step}\nscreen.show(2)\n}}\n"),
            &|folder| std::fs::write(folder.join("odd"), b"ok \xff").unwrap(),
        );
        assert!(code == 1 && out == "1\n" && errors.contains(want), "{step}: {errors}");
    }
    if system() != "windows" {
        for (step, want) in [
            ("x = files.read(\"sub\")", "it is a folder"),
            ("files.save(\"sub\", \"\")", "it is a folder"),
            ("x = files.list(\"odd\")", "it isn't in a folder, or isn't one"),
            ("files.save(\"/dev/full\", \"a\")", "the disk is full"),
            ("x = files.read(files.read(\"zero\"))", "its name isn't allowed"),
            ("x = files.read(\"loop\")", "the system gave error 40"),
            ("x = files.read(join(split(\"a a a\", \" \"), files.read(\"long\")))", "the system gave error 36"),
        ] {
            let (code, _, errors) = with_files(&format!("dock files\nmission {{\n{step}\n}}\n"), &|folder| {
                std::fs::write(folder.join("odd"), b"").unwrap();
                std::fs::write(folder.join("zero"), b"a\0b").unwrap();
                std::fs::write(folder.join("long"), "x".repeat(300)).unwrap();
                std::fs::create_dir(folder.join("sub")).unwrap();
                #[cfg(unix)]
                std::os::unix::fs::symlink("loop", folder.join("loop")).unwrap();
            });
            assert!(code == 1 && errors.contains(want), "{step}: {errors}");
        }
    }
    step_fails("x = files.read(\"a\")", "add this at the top: dock files");
    fails("dock files\nmission { files.open(\"a\") }", "it has: exists, read, save");
}

#[test]
fn angles() {
    shows("screen.show([sin(0.0), sin(90.0), sin(180.0), sin(270.0), sin(-90.0), sin(36000.0)])", "[0.0, 1.0, 0.0, -1.0, -1.0, 0.0]");
    shows("screen.show([cos(0.0), cos(90.0), cos(180.0), cos(270.0), cos(-180.0)])", "[1.0, 0.0, -1.0, 0.0, -1.0]");
    shows("screen.show([abs(sin(30.0) - 0.5) < 0.000000000000001, abs(cos(60.0) - 0.5) < 0.000000000000001])", "[true, true]");
    // Compiled and interpreted answers must match to the last digit.
    let steps = "far = 0.0\nfor i in -4000 to 4000 {\na = to_real(i) * 0.37\nscreen.write([sin(a), cos(a)])\noff = abs(sin(a) * sin(a) + cos(a) * cos(a) - 1.0)\nset far = max(far, off)\n}\nn = to_real(\"1e308\") * 10.0\nscreen.show([sin(n), cos(1000000000.0)])\nscreen.show(far < 0.000000000000001)";
    let (code, out, errors) = command("run", &format!("dock screen\nmission {{\n{steps}\n}}\n"));
    assert!(code == 0 && out.ends_with("true\n"), "{errors}");
}

#[test]
fn dice() {
    // Every side comes up, about as often as the others, and nothing else does.
    let steps = "counts = [0, 0, 0, 0, 0, 0, 0]\nfor i in 1 to 60000 {\nr = dice.roll(1, 6)\nset counts[r] = counts[r] + 1\n}\nfair = counts[0] == 0\nfor i in 1 to 6 {\nset fair = fair and counts[i] > 9000 and counts[i] < 11000\n}\nwide = dice.roll(-9223372036854775807, 9223372036854775807)\nscreen.show([fair, dice.roll(5, 5) == 5, dice.roll(-3, -2) < -1, wide == wide])";
    program(&format!("dock screen, dice\nmission {{\n{steps}\n}}\n"), "[true, true, true, true]");
    fails("dock dice\nmission { x = dice.roll(2, 1) }", "must not be larger");
    // A seed gives the same numbers on every system, for good.
    let steps = "dice.seed(7)\na = [dice.roll(1, 1000000), dice.roll(1, 6)]\nb = dice.share()\nhere = dice.place()\nc = dice.share()\ndice.seed(here)\nagain = c == dice.share()\ndice.seed(0)\nscreen.show(\"{a} {b} {c} {again} {here} {dice.roll(0, 99)} {dice.roll(-5, 5)}\")";
    let want = "[365948, 3] 0.9878125048909489 0.350647181695119 true 2691343689449507784 78 4";
    program(&format!("dock screen, dice\nmission {{\n{steps}\n}}\n"), want);
    let steps = "before = clock.ticks()\nclock.wait(0.2)\ntook = clock.ticks() - before\nscreen.show(took > 190000000 and took < 5000000000)";
    program(&format!("dock screen, clock\nmission {{\n{steps}\n}}\n"), "true");
}

#[test]
fn canvas_programs() {
    let ok = "dock canvas\nbody B {\non t(x: real, y: real) { canvas.circle(x, y, 5.0, canvas.color(1, 2, 3)) }\n}\nmission {\nb = launch B\nlink canvas.touched -> b.t\n}\n";
    let p = temp(ok);
    let path = p.to_str().unwrap();
    assert_eq!(perigree(&["check", path], "").0, 0);
    // Windows programs with a window don't get a console too, and need more of Windows.
    let out = format!("{path}.exe");
    for (system, starts) in [("linux", &b"\x7fELF"[..]), ("linux-arm", b"\x7fELF"), ("windows", b"MZ")] {
        let (code, _, errors) = perigree(&["build", "--for", system, "--name", "Zoé", path, "-o", &out], "");
        assert_eq!(code, 0, "{errors}");
        let made = std::fs::read(&out).unwrap();
        assert!(made.starts_with(starts) && String::from_utf8_lossy(&made).contains("Zoé"));
        if system == "windows" {
            assert!(made[64 + 24 + 68] == 2 && String::from_utf8_lossy(&made).contains("USER32.dll"));
        }
    }
    std::fs::remove_file(out).unwrap();
    std::fs::remove_file(p).unwrap();
    let body = "body B {\non t(x: real) { }\n}\nmission {\nb = launch B\n";
    fails(&format!("dock canvas\n{body}link canvas.touched -> b.t\n}}"), "'canvas.touched' sends (real, real)");
    fails(&format!("dock canvas\n{body}link canvas.tuoched -> b.t\n}}"), "it sends: touched, moved");
    fails(&format!("dock screen\n{body}link screen.show -> b.t\n}}"), "the screen dock doesn't send");
    fails("dock canvas, keyboard\nmission { }", "can't be used together yet");
    fails("dock canvas\nmission { canvas.circle(1, 2, 3, 4) }", "must be real");
    fails("dock canvas\nmission { canvas.clear(canvas.linear(0.0, 0.0, 1.0, 1.0, [1.0])) }", "list of whole");
    for name in ["star_catch", "star_player", "scanner", "deep_radio", "fetcher", "speed", "nebula", "beacon_board", "uplink", "house", "house_server", "camera_view"] {
        let file = format!("{}/examples/{name}.peri", env!("CARGO_MANIFEST_DIR"));
        assert_eq!(perigree(&["format", "--check", &file], "").0, 0);
        assert_eq!(perigree(&["check", &file], "").0, 0);
    }
}

#[test]
fn tables() {
    shows("t = [\"b\" to 1, \"a\" to 2, \"b\" to 3]\nset t[\"c\"] = 4\nu = t\nset u[\"a\"] = 9\nremove u[\"b\"]\nremove u[\"zz\"]\nscreen.show(\"{t} {u} {keys(u)} {length(t)} {has(t, \"a\")} {has(t, \"q\")} {t[\"a\"]}\")", "[\"b\" to 3, \"a\" to 2, \"c\" to 4] [\"a\" to 9, \"c\" to 4] [\"a\", \"c\"] 3 true false 2");
    shows("t = table of whole to list of text\nset t[5] = [\"x\"]\nadd \"y\" to t[5]\nset t[5][0] = \"z\"\nscreen.show(\"{t} {[1 to 2, 3 to 4] == [3 to 4, 1 to 2]} {[1 to 2] == [1 to 3]} {table of whole to text}\")", "[5 to [\"z\", \"y\"]] true false []");
    // Many keys, so that the index gets made, grows and is made again.
    shows("t = table of text to whole\nn = table of whole to whole\nfor i in 1 to 4000 {\nset t[\"k{i mod 1500}\"] = i\nset n[i * i] = i\n}\nfor i in 1 to 700 {\nremove t[\"k{i}\"]\n}\nsum = 0\nfor k in keys(t) {\nset sum = sum + t[k]\n}\nscreen.show([length(t), sum, t[\"k0\"], n[4000 * 4000], n[7] else -1])", "[800, 2530400, 3000, 4000, -1]");
    shows("l = [1, 2, 3, 4]\nremove l[1]\nremove l[length(l) - 1]\nscreen.show(\"{l} {has(l, 3)} {has(l, 2)} {has([[1], [2]], [2])}\")", "[1, 3] true false true");
    step_fails("t = [\"a\" to 1]\nx = t[\"b\\n\"]", "there is nothing for \"b\\n\" in this table");
    step_fails("t = [1 to [1 to 2]]\nset t[2][1] = 5", "there is nothing for 2 in this table");
    step_fails("l = [1]\nremove l[1]", "there is no item 1 in this list");
    step_fails("t = [1.5 to 2]", "keys must be text or whole");
    step_fails("t = [1 to 2, \"a\" to 3]", "every key in this table must be whole");
    step_fails("for k in [1 to 2] { }", "for name in keys(...)");
    step_fails("t = [1 to 2]\nadd 5 to t", "to put something in a table");
    step_fails("t = [1]\nremove t", "takes one thing out");
}

#[test]
fn dealing_with_problems() {
    shows("a = to_whole(\"12\") else 0\nb = to_whole(\"x\") else -1\nc = [1, 2][5] else 7\nd = [\"k\" to [3]][\"k\"][9] else [1][4] else 8\ne = to_real(\"?\") else 0.5\nscreen.show([a, b, c, d])\nscreen.show(e)", "[12, -1, 7, 8]\n0.5");
    shows("for t in [\"5\", \"six\", \"7\"] {\nn = to_whole(t) else problem {\nscreen.show(problem)\nskip\n}\nscreen.show(n)\n}", "5\n\"six\" isn't a whole number\n7");
    shows("x = [1]\nset x[0] = to_whole(\"no\") else {\nscreen.show(\"kept {x}\")\nreturn\n}\nscreen.show(\"never\")", "kept [1]");
    program("dock screen, files, keyboard\nfn f(name: text) -> text {\nt = files.read(name) else problem {\nreturn problem\n}\nreturn t\n}\nmission {\nscreen.show(f(\"not here.txt\"))\nfiles.remove(\"nor this\") else why {\nscreen.show(why)\n}\nname = keyboard.ask(\"\") else \"nobody\"\nscreen.show(name)\n}", "\"not here.txt\" can't be read: it doesn't exist\n\"nor this\" can't be removed: it doesn't exist\nnobody");
    step_fails("x = 5 else 6", "nothing right before it can fail");
    step_fails("x = [1][0] + 1 else 6", "nothing right before it can fail");
    step_fails("x = [1][0] else { }", "there would still be no value to use");
    step_fails("x = [1][0] else \"a\"", "the value after 'else' must be whole");
    // Problems in the parts still stop the program.
    step_fails("x = [1][to_whole(\"z\")] else 6", "\"z\" isn't a whole number");
}

#[test]
fn text_inside_braces() {
    shows("t = [\"a\\}\" to \"b\"]\nscreen.show(\"<{t[\"a\\}\"]}> {join([\"x\", \"{1 + 1}\"], \"-\")} {length(\"\\\"\\{\")}\")", "<b> x-2 2");
    step_fails("x = \"{length(\"a\")\"", "'{' in text is never closed");
}

#[test]
fn several_files() {
    let folder = std::env::temp_dir().join(format!("perigree-files-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("deep")).unwrap();
    let save = |name: &str, source: &str| {
        let path = folder.join(name);
        std::fs::write(&path, source).unwrap();
        path.to_str().unwrap().to_string()
    };
    // Files can use each other, in a circle too. Names are from the file that asks.
    save("a.peri", "use \"deep/b.peri\"\ndock screen\n\nfn one() -> whole {\n  return two() - 1\n}\n");
    save("deep/b.peri", "use \"../a.peri\"\ndock screen, clock\n\nfn two() -> whole {\n  return 2\n}\n\nfn bad() -> whole {\n  return [1][two()]\n}\n");
    let main = save("main.peri", "use \"a.peri\"\nuse \"deep/b.peri\"\ndock screen\n\nmission {\n  screen.show(one() + two() + min(1, clock.now()))\n}\n");
    let (code, out, errors) = perigree(&["run", &main], "");
    assert_eq!((code, out.trim()), (0, "4"), "{errors}");
    if can_build() {
        sealed_acts_the_same(&main, b"");
        // An open build gives back one file that does the same.
        let built = format!("{main}.exe");
        let back = format!("{main}.back.peri");
        assert_eq!(perigree(&["build", "--open", &main, "-o", &built], "").0, 0);
        assert_eq!(perigree(&["decompile", &built, "-o", &back], "").0, 0);
        assert_eq!(perigree(&["run", &back], "").1.trim(), "4");
        assert_eq!(perigree(&["format", "--check", &back], "").0, 0);
    }
    assert!(perigree(&["check", &save("part.peri", "fn f() { }\n")], "").1.contains("no mission"));
    let bad = save("bad.peri", "use \"deep/b.peri\"\nmission { x = bad() }\n");
    let errors = perigree(&["run", &bad], "").2;
    assert!(errors.contains("b.peri, line 9, column 13") && errors.contains("return [1][two()]"), "{errors}");
    let twice = save("twice.peri", "mission { }\n");
    let wrong = save("wrong.peri", "use \"twice.peri\"\nmission { }\n");
    assert!(perigree(&["check", &wrong], "").2.contains("has a mission, and this one is used"));
    assert!(perigree(&["check", &save("gone.peri", "use \"nope.peri\"\nmission { }\n")], "").2.contains("I can't read \"nope.peri\""));
    let _ = twice;
    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/word_count.peri");
    let (_, out, errors) = perigree(&["run", example], "");
    assert!(out.ends_with("star: 3\nsaw: 2\nship: 2\n7 different words\n"), "{out}{errors}");
    for name in ["word_count", "parts/words"] {
        let file = format!("{}/examples/{name}.peri", env!("CARGO_MANIFEST_DIR"));
        assert_eq!(perigree(&["format", "--check", &file], "").0, 0);
    }
    settle(|| std::fs::remove_dir_all(&folder));
}

/// Perigree says that some of this only works on phones. Only builds the program: running it
/// would open its window and wait for someone to close it, where there is a screen.
fn notes(path: &str) -> bool {
    let out = format!("{path}.note.exe");
    let (code, _, errors) = perigree(&["build", "--for", system(), path, "-o", &out], "");
    assert_eq!(code, 0, "{errors}");
    settle(|| std::fs::remove_file(&out));
    errors.contains("only works in Android apps")
}

#[test]
fn phone_docks() {
    let body = "body B {\non t(yes: truth) { }\non f() { }\n}\nmission {\nb = launch B\n";
    fails(&format!("dock music\n{body}link music.finished -> b.f\n}}"), "also uses the canvas dock");
    fails(&format!("dock canvas, music\n{body}link music.allowed -> b.f\n}}"), "'music.allowed' sends (truth)");
    fails(&format!("dock canvas, phone\n{body}link phone.gone -> b.f\n}}"), "it sends: hidden, shown, back");
    fails("dock sound\nmission { sound.beep() }", "it has: play, tone, slide and noise");
    fails("dock sound\nmission { sound.tone(1, 2, 3) }", "must be real");
    fails("mission { phone.close() }", "hasn't asked for the phone dock");
    let ok = "dock canvas, music, phone, sound\nmission {\nfor s in music.songs() {\nt = \"{music.title(s)} {music.seconds(s) + 0.5}\"\nif music.playing() and length(t) > to_whole(\"1\") { music.repeat(true) }\n}\ncanvas.disc(canvas.load(\"a.png\"), 1.0, 1.0, 1.0, 1.0)\nsound.play(\"b.wav\", 1.0)\n}\n";
    let p = temp(ok);
    let path = p.to_str().unwrap();
    assert_eq!(perigree(&["check", path], "").0, 0);
    let q = temp("dock canvas, photos\nmission { photos.ask() }");
    assert!(notes(q.to_str().unwrap()));
    std::fs::remove_file(q).unwrap();

    // Files are packed in, except hidden ones, and permissions are asked for.
    let folder = format!("{path}.pack");
    std::fs::create_dir_all(format!("{folder}/deep")).unwrap();
    std::fs::write(format!("{folder}/a.png"), "first file").unwrap();
    std::fs::write(format!("{folder}/deep/é.wav"), "second file").unwrap();
    std::fs::write(format!("{folder}/.hidden"), "third file").unwrap();
    let (out, key) = (format!("{path}.apk"), format!("{path}.key"));
    let build = |with: &str| perigree(&["build", "--for", "android", path, "-o", &out, "--key", &key, "--with", with], "");
    let (code, _, errors) = build(&folder);
    assert_eq!(code, 0, "{errors}");
    let app = inside(&out);
    let has = |t: &str| app.windows(t.len()).any(|w| w == t.as_bytes());
    assert!(has("assets/files/a.png") && has("first file") && has("assets/files/deep/é.wav") && has("second file"));
    assert!(!has("third file"));
    let wide: String = "READ_MEDIA_AUDIO".chars().flat_map(|c| [c, '\0']).collect();
    assert!(has("android.permission.VIBRATE") || has(&"VIBRATE".chars().flat_map(|c| [c, '\0']).collect::<String>()));
    assert!(has("READ_MEDIA_AUDIO") || has(&wide));
    assert!(build("nowhere").2.contains("I can't read nowhere"));
    std::fs::remove_dir_all(&folder).unwrap();
    for f in [path, &out, &key] {
        std::fs::remove_file(f).unwrap();
    }
}

/// Android's own tools check apps on GitHub too; see build.yml.
#[test]
fn android_apps() {
    let p = temp(&secrets());
    let path = p.to_str().unwrap();
    let key = format!("{path}.key");
    let out = format!("{path}.apk");
    let build = |more: &[&str]| {
        let mut args = vec!["build", "--for", "android", path, "-o", &out, "--key", &key];
        args.extend(more);
        perigree(&args, "")
    };
    let (code, text, errors) = build(&["--name", "Test é", "--id", "com.example.test_1", "--version", "1.2.3"]);
    assert_eq!(code, 0, "{errors}");
    assert!(text.contains("made a signing key") && text.contains("com.example.test_1, version 1.2.3"));
    let first = std::fs::read(&out).unwrap();
    let unpacked = inside(&out);
    assert!(first.starts_with(b"PK\x03\x04") && first.len() * 3 < unpacked.len());
    // The planet icon's packed bytes happen to spell one of the names, so it is left out.
    let picture = include_bytes!("../src/icon.png");
    let names: Vec<String> = secrets()
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|w| w.starts_with("zq") && w.len() > 5)
        .map(String::from)
        .collect();
    let leaked = |app: &[u8]| {
        let at = app.windows(picture.len()).position(|w| w == picture).unwrap();
        let rest = [&app[..at], &app[at + picture.len()..]].concat();
        let text = String::from_utf8_lossy(&rest).to_lowercase();
        names.iter().filter(|n| text.contains(*n)).count()
    };
    assert!(names.len() > 5 && leaked(&unpacked) == 0, "a name got into a sealed app");
    assert!(perigree(&["decompile", &out], "").2.contains("sealed build"));
    // The same key gives the same app, down to the last byte.
    let (_, text, _) = build(&["--name", "Test é", "--id", "com.example.test_1", "--version", "1.2.3"]);
    assert!(!text.contains("made a signing key"));
    assert!(first == std::fs::read(&out).unwrap());
    assert_eq!(build(&["--open"]).0, 0);
    assert_eq!(leaked(&inside(&out)), names.len());
    gives_source_back(path, &out);
    let icon = concat!(env!("CARGO_MANIFEST_DIR"), "/src/icon.png");
    assert_eq!(build(&["--icon", icon]).0, 0);
    for (more, want) in [
        (&["--id", "game"][..], "can't be an app's id"),
        (&["--id", "com.1.x"], "can't be an app's id"),
        (&["--version", "1.2"], "three numbers"),
        (&["--version", "0.0.0"], "three numbers"),
        (&["--name"], "--name needs something after it"),
        (&["--icon", path], "isn't a PNG picture"),
    ] {
        let (code, _, errors) = build(more);
        assert!(code == 2 && errors.contains(want), "{more:?} {errors}");
    }
    std::fs::write(&key, "perigree android key 1\n12").unwrap();
    assert!(build(&[]).2.contains("isn't a signing key"));
    for f in [path, &key, &out] {
        std::fs::remove_file(f).unwrap();
    }
}

/// Keys that Java's keytool made, where that is installed, checked by Android's own tool
/// where that is. A new app must have the same certificate as the key.
#[test]
fn borrowed_keys() {
    let p = temp("dock canvas\nmission { }\n");
    let path = p.to_str().unwrap();
    let (key, out) = (format!("{path}.jks"), format!("{path}.apk"));
    let build = |more: &[&str], password: &str| {
        let mut args = vec!["build", "--for", "android", path, "-o", &out, "--key", &key];
        args.extend(more);
        let done = Command::new(env!("CARGO_BIN_EXE_perigree"))
            .args(&args)
            .env("PERIGREE_KEY_PASSWORD", password)
            .finish()
            .unwrap();
        (done.status.code().unwrap(), String::from_utf8_lossy(&done.stderr).into_owned())
    };
    let (code, errors) = build(&[], "abc12345");
    assert!(code == 2 && errors.contains("there is no key file"), "{errors}");
    for (kind, method, size) in [("PKCS12", "RSA", "2048"), ("JKS", "RSA", "2048"), ("PKCS12", "EC", "256")] {
        let _ = std::fs::remove_file(&key);
        let made = Command::new("keytool")
            .args(["-genkeypair", "-keystore", &key, "-storetype", kind, "-alias", "Stellar", "-keyalg", method])
            .args(["-keysize", size, "-dname", "CN=Test", "-storepass", "abc12345", "-keypass", "abc12345"])
            .finish();
        if !made.is_ok_and(|m| m.status.success()) {
            continue;
        }
        let (code, errors) = build(&[], "abc12345");
        assert_eq!(code, 0, "{kind} {method}: {errors}");
        assert_eq!(build(&["--alias", "stellar"], "abc12345").0, 0);
        assert!(build(&["--alias", "other"], "abc12345").1.contains("has no key called 'other'"));
        assert!(build(&[], "wrong").1.contains("can't be opened with this password"));
        if let Ok(seen) = Command::new("apksigner").args(["verify", "--print-certs", &out]).finish() {
            let said = String::from_utf8_lossy(&seen.stdout).into_owned();
            assert!(seen.status.success() && said.contains("CN=Test"), "{said}{}", String::from_utf8_lossy(&seen.stderr));
        }
    }
    for f in [path, &key, &out] {
        let _ = std::fs::remove_file(f);
    }
}

/// Settings for portals, unpacking, links in zips, and secrets.
#[test]
fn packed_programs() {
    if !can_build() {
        return;
    }
    // Two zips: one with a file, a link to it and a program, and one whose link leads outside.
    let zip = |items: &[(&str, &str, u32)]| {
        let (mut out, mut list) = (vec![], vec![]);
        for (name, text, mode) in items {
            let sum = text.bytes().fold(!0u32, |c, b| (0..8).fold(c ^ b as u32, |c, _| c >> 1 ^ if c & 1 == 1 { 0xEDB88320 } else { 0 }));
            let mut about = [20u16, 0, 0, 0, 0x21].iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
            for n in [!sum, text.len() as u32, text.len() as u32] {
                about.extend(n.to_le_bytes());
            }
            about.extend([name.len() as u8, 0, 0, 0]);
            let at = out.len() as u32;
            out.extend([&b"PK\x03\x04"[..], &about, name.as_bytes(), text.as_bytes()].concat());
            list.extend([&b"PK\x01\x02\x14\x03"[..], &about, &[0; 6], &(mode << 16).to_le_bytes(), &at.to_le_bytes(), name.as_bytes()].concat());
        }
        let count = items.len() as u8;
        let end = [&b"PK\x05\x06\0\0\0\0"[..], &[count, 0, count, 0], &(list.len() as u32).to_le_bytes(), &(out.len() as u32).to_le_bytes(), &[0, 0]].concat();
        [out, list, end].concat()
    };
    let folder = temp("").with_extension("with");
    let work = temp("").with_extension("work");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(folder.join("good.zip"), zip(&[("lib/z.1", "here", 0o100644), ("lib/z", "z.1", 0o120777), ("bin/go", "#!/bin/sh\n", 0o100755)])).unwrap();
    std::fs::write(folder.join("bad.zip"), zip(&[("lib/up", "../../out", 0o120777)])).unwrap();
    let p = temp("dock screen, files, vault, portal
body B {
  on heard(name: text, line: text) { screen.show(\"{name}: {line}\") }
}
mission {
  screen.show(files.unpack(\"good.zip\", \"g.zip\") > 100)
  files.unpack(\"bad.zip\", \"b.zip\")
  screen.show(files.unzip(\"g.zip\", \"g\"))
  screen.show(files.read(\"g/lib/z\"))
  screen.show(files.unzip(\"b.zip\", \"b\") else -1)
  n = files.unpack(\"good.zip\", \"no/where\") else -1
  screen.show(n)
  screen.show(ends(files.full(\"g\"), \"g\") and length(files.full(\"g\")) > 3)
  screen.show(portal.tool(\"surely not here\") == \"\")
  screen.show(vault.kept(\"a\") == \"\")
  screen.show(vault.keep(\"a\", \"secret é\") and not vault.keep(\"../a\", \"x\"))
  locked = files.read(\"kept/a\")
  screen.show(\"{vault.kept(\"a\")} {has(locked, \"secret\")}\")
  vault.drop(\"a\")
  screen.show(vault.kept(\"a\") == \"\")
}
");
    let source = std::fs::read_to_string(&p).unwrap().replace("  files.unpack(\"bad.zip\", \"b.zip\")\n", "  m = files.unpack(\"bad.zip\", \"b.zip\")\n  screen.show(m > 100)\n");
    std::fs::write(&p, source).unwrap();
    let program = work.join("it.exe").to_str().unwrap().to_string();
    let (code, _, errors) =
        perigree(&["build", "--for", system(), p.to_str().unwrap(), "--with", folder.to_str().unwrap(), "-o", &program], "");
    assert_eq!(code, 0, "{errors}");
    let ran = built_command(&program).current_dir(&work).finish().unwrap();
    let out = String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n");
    let link = if system() == "windows" { "z.1" } else { "here" };
    assert_eq!(out, format!("true\ntrue\n3\n{link}\n-1\n-1\ntrue\ntrue\ntrue\ntrue\nsecret é false\ntrue\n"));
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::remove_dir_all(&work).unwrap();
    std::fs::remove_file(&p).unwrap();
}

/// What other apps may ask has to be said twice: in the program and when building.
#[test]
fn other_apps() {
    let p = temp("dock canvas, phone, widget\nbody B {\non asked(what: text, about: table of text to text) { }\non touched(x: whole, y: whole) { }\n}\nmission {\nb = launch B\nlink phone.asked -> b.asked\nlink widget.touched -> b.touched\n}\n");
    let path = p.to_str().unwrap();
    let (key, out) = (format!("{path}.key"), format!("{path}.apk"));
    let build = |more: &[&str]| {
        let mut args = vec!["build", "--for", "android", path, "-o", &out, "--key", &key];
        args.extend(more);
        let (code, _, errors) = perigree(&args, "");
        (code, errors)
    };
    assert!(build(&[]).1.contains("need each other"));
    assert!(build(&["--answers", "share,this"]).1.contains("can't have 'this'"));
    assert!(build(&["--answers", "share", "--knows", "x"]).1.contains("can't have 'x'"));
    assert!(build(&["--answers", "share", "--widget", "9x1"]).1.contains("--widget is"));
    let (code, errors) = build(&["--answers", "share, com.a.b.GO", "--knows", "com.a.c", "--widget", "3x2"]);
    assert_eq!(code, 0, "{errors}");
    let app = inside(&out);
    for name in ["android.intent.action.SEND", "com.a.b.GO", "com.a.c", "app.perigree.Face"] {
        let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(app.windows(wide.len()).any(|w| w == wide), "{name}");
    }
    // Android finds this by its name, to begin the program without a screen.
    let wakes = |app: &[u8]| app.windows(27).any(|w| w == b"Java_app_perigree_Face_wake");
    assert!(wakes(&app));
    std::fs::write(path, "dock canvas, phone\nmission { phone.buzz(0.1) }\n").unwrap();
    let (code, errors) = build(&[]);
    assert_eq!(code, 0, "{errors}");
    assert!(!wakes(&std::fs::read(&out).unwrap()));
    fails("dock canvas, widget\nmission { widget.buttons([\"a\"]) }", "list of whole");
    fails("dock canvas, phone\nbody B {\non asked(what: text) { }\n}\nmission {\nb = launch B\nlink phone.asked -> b.asked\n}", "table of text to text");
    fails("dock phone\nmission { phone.tell(\"a\", \"b\", [\"c\" to 1], [\"d\" to 2]) }", "table of text to text");
    for f in [path, &key, &out] {
        std::fs::remove_file(f).unwrap();
    }
}

/// A function so long that ordinary ARM jumps can't cross it.
#[test]
fn enormous_function() {
    let mut steps = String::from("dock screen\nmission {\nt = 1\n");
    for i in 1..12_000 {
        steps += &format!("if t mod {} == 1 and t > 0 or t == -{i} {{\nset t = t * 3 mod 1000003 + {i}\n}}\n", i % 7 + 2);
    }
    let (code, out, errors) = command("run", &format!("{steps}screen.show(t)\n}}\n"));
    assert!(code == 0 && !out.is_empty(), "{errors}");
}

/// ARM works out the rest of dividing reals in runtime code, so check it closely.
#[test]
fn real_rest() {
    let numbers = [
        "0.0", "1.0", "0.1", "0.3", "7.5", "2.0", "3.141592653589793", "123456789.125", "1000000000000000000000.0",
        "to_real(\"1e308\")", "to_real(\"1.7976931348623157e308\")", "to_real(\"5e-324\")", "to_real(\"1.5e-320\")",
        "to_real(\"2.2250738585072014e-308\")", "to_real(\"3e-308\")", "to_real(\"1e308\") * 10.0",
    ];
    let mut steps = format!("all = [{}]\n", numbers.join(", "));
    steps += "for a in all {\nfor b in all {\nif b != 0.0 {\nscreen.show([a mod b, -a mod b, a mod -b, a mod (b * 3.0)])\n}\n}\n}\nn = to_real(\"1e308\") * 10.0\nscreen.show((n - n) mod 2.0)\nscreen.show(2.0 mod (n - n))";
    let (code, _, errors) = command("run", &format!("dock screen\nmission {{\n{steps}\n}}\n"));
    assert_eq!(code, 0, "{errors}");
}

/// Dividing by known numbers takes a shortcut, which must round the same way.
#[test]
fn known_divisors() {
    let mut steps = String::from("values = [0, 1, -1, 6, 7, -7, 99, 1000000007, 9223372036854775807, -9223372036854775807, -9223372036854775807 - 1, 4611686018427387904]\nfor v in values {\n");
    for d in [2, 3, 5, 6, 7, 10, 11, 25, 64, 125, 641, 1000, 65537, 1000000007, 2147483647, 1073741824] {
        for d in [d, -d] {
            // 'e' is only known while running, so this compares the two methods.
            steps += &format!("orbit {{\ne = {d}\nif v / {d} != v / e or v mod {d} != v mod e {{\nscreen.show(\"wrong: {{v}} {d}\")\n}}\nscreen.write(v / {d} + v mod {d})\n}}\n");
        }
    }
    let (code, out, errors) = command("run", &format!("dock screen\nmission {{\n{steps}}}\n}}\n"));
    assert!(code == 0 && !out.contains("wrong"), "{errors}");
}

/// Any computer can build for any system, and the same source gives the same program.
#[test]
fn building_for_other_systems() {
    let p = temp("dock screen\nmission { screen.show(1) }\n");
    let path = p.to_str().unwrap();
    let arm = [&b"\x7fELF\x02\x01\x01"[..], &[0; 9], &[2, 0, 183, 0]].concat();
    for (system, first) in [("linux", &b"\x7fELF"[..]), ("linux-arm", &arm), ("windows", b"MZ")] {
        let out = format!("{path}.{system}.exe");
        let mut made = vec![];
        for _ in 0..2 {
            assert_eq!(perigree(&["build", path, "-o", &out, "--for", system], "").0, 0);
            made.push(std::fs::read(&out).unwrap());
        }
        assert!(made[0] == made[1] && made[0].starts_with(first));
        settle(|| std::fs::remove_file(&out));
    }
    // Windows programs always end in .exe.
    let named = format!("{path}.v2");
    assert_eq!(perigree(&["build", path, "-o", &named, "--for", "windows"], "").0, 0);
    settle(|| std::fs::remove_file(format!("{named}.exe")));
    assert_eq!(perigree(&["build", path, "--for", "mars"], "").0, 2);
    assert_eq!(perigree(&["run", path, "--for", "linux"], "").0, 2);
    std::fs::remove_file(p).unwrap();
}

/// Damaged programs must give an error, never a crash.
#[test]
fn broken_code_never_crashes() {
    let source = include_str!("../examples/survey.peri");
    let chars: Vec<char> = source.chars().collect();
    let mut seed = 7u64;
    for _ in 0..300 {
        let mut c = chars.clone();
        for _ in 0..2 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let at = (seed >> 33) as usize % c.len();
            match seed >> 60 & 3 {
                0 => drop(c.remove(at)),
                1 => c.insert(at, "{}()\"=.,->"[..].chars().nth((seed >> 20) as usize % 10).unwrap()),
                _ => c.truncate(at.max(1)),
            }
        }
        let broken: String = c.into_iter().collect();
        let (code, _, errors) = command("check", &broken);
        assert!(code == 0 || (code == 1 && errors.starts_with("Problem:")), "{code} {errors}\n{broken}");
    }
    let deep = format!("mission {{ x = {}1{} }}", "(".repeat(50_000), ")".repeat(50_000));
    assert_eq!(command("check", &deep).0, 1);
}

/// The library, saving shapes and functions that fail.
#[test]
fn shapes_and_tools() {
    program(include_str!("shapes.peri"), include_str!("shapes.txt").trim_end());
    program(include_str!("numbers.peri"), include_str!("numbers.txt").trim_end());
    let both = "dock screen, files
shape P { a: whole }
mission {
  p = read P from files.read(\"none\") else P { a = 7 }
  screen.show(p)
  q = read P from files.read(\"none\") else why { screen.show(why)
return }
}
";
    let (code, out, _) = with_files(both, &|_| {});
    assert!(code == 0 && out.starts_with("P { a = 7 }\n") && out.contains("doesn't exist"), "{out}");
    program(include_str!("tools.peri"), include_str!("tools.txt").trim_end());
    let days = [
        ("2026-12-20", 1797724800000i64),
        ("2026-12-20T18:05:09Z", 1797789909000),
        ("2026-12-20 18:05:09.123+01:30", 1797784509000),
        ("2026-12-20T18:05-0600", 1797811500000),
        ("1969-12-31T23:59:59Z", -1000),
        ("2026-13-01", 7),
        ("2026-12-20T1x:05:00Z", 7),
        ("tomorrow", 7),
    ];
    for (t, want) in days {
        shows(&format!("screen.show(read_time(\"{t}\") else 7)"), &want.to_string());
    }
}

#[test]
fn failing() {
    let half = "fn half(n: whole) -> whole {\nif n mod 2 != 0 { fail \"{n} is odd\" }\nreturn n / 2\n}\n";
    program(&format!("dock screen\n{half}mission {{ screen.show([half(4), half(3) else 0]) }}"), "[2, 0]");
    let (code, out, errors) = command("run", &format!("dock screen\n{half}mission {{\nscreen.show(1)\nx = half(5)\n}}\n"));
    assert!(code == 1 && out == "1\n" && errors.contains("5 is odd") && errors.contains("x = half(5)"), "{errors}");
    fails("fn f() { n = 3\nfail n }\nmission { }", "text");
    fails("fn f() -> whole { return 1 }\nmission { x = f() else 2 }", "nothing right before it can fail");
    fails("dock screen\nshape P { a: whole }\nmission { x = read P from 3 }", "text");
}

#[test]
fn folders_and_moving() {
    let (code, out, errors) = with_files(
        "dock screen, files
mission {
  files.make_folder(\"saves\")
  files.save(\"saves/one\", \"1\")
  files.move(\"saves/one\", \"two\")
  screen.show([files.read(\"two\")])
  screen.show([files.exists(\"saves/one\"), files.exists(\"saves\")])
  files.save(\"three\", \"3\")
  files.move(\"three\", \"two\")
  screen.show(files.read(\"two\"))
  files.make_folder(\"saves\") else problem {
    screen.show(problem)
  }
}
",
        &|_| {},
    );
    assert_eq!((code, errors.as_str()), (0, ""));
    assert!(out.starts_with("[\"1\"]\n[false, true]\n3\n") && out.contains("it exists already"), "{out}");
}

/// A small site of our own, so that this doesn't need the internet.
#[test]
fn web() {
    use std::io::Read;
    let site = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = site.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for line in site.incoming() {
            let mut line = line.unwrap();
            std::thread::spawn(move || {
                let mut asked = Vec::new();
                let mut some = [0; 4096];
                let (head, size) = loop {
                    let n = line.read(&mut some).unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    asked.extend(&some[..n]);
                    if let Some(at) = asked.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&asked[..at]).to_string();
                        let size = head.to_lowercase().split("content-length: ").nth(1).map_or(0, |t| t.lines().next().unwrap().parse().unwrap());
                        break (head, at + 4 + size);
                    }
                };
                while asked.len() < size {
                    let n = line.read(&mut some).unwrap();
                    asked.extend(&some[..n]);
                }
                let at = head.len() + 4;
                let first = head.lines().next().unwrap().replace(" HTTP/1.1", "");
                let key = head.lines().find_map(|l| l.strip_prefix("X-Key: ")).unwrap_or("no key");
                let (code, answer) = match first.as_str() {
                    "GET /bytes" => ("200 OK", vec![0, 255, 254, 10]),
                    "POST /bytes" => ("200 OK", format!("{key} {:?}", &asked[at..size]).into_bytes()),
                    "GET /empty" => ("200 OK", vec![]),
                    "GET /none" => ("404 Not Found", b"nothing here".to_vec()),
                    _ => ("200 OK", [format!("{first}, {key}, ").as_bytes(), &asked[at..size]].concat()),
                };
                let start = format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", answer.len());
                line.write_all(&[start.as_bytes(), &answer].concat()).unwrap();
            });
        }
    });
    let source = "dock screen, web, files
body Desk {
  answers = table of text to text
  shown = false
  on answered(name: text, answer: text) {
    set answers[name] = answer
    send self.count()
  }
  on failed(name: text, problem: text) {
    set answers[name] = \"failed: {problem}\"
    send self.count()
  }
  on count() {
    if length(answers) == 7 and not shown {
      set shown = true
      for name in sort(keys(answers)) {
        screen.show(\"{name} {answers[name]}\")
      }
      web.get(\"after\", \"SITE/after\")
    } else if length(answers) == 8 {
      screen.show(\"{answers[\"after\"]} {files.exists(\"b\")} {files.exists(\"c\")} {files.exists(\"b.part\")}\")
      screen.show(files.read_base64(\"b\"))
      files.save(\"d\", \"ab\")
      screen.show(files.read_base64(\"d\") else \"no\")
      screen.show(files.read_base64(\"gone\") else \"gone\")
      web.upload(\"no\", \"SITE/bytes\", table of text to text, \"gone\")
      web.upload(\"up\", \"SITE/bytes\", [\"X-Key\" to \"k\"], \"b\")
      web.fetch(\"get\", \"SITE/key\", [\"X-Key\" to \"k\"], \"key\")
    } else if length(answers) == 11 {
      screen.show(files.read(\"key\"))
      screen.show(\"{answers[\"no\"]}; {answers[\"up\"]}\")
      set answers[\"end\"] = \"\"
    }
  }
}
mission {
  desk = launch Desk
  link web.answered -> desk.answered
  link web.failed -> desk.failed
  screen.show(web.read(\"SITE/now\"))
  screen.show([web.read(\"SITE/empty\")])
  screen.show(web.read(\"SITE/none\") else \"none\")
  web.get(\"a\", \"SITE/first?x=1\")
  web.save(\"b\", \"SITE/bytes\", \"b\")
  web.fetch(\"c\", \"SITE/none\", [\"X-Key\" to \"k\"], \"c\")
  web.get(\"d\", \"SITE/bytes\")
  web.get(\"e\", \"SITE/none\")
  web.get(\"f\", \"ftp://x\")
  web.ask(\"g\", \"PUT\", \"SITE/up\", [\"X-Key\" to \"a \\\"secret\\\"\\\\\"], \"é \\\"line\\\"\\nnext\\t.\")
}
"
    .replace("SITE", &format!("http://127.0.0.1:{port}"));
    let (code, out, errors) = with_files(&source, &|_| {});
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(
        out,
        "GET /now, no key, \n[\"\"]\nnone\na GET /first?x=1, no key, \nb \nc failed: the site answered 404\n\
         d failed: what came back isn't text; use web.save for files\ne failed: the site answered 404: nothing here\n\
         f failed: an address starts with https:// or http://\ng PUT /up, a \"secret\"\\, é \"line\"\nnext\t.\n\
         GET /after, no key,  true false false\n\
         AP/+Cg==\nYWI=\ngone\nGET /key, k, \nfailed: the file can't be read; k [0, 255, 254, 10]\n"
    );
    fails("mission { web.get(\"a\", \"b\") }", "hasn't asked for the web dock");
    fails("dock web\nmission { web.look() }", "it has: get, ask, save, fetch, upload and read");
    fails("dock web\nbody B { on a(x: text) { } }\nmission {\nb = launch B\nlink web.answered -> b.a\n}", "'web.answered' sends (text, text)");
}

#[test]
fn radar_example() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/release_radar.peri");
    assert_eq!(perigree(&["format", "--check", path], "").0, 0);
    assert_eq!(perigree(&["check", path], "").0, 0);
    let p = temp("");
    let (out, key) = (format!("{}.apk", p.display()), format!("{}.key", p.display()));
    let (code, _, errors) = perigree(&["build", "--for", "android", path, "-o", &out, "--key", &key], "");
    assert_eq!(code, 0, "{errors}");
    for f in [p.to_str().unwrap(), &out, &key] {
        std::fs::remove_file(f).unwrap();
    }
}

/// A zip with these names, as others may make them. Nothing in it is packed.
fn zip_of(names: &[&str]) -> Vec<u8> {
    let (mut out, mut list) = (vec![], vec![]);
    for name in names {
        let at = out.len() as u32;
        // The check number of "1".
        let about = [&[20, 0, 0, 0, 0, 0, 0, 0, 33, 0, 0xB7, 0xEF, 0xDC, 0x83, 1, 0, 0, 0, 1, 0, 0, 0][..], &[name.len() as u8, 0, 0, 0]].concat();
        out.extend([b"PK\x03\x04", &about[..], name.as_bytes(), b"1"].concat());
        list.extend([b"PK\x01\x02\x14\x00", &about[..], &[0; 10], &at.to_le_bytes(), name.as_bytes()].concat());
    }
    let count = [names.len() as u8, 0];
    let (size, start) = ((list.len() as u32).to_le_bytes(), (out.len() as u32).to_le_bytes());
    [&out[..], &list, b"PK\x05\x06\0\0\0\0", &count, &count, &size, &start, &[0, 0]].concat()
}

#[test]
fn zips() {
    let source = "dock screen, files
mission {
  files.make_folder(\"in\")
  files.make_folder(\"in/deep\")
  files.save(\"in/a\", \"letters é\\n\")
  files.save(\"in/deep/b\", \"\")
  screen.show(files.zip(\"in\", \"ours\"))
  screen.show(files.unzip(\"ours\", \"out\"))
  screen.show([files.read(\"out/a\"), files.read(\"out/deep/b\")])
  screen.show(\"{files.unzip(\"packed\", \"p\")} {length(files.read(\"p/many\"))}\")
  for name in [\"fine\", \"up\", \"root\", \"slash\", \"disk\", \"middle\", \"cut\", \"text\", \"none\"] {
    n = files.unzip(name, \"new\") else problem {
      screen.show(\"{name}: {problem}\")
      skip
    }
    screen.show(\"{name} {n} {files.list(\"new\")}\")
    files.move(\"new\", \"old\")
  }
  screen.show(\"{files.exists(\"new\")} {files.exists(\"x\")}\")
  files.remove(\"in/deep/b\")
  files.remove(\"in/deep\")
  screen.show(files.list(\"in\"))
  screen.show(files.zip(\"gone\", \"g\") else -1)
}
";
    // 'many' has 100 letters a, packed into a few bytes.
    let mut packed = zip_of(&["many"]);
    let small = [0x4B, 0x4C, 0xA4, 0x3D, 0x00, 0x00];
    let sum = 0xAF707A64u32.to_le_bytes();
    packed.splice(34..35, small);
    for at in [0, 40 + 2] {
        packed[at + 8] = 8;
        packed[at + 14..at + 18].copy_from_slice(&sum);
        packed[at + 18] = small.len() as u8;
        packed[at + 22] = 100;
    }
    let end = packed.len() - 6;
    packed[end] = 40;
    let (code, out, errors) = with_files(source, &|folder| {
        let put = |name: &str, data: &[u8]| std::fs::write(folder.join(name), data).unwrap();
        put("packed", &packed);
        put("fine", &zip_of(&["x", "y/z", "y/..w", "y\\v"]));
        put("up", &zip_of(&["ok", "../x"]));
        put("root", &zip_of(&["/x"]));
        put("slash", &zip_of(&["..\\x"]));
        put("disk", &zip_of(&["c:x"]));
        put("middle", &zip_of(&["a/../../x"]));
        put("cut", &zip_of(&["x"])[..40]);
        put("text", b"not a zip");
    });
    assert_eq!((code, errors.as_str()), (0, ""));
    let outside = "this zip has a file that wants to be outside its folder";
    assert_eq!(
        out,
        format!(
            "2\n2\n[\"letters é\\n\", \"\"]\n1 100\nfine 4 [\"x\", \"y\"]\nup: {outside}\nroot: {outside}\nslash: {outside}\n\
             disk: {outside}\nmiddle: {outside}\ncut: this isn't a zip, or it is damaged\n\
             text: this isn't a zip, or it is damaged\nnone: the zip can't be read\nfalse false\n[\"a\"]\n-1\n"
        )
    );
}

/// Previews of apps, which can't do everything that apps can.
#[test]
fn previews() {
    let p = temp("");
    let path = p.to_str().unwrap();
    let out = format!("{path}.so");
    let build = |steps: &str, fence: &str| {
        std::fs::write(path, format!("dock canvas, music, phone, sound\nmission {{\n{steps}\n}}\n")).unwrap();
        std::fs::write(path, std::fs::read_to_string(path).unwrap().replace("music, ", &["music", "camera", "fx", "videos"].iter().filter(|d| steps.contains(*d)).map(|d| format!("{d}, ")).collect::<String>())).unwrap();
        perigree(&["build", "--for", "android", "--preview", fence, path, "-o", &out], "")
    };
    let (code, _, errors) = build("phone.buzz(1.0)", "try/this one");
    assert_eq!((code, errors.as_str()), (0, ""));
    let made = std::fs::read(&out).unwrap();
    assert!(made.starts_with(b"\x7fELF") && made.windows(12).any(|w| w == b"try/this one"));
    for (steps, what) in [("music.pause()", "the music dock"), ("camera.close()", "the camera dock"), ("fx.off()", "the fx dock"), ("videos.ask()", "the videos dock"), ("phone.work(\"x\")", "phone.work"), ("phone.install(\"x\")", "phone.install"), ("screen_text = phone.old_settings(\"x\")", "phone.old_settings"), ("phone.small(1.0, 1.0)", "phone.small")] {
        let (code, _, errors) = build(steps, "try");
        assert!(code == 4 && errors.contains(&format!("uses {what}, which a preview can't do")), "{code} {errors}");
    }
    for fence in ["/try", "..", "try/../x", "", "try/", "."] {
        let (code, _, errors) = build("phone.buzz(1.0)", fence);
        assert!(code == 2 && errors.contains("can't be the folder of a preview"), "{fence}: {code} {errors}");
    }
    for f in [path, &out] {
        std::fs::remove_file(f).unwrap();
    }
}

/// Codes for scanning. The picture was made by another program.
#[test]
fn codes() {
    let source = r##"dock screen, codes, files
mission {
  rows = codes.rows("HI")
  screen.show(length(rows))
  for row in rows { screen.show("{row}|") }
  screen.show(length(codes.rows(files.read("long.txt"))))
  screen.show(codes.rows(files.read("longer.txt")) else ["too long"])
  screen.show(codes.read("code.png"))
  screen.show(codes.read("plain.png") else "none")
  screen.show(codes.read("long.txt") else "no picture")
}
"##;
    let want = format!("21\n{}177\n[\"too long\"]\nhttps://stellar.example/disc?id=42 é\nnone\nno picture\n", include_str!("code.txt"));
    let (code, out, errors) = with_files(source, &|folder| {
        std::fs::write(folder.join("code.png"), include_bytes!("code.png")).unwrap();
        std::fs::write(folder.join("plain.png"), include_bytes!("../src/icon.png")).unwrap();
        std::fs::write(folder.join("long.txt"), "x".repeat(2331)).unwrap();
        std::fs::write(folder.join("longer.txt"), "x".repeat(2332)).unwrap();
    });
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(out, want);
}

/// Files of any size go in parts.
#[test]
fn files_in_parts() {
    let steps = "dock screen, files\nmission {\nfiles.save(\"a\", \"hello world, this is it\")\nat = 0\nwhile at < files.size(\"a\") {\nn = files.add_base64(\"b\", files.part(\"a\", at, 5))\nset at = at + n\n}\nscreen.show(\"{files.size(\"a\")} {files.size(\"gone\")} {files.read(\"b\")} [{files.part(\"a\", 100, 5)}]\")\nscreen.show(files.part(\"gone\", 0, 5) else \"gone\")\nscreen.show(\"{files.add_base64(\"b\", \"a*b\") else -5} {files.part(\"a\", -1, 5) else \"no\"}\")\nfiles.remove(\"a\")\nfiles.remove(\"b\")\n}\n";
    let p = temp(steps);
    let folder = std::env::temp_dir().join(format!("perigree-parts-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let out = folder.join("p.exe");
    let (code, _, errors) = perigree(&["build", "--for", system(), p.to_str().unwrap(), "-o", out.to_str().unwrap()], "");
    assert_eq!(code, 0, "{errors}");
    let got = settle(|| built_command(out.to_str().unwrap()).current_dir(&folder).finish());
    assert_eq!(String::from_utf8_lossy(&got.stdout), "23 -1 hello world, this is it []\ngone\n-5 no\n");
    std::fs::remove_dir_all(folder).unwrap();
    std::fs::remove_file(p).unwrap();
}

/// What needs a phone, and what an app may do because of it.
#[test]
fn camera_and_radio() {
    let p = temp("");
    let path = p.to_str().unwrap();
    let (out, key) = (format!("{path}.apk"), format!("{path}.key"));
    let has = |dock: &str, steps: &str| {
        std::fs::write(path, format!("dock canvas, {dock}\nmission {{\n{steps}\n}}\n")).unwrap();
        assert!(dock.starts_with("music") || notes(path));
        let (code, _, errors) = perigree(&["build", "--for", "android", path, "-o", &out, "--key", &key], "");
        assert_eq!(code, 0, "{errors}");
        let app = inside(&out);
        ["permission.CAMERA", "permission.READ_MEDIA_VIDEO", "permission.INTERNET", "app.perigree.Theater", "permission.ACCESS_NETWORK_STATE"].map(|t| {
            let wide: Vec<u8> = t.bytes().flat_map(|c| [c, 0]).collect();
            // The list for Android has them in this form, the program itself doesn't.
            app.windows(wide.len()).any(|w| w == wide)
        })
    };
    assert_eq!(has("camera", "camera.ask()"), [true, false, false, false, false]);
    assert_eq!(has("videos", "videos.watch(1)"), [false, true, false, true, false]);
    assert_eq!(has("videos", "videos.open(\"https://a.b/c.mp4\")"), [false, true, true, true, false]);
    assert_eq!(has("music, videos", "videos.title(\"a\", \"b\")\nvideos.colors(1, 2)\nvideos.subtitles(\"\")\nvideos.begin_at(1.0)\nvideos.neighbors(true, false)\nmusic.play(videos.song(1))\nif videos.playing() { videos.close() }\nif videos.place() > 2.0 { videos.watch(1) }"), [false, true, false, true, false]);
    assert_eq!(has("music, fx", "music.radio(\"https://a.b\")\nfx.fade(2.0)"), [false, false, true, false, false]);
    assert_eq!(has("music", "music.pause()"), [false; 5]);
    assert_eq!(has("music, videos", "music.play(videos.song(1))\ncanvas.picture(videos.picture(), 0.0, 0.0, 9.0, 9.0)"), [false, true, false, false, false]);
    assert_eq!(has("music, phone, files, screen", "if phone.metered() { phone.set_volume(phone.volume()) }\nscreen.show(\"{phone.country()} {files.room()} {music.words(1)} {music.genre(1)} {music.size(1)}\")\nmusic.remove_all([1, 2])")[4], true);
    // The color behind it while it starts, and going back.
    std::fs::write(path, "dock phone\nmission {\nphone.back_leaves(false)\nphone.dark_signs(true)\n}\n").unwrap();
    let launch = |color: &str| perigree(&["build", "--for", "android", path, "-o", &out, "--key", &key, "--launch", color], "");
    assert_eq!(launch("05040D").0, 0);
    let app = inside(&out);
    assert!(app.windows(8).any(|w| w == [8, 0, 0, 0x1C, 0x0D, 0x04, 0x05, 0xFF]));
    assert!(launch("blue").2.contains("six digits"));
    for f in [path, &out, &key] {
        std::fs::remove_file(f).unwrap();
    }
}

/// Songs, on computers. The sums are of what our own code makes of them, and must be the
/// same on every system; they were compared with what FFmpeg makes of them.
#[test]
fn songs() {
    let source = r##"dock screen, music, files, vault, fx
mission {
  music.folder("songs")
  all = music.songs()
  for s in all { screen.show("{music.title(s)}, {music.artist(s)}, {music.album(s)}, {round(music.seconds(s) * 10.0)}, {music.cover(s)}, {music.file(s)}, {music.track(s)}, {music.added(s) > 1000000000000}") }
  for name in files.list("songs") {
    size = music.save_wav("songs/{name}", "new.wav") else 0
    screen.show("{name} {size}")
    if size > 0 { screen.show(vault.hash_file("new.wav")) }
  }
  screen.show(music.save_wav("nothing.mp3", "new.wav") else 7)
  files.remove("new.wav")
  screen.show(fx.bands())
  fx.room(2)
  fx.speed(2.0)
  music.play(all[1])
  screen.show("{music.playing()} {round(music.length() * 10.0)}")
  music.pause()
  screen.show(music.playing())
  music.resume()
}
"##;
    let (code, out, errors) = with_files(source, &|folder| {
        let songs = folder.join("songs");
        std::fs::create_dir_all(songs.join("deep")).unwrap();
        for (name, data) in [
            ("a.mp3", &include_bytes!("songs/a.mp3")[..]),
            ("b.m4a", include_bytes!("songs/b.m4a")),
            ("c.flac", include_bytes!("songs/c.flac")),
            ("d.wav", include_bytes!("songs/d.wav")),
            ("e.ogg", include_bytes!("songs/e.ogg")),
            ("f.opus", include_bytes!("songs/f.opus")),
        ] {
            std::fs::write(songs.join(name), data).unwrap();
        }
        std::fs::write(songs.join("broken.mp3"), "this isn't music".repeat(99)).unwrap();
        std::fs::write(songs.join("deep/a.mp3"), include_bytes!("songs/a.mp3")).unwrap();
    });
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(out, include_str!("songs/want.txt"));
}

/// Large collections: the list of songs has to grow a few times.
#[test]
fn many_songs() {
    let source = "dock screen, music\nmission {\n  music.folder(\"songs\")\n  all = music.songs()\n  screen.show(\"{length(all)} {music.title(all[1899])} {music.ready(all[0])}\")\n}\n";
    let (code, out, errors) = with_files(source, &|folder| {
        let songs = folder.join("songs");
        std::fs::create_dir_all(&songs).unwrap();
        for n in 0..1900 {
            std::fs::write(songs.join(format!("{n:04}.wav")), include_bytes!("songs/d.wav")).unwrap();
        }
    });
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(out, "1900 1899 true\n");
}

/// The encryption gives the same as well known programs do, and refuses the rest.
#[test]
fn vault() {
    let source = "dock screen, vault, files
mission {
  known = \"UFZMVAEDAAAAAAECAwQFBgcICQoLDA0ODzIzNDU2Nzg5Ojs8PaccuD4M3v3KSRGsxSjtrllJdUsuW6okioZRXcathxRNwbHzItguRVlGSXc=\"
  screen.show(vault.unlock(known, \"open sesame\"))
  screen.show(vault.unlock(known, \"open sesame \") else \"no\")
  screen.show(vault.unlock(replace(known, \"accu\", \"accv\"), \"open sesame\") else \"changed\")
  screen.show(vault.unlock(\"what?\", \"x\") else \"nothing\")
  screen.show([vault.hash(\"\"), vault.hash(\"abc\")])
  screen.show(vault.hash(\"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq\"))
  key = vault.key()
  screen.show(\"{length(key)} {key == vault.key()}\")
  for t in [\"\", \"é\", \"0123456789012345678901234567890123456789012345678901234567890123\"] {
    a = vault.lock(t, key)
    screen.show(\"{vault.unlock(a, key) == t} {a == vault.lock(t, key)} {has(a, \"0123\")}\")
  }
  slow = vault.lock(\"mine\", \"short\")
  screen.show(\"{vault.unlock(slow, \"short\")} {vault.unlock(slow, key) else \"not yours\"}\")
  screen.show(files.save_base64(\"bytes\", \"AP/+Cg==\"))
  screen.show(files.save_base64(\"no\", \"a*b\") else -1)
  screen.show([vault.lock_file(\"bytes\", \"locked\", key), vault.unlock_file(\"locked\", \"again\", key)])
  screen.show([files.read_base64(\"again\"), \"{vault.hash_file(\"again\") == vault.hash_file(\"bytes\")}\"])
  screen.show(vault.unlock_file(\"bytes\", \"x\", key) else -1)
  screen.show(vault.lock_file(\"gone\", \"x\", key) else -1)
  for name in [\"bytes\", \"locked\", \"again\"] {
    files.remove(name)
  }
}
";
    let (code, out, errors) = with_files(source, &|_| {});
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(
        out,
        "a secret from elsewhere, é\nno\nchanged\nnothing\n\
         [\"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\", \"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\"]\n248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1\n\
         68 false\ntrue false false\ntrue false false\ntrue false false\nmine not yours\n\
         4\n-1\n[4, 4]\n[\"AP/+Cg==\", \"true\"]\n-1\n-1\n"
    );
}

/// Two programs that talk to each other, and one that has the wrong code.
#[test]
fn near() {
    if !can_build() {
        return;
    }
    let folder = temp("");
    std::fs::remove_file(&folder).unwrap();
    std::fs::create_dir(&folder).unwrap();
    let make = |name: &str, source: &str| -> String {
        let (file, out) = (folder.join(format!("{name}.peri")), folder.join(format!("{name}.exe")));
        std::fs::write(&file, source).unwrap();
        let out = out.to_str().unwrap().to_string();
        let (code, _, errors) = perigree(&["build", "--for", system(), "--name", "Test", file.to_str().unwrap(), "-o", &out], "");
        assert_eq!((code, errors.as_str()), (0, ""));
        out
    };
    // A room is there once the host has written down where. Computers that are busy take their time.
    let ready = || -> String {
        let file = folder.join("room.txt");
        for _ in 0..600 {
            if let Ok(place) = std::fs::read_to_string(&file) {
                let _ = std::fs::remove_file(&file);
                return place;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("no room was opened");
    };
    let open = "near.host(\"Host\", \"abcd-2345\")\n  files.save(\"room.txt\", near.address()) else { }\n";
    let links = "  link near.joined -> b.joined\n  link near.left -> b.left\n  link near.heard -> b.heard\n  link near.failed -> b.failed\n  link clock.rang -> b.rang\n";
    let shared = "  on joined(who: text) {\n    screen.show(\"joined {who}\")\n    near.say(\"hello {who}\")\n  }\n  on left(who: text) {\n    screen.show(\"left {who}\")\n  }\n  on failed(why: text) {\n    screen.show(why)\n  }\n";
    let host = make("host", &format!("dock screen, near, clock, files
body B {{
{shared}  on heard(who: text, words: text) {{
    screen.show(\"{{who}}: {{length(words)}}\")
    near.tell(who, words)
    near.tell(\"nobody\", \"lost\")
  }}
  on rang(name: text) {{
    if name == \"end\" {{
      near.leave()
    }}
  }}
}}
mission {{
  b = launch B
{links}  {open}  clock.ring(\"end\", 12.0)
}}
"));
    let guest = |name: &str, code: &str| make(name, &format!("dock screen, near, clock
body B {{
  sent = \"\"
{shared}  on heard(who: text, words: text) {{
    if length(words) < 100 {{
      screen.show(\"{{who}}: {{words}}\")
    }}
    if words == \"hello {name}\" {{
      set sent = \"é\"
      while length(sent) < 300000 {{
        set sent = \"{{sent}}{{sent}}\"
      }}
      near.say(sent)
    }} else if length(words) > 100 {{
      screen.show(words == sent)
      near.leave()
    }}
  }}
  on rang(name: text) {{ }}
}}
mission {{
  b = launch B
{links}  near.join(\"127.0.0.1\", \"{name}\", \"{code}\")
}}
"));
    let (good, bad) = (guest("Ann", "ABCD 2345"), guest("Bob", "ABCD 2346"));
    let running = built_command(&host).current_dir(&folder).begin().unwrap();
    ready();
    let say = |program: &str| String::from_utf8(built_command(program).finish().unwrap().stdout).unwrap();
    assert_eq!(say(&bad), "the code is wrong\n");
    assert_eq!(say(&good), "joined Host\nHost: hello Ann\nHost: hello Host\ntrue\n");
    let heard = String::from_utf8(running.finish().stdout).unwrap();
    assert_eq!(heard, "joined Ann\nAnn: 10\nAnn: 524288\nleft Ann\n");

    // Now the guest uses a portal of the host, but not the one that isn't offered.
    let echo = folder.join("echo.exe").to_str().unwrap().to_string();
    let file = folder.join("echo.peri");
    std::fs::write(&file, "dock screen, keyboard\nmission {\n  line = keyboard.ask(\"\") else \"\"\n  while line != \"\" {\n    screen.show(\"echo {line}\")\n    set line = keyboard.ask(\"\") else \"\"\n  }\n}\n").unwrap();
    // QEMU leaves starting programs to the PC, which needs one of its own kind.
    let kind = if system() == "linux-arm" && cfg!(target_arch = "x86_64") { "linux" } else { system() };
    assert_eq!(perigree(&["build", "--for", kind, file.to_str().unwrap(), "-o", &echo], "").0, 0);
    let tool = if cfg!(windows) { echo.replace('\\', "/") } else if system() == "windows" { format!("Z:{echo}") } else { echo };
    let host = make("host2", &format!("dock screen, near, portal, files
body B {{
  on heard(name: text, line: text) {{
    screen.show(\"{{name}}: {{line}}\")
  }}
  on ended(name: text, result: whole, why: text) {{
    screen.show(\"{{name}} {{result}}\")
  }}
  on left(who: text) {{
    portal.close(\"mine\")
    near.leave()
  }}
}}
mission {{
  b = launch B
  link portal.heard -> b.heard
  link portal.ended -> b.ended
  link near.left -> b.left
  portal.offer(\"echo\")
  portal.open(\"echo\", \"{tool}\", [] of text)
  portal.open(\"mine\", \"{tool}\", [] of text)
  {open}}}
"));
    let guest = make("guest2", "dock screen, near, portal
body B {
  on joined(who: text) {
    portal.reach(\"Nobody\", \"echo2\")
    portal.reach(who, \"mine\")
    portal.reach(who, \"echo\")
    portal.say(\"mine\", \"let me in\")
    portal.say(\"echo\", \"one\")
    portal.say(\"echo\", \"zwölf\")
    portal.finish(\"echo\")
  }
  on heard(name: text, line: text) {
    screen.show(\"{name}: {line}\")
  }
  on ended(name: text, result: whole, why: text) {
    screen.show(\"{name} {result} {why}\")
    if name == \"echo\" {
      near.leave()
    }
  }
}
mission {
  b = launch B
  link portal.heard -> b.heard
  link portal.ended -> b.ended
  link near.joined -> b.joined
  near.join(\"127.0.0.1\", \"Ann\", \"ABCD 2345\")
}
");
    let running = built_command(&host).current_dir(&folder).begin().unwrap();
    ready();
    assert_eq!(
        say(&guest),
        "echo2 -1 no device with that name has joined\nmine -1 that device doesn't offer it, or it isn't open there\necho: echo one\necho: echo zwölf\necho 0 \n"
    );
    let heard = String::from_utf8(running.finish().stdout).unwrap();
    assert_eq!(heard, "echo: echo one\necho: echo zwölf\necho 0\n");

    // And the host shows it a file, in several parts. It isn't a picture, but arrives as it is.
    let large: Vec<u8> = (0..150_000u32).map(|n| (n * n >> 7) as u8).collect();
    std::fs::write(folder.join("large.bin"), &large).unwrap();
    let host = make("host3", &format!("dock screen, near, files
body B {{
  on joined(who: text) {{
    screen.show(\"{{near.show(who, \"none.bin\")}} {{near.show(\"Zed\", \"large.bin\")}} {{near.show(who, \"large.bin\")}}\")
  }}
  on left(who: text) {{
    near.leave()
  }}
}}
mission {{
  b = launch B
  link near.joined -> b.joined
  link near.left -> b.left
  {open}}}
"));
    let guest = make("guest3", "dock screen, near
body B {
  on showed(who: text, name: text) {
    screen.show(\"{who} {name} {near.keep(who, \"got.bin\")} {near.keep(\"Zed\", \"no.bin\")} {near.picture(who)}\")
    near.leave()
  }
  on failed(why: text) {
    screen.show(why)
  }
}
mission {
  b = launch B
  link near.showed -> b.showed
  link near.failed -> b.failed
  near.join(\"127.0.0.1\", \"Ann\", \"ABCD 2345\")
}
");
    let running = built_command(&host).current_dir(&folder).begin().unwrap();
    ready();
    let shown = built_command(&guest).current_dir(&folder).finish().unwrap().stdout;
    assert_eq!(String::from_utf8(shown).unwrap(), "Host large.bin true false 0\n");
    assert_eq!(String::from_utf8(running.finish().stdout).unwrap(), "false false true\n");
    assert!(std::fs::read(folder.join("got.bin")).unwrap() == large);

    // A program that ours started goes on when ours ends, but doesn't keep its room's place.
    let slow = folder.join("slow.peri");
    std::fs::write(&slow, "dock clock\nmission {\n  clock.wait(20.0)\n}\n").unwrap();
    let out = folder.join("slow.exe").to_str().unwrap().to_string();
    assert_eq!(perigree(&["build", "--for", kind, slow.to_str().unwrap(), "-o", &out], "").0, 0);
    let tool = tool.replace("echo.exe", "slow.exe");
    let first = make("first", &format!("dock near, tools, clock, files
body B {{
  on rang(what: text) {{
    if what == \"help\" {{
      tools.run(\"slow\", \"{tool}\", [] of text, \"\")
      clock.ring(\"end\", 1.0)
    }} else {{
      files.save(\"room.txt\", near.address()) else {{ }}
    }}
  }}
}}
mission {{
  b = launch B
  link clock.rang -> b.rang
  near.host(\"Host\", \"abcd-2345\")
  clock.ring(\"help\", 0.2)
}}
"));
    let next = make("next", &format!("dock near, files, clock
body B {{
  on rang(what: text) {{
    near.leave()
  }}
}}
mission {{
  b = launch B
  link clock.rang -> b.rang
  {open}  clock.ring(\"end\", 0.1)
}}
"));
    let running = built_command(&first).current_dir(&folder).begin().unwrap();
    assert!(!ready().contains(':'), "another program has the place for rooms");
    // Ended from outside, so that nothing gets tidied up.
    drop(running);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let running = built_command(&next).current_dir(&folder).begin().unwrap();
    assert!(!ready().contains(':'), "the program that was started keeps the place for rooms");
    running.finish();
    settle(|| std::fs::remove_dir_all(&folder));
    fails("dock near\nmission { near.host(\"a\") }", "near.host");
}

#[test]
fn running_tools() {
    if system() == "windows" && !cfg!(windows) {
        return; // Wine keeps its own programs apart from this one
    }
    // Perigree itself is a tool that is there on every system.
    let tool = env!("CARGO_BIN_EXE_perigree").replace('\\', "/");
    let source = format!(
        "dock screen, tools, files
body B {{
  on done(name: text, result: whole, output: text) {{
    screen.show(\"{{name}} {{result}} {{has(output, \"perigree v\")}} {{has(output, \"I can't read a  \\\"b\\\"\")}}\")
    if name == \"version\" {{
      tools.run(\"missing\", \"no-such-tool\", [] of text, \"\")
    }} else if name == \"missing\" {{
      tools.run(\"problem\", \"{tool}\", [\"check\", \"a  \\\"b\\\"\"], \"unread\")
    }}
  }}
}}
mission {{
  b = launch B
  link tools.done -> b.done
  screen.show(files.packed(\"none.txt\") else \"not packed\")
  tools.run(\"version\", \"{tool}\", [\"version\"], \"\")
}}
"
    );
    let (code, out, errors) = with_files(&source, &|_| {});
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(out, "not packed\nversion 0 true false\nmissing -1 false false\nproblem 2 false true\n");
    fails("dock tools\nmission { tools.run(\"a\", \"b\", \"c\", \"\") }", "list of text");
}

/// A program behind a wall: it talks, can't reach a file outside, crashes and comes back.
#[test]
fn portals() {
    if !can_build() {
        return;
    }
    let helper_source = "dock screen, keyboard, files

mission {
  screen.show(\"ready\")
  line = keyboard.ask(\"\") else \"end\"
  while line != \"end\" {
    if line == \"crash\" {
      gone = [1]
      screen.show(gone[5])
    }
    screen.show(\"{line}: {files.read(line) else \"hidden\"}\")
    set line = keyboard.ask(\"\") else \"end\"
  }
  files.save(\"made.txt\", \"made\")
  screen.show(\"bye\")
}
";
    let file = temp(helper_source);
    let helper = file.with_extension("exe");
    // QEMU leaves starting programs to the PC, which needs one of its own kind.
    let kind = if system() == "linux-arm" && cfg!(target_arch = "x86_64") { "linux" } else { system() };
    // 'perigree run' makes programs for this computer, whatever is tested.
    let own = file.with_extension("own.exe");
    let here = if cfg!(windows) { "windows" } else if cfg!(target_arch = "aarch64") { "linux-arm" } else { "linux" };
    for (kind, out) in [(kind, &helper), (here, &own)] {
        let (code, _, errors) = perigree(&["build", "--for", kind, file.to_str().unwrap(), "-o", out.to_str().unwrap()], "");
        assert_eq!((code, errors.as_str()), (0, ""));
    }
    let tool = "tools/helper.exe";
    let source = format!(
        "dock screen, portal, files

body Desk {{
  times = 0

  on heard(name: text, line: text) {{
    if starts(line, \"../../secret.txt: \") {{
      // Only some systems can hide files.
      screen.show(ends(line, \"hidden\") == has(portal.wall(), \"files\"))
    }} else {{
      screen.show(\"{{name}} {{line}}\")
    }}
    if line == \"ready\" {{
      portal.say(name, \"../../secret.txt\")
      if times < 2 {{
        portal.say(name, \"crash\")
      }} else {{
        portal.finish(name)
      }}
      set times = times + 1
    }}
  }}

  on mended(name: text, count: whole) {{
    screen.show(\"{{name}} mended {{count}}\")
  }}

  on ended(name: text, result: whole, why: text) {{
    screen.show(\"{{name}} ended {{result}} {{why}} {{portal.running(name)}}\")
    if name == \"helper\" {{
      screen.show(files.read(\"portals/helper/made.txt\") else \"nothing\")
    }}
  }}
}}

mission {{
  desk = launch Desk
  link portal.heard -> desk.heard
  link portal.mended -> desk.mended
  link portal.ended -> desk.ended
  portal.open(\"none\", \"no-such-tool\", [] of text)
  portal.open(\"../out\", \"{tool}\", [] of text)
  portal.graphics(\"helper\", true)
  portal.mend(\"helper\", 2)
  portal.open(\"helper\", \"{tool}\", [] of text)
}}
"
    );
    let (code, out, errors) = with_files(&source, &|folder| {
        let from = if folder.ends_with("run") { &own } else { &helper };
        std::fs::create_dir(folder.join("tools")).unwrap();
        std::fs::copy(from, folder.join("tools/helper.exe")).unwrap();
        std::fs::write(folder.join("secret.txt"), "secret").unwrap();
    });
    assert_eq!((code, errors.as_str()), (0, ""));
    let round = "helper ready\ntrue\n";
    assert_eq!(
        out,
        format!(
            "none ended -1 this program isn't here false\n../out ended -1 a portal's name has 1 to 60 letters from a to z, digits, - or _ false\n\
             {round}helper mended 1\n{round}helper mended 2\n{round}helper bye\nhelper ended 0  false\nmade\n"
        )
    );
    std::fs::remove_file(&file).unwrap();
    settle(|| std::fs::remove_file(&helper));
    settle(|| std::fs::remove_file(&own));
    fails("dock portal\nmission { portal.open(\"a\", \"b\", \"c\") }", "list of text");
}

#[test]
fn moments() {
    let source = "dock screen, clock
body Bell {
  on rang(name: text) {
    screen.show(name)
    if name == \"first\" {
      clock.forget(\"never\")
      clock.ring(\"last\", 0.2)
    }
  }
}
mission {
  bell = launch Bell
  link clock.rang -> bell.rang
  clock.ring(\"never\", 30.0)
  clock.ring(\"second\", 9.0)
  clock.ring(\"second\", 0.1)
  clock.ring(\"first\", 0.0)
}
";
    let (code, out, errors) = with_files(source, &|_| {});
    assert_eq!((code, out.as_str(), errors.as_str()), (0, "first\nsecond\nlast\n", ""));
    fails("dock clock\nmission { clock.ring(1, 2.0) }", "text");
}

/// Apps get our small classes only if they need them.
#[test]
fn apps_that_go_on() {
    let p = temp("");
    let path = p.to_str().unwrap();
    let (out, key) = (format!("{path}.apk"), format!("{path}.key"));
    let has = |steps: &str, words: &[&str]| -> Vec<bool> {
        std::fs::write(path, format!("dock canvas, music, phone\nmission {{\n{steps}\n}}\n")).unwrap();
        let (code, _, errors) = perigree(&["build", "--for", "android", path, "-o", &out, "--key", &key], "");
        assert_eq!(code, 0, "{errors}");
        let app = inside(&out);
        let wide = |t: &str| t.bytes().flat_map(|b| [b, 0]).collect::<Vec<u8>>();
        let holds = |b: &[u8]| app.windows(b.len()).any(|w| w == b);
        // The app's description has its words in two bytes a letter.
        words.iter().map(|t| if t.contains('.') { holds(t.as_bytes()) } else { holds(&wide(t)) }).collect()
    };
    let words = ["classes.dex", "FOREGROUND_SERVICE_MEDIA_PLAYBACK", "POST_NOTIFICATIONS", "FOREGROUND_SERVICE_DATA_SYNC"];
    assert_eq!(has("phone.buzz(1.0)", &words), [false; 4]);
    assert_eq!(has("music.background(true)", &words), [true, true, true, false]);
    assert_eq!(has("phone.notify(\"a\", \"b\", \"c\")", &words), [true, false, true, false]);
    assert_eq!(has("phone.pick(\"a\", \"*/*\")", &words), [true, false, false, false]);
    assert_eq!(has("phone.work(\"a\")", &words), [true, false, true, true]);
    for f in [path, &out, &key] {
        std::fs::remove_file(f).unwrap();
    }
}

#[test]
fn waiting() {
    let steps = "start = clock.now()\nclock.wait(0.3)\nclock.wait(-1.0)\ngone = clock.now() - start\nscreen.show(gone > 290 and gone < 5000)";
    let (code, out, errors) = command("run", &format!("dock screen, clock\nmission {{\n{steps}\n}}\n"));
    assert_eq!((code, out.as_str()), (0, "true\n"), "{errors}");
}

/// Without the chip itself we can only look at the file that it starts from.
#[test]
fn small_chips() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let build = |file: &std::path::Path, system: &str| {
        let out = temp("");
        let done = perigree(&["build", "--for", system, file.to_str().unwrap(), "-o", out.to_str().unwrap()], "");
        let bytes = std::fs::read(&out).unwrap();
        std::fs::remove_file(out).unwrap();
        (done, bytes)
    };
    for name in ["hello", "blink", "guard", "sense", "board_talk", "heat_card", "probe", "survey"] {
        let ((code, _, errors), bytes) = build(&folder.join(format!("{name}.peri")), "esp32-c3");
        assert_eq!(code, 0, "{errors}");
        assert_eq!(bytes[..4], [0xE9, 2, 2, 0x20], "{name}");
        assert_eq!(bytes[12], 5, "{name}: the number of the chip");
        assert!(bytes.len() < 64_000, "{name} has {} bytes", bytes.len());
        // Parts have to come one after the other, and a sum closes them.
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let (mut at, mut sum) = (24, 0xEF);
        for _ in 0..2 {
            let size = word(at + 4);
            sum = bytes[at + 8..at + 8 + size].iter().fold(sum, |sum, b| sum ^ b);
            at += 8 + size;
        }
        assert_eq!(bytes[at / 16 * 16 + 15], sum, "{name}");
    }
    // With Wi-Fi: the part for that, which is always the same, and then the program.
    let ((code, _, errors), bytes) = build(&folder.join("house_light.peri"), "esp32-c3");
    assert_eq!(code, 0, "{errors}");
    assert_eq!((bytes[..2].to_vec(), &bytes[0x8000..0x8002], bytes[0x10000]), (vec![0xE9, 3], &[0xAA, 0x50][..], 0xE9));
    assert!(bytes[0xA0000..].starts_with(b"PERI") && bytes.len() < 800_000, "{}", bytes.len());
    let text = |t: &[u8]| bytes.windows(t.len()).any(|w| w == t);
    assert!(text(b"libpp") || text(b"wifi"), "the radio");
    assert!(!text(b"Task stack range"), "the radio part must allow our own stack");
    assert!(!text(b"pretend"), "this radio.bin is the one for the emulator");
    // For the older chip the program begins 4 KB later, and its code goes to another place.
    let ((code, _, errors), bytes) = build(&folder.join("blink.peri"), "esp32");
    assert_eq!(code, 0, "{errors}");
    assert!(bytes[..0x1000].iter().all(|b| *b == 0xFF) && bytes[0x1000..0x1002] == [0xE9, 2] && bytes[0x100C] == 0);
    assert_eq!(bytes[0x1018..0x101C], 0x3FFB0000u32.to_le_bytes());
    assert!(bytes.len() < 40_000, "{}", bytes.len());
    // With Wi-Fi it is as for the other chip: first the part for that.
    let light = std::fs::read_to_string(folder.join("house_light.peri")).unwrap().replace("pins.heat()", "1.0");
    let light = temp(&light);
    let ((code, _, errors), bytes) = build(&light, "esp32");
    std::fs::remove_file(light).unwrap();
    assert_eq!(code, 0, "{errors}");
    assert_eq!((bytes[0x1000], bytes[0x100C], &bytes[0x8000..0x8002], bytes[0x10000]), (0xE9, 0, &[0xAA, 0x50][..], 0xE9));
    assert!(bytes[0xA0000..].starts_with(b"PERI") && bytes.len() < 800_000, "{}", bytes.len());
    assert!(!bytes.windows(7).any(|w| w == b"openeth"), "this radio-esp32.bin is the one for the emulator");
    // A camera board gets another part, which runs its camera too.
    let ((code, _, errors), bytes) = build(&folder.join("camera_board.peri"), "esp32");
    assert_eq!((code, errors.as_str()), (0, ""));
    assert!(bytes[0xA0000..].starts_with(b"PERI") && bytes.len() < 900_000, "{}", bytes.len());
    assert!(!bytes.windows(7).any(|w| w == b"openeth"), "this radio-esp32-camera.bin is the one for the emulator");
    for (file, system, want) in [
        ("camera_board", "esp32-c3", "no place for a camera"),
        ("camera_board", "linux", "only an ESP32 with a camera"),
        ("house_light", "esp32", "can't tell how warm it is"),
        ("heat_card", "esp32", "can't tell how warm it is"),
        ("house_light", "linux", "only a small chip has pins"),
        ("house_remote", "esp32-c3", "a small chip has no canvas dock"),
        ("blink", "linux", "only a small chip has pins"),
        ("heat_card", "linux", "only a small chip has pins"),
        ("star_catch", "esp32-c3", "a small chip has no canvas dock"),
    ] {
        let ((code, _, errors), _) = build(&folder.join(format!("{file}.peri")), system);
        assert_eq!(code, 4);
        assert!(errors.contains(want), "{errors}");
    }
    let local = temp("dock screen, clock\nmission {\nscreen.show(clock.local())\n}\n");
    assert!(build(&local, "esp32-c3").0 .2.contains("doesn't know the date"));
    std::fs::remove_file(local).unwrap();
    let (code, _, errors) = perigree(&["flash", "no_such.bin"], "");
    assert!(code == 1 && errors.contains("I can't read no_such.bin"), "{errors}");
}

/// Programs for an Arduino Uno. With PERIGREE_UNO set to what tests/uno/sim.c makes, they also run.
#[test]
fn an_uno() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let simulator = std::env::var("PERIGREE_UNO").ok();
    let built = |path: &std::path::Path| {
        let out = temp("").with_extension("hex");
        let done = perigree(&["build", "--for", "uno", path.to_str().unwrap(), "-o", out.to_str().unwrap()], "");
        let _ = std::fs::remove_file(out.with_extension("peri"));
        (done, out)
    };
    let runs = |out: &std::path::Path, more: &[&str]| -> Option<String> {
        let done = Command::new(simulator.as_ref()?).arg(out).args(more).output().unwrap();
        let trouble = String::from_utf8(done.stderr).unwrap();
        assert!(!trouble.contains("PART"), "{}: {trouble}", out.display());
        Some(String::from_utf8(done.stdout).unwrap())
    };
    let mut count = 0;
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("uno_") {
            continue;
        }
        count += 1;
        let ((code, _, errors), out) = built(&path);
        assert_eq!((code, errors.as_str()), (0, ""), "{name}");
        let hex = std::fs::read_to_string(&out).unwrap();
        // It begins with a jump, as all programs for this chip do.
        assert!(hex.starts_with(":100000000C94") && hex.ends_with(":00000001FF\n") && hex.len() < 72_000, "{name}: {}", hex.len());
        let (args, want): (&[&str], &str) = match name.as_str() {
            "uno_blink" => (&["-t", "2.5"], "Blink 1 from orbit\nBlink 2 from orbit\n"),
            "uno_button" => (&["-t", "3", "-p", "2=1@0", "-p", "2=0@1", "-p", "2=1@1.2"], "Press the button between pin 2 and GND\nPress 1: the light is on: true\n"),
            "uno_glow" => (&["-t", "2", "-p", "2=1@0", "-p", "2=0@1", "-p", "2=1@1.2"], "Press the button between pin 2 and GND\nStep 1 of 5\n"),
            "uno_knob" => (&["-t", "0.3", "-a", "0=5000"], "100 percent, 5000 thousandths of a volt\n"),
            "uno_beacon" => (&["-t", "1.5"], "Vega: 1\nRigel: 1\nRigel: 2\nRigel: 3\n"),
            "uno_morse" => (&["-t", "2"], "h ....\ne .\n"),
            "uno_tune" => (&["-t", "9"], "Lift-off\nLanded\n"),
            // The simulator has these parts too, and says PART: if someone treats them wrongly.
            "uno_air" => (&["-t", "2", "-s", "big@7=-3.4,45.6"], "-3.4 degrees Celsius, 45.6 percent damp\n"),
            "uno_probe" => (&["-t", "2", "-s", "probe@7=-10.125"], "-10.125 °C, between -10.125 and -10.125 so far\n"),
            "uno_clock" => (&["-t", "1", "-s", "ds1302@6,5,7"], "2026-12-31 23:59:57\n"),
            "uno_ir" => (&["-t", "2", "-r", "11=69@1", "-r", "11=again@1.11"], "Point the remote at the receiver and press\nButton 69\n"),
            "uno_dial" => (&["-t", "1", "-p", "2=1@0", "-p", "3=1@0", "-p", "4=1@0", "-p", "2=0@.5", "-p", "3=0@.51", "-p", "2=1@.52", "-p", "3=1@.53"], "Turn it\n1 of 20\n"),
            "uno_distance" => (&["-t", "1", "-s", "echo@7,8=33"], "33 centimeters\n"),
            "uno_night" => (&["-t", "1", "-a", "0=3000"], "0 percent dark, 2996 thousandths of a volt\n"),
            "uno_motion" => (&["-t", "0.5", "-s", "motion@18,19", "-s", "display@18,19"], "It is flat\n[display on]\n"),
            "uno_station" => (&["-t", "2.5", "-s", "air@7=23.4,45", "-s", "sh1106@18,19"], "23.4 degrees Celsius, 45.0 percent damp\n[display on]\n\n\n\n      ########            ########"),
            "uno_screen" => (&["-t", "0.5", "-s", "display@18,19"], "The display is on\n[display on]\n ...   ....  ...   ...    ..   ...   ....  ....\n"),
            _ => (&["-t", "0.1"], ""),
        };
        if let Some(said) = runs(&out, args) {
            assert!(said.starts_with(want), "{name}: {said}");
        }
        std::fs::remove_file(out).unwrap();
    }
    assert_eq!(count, 20);
    // The same answers as anywhere, although numbers only get the bytes they need.
    for steps in [
        "n = 1\nfor i in 1 to 62 {\nset n = n * 2\n}\nscreen.show(\"{n} {n / 7} {n mod 1000} {-n / 3}\")",
        "sum = 0\nfor i in 125 to 130 {\nset sum = sum + i * i * i\nscreen.show(\"{i} {sum}\")\n}",
        "screen.show([1.0 / 3.0, 0.1 + 0.2, sqrt(2.0), sin(30.0), cos(60.0), 1234567.875, 0.000001])",
        "screen.show([round(2.5), round(-2.5), to_whole(-1.9), 7 / -2, 7 mod -2, -7 mod 2])",
        "words = split(\"a,bb,,ccc\", \",\")\nadd \"é€\" to words\nset words[0] = \"x\\ny\"\nscreen.show(\"{words} {length(words[4])} {find(join(words, \"-\"), \"ccc\")}\")",
        "a = [[1], [2, 3]]\nb = a\nadd 300 to a[1]\nremove a[0]\nscreen.show(\"{a} {b} {a == b} {has(b, [1])}\")",
        "x = to_whole(\"12a\") else -1\ny = to_real(\" 2.5e3 \") else 0.0\nscreen.show(\"{x} {y}\")",
        "n = 9223372036854775807\nscreen.show(n)\nscreen.show(n + 1)",
        "a = [1, 2]\ni = 2\nscreen.show(a[i])",
        "a = [1]\nset a[-1] = 2",
        "n = 5\nscreen.show(1)\nscreen.show(n / (n - 5))",
    ] {
        let path = temp(&format!("dock screen\nmission {{\n{steps}\n}}\n"));
        let (_, shown, errors) = perigree(&["run", path.to_str().unwrap()], "");
        let ((code, _, trouble), out) = built(&path);
        assert_eq!((code, trouble.as_str()), (0, ""), "{steps}");
        if let Some(said) = runs(&out, &["-t", "10"]) {
            let problem = errors.lines().next().unwrap_or("");
            assert!(said.starts_with(&format!("{shown}{problem}")), "{steps}\nwanted: {shown}{problem}\ngot: {said}");
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(out).unwrap();
    }
    for (source, want) in [
        ("dock screen\nmission {\nscreen.show([\"a\" to 1])\n}\n", "too little memory for tables"),
        ("mission {\norbit { }\n}\n", "too little memory for orbits"),
        ("dock wifi\nmission { }\n", "has no wifi dock yet"),
        ("dock pins, screen\nmission {\nscreen.show(pins.heat())\n}\n", "an Uno has no pins.heat"),
        ("dock screen, clock\nmission {\nscreen.show(clock.local())\n}\n", "doesn't know the date"),
    ] {
        let path = temp(source);
        let ((code, _, errors), _) = built(&path);
        assert!(code == 4 && errors.contains(want), "{errors}");
        let (code, _, errors) = perigree(&["check", "--for", "uno", path.to_str().unwrap()], "");
        assert!(code == 1 && errors.contains(want), "{errors}");
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn steps_and_checking_for_chips() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let (blink, catch) = (folder.join("blink.peri"), folder.join("star_catch.peri"));
    let out = temp("");
    let done = perigree(&["build", "--steps", "--for", "esp32-c3", blink.to_str().unwrap(), "-o", out.to_str().unwrap()], "");
    assert_eq!(done.0, 0, "{}", done.2);
    let numbers: Vec<u32> = done.1.lines().filter_map(|l| l.get(..3)?.trim().parse().ok()).collect();
    assert!(numbers.len() > 6 && numbers.is_sorted() && numbers.last() == Some(&100), "{}", done.1);
    std::fs::remove_file(out).unwrap();
    assert_eq!(perigree(&["check", "--for", "esp32-c3", blink.to_str().unwrap()], "").0, 0);
    let (code, text, _) = perigree(&["check", "--json", "--for", "esp32-c3", catch.to_str().unwrap()], "");
    assert!(code == 1 && text.contains("a small chip has no canvas dock") && text.contains("\"line\": 3"), "{text}");
}

/// What a tool writes comes while it runs, and altogether at the end.
#[test]
#[cfg(target_os = "linux")]
fn tools_tell_while_running() {
    if !runner().is_empty() || !can_build() {
        return;
    }
    let source = "dock screen, tools\n\nbody Log {\n  n = 0\n\n  on wrote(name: text, words: text) {\n    set n = n + 1\n    screen.write(\"<{n} {words}>\")\n  }\n\n  on done(name: text, result: whole, output: text) {\n    screen.show(\"{result} {length(output)}\")\n  }\n}\n\nmission {\n  log = launch Log\n  link tools.wrote -> log.wrote\n  link tools.done -> log.done\n  tools.run(\"x\", \"sh\", [\"-c\", \"printf 'caf\\\\303'; sleep 0.5; printf '\\\\251 ok'\"], \"\")\n}\n";
    let (code, out, errors) = perigree(&["run", temp(source).to_str().unwrap()], "");
    assert_eq!((code, out.as_str()), (0, "<1 caf><2 é ok>0 7\n"), "{errors}");
}

/// Tell a tool more while it runs.
#[test]
fn talking_to_tools() {
    if system() != "linux" && system() != "linux-arm" {
        return; // 'cat' isn't there
    }
    let source = "dock screen, tools
body B {
  on wrote(name: text, words: text) {
    screen.show(\"wrote {trim(words)}\")
    if has(words, \"one\") {
      tools.say(\"cat\", \"two\")
    } else {
      tools.end(\"cat\")
    }
  }
  on done(name: text, result: whole, output: text) {
    screen.show(\"done {result} {split(output, \"\\n\")}\")
  }
}
mission {
  b = launch B
  link tools.wrote -> b.wrote
  link tools.done -> b.done
  tools.open(\"cat\", \"cat\", [] of text)
  tools.say(\"cat\", \"one\")
  tools.say(\"nobody\", \"lost\")
}
";
    let (code, out, errors) = with_files(source, &|_| {});
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(out, "wrote one\nwrote two\ndone 137 [\"one\", \"two\", \"\"]\n");
}

/// The cable dock, with a pipe in place of a chip: all that goes in comes out again.
#[test]
fn cable() {
    if system() != "linux" || !cfg!(target_os = "linux") {
        return;
    }
    let source = temp("dock screen, cable, clock
body B {
  count = 0
  on rang(name: text) {
    cable.tell(\"a \\n b ✓\")
  }
  on heard(words: text) {
    screen.show(\"heard {to_json(words)}\")
    set count = count + 1
    if count == 1 {
      cable.tell(\"\")
    } else {
      cable.close()
    }
  }
}
mission {
  b = launch B
  link clock.rang -> b.rang
  link cable.heard -> b.heard
  clock.ring(\"later\", 0.5)
  cable.open()
}
");
    let (pipe, out) = (temp(""), temp(""));
    std::fs::remove_file(&pipe).unwrap();
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let (code, _, errors) = perigree(&["build", "--for", "linux", source.to_str().unwrap(), "-o", out.to_str().unwrap()], "");
    assert_eq!(code, 0, "{errors}");
    let done = std::process::Command::new(&out).env("PERIGREE_BOARD", &pipe).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&done.stdout), "heard \"a \\n b ✓\"\nheard \"\"\n");
    for file in [source, pipe, out] {
        std::fs::remove_file(file).unwrap();
    }
}

#[test]
fn chips_and_their_parts() {
    for (source, want) in [
        ("dock sensors, screen\nmission {\nscreen.show(\"{sensors.air_heat(4) else 0.0} {sensors.motion(4, 5) else [0.0]}\")\n}\n", ""),
        ("dock cable\nmission {\ncable.open()\ncable.tell(\"hi\")\n}\n", ""),
        ("dock near\nmission {\nnear.search()\n}\n", "a small chip has to join a Wi-Fi"),
        ("dock wifi, near\nmission {\nnear.family(\"a\")\nwifi.join(\"a\", \"b\")\nnear.join(\"1.2.3.4\", \"c\", \"d\")\n}\n", ""),
        ("dock files\nmission {\nfiles.save(\"a\", \"b\")\n}\n", ""),
        ("dock wifi, near, files\nmission {\nwifi.join(\"a\", \"b\")\nif near.show(\"\", \"a\") {\nfiles.save(\"a\", \"b\")\n}\n}\n", ""),
        ("dock files\nmission {\nfiles.card(7, 4, 5, 6)\nfiles.move(\"a\", \"b\")\n}\n", "the files dock only has card"),
        ("dock files\nmission {\nfiles.format_card(7, 4, 5, 6)\nfiles.save(\"a\", \"b\")\n}\n", ""),
        ("dock sensors\nmission {\nsensors.dial(1)\n}\n", "2"),
    ] {
        let file = temp(source);
        let out = temp("");
        let (code, _, errors) = perigree(&["build", "--for", "esp32-c3", file.to_str().unwrap(), "-o", out.to_str().unwrap()], "");
        assert_eq!(code == 0, want.is_empty(), "{source}{errors}");
        assert!(errors.contains(want), "{errors}");
        let _ = (std::fs::remove_file(file), std::fs::remove_file(out));
    }
    for (source, chip, want) in [
        ("dock pins, screen\nmission {\nscreen.show(pins.beside())\n}\n", "esp32", ""),
        ("dock clock, screen\nmission {\nscreen.show(\"{clock.frozen()}\")\n}\n", "esp32", ""),
        ("dock clock, screen\nmission {\nscreen.show(\"{clock.frozen()}\")\n}\n", "linux", ""),
        ("dock clock, screen\nmission {\nscreen.show(\"{clock.frozen()}\")\n}\n", "uno", "clock without frozen, cause or memory"),
        ("dock clock, screen\nmission {\nscreen.show(clock.cause())\n}\n", "esp32-c3", ""),
        ("dock clock, screen\nmission {\nscreen.show(\"{clock.memory()}\")\n}\n", "esp32-c3", ""),
        ("dock clock, screen\nmission {\nscreen.show(\"{clock.memory()}\")\n}\n", "linux", "only a small chip has clock.memory"),
        ("dock camera\nmission {\nif camera.open(false) {\ncamera.tune(\"auto\", 1)\n}\n}\n", "esp32", ""),
        ("dock camera\nmission {\ncamera.tune(\"auto\", 1)\n}\n", "linux", "camera.tune"),
        ("dock clock, screen\nmission {\nscreen.show(clock.cause())\n}\n", "linux", ""),
        ("dock clock, screen\nmission {\nscreen.show(clock.cause())\n}\n", "uno", "clock without frozen, cause or memory"),
        ("dock pins\nmission {\npins.servo(18, 90.0)\npins.tone(19, 440.0)\n}\n", "esp32", ""),
        ("dock sensors, screen\nmission {\nscreen.show(\"{sensors.loud(26, 25, 33) else 0.0}\")\n}\n", "esp32", ""),
        ("dock sensors, screen\nbody B {\non heard(times: whole) {\nscreen.show(\"{times}\")\n}\n}\nmission {\nb = launch B\nlink sensors.clapped -> b.heard\nsensors.claps(5, 6, 7)\n}\n", "esp32-c3", ""),
        ("dock pins, sensors, screen\nmission {\nscreen.show(\"{pins.beside()}{sensors.loud(26, 25, 33) else 0.0}\")\n}\n", "esp32", "a program of its own"),
        ("dock pins\nmission {\npins.servo(18, 90)\n}\n", "esp32", "real"),
        ("dock display\nmission {\ndisplay.open(21, 22)\ndisplay.write(\"21 °C\", 128 - display.width(\"a\", 2), 0, 2, true)\ndisplay.show()\n}\n", "esp32", ""),
        ("dock display, wifi\nmission {\ndisplay.open(0, 1)\ndisplay.bright(0.5)\nwifi.join(\"a\", \"b\")\n}\n", "esp32-c3", ""),
        ("dock display\nmission {\ndisplay.open(0, 1)\n}\n", "linux", "only a small chip has display"),
        (MOTORS, "esp32-c3", ""),
        (MOTORS, "esp32", ""),
        (MOTORS, "linux", "only a small chip has motors"),
        (MOTORS, "uno", "no motors dock yet"),
        (LIGHTS, "esp32-c3", ""),
        (LIGHTS, "esp32", ""),
        (LIGHTS, "linux", "only a small chip has lights"),
        (LIGHTS, "uno", "no lights dock yet"),
        ("dock pins, screen\nmission {\nscreen.show(pins.beside())\n}\n", "esp32-c3", "only an ESP32 has"),
        ("dock pins, wifi, screen\nmission {\nwifi.join(\"a\", \"b\")\nscreen.show(pins.beside())\n}\n", "esp32", "a program of its own"),
        ("dock pins, sensors, files\nmission {\nfiles.card(13, 14, 15, 2)\nfiles.save(\"a\", \"{pins.beside()}{sensors.air_heat(4) else 0.0}\")\n}\n", "esp32", ""),
        ("dock wifi\nmission {\nwifi.updates(\"Lamp\", \"a\")\nwifi.join(\"a\", \"b\")\n}\n", "esp32-c3", ""),
        ("dock wifi, near\nmission {\nwifi.host(\"a\", \"moonbeam\")\nnear.host(\"{wifi.guests()}\", \"b\")\n}\n", "esp32", ""),
        ("dock wifi\nmission {\nwifi.host(\"a\", \"moonbeam\")\n}\n", "esp32-c3", "only an ESP32 can open"),
        ("dock wifi, camera, screen\nmission {\nwifi.host(\"a\", \"moonbeam\")\nscreen.show(\"{camera.open(false)}\")\n}\n", "esp32", "no room left"),
        ("dock wifi, near\nmission {\nwifi.updates(\"Lamp\", \"a\")\nwifi.join(\"a\", \"b\")\nnear.host(\"a\", \"b\")\n}\n", "esp32", ""),
        ("dock wifi, files\nmission {\nfiles.card(7, 4, 5, 6)\nwifi.update(\"new.bin\")\nwifi.join(\"a\", \"b\")\n}\n", "esp32-c3", ""),
        ("dock wifi\nmission {\nwifi.update(\"new.bin\")\nwifi.join(\"a\", \"b\")\n}\n", "esp32", "from a memory card"),
        ("dock wifi, near\nmission {\nwifi.join(\"a\", \"b\")\nif near.update(\"a\", \"b\") {\nnear.leave()\n}\n}\n", "esp32", "the other side"),
    ] {
        let file = temp(source);
        let out = temp("");
        let (code, _, errors) = perigree(&["build", "--for", chip, file.to_str().unwrap(), "-o", out.to_str().unwrap()], "");
        assert_eq!(code == 0, want.is_empty(), "{source}{errors}");
        assert!(errors.contains(want), "{errors}");
        let _ = (std::fs::remove_file(file), std::fs::remove_file(out));
    }
    let (code, _, errors) = perigree(&["board", "--port", "/no/port"], "");
    assert!(code != 0 && errors.contains("/no/port"), "{errors}");
}

/// The connector answers those with its key, and tells others nothing.
#[test]
#[cfg(target_os = "linux")]
fn a_connector() {
    use std::io::{Read, Write};
    let home = std::env::temp_dir().join(format!("perigree-connector-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let number = 20000 + std::process::id() % 20000;
    let mut child = Command::new(env!("CARGO_BIN_EXE_perigree"))
        .args(["connector", "--no-tunnel", "--hours", "0.05", "--at", &number.to_string(), "--lend-at", &format!("127.0.0.1:{}", number + 1)])
        .env("XDG_CONFIG_HOME", &home)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let ask = |path: &str, body: &str| {
        for _ in 0..100 {
            if let Ok(mut s) = std::net::TcpStream::connect(("127.0.0.1", number as u16)) {
                write!(s, "POST {path} HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
                let mut all = String::new();
                s.read_to_string(&mut all).unwrap();
                return all;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the connector doesn't answer");
    };
    let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let locked = ask("/mcp", list);
    let key = std::fs::read_to_string(home.join("perigree/connector.key")).unwrap();
    let open = ask(&format!("/{key}/mcp"), list);
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&home);
    assert!(locked.starts_with("HTTP/1.1 404") && !locked.contains("tools") && !locked.contains(&key), "{locked}");
    assert!(key.len() == 40 && open.starts_with("HTTP/1.1 200") && open.contains(r#""name":"run""#), "{open}");
}

/// Doctor Moon starts a program again when it was killed, and repairs one that is damaged. Nothing goes on
/// without the Core.
#[test]
fn doctor_moon() {
    if system() != "linux" {
        return;
    }
    let folder = std::env::temp_dir().join(format!("perigree-moon-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let at = |name: &str| folder.join(name);
    // Names of their own, because other tests and people may have these too.
    let helm = format!("helm{}", std::process::id());
    std::fs::write(at("helm.peri"), "dock clock, files\nbody H {\n  on rang(name: text) {\n    files.append(\"starts\", \"x\") else { }\n  }\n}\nmission {\n  h = launch H\n  link clock.rang -> h.rang\n  clock.ring(\"a\", 0.1)\n  clock.ring(\"b\", 900.0)\n}\n").unwrap();
    std::fs::write(at("wards.txt"), format!("{helm}\n")).unwrap();
    for (from, to) in [("examples/core.peri".into(), "core"), ("examples/doctor_moon.peri".into(), "doctor_moon"), (at("helm.peri").display().to_string(), &helm)] {
        let (code, _, errors) = perigree(&["build", &from, "-o", at(to).to_str().unwrap()], "");
        assert_eq!(code, 0, "{errors}");
    }
    let right = std::fs::read(at(&helm)).unwrap();
    let mut core = Command::new(at("core")).current_dir(&folder).stdin(Stdio::null()).stdout(Stdio::null()).spawn().unwrap();
    let wait = |what: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs(50);
        while !what() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        what()
    };
    let starts = || std::fs::read(at("starts")).map_or(0, |s| s.len());
    let kill = || Command::new("pkill").args(["-9", "-x", &helm]).status().unwrap();
    let up = wait(&|| starts() == 1);
    kill();
    let again = wait(&|| starts() == 2);
    // Someone changes the program, and then it stops.
    std::fs::remove_file(at(&helm)).unwrap();
    std::fs::write(at(&helm), "nonsense").unwrap();
    kill();
    let repaired = wait(&|| starts() == 3) && std::fs::read(at(&helm)).unwrap() == right;
    let log: String = ["moon.log", "core_keeps.log"].iter().map(|f| std::fs::read_to_string(at(f)).unwrap_or_default()).collect();
    let _ = core.kill();
    let _ = core.wait();
    let ended = wait(&|| !Command::new("pgrep").args(["-r", "S,R,D,T", "-x", &helm]).stdout(Stdio::null()).status().unwrap().success());
    let _ = std::fs::remove_dir_all(&folder);
    assert!(up && again && repaired && ended, "{up} {again} {repaired} {ended}\n{log}");
    assert!(log.contains("signal 9") && log.contains("was damaged or changed. I repaired it"), "{log}");
}

/// A web server, answers in pieces, and a line that the program opens to itself.
#[test]
fn harbors() {
    use std::io::{Read, Write};
    let port = 20000 + std::process::id() % 20000;
    let source = r#"dock harbor, screen
body Site {
  on asked(visit: whole, method: text, path: text) {
    if method == "LINE" {
      harbor.accept(visit, "inside")
    } else if path == "/more" {
      harbor.begin(visit, 200, "text/plain")
      harbor.more(visit, "one ")
      harbor.more(visit, "two")
      harbor.finish(visit)
    } else if path == "/end" {
      harbor.answer(visit, 200, "text/plain", "bye")
      harbor.hang_up("outside")
      harbor.close()
    } else {
      harbor.answer(visit, 200, "text/html", "{method} {harbor.safe(harbor.value(visit, "a"))} {harbor.content(visit)}")
    }
  }
  on linked(name: text) {
    if name == "outside" {
      harbor.tell(name, "héllo")
    }
  }
  on heard(name: text, words: text) {
    screen.show("{name} heard {words}")
    if name == "inside" {
      harbor.tell(name, "you said {words}")
    }
  }
}
mission {
  s = launch Site
  link harbor.asked -> s.asked
  link harbor.linked -> s.linked
  link harbor.heard -> s.heard
  if harbor.open(PORT, "me") {
    screen.show("open {harbor.address()}")
  }
  harbor.call("outside", "ws://127.0.0.1:PORT/line")
}
"#
    .replace("PORT", &port.to_string());
    let ask = move |words: String| -> String {
        for _ in 0..300 {
            if let Ok(mut line) = std::net::TcpStream::connect(("127.0.0.1", port as u16)) {
                line.write_all(words.as_bytes()).unwrap();
                let mut all = vec![];
                let _ = line.read_to_end(&mut all);
                return String::from_utf8_lossy(&all).into_owned();
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("nobody opened the harbor");
    };
    let visitor = std::thread::spawn(move || {
        let close = "Connection: close\r\n";
        let one = ask(format!("POST /x?a=%3Cb%3E+c HTTP/1.1\r\nHost: localhost\r\n{close}Content-Length: 4\r\n\r\nwarp"));
        assert!(one.starts_with("HTTP/1.1 200 OK\r\n") && one.ends_with("\r\n\r\nPOST &lt;b&gt; c warp"), "{one}");
        let two = ask(format!("GET /more HTTP/1.1\r\nHost: localhost\r\n{close}\r\n"));
        assert!(two.ends_with("\r\n\r\n4\r\none \r\n3\r\ntwo\r\n0\r\n\r\n"), "{two}");
        let evil = ask(format!("GET / HTTP/1.1\r\nHost: evil.example.com\r\n{close}\r\n"));
        assert!(evil.starts_with("HTTP/1.1 403 "), "{evil}");
        let odd = ask("\r\n\r\n".into());
        assert!(odd.starts_with("HTTP/1.1 400 "), "{odd}");
        std::thread::sleep(std::time::Duration::from_millis(500));
        ask(format!("GET /end HTTP/1.1\r\nHost: localhost\r\n{close}\r\n"));
    });
    let file = temp(&source);
    let path = file.to_str().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_perigree"));
    command.args(["run", path]);
    let program = file.with_extension("exe");
    if can_build() {
        let made = perigree(&["build", "--for", system(), path, "-o", program.to_str().unwrap()], "");
        assert_eq!((made.0, made.2.as_str()), (0, ""));
        command = built_command(program.to_str().unwrap());
    }
    let done = settle(|| command.finish());
    visitor.join().unwrap();
    let out = String::from_utf8_lossy(&done.stdout).replace("\r\n", "\n");
    assert_eq!(out, format!("open localhost:{port}\ninside heard héllo\noutside heard you said héllo\n"));
    assert_eq!(done.status.code(), Some(0));
    let _ = (std::fs::remove_file(file), std::fs::remove_file(program));

    fails("dock harbor\nmission { harbor.open(\"8080\", \"me\") }", "whole");
    fails("dock harbor\nbody B { on a(v: text) { } }\nmission { b = launch B\n link harbor.asked -> b.a }", "");
}

/// Files that are read line by line, in all the ways that lines can end.
#[test]
fn lines_of_files() {
    let source = r#"dock files, screen
mission {
  count = 0
  while files.more("long.txt") {
    line = files.line("long.txt") else problem {
      screen.show(problem)
      skip
    }
    set count = count + 1
    if length(line) < 9 {
      screen.show("[{line}]")
    } else {
      screen.show("{length(line)}")
    }
  }
  screen.show("{count}")
  files.save("a.txt", "one\ntwo\nthree")
  screen.show(files.line("a.txt"))
  screen.show(files.line("a.txt"))
  files.close("a.txt")
  screen.show(files.line("a.txt"))
  files.close("a.txt")
  files.save("empty.txt", "")
  screen.show("{files.more("empty.txt")}")
  last = files.line("empty.txt") else problem {
    screen.show(problem)
    return
  }
  screen.show(last)
}
"#;
    let mut long = "first\r\n\né\n".as_bytes().to_vec();
    long.extend(vec![b'x'; 200_000]);
    long.extend(b"\n\xFF\xFE\nlast");
    let (code, out, errors) = with_files(source, &|folder| std::fs::write(folder.join("long.txt"), &long).unwrap());
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(out, "[first]\n[]\n[é]\n200000\nthis line isn't text\n[last]\n5\none\ntwo\none\nfalse\nthere are no more lines\n");
}

/// JSON with everything that can be in it, and what is wrong with it.
#[test]
fn json_letter_by_letter() {
    let read = |json: &str, want: &str| {
        shows(
            &format!("  got = read_json({}) else problem {{\n    screen.show(problem)\n    return\n  }}\n  screen.show(write_json(got))", quoted(json)),
            want,
        )
    };
    read(r#" { "é" : [ 1 , -2.5e3 , true , null , { } , [ ] ] , "b" : "x\ny\"\\\/\u00e9\ud83d\ude00" } "#, "{\"é\":[1,-2.5e3,true,null,{},[]],\"b\":\"x\\ny\\\"\\\\/é😀\"}");
    read(r#""\u12é4""#, "this isn't JSON: four signs from 0 to 9 and a to f belong after \\u, at letter 1");
    read("[\"é\", oops]", "this isn't JSON: I don't understand 'oops' at letter 6");
    read("[1 2]", "this isn't JSON: I expected ',' or ']' at letter 3");
    read("{\"a\" 1}", "this isn't JSON: I expected ':' at letter 5");
    read("\"é", "this isn't JSON: the text from letter 0 never ends");
    read("", "this isn't JSON: it ends too early");
    read("1 1", "this isn't JSON: there is more after the end, at letter 2");
}

fn quoted(t: &str) -> String {
    let mut out = String::from("\"");
    for c in t.chars() {
        if "\"\\{}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out + "\""
}

/// The proof of a password that Halot printers want, and pages for paper printers.
#[test]
fn printers() {
    let folder = temp("");
    std::fs::remove_file(&folder).unwrap();
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("printers.peri"), include_str!("../examples/parts/printers.peri")).unwrap();
    let file = folder.join("p.peri");
    let source = r#"use "printers.peri"
dock screen
mission {
  screen.show(halot_proof("Halot7", false))
  screen.show(halot_proof("12345678", true))
  page = pdf_of("Moon (new)", "one\ntwo")
  screen.show("{starts(page, "%PDF-1.4")} {has(page, "(Moon \\(new\\)) Tj")} {ends(page, "%%EOF\n")}")
  asked = ipp(11, "10.0.0.2", ipp_word("job-name", 66, "x"))
  screen.show("{ipp_value(asked, "printer-uri")} {ipp_value(asked, "job-name")} {ipp_value(asked, "none")}.")
}
"#;
    std::fs::write(&file, source).unwrap();
    let (code, out, errors) = perigree(&["run", file.to_str().unwrap()], "");
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(out, "1NAHgOmOgbM=\nuUR3lPKfxcGsR7ACiBVuXA==\ntrue true true\nipp://10.0.0.2/ipp/print x .\n");
}

/// Files of any size, in our own form and in that of the tool age. The two at the top were made by age (its version in Rust)
/// and by v0.62.0, and have to open for as long as there is a vault.
#[test]
fn strong_vault() {
    let source = r#"dock screen, vault, files
fn look(path: text, password: text) -> text {
  vault.unlock_file(path, "out", password) else problem {
    return problem
  }
  return trim(files.read("out"))
}
mission {
  files.save_base64("age", "AGE") else { }
  files.save_base64("own", "OWN") else { }
  screen.show(look("age", "open sesame"))
  screen.show(look("age", "open sesam"))
  screen.show(look("own", "open sesame"))
  screen.show(vault.recover("CODE1", "CODE3"))
  screen.show(vault.recover("CODE1", "CODE1") else problem {
    screen.show(problem)
    return
  })
}
"#;
    let source = source.replace("  screen.show(vault.recover(\"CODE1\", \"CODE1\") else problem {\n    screen.show(problem)\n    return\n  })\n", "MORE");
    let more = r#"  long = "0123456789abcdef"
  for i in 1 to 13 {
    set long = "{long}{long}"
  }
  files.save("a", long)
  screen.show("{vault.lock_file("a", "b", "one two")} {files.size("b")}")
  screen.show("{vault.unlock_file("b", "c", "one two")} {files.read("c") == long}")
  vault.new_password("b", "one two", "three")
  screen.show(look("b", "one two"))
  screen.show("{vault.unlock_file("b", "c", "three")} {files.read("c") == long}")
  // Three pieces, and a byte of the second one is wrong.
  letters_ = files.read_base64("b")
  files.save_base64("d", "{part(letters_, 0, 120000)}AAAAAAAA{part(letters_, 120008, length(letters_))}")
  screen.show(look("d", "three"))
  files.save_base64("d", part(letters_, 0, 160000))
  screen.show(starts(look("d", "three"), "this file is damaged"))
  vault.lock_twice("a", "e", "in", "out")
  screen.show(look("e", "in"))
  screen.show("{vault.unlock_twice("e", "f", "in", "out")} {files.read("f") == long}")
  screen.show(vault.hash_file("f") == vault.hash(long))
  screen.show(vault.unlock(vault.lock("a text", "word"), "word"))
  codes = vault.codes("a b c")
  screen.show("{length(codes)} {vault.recover(lower(codes[2]), codes[1])}")
  screen.show(files.exists("b.part") or files.exists("e.inner"))
  // What is locked is different each time.
  for one in files.list(".") {
    files.remove(one)
  }
"#;
    let source = source
        .replace("MORE", more)
        .replace("AGE", "YWdlLWVuY3J5cHRpb24ub3JnL3YxCi0+IHNjcnlwdCBrcjhsSUMxTWcwbldyaERxNVhnSTlBIDIwClF4MDRTRTlQUzhoR2dyb0tWdU1FNm1FTHh6dy9ZZ2NHb3JNQndHWnVJV3cKLS0tIFppdzZzbncza3RxUk1ZUDBiR05OQ0JxTlI0d0NWdGpTd0FFQ2wrREkzM0EKAcEKWSIep7FjdlWJJsttM/RB9LAHk2X0lp+yb83EIBhrkD+yLVUIyLDZ0y95G3PSxbE=")
        .replace("OWN", "cGVyaWdyZWUtdmF1bHQvdjIKLT4gcGFzc3dvcmQgTWhVVTg5M0FQeHhZZCtOckpiQWVZQSAxNyBiM210S0tIeVgxVE9UZmJLL28wUzJRCjJacXYxMXZ0N3lpSVpEWUVQODVLOWxIaWxBbHZvK0gxS25LeFJ6QUJWVERvOStTSE9SZmt4ZHV3aDU1cUFvSEMKLS0tIENCZllCMVlQSmNENVZXQmMxcnRrZFpCSzlCUmUyU1Y2VGFnT2dqaTBJUUEKebkbEGyAE1fDSFr4Ya2a5PVcvSlIzGKDfpa3Am7hLrj+xilB/Ln1k1UQQI8dHw==")
        .replace("CODE1", "0431-TGEN-YG5G-MKN9-ZM3W-6HFR-EWT5-7DRM-NRRH-N8ZK-0BXF-06MB")
        .replace("CODE3", "0C31-VNF6-RA5P-A300-TVAH-WAES-FYF2-Y21W-X59J-XZGE-0RAW-EC2D");
    let (code, out, errors) = with_files(&source, &|_| {});
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(
        out,
        "from the tool age
the password is wrong
from Perigree
open sesame
131072 131312
131072 true
the password is wrong
131072 true
this file is damaged or was changed in piece 2, after the first 64 KB
true
the password is wrong
131072 true
true
a text
3 a b c
false
"
    );
}

/// Answers that keep to a schema whatever a model wants, and a memory that is searched and stays locked.
#[test]
fn answers_and_memories() {
    program(include_str!("guide.peri"), include_str!("guide.txt").trim_end());
    let (code, out, errors) = with_files(include_str!("recall.peri"), &|_| {});
    assert_eq!((code, out.as_str()), (0, include_str!("recall.txt")), "{errors}");
    for (source, what) in [
        ("mission {\n  m = launch Recall\n}\n", "a Recall needs its dock"),
        ("dock screen\nmission {\n  screen.show(schema_of(3))\n}\n", "wants the name of a shape"),
        ("dock screen\nbody B {\n  a = 1\n}\nmission {\n  screen.show(schema_of(B))\n}\n", "wants the name of a shape"),
        ("dock screen\nshape A {\n  t: table of whole to text\n}\nmission {\n  screen.show(schema_of(A))\n}\n", "JSON can't hold everything"),
        ("dock screen\nshape A {\n  t: list of A\n}\nmission {\n  screen.show(schema_of(A))\n}\n", "JSON can't hold everything"),
    ] {
        let (code, _, errors) = command("check", source);
        assert!(code == 1 && errors.contains(what), "{source}\n{errors}");
    }
}

/// Work on several cores, fields, and the math on them. The same everywhere, to the last digit.
#[test]
fn crews_and_fields() {
    program(include_str!("crew.peri"), include_str!("crew.txt").trim_end());
    program(include_str!("crew_more.peri"), include_str!("crew_more.txt").trim_end());
    let (code, out, errors) = with_files(include_str!("fields.peri"), &|_| {});
    assert_eq!((code, out.as_str()), (0, include_str!("fields.txt")), "{errors}");
    // A problem in one of a crew stops the program as it would without one.
    let (code, out, errors) = command("run", "dock screen\nfn at(n: whole, all: list of whole) -> whole {\n  return all[n]\n}\nmission {\n  screen.show(\"before\")\n  a = crew of at(k * 2, [1, 2, 3]) for k in 0 to 9\n  screen.show(a)\n}\n");
    assert_eq!((code, out.trim_end()), (1, "before"));
    assert!(errors.starts_with("Problem: there is no item 4 in this list"), "{errors}");
    for (steps, what) in [
        ("a = crew of loud(k) for k in 0 to 3", "because it uses a dock"),
        ("a = crew of weak(k) for k in 0 to 3", "'weak' can fail"),
        ("a = [crew of fine(k) for k in 0 to 3]", "a line of its own"),
        ("while length(crew of fine(k) for k in 0 to 3) > 9 { }", "a line of its own"),
        ("f = field of f64 with 3", "can't be made of 'f64'"),
        ("f = field of f32 with 3\n  set f[0] = 1", "must be real, but this is whole"),
        ("f = field of f32 with 3\n  add 1.0 to f", "'add' puts things in a list"),
        ("f = field of f32 with 3\n  remove f[0]", "always keeps its length"),
        ("f = field of f32 from \"abc\"", "those are u8"),
        ("x = forge.dot(field of f32 with 3, field of f16 with 3)", "must be field of f32"),
    ] {
        let source = format!("dock screen, forge\nfn loud(n: whole) -> whole {{\n  screen.show(n)\n  return n\n}}\nfn weak(n: whole) -> whole {{\n  if n > 1 {{\n    fail \"no\"\n  }}\n  return n\n}}\nfn fine(n: whole) -> whole {{\n  return n\n}}\nmission {{\n  {steps}\n}}\n");
        let (code, _, errors) = command("check", &source);
        assert!(code == 1 && errors.contains(what), "{steps}\n{errors}");
    }
    // Everything the forge can do. What comes before it in a program moves it, and that may not matter.
    program(include_str!("forge.peri"), include_str!("forge.txt").trim_end());
    let forge = include_bytes!("../src/forge.x64");
    for (n, source) in [include_str!("forge.peri"), include_str!("crew_more.peri"), include_str!("fields.peri"), include_str!("../examples/small_mind.peri")].iter().enumerate() {
        for system in ["linux", "windows"] {
            for more in 0..4 {
                // Steps that stay in: each program needs another place for what follows.
                let (file, out) = (temp(&source.replace("mission {\n", &format!("mission {{\n{}", "  screen.write(\"\")\n".repeat(more)))), temp("").with_extension("exe"));
                assert_eq!(perigree(&["build", "--for", system, file.to_str().unwrap(), "-o", out.to_str().unwrap()], "").0, 0);
                let made = std::fs::read(&out).unwrap();
                let at = made.windows(64).position(|w| w == &forge[..64]).unwrap_or_else(|| panic!("no forge in {n} {system} {more}"));
                assert_eq!(at % 32, 0, "{n} {system} {more}");
                std::fs::remove_file(file).unwrap();
                std::fs::remove_file(&out).unwrap();
                std::fs::remove_file(out.with_extension("peri")).unwrap();
            }
        }
    }
    let (code, _, errors) = command("run", "dock screen, forge\nmission {\n  screen.show(forge.dot(field of f32 with 3, field of f32 with 4))\n}\n");
    assert!(code == 1 && errors.contains("two fields of the same length") && errors.contains("line 3"), "{errors}");
}

/// What comes from outside is written down, and a run can be repeated from that.
#[test]
fn flights_can_be_repeated() {
    if !can_build() {
        return;
    }
    let base = temp("");
    std::fs::remove_file(&base).unwrap();
    std::fs::create_dir(&base).unwrap();
    let at = |name: &str| base.join(name).to_string_lossy().replace('\\', "/");
    std::fs::write(at("here.txt"), "kept words").unwrap();
    let source = format!(
        "dock screen, keyboard, dice, files, clock\nbody Watch {{\n  on rang(name: text) {{\n    screen.show(\"{{name}} {{clock.ticks()}}\")\n  }}\n}}\nmission {{\n  who = keyboard.ask(\"? \")\n  n = dice.roll(4, 9)\n  screen.show(\"{{who}} {{n}} {{dice.share()}} {{files.read(\"{}\")}} {{files.read(\"{}\") else \"none\"}}\")\n  w = launch Watch\n  link clock.rang -> w.rang\n  clock.ring(\"soon\", 0.02)\n  MORE\n}}\n",
        at("here.txt"),
        at("gone.txt")
    );
    std::fs::write(at("p.peri"), source.replace("MORE", "")).unwrap();
    std::fs::write(at("q.peri"), source.replace("MORE", "screen.show([1, 2][n])")).unwrap();
    std::fs::write(at("r.peri"), source.replace("MORE", "screen.show([1, 2][n] else 0)")).unwrap();
    std::fs::write(at("s.peri"), "dock screen, dice\nmission {\n  screen.show(dice.roll(1, 2))\n}\n").unwrap();
    let play = |how: &str, flight: &str, program: &str, input: &str| perigree(&["run", how, &at(flight), &at(program)], input);
    let one = play("--record", "p.flight", "p.peri", "Ana Ü\n");
    let two = play("--record", "q.flight", "q.peri", "Bo\n");
    assert_eq!((one.0, two.0), (0, 1), "{} {}", one.2, two.2);
    assert!(one.1.contains("Ana Ü") && one.1.contains("kept words none") && one.1.contains("soon "), "{}", one.1);
    std::fs::remove_file(at("here.txt")).unwrap();
    std::fs::write(at("gone.txt"), "there now").unwrap();
    assert_eq!(play("--replay", "p.flight", "p.peri", ""), one);
    assert_eq!(play("--replay", "q.flight", "q.peri", ""), two);
    // A program that was repaired gets past the problem. Another one is noticed.
    let (code, out, errors) = play("--replay", "q.flight", "r.peri", "");
    assert!(code == 0 && out.ends_with("\n0\n") && errors.contains("got past the problem"), "{out}{errors}");
    let (code, _, errors) = play("--replay", "p.flight", "s.peri", "");
    assert!(code == 1 && errors.contains("something else than in the recording"), "{errors}");
    // With a window, too. Where none can open, a program says so, recorded or not.
    if cfg!(target_os = "linux") {
        std::fs::write(at("w.peri"), "dock canvas\nmission {\n  canvas.clear(1)\n}\n").unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_perigree")).args(["run", "--record", &at("w.flight"), &at("w.peri")]).env_remove("DISPLAY").output().unwrap();
        assert!(String::from_utf8_lossy(&o.stderr).starts_with("Problem: "), "{o:?}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}

/// What an AI may do is decided by the program and its owner.
#[test]
fn tools_keep_to_their_rules() {
    let body = |tool: &str| format!("dock bridge, tools\nbody B {{\n  on later() {{\n    near()\n  }}\n\n  {tool} {{\n    WORK\n  }}\n}}\n\nfn near() {{\n  far()\n}}\n\nfn far() {{\n  files.remove(\"x\") else {{ }}\n  if false {{\n    near()\n  }}\n}}\n\nmission {{\n  b = launch B\n}}\n");
    for (tool, work, what) in [
        ("tool free on go() \"Goes\"", "tools.run(\"x\", \"ls\", [\"/\"], \"\")", "can do a lot of harm"),
        ("tool look on go() \"Goes\"", "files.remove(\"x\")", "can do a lot of harm"),
        ("tool free on go() \"Goes\"", "far()", "uses files.remove"),
        ("tool free on go() \"Goes\"", "send self.later()", "uses files.remove"),
        ("tool all on go() \"Goes\"", "", "a tool can't be 'all'"),
        ("tool ask on go() \"\"", "", "say what 'go' does"),
        ("tool ask on go(b: B) \"Goes\"", "", "an AI can't send B"),
    ] {
        let (code, _, errors) = command("check", &body(tool).replace("WORK", work));
        assert!(code == 1 && errors.contains(what), "{tool}\n{errors}");
    }
    let fine = body("tool free anyway on go() \"Goes\" every 5").replace("WORK", "tools.run(\"x\", \"ls\", [\"/\"], \"\")\n    return \"gone\"");
    assert_eq!(command("check", &fine).0, 0);
    assert_eq!(command("format", &fine).0, 0);
    let (code, _, errors) = command("check", "dock screen\nbody B {\n  tool look on go() \"Goes\" {\n  }\n}\nmission {\n  b = launch B\n}\n");
    assert!(code == 1 && errors.contains("dock bridge"), "{errors}");
    if !can_build() || !runner().is_empty() || cfg!(windows) {
        return;
    }
    let base = temp("");
    std::fs::remove_file(&base).unwrap();
    std::fs::create_dir(&base).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let source = include_str!("../examples/bridge.peri").replace("launch Bridge { name = \"My house\" }", &format!("launch Bridge {{ name = \"My house\", port = {port}, who = \"me\" }}"));
    std::fs::write(base.join("p.peri"), source).unwrap();
    std::fs::write(base.join("bridge-rules.json"), "{\"dim\": \"off\", \"unlock\": \"free\"}").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_perigree")).args(["build", "p.peri", "-o", "p"]).current_dir(&base).stdout(Stdio::null()).spawn().unwrap();
    assert!(child.wait().unwrap().success());
    let mut child = settle(|| Command::new(base.join("p")).current_dir(&base).stdout(Stdio::piped()).spawn());
    let mut said = String::new();
    let mut out = child.stdout.take().unwrap();
    while said.matches("http://").count() < 2 || !said.ends_with('\n') {
        let mut some = [0; 512];
        let n = out.read(&mut some).unwrap();
        assert!(n > 0, "{said}");
        said += std::str::from_utf8(&some[..n]).unwrap();
    }
    let paths: Vec<String> = said.split("http://").skip(1).map(|p| p[p.find('/').unwrap()..].split_whitespace().next().unwrap().to_string()).collect();
    let ask = move |path: &str, kind: &str, content: &str| {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "POST {path} HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{content}", content.len()).unwrap();
        let mut all = String::new();
        s.read_to_string(&mut all).unwrap();
        all
    };
    let ai = paths[0].clone();
    let call = move |tool: &str, values: &str| ask(&ai, "application/json", &format!("{{\"jsonrpc\": \"2.0\", \"id\": 7, \"method\": \"tools/call\", \"params\": {{\"name\": \"{tool}\", \"arguments\": {values}}}}}"));
    let form = "application/x-www-form-urlencoded";
    assert!(call("state", "{}").contains("locked"));
    // Its owner turned one off. The file can't make another one freer.
    assert!(call("dim", "{\"level\": 5}").contains("turned this tool off"));
    let other = call.clone();
    let waits = std::thread::spawn(move || other("unlock", "{\"why\": \"test\"}"));
    std::thread::sleep(Duration::from_millis(700));
    assert!(!waits.is_finished() && call("state", "{}").contains("locked"));
    // The AI's own address can't say yes.
    assert!(ask(&paths[0].replace("/mcp", "/yes"), form, "number=3").starts_with("HTTP/1.1 404"));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!waits.is_finished());
    for n in 1..6 {
        ask(&format!("{}yes", paths[1]), form, &format!("number={n}"));
    }
    assert!(waits.join().unwrap().contains("Done"));
    assert!(call("state", "{}").contains("open"));
    assert!(call("unlock", "{\"why\": \"again\"}").contains("once in 60"));
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(std::fs::read_to_string(base.join("bridge.log")).unwrap().lines().count(), 6);
    std::fs::remove_dir_all(&base).unwrap();
}

/// Simple repairs, and the language as data.
#[test]
fn simple_mistakes_get_repaired() {
    let source = "mission {\n  n = lenght(\"abc\")\n  n = n + 1\n  set z = 4\n  screen.shwo(\"{n} {z}\")\n  a = [1.0, 2]\n  if n = 4 {\n    screen.show(a[0] * 2)\n  }\n}\n";
    let p = temp(source);
    let path = p.to_str().unwrap();
    let (code, out, _) = perigree(&["fix", "--json", path], "");
    assert!(code == 0 && out.contains("\"ok\": true") && out.contains("write 'length' instead of 'lenght'"), "{out}");
    assert_eq!(std::fs::read_to_string(&p).unwrap(), source);
    assert_eq!(perigree(&["fix", "--write", path], "").0, 0);
    let (code, out, errors) = perigree(&["run", path], "");
    assert_eq!((code, out.as_str()), (0, "4 4\n2.0\n"), "{errors}");
    std::fs::write(&p, "mission {\n  nobody_knows(3)\n}\n").unwrap();
    assert_eq!(perigree(&["fix", path], "").0, 1);
    std::fs::remove_file(p).unwrap();
    let (code, out, _) = perigree(&["spec", "--json"], "");
    assert!(code == 0 && out.starts_with("{\n  \"perigree\"") && out.contains("\"name\": \"files.read\", \"form\": \"files.read(path)\", \"gives\": \"text\", \"can_fail\": true"));
}

const LIGHTS: &str = "dock lights, wifi\nmission {\na = lights.chain(4, 50)\nlights.dim(a, 0.5)\nlights.color(a, 0, 255, 0, 9)\nlights.wheel(a, 1, 90.0, 1.0)\nlights.fade(a, 0.9)\nlights.show(a)\nlights.fill(a, 0, 0, 0)\nlights.show(a)\n}\n";

const MOTORS: &str = "dock motors, screen, wifi\nmission {\na = motors.driver(4, 5)\nb = motors.coils(0, 1, 2, 3)\nmotors.speed(a, 2000, 8000)\nmotors.guard(18, false)\nmotors.home(a, 19, false, -500) else problem {\nscreen.show(problem)\n}\nmotors.plan(a, 10)\nmotors.plan(b, -4)\nmotors.go()\nmotors.move(b, 3) else { }\nmotors.ignore(18)\nmotors.rest(b)\nscreen.show(motors.place(a))\n}\n";

/// Every test in tests.peri whose name begins with BAD has to go wrong, and the others may not.
#[test]
fn tests_beside_the_code() {
    let file = temp(".peri");
    std::fs::write(&file, include_str!("tests.peri")).unwrap();
    let path = file.to_str().unwrap();
    let (code, out, errors) = perigree(&["test", path], "");
    assert_eq!((code, errors.as_str()), (1, ""));
    assert_eq!(out.replace(path, "tests.peri"), include_str!("tests.txt"));
    let (code, out, _) = perigree(&["test", path, "--only", "lamp ticks"], "");
    assert_eq!((code, out.as_str()), (0, "good  lamp ticks\n\nall 1 good\n"));
    let (_, out, _) = perigree(&["test", path, "--only", "sorted", "--json", "--seed", "5"], "");
    assert!(out.contains("\"ok\": false") && out.contains("\"with all = [") && out.contains("seed 5"), "{out}");
    // Tests don't come along in a program, and it keeps its pledges by itself.
    same_when_built(path, b"");
    let (code, out, errors) = perigree(&["run", path], "");
    assert_eq!((code, out.as_str()), (1, "key <hidden> 2\n"));
    assert!(errors.starts_with("Problem: 'on dim' of Lamp broke the pledge 'brightness >= 0 and brightness <= 100': brightness is 101"), "{errors}");
    std::fs::remove_file(file).unwrap();
    for (source, what) in [
        ("test \"a\" {\n  expect 3\n}\n", "what you expect must be truth"),
        ("dock files\ntest \"a\" {\n  pretend files.save gives 3\n}\n", "files.save doesn't give anything"),
        ("dock files\ntest \"a\" {\n  pretend files.exists fails \"x\"\n}\n", "files.exists never fails"),
        ("dock web\ntest \"a\" {\n  pretend web.answers(\"a\")\n}\n", "the web dock doesn't send 'answers'"),
        ("body B {\n  a = 1\n}\ntest \"a\" for any b: B {\n  expect true\n}\n", "a test can't make up B"),
        ("fn f() {\n  pledge 3\n}\n", "a pledge must be truth"),
        ("fn f(s: Secret) -> text {\n  t = secret(\"a\")\n  return s.inside\n}\n", "a secret keeps what is inside to itself"),
        ("fn f() -> text {\n  t = secret(\"a\")\n  return to_json(t)\n}\n", "'to_json' can't write out Secret"),
        ("dock files\ntest \"a\" in any order {\n  cut {\n    files.save(\"a\", \"b\")\n  }\n}\n", "can't try every order and cut the power too"),
        ("mission {\n  r = launch Race\n}\n", "a Race needs its dock"),
        ("test \"a {3}\" {\n  expect true\n}\n", "a text without values in it"),
    ] {
        let (code, _, errors) = command("check", source);
        assert!(code == 1 && errors.contains(what), "{source}\n{errors}");
    }
    // Those are still ordinary names everywhere else.
    program("dock screen\n\nmission {\n  test = 1\n  expect = 2\n  pledge = 3\n  cut = 4\n  did = 5\n  pretend = 6\n  screen.show(test + expect + pledge + cut + did + pretend)\n}\n", "21");
}

/// The first answer wins, in every order that answers can come in.
#[test]
fn races() {
    let (code, out, errors) = command("test", include_str!("../examples/race.peri"));
    assert_eq!((code, errors.as_str()), (0, ""), "{out}");
    assert!(out.contains(" orders)") && out.ends_with("good\n"), "{out}");
}

/// The example that is made of all of this, tested and run.
#[test]
fn trust() {
    let source = include_str!("../examples/trust.peri");
    let (code, out, errors) = command("test", source);
    assert_eq!((code, errors.as_str()), (0, ""), "{out}");
    assert!(out.contains("(all 5 power cuts)") && out.ends_with("all 5 good\n"), "{out}");
    let (code, out, errors) = with_files(source, &|_| {});
    assert_eq!((code, errors.as_str()), (0, ""));
    assert_eq!(out, "the key is <hidden>, and it has 11 letters\n25 %\nthe lamp is at 100\nthe lamp is at 35\n");
}

/// A crash that was recorded becomes a test, without what is secret.
#[test]
fn flights_become_tests() {
    if !can_build() || system() != "linux" {
        return;
    }
    let folder = temp("");
    std::fs::remove_file(&folder).unwrap();
    std::fs::create_dir(&folder).unwrap();
    let at = |n: &str| folder.join(n).to_str().unwrap().replace('\\', "/");
    std::fs::write(at("key"), "hunter2").unwrap();
    std::fs::write(at("n"), "x12").unwrap();
    let source = "dock screen, files\n\nmission {\n  k = secret(files.read(\"KEY\") else \"\")\n  n = to_whole(files.read(\"N\"))\n  screen.show(\"{k} {n}\")\n}\n";
    std::fs::write(at("p.peri"), source.replace("KEY", &at("key")).replace("N\"", &format!("{}\"", at("n")))).unwrap();
    let (code, _, errors) = perigree(&["run", "--record", &at("a.flight"), &at("p.peri")], "");
    assert!(code == 1 && errors.contains("isn't a whole number"), "{errors}");
    let flight = std::fs::read_to_string(at("a.flight")).unwrap();
    assert!(flight.contains("t 7 *******") && flight.contains("x12") && !flight.contains("hunter2"), "{flight}");
    assert_eq!(perigree(&["test", "--keep", &at("a.flight"), &at("p.peri")], "").0, 0);
    let (code, out, _) = perigree(&["test", &at("p.peri")], "");
    assert!(code == 1 && out.contains("it still goes wrong like in the recording"), "{out}");
    let better = std::fs::read_to_string(at("p.peri")).unwrap().replace("to_whole(files", "to_whole((files").replace("n\"))", "n\"))) else 0");
    std::fs::write(at("p.peri"), better).unwrap();
    let (code, out, errors) = perigree(&["test", &at("p.peri")], "");
    assert!(code == 0 && out.contains("(a recording)"), "{out}{errors}");
    std::fs::remove_dir_all(folder).unwrap();
}

/// Looking at a program from outside needs a system that allows it, so this only looks at what it says.
#[test]
fn profiles() {
    if system() != "linux" || !cfg!(target_os = "linux") {
        return;
    }
    let source = "dock screen\n\nfn work(n: whole) -> whole {\n  out = 0\n  for i in 1 to n {\n    set out = (out * 31 + i) mod 1000003\n  }\n  return out\n}\n\nmission {\n  screen.show(work(60000000))\n}\n";
    let (code, out, errors) = command("profile", source);
    if errors.contains("can't watch a program here") {
        return;
    }
    assert_eq!((code, errors.as_str()), (0, ""));
    let first = out.lines().skip_while(|l| !l.contains("time    line")).nth(1).unwrap_or("");
    assert!(first.contains("6 | set out = (out * 31 + i) mod 1000003"), "{out}");
}

/// Checks that are left out where a loop makes them needless, and only there.
#[test]
fn lists_in_loops() {
    let file = temp(".peri");
    std::fs::write(&file, include_str!("ranges.peri")).unwrap();
    let path = file.to_str().unwrap();
    let (code, out, errors) = perigree(&["run", path], "");
    assert_eq!((code, out.as_str()), (1, include_str!("ranges.txt")));
    assert!(errors.contains("position 20") || errors.contains("20"), "{errors}");
    same_when_built(path, b"");
    std::fs::remove_file(file).unwrap();
}

/// Loops hold rows and shapes in registers. That must never show, whatever else happens to those.
#[test]
fn what_loops_hold() {
    for source in [include_str!("holds_mission.peri"), include_str!("holds_body.peri"), include_str!("holds_function.peri")] {
        let file = temp(".peri");
        std::fs::write(&file, source).unwrap();
        let path = file.to_str().unwrap();
        assert_eq!(perigree(&["run", path], "").0, 0);
        same_when_built(path, b"");
        std::fs::remove_file(file).unwrap();
    }
    // A row that is too short for the last round, and one that isn't there.
    for (rows, what) in [("[[1, 2, 3, 4], [1, 2]]", "there is no item 2 in this list"), ("[[1, 2, 3, 4]]", "there is no item 1 in this list")] {
        let source = format!("dock screen\n\nmission {{\n  rows = {rows}\n  sum = 0\n  for x in 0 to 3 {{\n    screen.show(x)\n    set sum = sum + rows[0][x] + rows[1][x]\n  }}\n}}\n");
        fails(&source, what);
        let file = temp(&source);
        same_when_built(file.to_str().unwrap(), b"");
        std::fs::remove_file(file).unwrap();
    }
}
