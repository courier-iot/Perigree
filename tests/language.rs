//! Runs the real perigee command on small programs.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

fn perigee(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_perigee"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let o = child.wait_with_output().unwrap();
    let s = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (o.status.code().unwrap_or(-1), s(o.stdout), s(o.stderr))
}

fn temp(source: &str) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let p = std::env::temp_dir().join(format!("perigee-{}-{n}.peri", std::process::id()));
    std::fs::write(&p, source).unwrap();
    p
}

fn command(cmd: &str, source: &str) -> (i32, String, String) {
    let p = temp(source);
    let r = perigee(&[cmd, p.to_str().unwrap()], "");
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
    let before = perigee(&["core", path], "").1;
    assert_eq!(perigee(&["format", path], "").0, 0);
    let after = perigee(&["core", path], "").1;
    let check = perigee(&["format", "--check", path], "");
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
    perigee(&["format", p.to_str().unwrap()], "");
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
    ] {
        let path = dir.join(format!("{name}.peri"));
        let path = path.to_str().unwrap();
        assert_eq!(perigee(&["format", "--check", path], "").0, 0, "{name} isn't tidy");
        let (code, out, errors) = perigee(&["run", path], input);
        assert_eq!(code, 0, "{name}: {errors}");
        assert_eq!(out.lines().last(), Some(want), "{name}");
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
    step_fails("orbit {\n}", "planned for v0.2.0");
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

/// Damaged programs must give an error, never a crash.
#[test]
fn broken_code_never_crashes() {
    let source = include_str!("../examples/probe.peri");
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
