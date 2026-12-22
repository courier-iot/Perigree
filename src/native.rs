//! Turns Core into machine code for 64-bit Linux and Windows. The instructions
//! have neutral names here; asm.rs knows their form on each kind of chip.
//!
//! How compiled code works:
//! - Every value is 8 bytes: a number, or the address of a text, list, shape or body.
//! - Those four count their uses and are freed when nothing uses them. Changing
//!   a list or shape that has other uses copies it first.
//! - Results arrive in VALUE. Values passed to a function are pushed in order and
//!   belong to that function. In a body's code SELF is the body. Busy number
//!   variables live in KEPT1 to KEPT3 (ARM has more), and in SELF elsewhere.
//!   Every function puts those registers back before it returns.
//! - runtime.peri supplies the rest, with linux.peri or windows.peri, and is
//!   compiled along with the program.

use crate::ast::BinOp;
use crate::check::{check_runtime, phone_result, DOCK_SIGNALS, GIVES_REASON};
use crate::core::*;
use crate::error::{err_hint, err, location, Error, Pos, Res};
use crate::inline::{improve, only_used};
use crate::parser::parse;
use crate::run::bad_roll;
use crate::asm::*;
use std::collections::HashMap;

const RUNTIME: &str = include_str!("runtime.peri");

/// What a program without portals has instead of portal.peri.
const NO_PORTAL: &str = "fn pt_look() -> truth {\n  return false\n}\nfn pt_any() -> truth {\n  return false\n}\nfn pt_near(q: whole, kind: whole, p: whole, count: whole) { }\nfn pt_gone(q: whole) { }\n";

/// What computers have instead of deck.peri, when there is no music.
const QUIET: &str = "fn mu_feed() { }\nfn mu_stay() -> truth {\n  return false\n}\nfn mu_ahead(samples: whole) { }\nfn mu_fading() -> whole {\n  return -1\n}\nfn mu_fade() { }\nfn mu_heard() -> truth {\n  return false\n}\nfn mu_check() -> truth {\n  return false\n}\nfn mu_watched() -> truth {\n  return false\n}\nfn mu_allowed() -> truth {\n  return false\n}\nfn mu_background(yes: truth) { }\nfn mu_label(title: whole, artist: whole) { }\n";

/// The kind of computer a program is for.
#[derive(Clone, Copy, PartialEq)]
pub enum System {
    Linux,
    LinuxArm,
    Windows,
    Android,
}

impl System {
    /// The kind of computer this is, or the nearest we can build for.
    pub fn here() -> System {
        if cfg!(windows) {
            System::Windows
        } else if cfg!(target_arch = "aarch64") {
            System::LinuxArm
        } else {
            System::Linux
        }
    }

    pub fn chip(self) -> Chip {
        if matches!(self, System::LinuxArm | System::Android) { Chip::Arm64 } else { Chip::X64 }
    }

    pub fn describe(self) -> &'static str {
        match self {
            System::Linux => "64-bit Linux",
            System::LinuxArm => "64-bit ARM Linux",
            System::Windows => "64-bit Windows",
            System::Android => "64-bit Android phones",
        }
    }
}
/// Globals, the output and input buffers, then more globals for apps and
/// windows; see runtime.peri and canvas.peri.
const GLOBAL_BYTES: usize = 256 * 8 + 2 * 65536 + 512 * 8;
/// The first global that holds links from docks; see canvas.peri.
const DOCK_LINKS: usize = 16640 + 200;
const STACK_BYTES: i64 = 512 << 20;
/// The sizes of the fixed parts of a list and a body.
const LIST: i32 = 24;
const BODY: i32 = 56;

/// What goes with a program that has a window or makes sounds.
#[derive(Default)]
pub struct Extras {
    /// What the window's title says.
    pub title: String,
    /// Names and contents of files packed in. Android apps have them elsewhere.
    pub files: Vec<(String, Vec<u8>)>,
    /// For a preview inside another app: the folder that it has to stay in.
    pub fence: Option<String>,
}

/// `shown` is the file name and source to use in messages about problems.
/// Without it, nothing from the source goes in except what the program needs.
pub fn build(program: &Program, system: System, shown: Option<(&str, &str)>, extras: &Extras) -> Vec<u8> {
    let program = &improve(&only_used(program));
    let made = attempt(program, system, shown, extras, false).or_else(|| attempt(program, system, shown, extras, true));
    made.expect("far jumps always reach")
}

fn attempt(
    program: &Program,
    system: System,
    shown: Option<(&str, &str)>,
    extras: &Extras,
    far: bool,
) -> Option<Vec<u8>> {
    let mut g = Gen {
        font: 0,
        packed: 0,
        fence: 0,
        title: 0,
        system,
        p: program,
        shown,
        a: Asm::new(system.chip(), far),
        names: HashMap::new(),
        texts: HashMap::new(),
        types: vec![],
        visible: vec![],
        tools: vec![],
        tell: false,
        on_screen: vec![],
        extra: String::new(),
        body: None,
        slots: vec![],
        places: vec![],
        in_frame: 0,
        hidden: 0,
        drops: vec![],
        open: vec![],
        done: 0,
        stubs: vec![],
        in_runtime: false,
    };
    // Windows, touch, pictures and sounds. An app always has a screen of its own.
    let rich = system == System::Android || program.native;
    // Songs take a lot of code, which most programs don't need.
    let music = system != System::Android && (program.phone.contains(&"music") || program.phone.contains(&"fx")) || program.uses.contains("mu_save_wav");
    if rich {
        g.a.data.extend(include_bytes!("font.bin"));
        g.title = g.text(&extras.title);
        if system != System::Android {
            // The letters' license has to come along. In apps it is a file.
            g.a.data.extend(include_bytes!("../font/OFL.txt"));
            // So does the one of libopus, which the Opus part follows.
            if music {
                g.a.data.extend(include_bytes!("../licenses/libopus.txt"));
            }
        }
        g.packed = g.pack_files(if system == System::Android && extras.fence.is_none() { &[] } else { &extras.files });
    }
    g.fence = g.text(extras.fence.as_deref().unwrap_or_default());
    let start = g.start();
    for (i, f) in program.fns.iter().enumerate() {
        g.routine(&format!("fn {i}"), f, None);
    }
    for (b, body) in program.bodies.iter().enumerate() {
        for (h, r) in body.handlers.iter().enumerate() {
            g.routine(&format!("on {b} {h}"), r, Some(b));
            g.deliverer(b, h, r);
        }
    }
    g.routine("mission", &program.mission, None);
    for b in 0..program.bodies.len() {
        g.body_helpers(b);
    }
    if rich {
        for (n, (_, _, params)) in DOCK_SIGNALS.iter().enumerate() {
            g.emitter(&format!("cv_emit{n}"), params, false);
        }
    }
    g.type_helpers();

    let linux = include_str!("linux.peri");
    let mut os = match system {
        System::Linux | System::LinuxArm => vec![linux, include_str!("terminal.peri")],
        System::Windows => vec![include_str!("windows.peri")],
        System::Android => vec![linux, include_str!("android.peri"), include_str!("services.peri"), include_str!("fetch.peri"), include_str!("background.peri"), include_str!("child.peri"), include_str!("keyboard.peri"), include_str!("photos.peri"), include_str!("camera.peri"), include_str!("fx.peri")],
    };
    if rich {
        os.extend([include_str!("canvas.peri"), include_str!("pictures.peri"), include_str!("sounds.peri"), include_str!("web.peri"), include_str!("moments.peri"), include_str!("tools.peri"), include_str!("png.peri"), include_str!("zip.peri"), include_str!("vault.peri"), include_str!("near.peri"), include_str!("qr.peri")]);
        if music {
            os.extend([include_str!("tunes.peri"), include_str!("ogg.peri"), include_str!("opus.peri")]);
        }
    }
    if rich {
        if program.phone.contains(&"portal") {
            os.push(include_str!("portal.peri"));
            os.extend(match system {
                System::Windows => vec![include_str!("portal32.peri")],
                System::Android => vec![include_str!("wall.peri"), "fn os_app() -> truth {\n  return true\n}\n"],
                _ => vec![include_str!("wall.peri"), "fn os_app() -> truth {\n  return false\n}\n"],
            });
        } else {
            os.push(NO_PORTAL);
        }
        os.push(if system == System::Windows { include_str!("winsock.peri") } else { include_str!("net.peri") });
    }
    if rich && system != System::Android {
        os.extend([include_str!("window.peri"), include_str!("curl.peri"), include_str!("jpeg.peri")]);
        os.extend(if music { [include_str!("deck.peri"), include_str!("station.peri"), include_str!("songs.peri")] } else { [QUIET, "", ""] });
        if system == System::Windows {
            os.push(include_str!("user32.peri"));
        } else {
            os.extend([include_str!("child.peri"), include_str!("process.peri"), include_str!("x11.peri")]);
        }
    } else {
        os.push("fn os_show_problem(t: whole) { }");
    }
    let os = os.join("\n");
    let arm = if system.chip() == Chip::Arm64 { include_str!("arm.peri") } else { "" };
    let text = format!("{RUNTIME}\n{os}\n{arm}\n{}\nmission {{ }}\n", g.extra);
    let ready = |e: Vec<Error>| -> Program { panic!("runtime: {}", e[0].render("runtime.peri", &text)) };
    let runtime = parse(&text).map_err(|e| vec![*e]).and_then(|i| check_runtime(&i)).unwrap_or_else(ready);
    g.runtime(&improve(&runtime));
    let mut created = None;
    if system == System::Android {
        created = Some(g.android_entries(&runtime));
    }
    let Gen { a, .. } = g;
    match system {
        System::Linux | System::LinuxArm => a.linux_program(start, GLOBAL_BYTES),
        System::Windows => Some(a.windows_program(start, GLOBAL_BYTES, STACK_BYTES as u64, program.canvas)),
        System::Android => a.android_library(created.unwrap(), GLOBAL_BYTES),
    }
}

#[derive(Clone, Copy)]
enum Simple {
    Number(i32),
    Slot(u8, i32),
    /// A variable that lives in a register: KEPT1 to KEPT3 or, outside bodies, SELF.
    Reg(u8),
}

/// Something 'return', 'stop' and 'skip' may have to leave.
enum Open {
    Loop { again: Label, out: Label },
    Orbit(usize, usize),
}

enum Stub {
    Text(usize),
    /// Position in SECOND, list in VALUE.
    Index(usize),
    /// How far up the stack the key is, and whether it is a text.
    Key(usize, bool, usize),
    /// A function failed; the message is in global 200.
    Failed(usize),
    /// The unreadable text is on top of the stack.
    Read(usize),
    /// The problem is in VALUE, and the path this far up the stack.
    File(i32, usize, usize),
}

struct Gen<'p> {
    /// Where the font is in the data, for apps.
    font: usize,
    /// Where packed files and the title are.
    packed: usize,
    fence: usize,
    title: usize,
    system: System,
    p: &'p Program,
    shown: Option<(&'p str, &'p str)>,
    a: Asm,
    names: HashMap<String, Label>,
    texts: HashMap<String, usize>,
    /// Lists, shapes and bodies that need helper functions.
    types: Vec<Type>,
    /// Which of those are ever shown. Only they bring their names along.
    visible: Vec<usize>,
    /// Extra helper functions for some of those types.
    tools: Vec<(usize, &'static str)>,
    /// Whether to say what went wrong when something fails.
    tell: bool,
    /// Signals linked to the screen somewhere: body, signal.
    on_screen: Vec<(usize, usize)>,
    /// Helper functions, written as Perigree source.
    extra: String,

    // About the routine being compiled:
    body: Option<usize>,
    slots: Vec<Type>,
    /// Where each slot lives.
    places: Vec<Simple>,
    /// How many 8-byte steps of the frame hold variables; loop places come after.
    in_frame: usize,
    hidden: usize,
    drops: Vec<(i32, Type)>,
    open: Vec<Open>,
    done: Label,
    stubs: Vec<(Label, Stub)>,
    in_runtime: bool,
}

/// Loops keep their place in extra slots; this many are needed.
fn loops(code: &Code) -> usize {
    code.iter()
        .map(|s| match s {
            St::If(arms, last) => arms.iter().map(|a| loops(&a.1)).sum::<usize>() + loops(last),
            St::While(_, c) | St::Orbit(_, _, c) | St::Rescue(_, _, _, c) => loops(c),
            St::ForRange(_, _, _, c) | St::ForEach(_, _, c) => 2 + loops(c),
            _ => 0,
        })
        .sum()
}

/// The number that Linux on this chip gives a system call.
fn linux_number(name: &str, chip: Chip) -> i32 {
    let (x64, arm64) = match name {
        "sys_read" => (0, 63),
        "sys_write" => (1, 64),
        "sys_lseek" => (8, 62),
        "sys_close" => (3, 57),
        "sys_mmap" => (9, 222),
        "sys_munmap" => (11, 215),
        "sys_exit" => (231, 94),
        "sys_ioctl" => (16, 29),
        "sys_clock" => (228, 113),
        "sys_getdents" => (217, 61),
        "sys_openat" => (257, 56),
        "sys_faccessat" => (269, 48),
        "sys_unlinkat" => (263, 35),
        "sys_mkdirat" => (258, 34),
        "sys_renameat" => (264, 38),
        "sys_clone" => (56, 220),
        "sys_sigaction" => (13, 134),
        "sys_dup3" => (292, 24),
        "sys_execve" => (59, 221),
        "sys_kill" => (62, 129),
        "sys_setsid" => (112, 157),
        "sys_getuid" => (102, 174),
        "sys_prctl" => (157, 167),
        "sys_prlimit" => (302, 261),
        "sys_getcwd" => (79, 17),
        "sys_wait4" => (61, 260),
        "sys_pipe" => (293, 59),
        "sys_chdir" => (80, 49),
        "sys_mprotect" => (10, 226),
        "sys_random" => (318, 278),
        "sys_bind" => (49, 200),
        "sys_listen" => (50, 201),
        "sys_accept" => (288, 242),
        "sys_getsockname" => (51, 204),
        "sys_sendto" => (44, 206),
        "sys_recvfrom" => (45, 207),
        "sys_setsockopt" => (54, 208),
        "sys_fchmodat" => (268, 53),
        "sys_sigmask" => (14, 135),
        "sys_sigstack" => (131, 132),
        "sys_ppoll" => (271, 73),
        "sys_socket" => (41, 198),
        "sys_connect" => (42, 203),
        "sys_fcntl" => (72, 25),
        // Not a call, but the flag that says to open only folders.
        "sys_folder" => (0x10000, 0x4000),
        _ => unreachable!("{name}"),
    };
    if chip == Chip::X64 { x64 } else { arm64 }
}

/// Estimate how often each slot is used, counting a loop as ten rounds.
struct Uses(Vec<u64>);

impl Uses {
    fn slot(&mut self, n: usize, times: u64) {
        self.0[n] = self.0[n].saturating_add(times);
    }

    fn ex(&mut self, e: &Ex, times: u64) {
        if let Ex::Local(n) = e {
            self.slot(*n, times);
        }
        if let Ex::With(first, _) = e {
            first.iter().for_each(|x| self.slot(x.0, times));
        }
        e.parts(&mut |x| self.ex(x, times));
    }

    fn code(&mut self, code: &Code, times: u64) {
        let inner = times.saturating_mul(10);
        for s in code {
            match s {
                St::Create(n, e) => {
                    self.slot(*n, times);
                    self.ex(e, times);
                }
                St::Set(p, e) | St::Add(p, e) => {
                    if let Root::Local(n) = p.root {
                        self.slot(n, times);
                    }
                    for s in &p.path {
                        if let Step::Index(e, _) = s {
                            self.ex(e, times);
                        }
                    }
                    self.ex(e, times);
                }
                St::Remove(p) => {
                    for s in &p.path {
                        if let Step::Index(e, _) = s {
                            self.ex(e, times);
                        }
                    }
                }
                St::Rescue(slot, e, _, code) => {
                    slot.iter().for_each(|n| self.slot(*n, times));
                    self.ex(e, times);
                    self.code(code, times);
                }
                St::If(arms, last) => {
                    for (c, code) in arms {
                        self.ex(c, times);
                        self.code(code, times);
                    }
                    self.code(last, times);
                }
                St::While(c, code) => {
                    self.ex(c, inner);
                    self.code(code, inner);
                }
                St::Orbit(_, _, code) => self.code(code, times),
                St::ForRange(n, a, z, code) => {
                    self.slot(*n, inner * 2);
                    self.ex(a, times);
                    self.ex(z, times);
                    self.code(code, inner);
                }
                St::ForEach(n, e, code) => {
                    self.slot(*n, inner);
                    self.ex(e, times);
                    self.code(code, inner);
                }
                St::Return(Some(e)) | St::Do(e) | St::Fail(e, ..) => self.ex(e, times),
                St::Return(None) | St::Stop | St::Skip => {}
                St::Link(e, _, to, _) => {
                    self.ex(e, times);
                    if let Target::Handler(e, _) = to {
                        self.ex(e, times);
                    }
                }
                St::LinkDock(_, e, _, _) => self.ex(e, times),
                St::Send(e, _, args, _) => {
                    self.ex(e, times);
                    args.iter().for_each(|e| self.ex(e, times));
                }
                St::Emit(_, args) => args.iter().for_each(|e| self.ex(e, times)),
            }
        }
    }
}

/// A multiplier and shift that do the same as dividing by d, for |d| >= 2.
/// The method is from Warren's "Hacker's Delight".
fn divide_by(d: i64) -> (i64, u8) {
    let two63 = 1u128 << 63;
    let size = d.unsigned_abs() as u128;
    let t = two63 + (d < 0) as u128;
    let limit = t - 1 - t % size;
    let mut p = 63;
    loop {
        p += 1;
        let power = 1u128 << p;
        if power > limit * (size - power % size) {
            let m = ((power + size - power % size) / size) as u64 as i64;
            return (if d < 0 { m.wrapping_neg() } else { m }, (p - 64) as u8);
        }
    }
}

/// The function that finds a key in a table.
fn find_key(key: &Type) -> &'static str {
    if *key == Type::Text { "rt_find_text" } else { "rt_find_whole" }
}

/// The processor's condition for whole numbers, and its opposite.
fn conditions(op: BinOp) -> (u8, u8) {
    match op {
        BinOp::Eq => (E, NE),
        BinOp::Ne => (NE, E),
        BinOp::Lt => (L, GE),
        BinOp::Le => (LE, G),
        BinOp::Gt => (G, LE),
        _ => (GE, L),
    }
}

impl<'p> Gen<'p> {
    fn name(&mut self, name: &str) -> Label {
        if let Some(l) = self.names.get(name) {
            return *l;
        }
        let l = self.a.label();
        self.names.insert(name.into(), l);
        l
    }

    /// Call a function whose values are already pushed.
    fn call(&mut self, name: &str, count: usize) {
        let l = self.name(name);
        self.a.call(l);
        self.a.discard(count);
    }

    /// Store a text in the program file. Its use count never runs out.
    fn text(&mut self, s: &str) -> usize {
        if let Some(at) = self.texts.get(s) {
            return *at;
        }
        let d = &mut self.a.data;
        d.resize(d.len().next_multiple_of(8), 0);
        let at = d.len();
        d.extend((1i64 << 62).to_le_bytes());
        d.extend((s.len() as i64).to_le_bytes());
        d.extend(s.as_bytes());
        self.texts.insert(s.into(), at);
        at
    }

    /// Put files in the program; window.peri says how. Gives where they start.
    fn pack_files(&mut self, files: &[(String, Vec<u8>)]) -> usize {
        let mut list = (files.len() as i64).to_le_bytes().to_vec();
        let mut all: Vec<u8> = vec![];
        let from = 8 + files.len() * 32;
        for (name, data) in files {
            for part in [name.as_bytes(), data] {
                list.extend(((from + all.len()) as i64).to_le_bytes());
                list.extend((part.len() as i64).to_le_bytes());
                all.extend(part);
            }
        }
        let d = &mut self.a.data;
        d.resize(d.len().next_multiple_of(8), 0);
        let at = d.len();
        d.extend(list);
        d.extend(all);
        at
    }

    fn push_text(&mut self, s: &str) {
        let at = self.text(s);
        self.a.data_address(at);
        self.a.push(VALUE);
    }

    // ---- types ----

    fn type_id(&mut self, t: &Type) -> usize {
        if let Some(i) = self.types.iter().position(|x| x == t) {
            return i;
        }
        self.types.push(t.clone());
        self.types.len() - 1
    }

    fn free_name(&mut self, t: &Type) -> String {
        if *t == Type::Text { "rt_text_free".into() } else { format!("t{}_free", self.type_id(t)) }
    }

    /// The function that shows a value; inside lists and shapes, text gets quotes.
    fn show_name(&mut self, t: &Type, inside: bool) -> String {
        match t {
            Type::Whole => "rt_put_whole".into(),
            Type::Real => "rt_put_real".into(),
            Type::Truth => "rt_put_truth".into(),
            Type::Text if inside => "rt_put_quoted".into(),
            Type::Text => "rt_put".into(),
            _ => {
                let id = self.type_id(t);
                if !self.visible.contains(&id) {
                    self.visible.push(id);
                }
                format!("t{id}_show")
            }
        }
    }

    /// Perigree code that ends one use of a value.
    fn drop_source(&mut self, t: &Type, value: &str) -> String {
        if !counted(t) {
            return String::new();
        }
        let free = self.free_name(t);
        format!("raw_store({value}, raw_load({value}) - 1)\nif raw_load({value}) == 0 {{\n{free}({value})\n}}\n")
    }

    fn same_source(&mut self, t: &Type, a: &str, b: &str) -> String {
        match t {
            Type::Real => format!("raw_real({a}) == raw_real({b})"),
            Type::Text => format!("rt_text_same({a}, {b})"),
            Type::List(_) | Type::Table(..) | Type::Shape(_) => format!("t{}_same({a}, {b})", self.type_id(t)),
            _ => format!("{a} == {b}"),
        }
    }

    /// Write the helper functions for every type in use.
    fn type_helpers(&mut self) {
        let (mut i, mut v, mut n) = (0, 0, 0);
        // Writing one helper can call for another.
        while i < self.types.len() || v < self.visible.len() || n < self.tools.len() {
            if i == self.types.len() && n < self.tools.len() {
                let (id, name) = self.tools[n];
                self.tool_helper(id, name);
                n += 1;
                continue;
            }
            if i == self.types.len() {
                self.show_helper(self.visible[v]);
                v += 1;
                continue;
            }
            let t = self.types[i].clone();
            let (mut free, mut copy, mut same) = (String::new(), String::new(), String::new());
            match &t {
                Type::List(inner) => {
                    let item = "item = raw_load(p + 24 + i * 8)";
                    let each = "for i in 0 to raw_load(p + 8) - 1 {";
                    if counted(inner) {
                        free = format!("{each}\n{item}\n{}}}\n", self.drop_source(inner, "item"));
                        copy = format!("{each}\nrt_keep(raw_load(p + 24 + i * 8))\n}}\n");
                    }
                    free += "rt_list_free(p)\n";
                    copy += "return rt_list_copy(p)\n";
                    let eq = self.same_source(inner, "raw_load(p + 24 + i * 8)", "raw_load(q + 24 + i * 8)");
                    same = format!("if raw_load(p + 8) != raw_load(q + 8) {{\nreturn false\n}}\n{each}\nif not ({eq}) {{\nreturn false\n}}\n}}\nreturn true\n");
                }
                Type::Table(key, value) => {
                    let (keys, values) = (Type::List(key.clone()), Type::List(value.clone()));
                    free = "keys = raw_load(p + 16)\nvalues = raw_load(p + 24)\n".into();
                    free += &self.drop_source(&keys, "keys");
                    free += &self.drop_source(&values, "values");
                    free += "rt_index_free(p)\nrt_free(p, 48)\n";
                    copy = "return rt_table_copy(p)\n".into();
                    let find = find_key(key);
                    let eq = self.same_source(value, "raw_load(values + i * 8)", "raw_load(raw_load(q + 24) + 24 + n * 8)");
                    same = format!("if raw_load(p + 8) != raw_load(q + 8) {{\nreturn false\n}}\nkeys = raw_load(p + 16) + 24\nvalues = raw_load(p + 24) + 24\nfor i in 0 to raw_load(p + 8) - 1 {{\nn = {find}(q, raw_load(keys + i * 8))\nif n < 0 {{\nreturn false\n}}\nif not ({eq}) {{\nreturn false\n}}\n}}\nreturn true\n");
                }
                Type::Shape(id) => {
                    let shape = &self.p.shapes[*id];
                    let size = 8 + shape.fields.len() * 8;
                    copy = format!("q = rt_shape({size})\nraw_copy(q + 8, p + 8, {})\nraw_store(p, raw_load(p) - 1)\n", size - 8);
                    for (n, (_, ty)) in shape.fields.iter().enumerate() {
                        let at = 8 + n * 8;
                        if counted(ty) {
                            free += &format!("f{n} = raw_load(p + {at})\n{}", self.drop_source(ty, &format!("f{n}")));
                            copy += &format!("rt_keep(raw_load(p + {at}))\n");
                        }
                        let eq = self.same_source(ty, &format!("raw_load(p + {at})"), &format!("raw_load(q + {at})"));
                        same += &format!("if not ({eq}) {{\nreturn false\n}}\n");
                    }
                    free += &format!("rt_free(p, {size})\n");
                    copy += "return q\n";
                    same += "return true\n";
                }
                Type::Body(_) => free += "rt_free(p, raw_load(p + 16))\n",
                _ => unreachable!("only counted types have helpers"),
            }
            self.extra += &format!("fn t{i}_free(p: whole) {{\n{free}}}\n");
            if !matches!(t, Type::Body(_)) {
                self.extra += &format!("fn t{i}_copy(p: whole) -> whole {{\n{copy}}}\n");
                self.extra += &format!("fn t{i}_same(p: whole, q: whole) -> truth {{\n{same}}}\n");
            }
            i += 1;
        }
    }

    /// The name of a helper that only some programs need.
    fn tool(&mut self, t: &Type, name: &'static str) -> String {
        let id = self.type_id(t);
        if !self.tools.contains(&(id, name)) {
            self.tools.push((id, name));
        }
        format!("t{id}_{name}")
    }

    fn tool_helper(&mut self, id: usize, name: &str) {
        let source = match (name, self.types[id].clone()) {
            // Make sure nothing else uses the list in this slot, and give it.
            ("ours", _) => format!("(slot: whole) -> whole {{
p = raw_load(slot)
if raw_load(p) > 1 {{
q = t{id}_copy(p)
raw_store(slot, q)
return q
}}
return p
}}"),
            ("has", Type::List(inner)) => {
                let eq = self.same_source(&inner, "raw_load(p + 24 + i * 8)", "what");
                format!("(p: whole, what: whole) -> truth {{
for i in 0 to raw_load(p + 8) - 1 {{
if {eq} {{
return true
}}
}}
return false
}}")
            }
            ("cut", Type::List(inner)) => {
                let drop = self.drop_source(&inner, "old");
                format!("(p: whole, n: whole) {{
old = raw_load(p + 24 + n * 8)
{drop}rt_close(p, n)
}}")
            }
            (_, Type::Table(key, value)) => {
                let find = find_key(&key);
                let keys = self.tool(&Type::List(key.clone()), "ours");
                let values = self.tool(&Type::List(value.clone()), "ours");
                let drop_key = self.drop_source(&key, "key");
                let drop_old = self.drop_source(&value, "old");
                let hash = if *key == Type::Text { "rt_hash_text" } else { "rt_hash_whole" };
                match name {
                    // The key and value are given away.
                    "put" => format!("(p: whole, key: whole, value: whole) {{
n = {find}(p, key)
values = {values}(p + 24)
if n >= 0 {{
old = raw_load(values + 24 + n * 8)
raw_store(values + 24 + n * 8, value)
{drop_old}{drop_key}return
}}
{keys}(p + 16)
rt_push(p + 16, key)
rt_push(p + 24, value)
raw_store(p + 8, raw_load(p + 8) + 1)
rt_index_add(p, {hash}(key))
}}"),
                    "spot" => format!("(p: whole, key: whole) -> whole {{
n = {find}(p, key)
if n < 0 {{
return 0
}}
return {values}(p + 24) + 24 + n * 8
}}"),
                    _ => {
                        let drop_key = self.drop_source(&key, "old_key");
                        format!("(p: whole, key: whole) {{
n = {find}(p, key)
if n < 0 {{
return
}}
keys = {keys}(p + 16)
values = {values}(p + 24)
old_key = raw_load(keys + 24 + n * 8)
old = raw_load(values + 24 + n * 8)
{drop_key}{drop_old}rt_close(keys, n)
rt_close(values, n)
raw_store(p + 8, raw_load(p + 8) - 1)
rt_index_free(p)
}}")
                    }
                }
            }
            _ => unreachable!("no such helper"),
        };
        self.extra += &format!("fn t{id}_{name}{source}\n");
    }

    fn show_helper(&mut self, id: usize) {
        let show = match self.types[id].clone() {
            Type::List(inner) => {
                let one = self.show_name(&inner, true);
                format!("rt_put_byte(91)\nfor i in 0 to raw_load(p + 8) - 1 {{\nif i > 0 {{\nrt_put(raw_addr(\", \"))\n}}\n{one}(raw_load(p + 24 + i * 8))\n}}\nrt_put_byte(93)\n")
            }
            Type::Table(key, value) => {
                let (one, two) = (self.show_name(&key, true), self.show_name(&value, true));
                format!("rt_put_byte(91)\nfor i in 0 to raw_load(p + 8) - 1 {{\nif i > 0 {{\nrt_put(raw_addr(\", \"))\n}}\n{one}(raw_load(raw_load(p + 16) + 24 + i * 8))\nrt_put(raw_addr(\" to \"))\n{two}(raw_load(raw_load(p + 24) + 24 + i * 8))\n}}\nrt_put_byte(93)\n")
            }
            Type::Shape(s) => {
                let shape = &self.p.shapes[s];
                let mut show = format!("rt_put(raw_addr(\"{} \\{{ \"))\n", shape.name);
                for (n, (name, ty)) in shape.fields.iter().enumerate() {
                    let one = self.show_name(ty, true);
                    let comma = if n > 0 { ", " } else { "" };
                    show += &format!("rt_put(raw_addr(\"{comma}{name} = \"))\n{one}(raw_load(p + {}))\n", 8 + n * 8);
                }
                show + if shape.fields.is_empty() { "rt_put_byte(125)\n" } else { "rt_put(raw_addr(\" \\}\"))\n" }
            }
            Type::Body(b) => {
                let name = &self.p.bodies[b].name;
                format!("rt_put(raw_addr(\"{name} #\"))\nrt_put_whole(raw_load(p + 24))\n")
            }
            _ => unreachable!("only counted types have helpers"),
        };
        self.extra += &format!("fn t{id}_show(p: whole) {{\n{show}}}\n");
    }

    fn links_at(&self, body: usize, signal: usize) -> i32 {
        BODY + (self.p.bodies[body].fields.len() + signal) as i32 * 8
    }

    /// A function that sends a signal to everything linked to it.
    fn emitter(&mut self, function: &str, params: &[Type], to_screen: bool) {
        let names: String = (0..params.len()).map(|n| format!("v{n}: whole, ")).collect();
        let mut keep = String::new();
        let mut fill = String::new();
        let mut drop = String::new();
        for (n, t) in params.iter().enumerate() {
            if counted(t) {
                keep += &format!("rt_keep(v{n})\n");
            }
            fill += &format!("raw_store(m + {}, v{n})\n", n * 8);
            drop += &self.drop_source(t, &format!("v{n}"));
        }
        let screen = match params {
            [t] if to_screen => {
                let show = self.show_name(t, false);
                format!("if code <= 2 {{\nmark = raw_load(raw_global(3))\n{show}(v0)\nif code == 1 {{\nrt_print_line(mark)\n}} else {{\nrt_print(mark)\n}}\n}} else ")
            }
            _ => String::new(),
        };
        self.extra += &format!(
            "fn {function}({names}links: whole) {{
if links != 0 {{
i = 0
while i < raw_load(links + 8) {{
code = raw_load(links + 24 + i * 8)
target = raw_load(links + 32 + i * 8)
{screen}if raw_load(target + 8) == 0 {{
rt_tidy(links)
skip
}} else {{
{keep}m = rt_post(target, code, {})
{fill}}}
set i = i + 2
}}
}}
{drop}}}
",
            params.len()
        );
    }

    /// Cleaning up a body when its orbit ends, and sending each of its signals.
    fn body_helpers(&mut self, b: usize) {
        let body = &self.p.bodies[b];
        let mut clean = String::new();
        for (n, f) in body.fields.iter().enumerate() {
            if counted(&f.ty) {
                clean += &format!("f{n} = raw_load(p + {})\n{}", BODY + n as i32 * 8, self.drop_source(&f.ty, &format!("f{n}")));
            }
        }
        for (s, sig) in body.emits.iter().enumerate() {
            clean += &format!("rt_links_free(raw_load(p + {}))\n", self.links_at(b, s));
            self.emitter(&format!("b{b}_emit{s}"), &sig.params, self.on_screen.contains(&(b, s)));
        }
        self.extra += &format!("fn b{b}_clean(p: whole) {{\n{clean}}}\n");
    }

    // ---- routines ----

    /// Where the program begins: get a roomy stack, then run the mission.
    fn start(&mut self) -> Label {
        let start = self.name("entry_program");
        self.a.here(start);
        match self.system {
            System::Linux | System::LinuxArm | System::Android => self.a.linux_stack(STACK_BYTES as u32),
            System::Windows => {
                // Windows gives us the size asked for in the file. Keep 4 MB spare.
                self.a.limit_below_top(STACK_BYTES as i32 - (4 << 20));
            }
        }
        self.a.set(SELF, 0);
        self.call("rt_start", 0);
        let canvas = self.p.canvas;
        if canvas {
            self.call("cv_open", 0);
        }
        self.call("mission", 0);
        if canvas {
            self.call("cv_run", 0);
            if self.system != System::Android {
                self.call("wn_stay", 0);
            }
        }
        if !canvas && (self.p.phone.contains(&"web") || self.p.phone.contains(&"tools") || self.p.phone.contains(&"portal") || self.p.phone.contains(&"near") || self.p.uses.contains("tm_ring")) {
            self.call("wb_run", 0);
        }
        if self.system != System::Android && !self.p.phone.is_empty() {
            self.call("sd_wait", 0);
        }
        self.call("rt_finish", 0);
        start
    }

    /// Make the functions that Android calls. Gives the first one it calls.
    fn android_entries(&mut self, runtime: &Program) -> Label {
        let web = runtime.fns.iter().any(|f| f.name == "wk_main");
        let mut entry = |name: &str| {
            let l = self.name(&format!("entry_{name}"));
            let function = self.name(name);
            let r = runtime.fns.iter().find(|f| f.name == name).expect("in android.peri");
            self.a.here(l);
            self.a.android_entry(r.params.len(), function);
            l
        };
        for name in ["destroy", "window", "redraw", "no_window", "queue", "no_queue", "space", "output", "input", "start", "stop", "pause", "resume"] {
            entry(&format!("ui_{name}"));
        }
        if web {
            entry("wk_main");
            entry("ui_tell");
        }
        entry("ui_create")
    }

    fn runtime(&mut self, runtime: &Program) {
        // Runtime code can't fail or use the program's types, so only names differ.
        for f in &runtime.fns {
            self.routine_with(&f.name, f, None, Some(runtime));
        }
    }

    /// Where a slot kept in memory is. Counted values always are.
    fn slot_at(&self, n: usize) -> i32 {
        match self.places[n] {
            Simple::Slot(_, at) => at,
            _ => unreachable!("counted values stay in memory"),
        }
    }

    fn hidden_at(&self, n: usize) -> i32 {
        -8 * (self.in_frame + n + 1) as i32
    }

    /// Decide which variables get registers and where the others go.
    /// Gives the registers used.
    fn arrange(&mut self, r: &Routine) -> Vec<u8> {
        let mut uses = Uses(vec![0; self.slots.len()]);
        uses.code(&r.code, 1);
        let mut order: Vec<usize> = (0..self.slots.len())
            .filter(|n| !counted(&self.slots[*n]) && uses.0[*n] >= 6)
            .collect();
        order.sort_by_key(|n| std::cmp::Reverse(uses.0[*n]));
        // In a body, SELF is the body.
        let mut free = vec![KEPT1, KEPT2, KEPT3];
        if self.body.is_none() {
            free.insert(0, SELF);
        }
        if self.system.chip() == Chip::Arm64 {
            free.extend(KEPT_ARM);
        }
        let used: Vec<u8> = free[..order.len().min(free.len())].to_vec();
        let params = r.params.len();
        self.places = vec![];
        self.in_frame = 0;
        for n in 0..self.slots.len() {
            self.places.push(if let Some(i) = order.iter().take(used.len()).position(|x| *x == n) {
                Simple::Reg(used[i])
            } else if n < params {
                Simple::Slot(FRAME, 16 + (params - 1 - n) as i32 * 8)
            } else {
                self.in_frame += 1;
                Simple::Slot(FRAME, -8 * self.in_frame as i32)
            });
        }
        used
    }

    fn routine(&mut self, name: &str, r: &'p Routine, body: Option<usize>) {
        self.routine_with(name, r, body, None);
    }

    fn routine_with(&mut self, name: &str, r: &Routine, body: Option<usize>, runtime: Option<&Program>) {
        self.body = body;
        self.slots = r.slots.iter().map(|s| s.1.clone()).collect();
        let used = self.arrange(r);
        self.hidden = 0;
        self.drops = vec![];
        self.done = self.a.label();
        for n in 0..self.slots.len() {
            if counted(&self.slots[n]) {
                self.drops.push((self.slot_at(n), self.slots[n].clone()));
            }
        }
        let l = self.name(name);
        self.a.here(l);
        self.a.enter();
        let frame = self.in_frame + loops(&r.code);
        for _ in 0..frame {
            self.a.push_number(0);
        }
        for reg in &used {
            self.a.push(*reg); // whoever called us may be using it
        }
        for n in 0..r.params.len() {
            if let Simple::Reg(reg) = self.places[n] {
                self.a.load(reg, FRAME, 16 + (r.params.len() - 1 - n) as i32 * 8);
            }
        }
        self.in_runtime = runtime.is_some();
        self.code_in(&r.code, runtime);
        let done = self.done;
        self.a.here(done);
        let drops = std::mem::take(&mut self.drops);
        if !drops.is_empty() {
            self.a.push(VALUE);
            for (at, t) in drops {
                self.a.load(VALUE, FRAME, at);
                self.drop_rax(&t, true);
            }
            self.a.pop(VALUE);
        }
        for (n, reg) in used.iter().enumerate() {
            self.a.load(*reg, FRAME, -8 * (frame + n + 1) as i32);
        }
        self.a.leave();
        for (l, stub) in std::mem::take(&mut self.stubs) {
            self.a.here(l);
            match stub {
                Stub::Text(at) => {
                    self.a.data_address(at);
                    self.a.push(VALUE);
                    self.call("rt_stop_with", 1);
                }
                Stub::Index(at) => {
                    self.a.push(SECOND);
                    self.a.push_mem(VALUE, 8); // push the length
                    self.a.data_address(at);
                    self.a.push(VALUE);
                    self.call("rt_bad_index", 3);
                }
                Stub::Failed(at) => {
                    self.a.data_address(at);
                    self.a.push(VALUE);
                    self.call("rt_failed", 1);
                }
                Stub::Key(up, text, at) => {
                    self.a.push_mem(TOP, up as i32 * 8);
                    self.a.data_address(at);
                    self.a.push(VALUE);
                    self.call(if text { "rt_bad_key_text" } else { "rt_bad_key_whole" }, 2);
                }
                Stub::File(path, deed, place) => {
                    self.a.push_mem(TOP, path);
                    self.a.push(VALUE);
                    for at in [deed, place] {
                        self.a.data_address(at);
                        self.a.push(VALUE);
                    }
                    self.call("rt_bad_file", 4);
                }
                Stub::Read(at) => {
                    self.a.data_address(at);
                    self.a.push(VALUE);
                    self.call("rt_bad_text", 2);
                }
            }
        }
    }

    /// Unpacks a message and runs the 'on' block it is for.
    fn deliverer(&mut self, b: usize, h: usize, r: &Routine) {
        let l = self.name(&format!("deliver {b} {h}"));
        self.a.here(l);
        self.a.enter();
        let full = self.too_deep(&r.name, Pos::default());
        self.a.compare_stack_limit();
        self.a.jump_if(B, full);
        let count = r.params.len();
        for n in 0..count {
            self.a.load(VALUE, FRAME, 16);
            self.a.push_mem(VALUE, 24 + n as i32 * 8);
        }
        self.a.push_mem(FRAME, 16);
        self.a.set(VALUE, 24 + count as i64 * 8);
        self.a.push(VALUE);
        self.call("rt_free", 2);
        self.call(&format!("on {b} {h}"), count);
        self.a.leave();
        for (l, stub) in std::mem::take(&mut self.stubs) {
            self.a.here(l);
            if let Stub::Text(at) = stub {
                self.a.data_address(at);
                self.a.push(VALUE);
                self.call("rt_stop_with", 1);
            }
        }
    }

    // ---- problems while running ----

    fn stub(&mut self, stub: Stub) -> Label {
        let l = self.a.label();
        self.stubs.push((l, stub));
        l
    }

    /// Somewhere to jump to that shows this problem and stops.
    fn problem(&mut self, r: Res<()>) -> Label {
        let shown = if self.in_runtime {
            "Problem: Perigree's own support code failed. This is a bug in Perigree.\n".into()
        } else {
            let e = r.unwrap_err();
            let hint = e.hint.map(|h| format!("\nTry: {h}\n")).unwrap_or_default();
            format!("Problem: {}{}{hint}", e.message, self.place(e.pos))
        };
        let at = self.text(&shown);
        self.stub(Stub::Text(at))
    }

    /// Where a problem is: with the source line, or only its number in a sealed build.
    fn place(&self, pos: Pos) -> String {
        match self.shown {
            Some((file, source)) => location(pos, file, source),
            None if pos.line == 0 => "\n".into(),
            None => {
                let of = if pos.file > 0 { format!(" of file {}", pos.file + 1) } else { String::new() };
                format!("\n  at line {}, column {}{of}\n", pos.line, pos.col)
            }
        }
    }

    fn bad_index(&mut self, pos: Pos) -> Label {
        let place = self.place(pos);
        let at = self.text(&place);
        self.stub(Stub::Index(at))
    }

    fn too_big(&mut self, pos: Pos) -> Label {
        self.problem(err_hint(pos, "this whole number got too large to hold", "use a real if you need bigger numbers"))
    }

    fn too_deep(&mut self, name: &str, pos: Pos) -> Label {
        let who = if self.shown.is_some() { format!("'{name}'") } else { "a function".into() };
        self.problem(err_hint(
            pos,
            format!("{who} keeps calling itself and never finishes"),
            "check that it has a case that returns without calling itself again",
        ))
    }

    // ---- values in VALUE ----

    fn keep_rax(&mut self) {
        self.a.keep();
    }

    /// End one use of the value in VALUE.
    fn drop_rax(&mut self, t: &Type, maybe_empty: bool) {
        if !counted(t) {
            return;
        }
        let l = self.a.label();
        if maybe_empty {
            self.a.test(VALUE);
            self.a.jump_if(E, l);
        }
        self.a.unkeep();
        self.a.jump_if(NE, l);
        self.a.push(VALUE);
        let free = self.free_name(t);
        self.call(&free, 1);
        self.a.here(l);
    }

    /// End one use of the value on top of the stack, leaving VALUE alone.
    fn drop_top(&mut self, t: &Type) {
        self.a.push(VALUE);
        self.a.load(VALUE, TOP, 8);
        self.drop_rax(t, false);
        self.a.pop(VALUE);
        self.a.discard(1);
    }

    fn type_of(&self, e: &Ex) -> Type {
        self.type_of_in(e, None)
    }

    fn type_of_in(&self, e: &Ex, rt: Option<&Program>) -> Type {
        use Builtin::*;
        match e {
            Ex::Whole(_) | Ex::NegWhole(..) | Ex::WholeOp(..) => Type::Whole,
            Ex::Real(_) | Ex::NegReal(_) | Ex::RealOp(..) => Type::Real,
            Ex::Truth(_) | Ex::Not(_) | Ex::And(..) | Ex::Or(..) => Type::Truth,
            Ex::WholeCmp(..) | Ex::RealCmp(..) | Ex::Same(..) => Type::Truth,
            Ex::Text(_) | Ex::Join(_) => Type::Text,
            Ex::Local(n) => self.slots[*n].clone(),
            Ex::Field(n) => self.p.bodies[self.body.unwrap()].fields[*n].ty.clone(),
            Ex::SelfBody => Type::Body(self.body.unwrap()),
            Ex::List(t, _) => Type::List(Box::new(t.clone())),
            Ex::Shape(id, _) => Type::Shape(*id),
            Ex::Launch(id, _) => Type::Body(*id),
            Ex::Call(f, ..) => rt.unwrap_or(self.p).fns[*f].ret.clone(),
            Ex::Member(x, n) => match self.type_of(x) {
                Type::Shape(id) => self.p.shapes[id].fields[*n].1.clone(),
                _ => unreachable!("checked: shape"),
            },
            Ex::Index(x, ..) => match self.type_of(x) {
                Type::List(t) | Type::Table(_, t) => *t,
                _ => unreachable!("checked: list or table"),
            },
            Ex::Table(k, v, _) => Type::Table(Box::new(k.clone()), Box::new(v.clone())),
            Ex::Else(_, x) => self.type_of(x),
            Ex::Builtin(Keys, args, _) => match self.type_of(&args[0]) {
                Type::Table(k, _) => Type::List(k),
                _ => unreachable!("checked: table"),
            },
            Ex::Builtin(b, ..) => match b {
                Letters | Split => Type::List(Box::new(Type::Text)),
                Join | Letter | Trim | Part => Type::Text,
                IsWhole | IsNumber | Has | Starts | Ends => Type::Truth,
                TextToReal | WholeToReal | Sin | Cos | Sqrt | AbsReal | MinReal | MaxReal => Type::Real,
                _ => Type::Whole,
            },
            Ex::Choose(_, a, _) => self.type_of_in(a, rt),
            Ex::With(_, x) => self.type_of_in(x, rt),
            Ex::Dock(d, ..) => match d {
                Dock::KeyboardAsk => Type::Text,
                Dock::ClockNow | Dock::ClockLocal => Type::Whole,
                Dock::DiceRoll => Type::Whole,
                Dock::Phone(name, _) => phone_result(name),
                Dock::FilesExists => Type::Truth,
                Dock::FilesRead => Type::Text,
                Dock::FilesList => Type::List(Box::new(Type::Text)),
                _ => Type::Nothing,
            },
        }
    }

    /// Numbers the processor can use directly, without working anything out first.
    fn simple(&self, e: &Ex) -> Option<Simple> {
        match e {
            Ex::Whole(n) => i32::try_from(*n).ok().map(Simple::Number),
            Ex::NegWhole(x, _) => match **x {
                Ex::Whole(n) => i32::try_from(-n).ok().map(Simple::Number),
                _ => None,
            },
            Ex::Truth(b) => Some(Simple::Number(*b as i32)),
            Ex::Builtin(Builtin::Raw(name), ..) if name.starts_with("sys_") => {
                Some(Simple::Number(linux_number(name, self.system.chip())))
            }
            Ex::Local(n) if !counted(&self.slots[*n]) => Some(self.places[*n]),
            Ex::Field(n) if !counted(&self.type_of(e)) => Some(Simple::Slot(SELF, BODY + *n as i32 * 8)),
            _ => None,
        }
    }

    fn set_simple(&mut self, reg: u8, s: Simple) {
        match s {
            Simple::Number(n) => self.a.set(reg, n as i64),
            Simple::Slot(base, at) => self.a.load(reg, base, at),
            Simple::Reg(from) => self.a.math_reg(Math::Move, reg, from),
        }
    }

    /// Add, subtract or compare VALUE with an operand.
    fn with_simple(&mut self, op: Math, s: Simple) {
        match s {
            Simple::Number(n) => self.a.math_number(op, n),
            Simple::Slot(base, at) => self.a.math_mem(op, VALUE, base, at),
            Simple::Reg(from) => self.a.math_reg(op, VALUE, from),
        }
    }

    fn push_value(&mut self, e: &Ex, rt: Option<&Program>) {
        match self.simple(e) {
            Some(Simple::Number(n)) => self.a.push_number(n),
            Some(Simple::Slot(base, at)) => self.a.push_mem(base, at),
            Some(Simple::Reg(from)) => self.a.push(from),
            None => {
                self.ex(e, rt);
                self.a.push(VALUE);
            }
        }
    }

    /// First value in VALUE, second in SECOND.
    fn pair(&mut self, a: &Ex, b: &Ex, rt: Option<&Program>) {
        if let Some(s) = self.simple(b) {
            self.ex(a, rt);
            self.set_simple(SECOND, s);
        } else if let Some(s) = self.simple(a) {
            // Nothing in b can change a variable, so a can wait.
            self.ex(b, rt);
            self.a.move_reg(SECOND, VALUE);
            self.set_simple(VALUE, s);
        } else {
            self.push_value(a, rt);
            self.ex(b, rt);
            self.a.move_reg(SECOND, VALUE);
            self.a.pop(VALUE);
        }
    }

    /// Compare two whole numbers, setting the processor's flags.
    fn compare(&mut self, a: &Ex, b: &Ex, rt: Option<&Program>) {
        if let Some(s) = self.simple(b) {
            self.ex(a, rt);
            self.with_simple(Math::Compare, s);
        } else {
            self.pair(a, b, rt);
            self.a.compare_pair();
        }
    }

    /// VALUE = 1 if the condition holds, otherwise 0.
    fn flag(&mut self, cc: u8) {
        self.a.flag(cc);
    }

    fn jump_unless(&mut self, e: &Ex, to: Label, rt: Option<&Program>) {
        match e {
            Ex::WholeCmp(op, a, b) => {
                self.compare(a, b, rt);
                self.a.jump_if(conditions(*op).1, to);
            }
            Ex::And(a, b) => {
                self.jump_unless(a, to, rt);
                self.jump_unless(b, to, rt);
            }
            Ex::Or(a, b) => {
                let (second, yes) = (self.a.label(), self.a.label());
                self.jump_unless(a, second, rt);
                self.a.jump(yes);
                self.a.here(second);
                self.jump_unless(b, to, rt);
                self.a.here(yes);
            }
            Ex::Not(x) => {
                let no = self.a.label();
                self.jump_unless(x, no, rt);
                self.a.jump(to);
                self.a.here(no);
            }
            _ => {
                self.ex(e, rt);
                self.a.test_truth();
                self.a.jump_if(E, to);
            }
        }
    }

    fn jump_when(&mut self, e: &Ex, to: Label, rt: Option<&Program>) {
        match e {
            Ex::WholeCmp(op, a, b) => {
                self.compare(a, b, rt);
                self.a.jump_if(conditions(*op).0, to);
            }
            Ex::And(a, b) => {
                let no = self.a.label();
                self.jump_unless(a, no, rt);
                self.jump_when(b, to, rt);
                self.a.here(no);
            }
            Ex::Or(a, b) => {
                self.jump_when(a, to, rt);
                self.jump_when(b, to, rt);
            }
            Ex::Not(x) => self.jump_unless(x, to, rt),
            _ => {
                self.ex(e, rt);
                self.a.test_truth();
                self.a.jump_if(NE, to);
            }
        }
    }

    /// Get a value just to look at. True means it must be dropped afterwards.
    fn look(&mut self, e: &Ex, rt: Option<&Program>) -> bool {
        if let Some(s) = self.simple(e) {
            self.set_simple(VALUE, s);
            return false;
        }
        match e {
            Ex::Local(n) => {
                let at = self.slot_at(*n);
                self.a.load(VALUE, FRAME, at);
                false
            }
            Ex::Field(n) => {
                self.a.load(VALUE, SELF, BODY + *n as i32 * 8);
                false
            }
            Ex::Member(x, n) if self.steady(x) => {
                self.look(x, rt);
                self.a.load(VALUE, VALUE, 8 + *n as i32 * 8);
                false
            }
            Ex::Index(x, i, pos) if self.steady(x) => {
                let from = self.type_of(x);
                self.look(x, rt);
                self.item(&from, i, *pos, rt);
                false
            }
            _ => {
                self.ex(e, rt);
                counted(&self.type_of_in(e, rt))
            }
        }
    }

    /// Part of a variable, which stays put while we look at it.
    fn steady(&self, e: &Ex) -> bool {
        match e {
            Ex::Local(_) | Ex::Field(_) => true,
            Ex::Member(x, _) | Ex::Index(x, ..) => self.steady(x),
            _ => false,
        }
    }

    /// VALUE = item of the list or table in VALUE.
    fn item(&mut self, from: &Type, i: &Ex, pos: Pos, rt: Option<&Program>) {
        if let Type::Table(key, _) = from {
            self.a.push(VALUE);
            let owned = self.look(i, rt);
            self.a.push(VALUE);
            self.call(find_key(key), 0);
            let bad = self.bad_key(0, key, pos);
            self.a.test(VALUE);
            self.a.jump_if(S, bad);
            if owned { self.drop_top(key) } else { self.a.discard(1) }
            self.a.move_reg(SECOND, VALUE);
            self.a.pop(VALUE);
            self.a.load(VALUE, VALUE, 24);
            return self.a.load_item(LIST);
        }
        if let Some(s) = self.simple(i) {
            self.set_simple(SECOND, s);
        } else {
            self.a.push(VALUE);
            self.ex(i, rt);
            self.a.move_reg(SECOND, VALUE);
            self.a.pop(VALUE);
        }
        self.check_index(pos);
        self.a.load_item(LIST);
    }

    /// Somewhere to jump to when a table doesn't have the key that is this far up.
    fn bad_key(&mut self, up: usize, key: &Type, pos: Pos) -> Label {
        let place = self.place(pos);
        let hint = "\nTry: check first with has(...), or add: else ...\n";
        let at = self.text(&format!("{place}{hint}"));
        self.stub(Stub::Key(up, *key == Type::Text, at))
    }

    /// Stop unless SECOND is a position in the list in VALUE.
    fn check_index(&mut self, pos: Pos) {
        let bad = self.bad_index(pos);
        self.a.math_mem(Math::Compare, SECOND, VALUE, 8);
        self.a.jump_if(AE, bad); // unsigned, so this catches negatives too
    }

    /// Add a value to the text being built.
    fn show(&mut self, e: &Ex) {
        if let Ex::Text(s) = e {
            self.push_text(s);
            return self.call("rt_put", 1);
        }
        let t = self.type_of(e);
        let owned = self.look(e, None);
        self.a.push(VALUE);
        let show = self.show_name(&t, false);
        self.call(&show, 0);
        if owned { self.drop_top(&t) } else { self.a.discard(1) }
    }

    /// Remember how much text has been built so far.
    fn push_mark(&mut self) {
        self.a.global_address(3 * 8);
        self.a.push_mem(VALUE, 0);
    }

    fn print(&mut self, e: &Ex, line: bool) {
        self.push_mark();
        match e {
            // Build it straight into the output.
            Ex::Join(parts) => parts.iter().for_each(|p| self.show(p)),
            _ => self.show(e),
        }
        self.call(if line { "rt_print_line" } else { "rt_print" }, 1);
    }

    /// Work out a value; the result in VALUE is ours to keep or drop.
    fn ex(&mut self, e: &Ex, rt: Option<&Program>) {
        if let Some(s) = self.simple(e) {
            return self.set_simple(VALUE, s);
        }
        match e {
            Ex::Whole(n) => self.a.set(VALUE, *n),
            Ex::Real(n) => self.a.set(VALUE, n.to_bits() as i64),
            Ex::Truth(b) => self.a.set(VALUE, *b as i64),
            Ex::Text(s) => {
                let at = self.text(s);
                self.a.data_address(at);
            }
            Ex::Join(parts) => {
                self.push_mark();
                for p in parts {
                    self.show(p);
                }
                self.call("rt_take", 1);
            }
            Ex::SelfBody => {
                self.a.move_reg(VALUE, SELF);
                self.keep_rax();
            }
            Ex::Local(_) | Ex::Field(_) => {
                self.look(e, rt);
                self.keep_rax();
            }
            Ex::Member(x, _) | Ex::Index(x, ..) if self.steady(x) => {
                let t = self.type_of(e);
                self.look(e, rt);
                if counted(&t) {
                    self.keep_rax();
                }
            }
            Ex::Member(x, _) | Ex::Index(x, ..) => {
                let (whole, part) = (self.type_of(x), self.type_of(e));
                self.ex(x, rt);
                self.a.push(VALUE);
                match e {
                    Ex::Index(_, i, pos) => self.item(&whole, i, *pos, rt),
                    Ex::Member(_, n) => self.a.load(VALUE, VALUE, 8 + *n as i32 * 8),
                    _ => unreachable!(),
                }
                if counted(&part) {
                    self.keep_rax();
                }
                self.drop_top(&whole);
            }
            Ex::List(_, es) => {
                for e in es {
                    self.push_value(e, rt);
                }
                self.a.set(VALUE, es.len() as i64);
                self.a.push(VALUE);
                self.call("rt_list", 1);
                for n in (0..es.len()).rev() {
                    self.a.pop(SECOND);
                    self.a.store(VALUE, LIST + n as i32 * 8, SECOND);
                }
            }
            Ex::Shape(id, fs) => {
                for (_, e) in fs {
                    self.push_value(e, rt);
                }
                let size = 8 + self.p.shapes[*id].fields.len() as i64 * 8;
                self.a.set(VALUE, size);
                self.a.push(VALUE);
                self.call("rt_shape", 1);
                for (n, _) in fs.iter().rev() {
                    self.a.pop(SECOND);
                    self.a.store(VALUE, 8 + *n as i32 * 8, SECOND);
                }
            }
            Ex::Launch(id, given) => self.launch(*id, given),
            Ex::NegWhole(x, pos) => {
                self.ex(x, rt);
                let big = self.too_big(*pos);
                self.a.negate();
                self.a.jump_overflow(big);
            }
            Ex::NegReal(x) => {
                self.ex(x, rt);
                self.a.flip_sign();
            }
            Ex::Not(x) => {
                self.ex(x, rt);
                self.a.flip_truth();
            }
            Ex::And(..) | Ex::Or(..) => {
                let (no, end) = (self.a.label(), self.a.label());
                self.jump_unless(e, no, rt);
                self.a.set(VALUE, 1);
                self.a.jump(end);
                self.a.here(no);
                self.a.set(VALUE, 0);
                self.a.here(end);
            }
            Ex::WholeCmp(op, a, b) => {
                self.compare(a, b, rt);
                self.flag(conditions(*op).0);
            }
            Ex::WholeOp(op, a, b, pos) => self.whole_op(*op, a, b, *pos, rt),
            Ex::RealCmp(op, a, b) => {
                self.reals(a, b, rt);
                self.a.real_compare(*op);
            }
            Ex::RealOp(op, a, b, pos) => {
                self.reals(a, b, rt);
                if matches!(op, BinOp::Div | BinOp::Mod) {
                    let zero = self.problem(err(*pos, "you can't divide by zero"));
                    self.a.test_real_zero();
                    self.a.jump_if(E, zero);
                }
                if *op == BinOp::Mod {
                    if self.system.chip() == Chip::X64 {
                        return self.a.real_mod();
                    }
                    self.a.push(VALUE);
                    self.a.push(SECOND);
                    return self.call("rt_real_mod", 2);
                }
                self.a.real_math(*op);
            }
            Ex::Table(_, _, all) => {
                let put = (!all.is_empty()).then(|| self.tool(&self.type_of(e), "put"));
                self.call("rt_table", 0);
                self.a.push(VALUE);
                for (k, v) in all {
                    self.a.push_mem(TOP, 0);
                    self.push_value(k, rt);
                    self.push_value(v, rt);
                    self.call(put.as_ref().unwrap(), 3);
                }
                self.a.pop(VALUE);
            }
            Ex::Else(x, other) => {
                let (failed, end) = (self.a.label(), self.a.label());
                let tell = std::mem::replace(&mut self.tell, false);
                self.attempt(x, failed);
                self.tell = tell;
                self.a.jump(end);
                self.a.here(failed);
                self.ex(other, rt);
                self.a.here(end);
            }
            Ex::Choose(c, a, b) => {
                let (other, end) = (self.a.label(), self.a.label());
                self.jump_unless(c, other, rt);
                self.ex(a, rt);
                self.a.jump(end);
                self.a.here(other);
                self.ex(b, rt);
                self.a.here(end);
            }
            Ex::With(first, x) => {
                for (slot, e) in first {
                    self.ex(e, rt);
                    self.replace(self.places[*slot], &Type::Whole);
                }
                self.ex(x, rt);
            }
            Ex::Same(yes, a, b) => self.same(*yes, a, b, rt),
            Ex::Call(f, args, pos, risky) => {
                for a in args {
                    self.push_value(a, rt);
                }
                match rt {
                    Some(rt) => self.call(&rt.fns[*f].name, args.len()),
                    None => {
                        let full = self.too_deep(&self.p.fns[*f].name, *pos);
                        self.a.compare_stack_limit();
                        self.a.jump_if(B, full);
                        self.call(&format!("fn {f}"), args.len());
                        if *risky {
                            let place = self.place(*pos);
                            let at = self.text(&place);
                            let failed = self.stub(Stub::Failed(at));
                            self.jump_failed(failed);
                        }
                    }
                }
            }
            Ex::Builtin(Builtin::Raw(name), args, _) => self.raw(name, args, rt),
            Ex::Builtin(b, args, pos) => self.builtin(*b, args, *pos, rt),
            Ex::Dock(d, args, pos) => match d {
                Dock::ScreenShow => self.print(&args[0], true),
                Dock::ScreenWrite => self.print(&args[0], false),
                Dock::ClockNow => self.call("os_now", 0),
                Dock::ClockLocal => self.call("os_local", 0),
                Dock::Phone(f, _) if GIVES_REASON.contains(f) => {
                    self.call_looking(f, args);
                    let place = self.place(*pos);
                    let at = self.text(&place);
                    let failed = self.stub(Stub::Failed(at));
                    self.jump_failed(failed);
                }
                Dock::Phone(_, true) => self.files(*d, args, *pos),
                Dock::Phone(name, false) => self.call_looking(name, args),
                Dock::DiceRoll => {
                    self.push_value(&args[0], rt);
                    self.push_value(&args[1], rt);
                    let bad = self.problem(bad_roll(*pos));
                    self.a.load(VALUE, TOP, 8);
                    self.a.math_mem(Math::Compare, VALUE, TOP, 0);
                    self.a.jump_if(G, bad);
                    self.call("rt_roll", 2);
                }
                Dock::FilesExists => self.call_looking("os_exists", args),
                Dock::FilesRead
                | Dock::FilesSave
                | Dock::FilesAppend
                | Dock::FilesRemove
                | Dock::FilesFolder
                | Dock::FilesMove
                | Dock::FilesList => self.files(*d, args, *pos),
                Dock::KeyboardAsk => {
                    self.print(&args[0], false);
                    self.call("rt_ask", 0);
                    let ended = self.problem(err(*pos, "the keyboard input ended before an answer came"));
                    let odd = self.problem(err(*pos, "the keyboard could not be read: stream did not contain valid UTF-8"));
                    self.a.compare_small(VALUE, 1);
                    self.a.jump_if(B, ended);
                    self.a.jump_if(E, odd);
                }
            },
        }
    }

    /// Jump if a function that just ended has failed, leaving VALUE alone.
    fn jump_failed(&mut self, to: Label) {
        self.a.push(VALUE);
        self.a.global_address(200 * 8);
        self.a.load(VALUE, VALUE, 0);
        self.a.test(VALUE);
        self.a.pop(VALUE);
        self.a.jump_if(NE, to);
    }

    fn whole_op(&mut self, op: BinOp, a: &Ex, b: &Ex, pos: Pos, rt: Option<&Program>) {
        let quick = self.simple(b);
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                match (quick, op) {
                    (Some(s), BinOp::Add) => {
                        self.ex(a, rt);
                        self.with_simple(Math::Add, s);
                    }
                    (Some(s), BinOp::Sub) => {
                        self.ex(a, rt);
                        self.with_simple(Math::Subtract, s);
                    }
                    _ => {
                        self.pair(a, b, rt);
                        self.a.pair_math(op);
                    }
                }
                // The runtime only works with sizes and addresses, which always fit.
                if !self.in_runtime {
                    let big = self.too_big(pos);
                    self.a.jump_overflow(big);
                }
            }
            _ if matches!(quick, Some(Simple::Number(n)) if n.unsigned_abs() >= 2) => {
                let Some(Simple::Number(n)) = quick else { unreachable!() };
                self.ex(a, rt);
                self.divide(n, op == BinOp::Mod);
            }
            _ => {
                self.pair(a, b, rt);
                let safe = matches!(quick, Some(Simple::Number(n)) if n != 0 && n != -1);
                let (divide, end) = (self.a.label(), self.a.label());
                if !safe {
                    let zero = self.problem(err(pos, "you can't divide by zero"));
                    self.a.test(SECOND);
                    self.a.jump_if(E, zero);
                    // Dividing the smallest number by -1 would crash the processor.
                    self.a.compare_small(SECOND, -1);
                    self.a.jump_if(NE, divide);
                    if op == BinOp::Div {
                        let big = self.too_big(pos);
                        self.a.negate();
                        self.a.jump_overflow(big);
                    } else {
                        self.a.set(VALUE, 0);
                    }
                    self.a.jump(end);
                }
                self.a.here(divide);
                self.a.divide_pair();
                if op == BinOp::Mod {
                    self.a.move_reg(VALUE, THIRD);
                }
                self.a.here(end);
            }
        }
    }

    /// Divide VALUE by a known number. Multiplying instead is several times faster.
    fn divide(&mut self, n: i32, rest: bool) {
        let (m, shift) = divide_by(n as i64);
        self.a.move_reg(SECOND, VALUE);
        self.a.set(THIRD, m);
        self.a.multiply_high();
        if n > 0 && m < 0 {
            self.a.adjust_high(true);
        } else if n < 0 && m > 0 {
            self.a.adjust_high(false);
        }
        self.a.finish_divide(shift);
        if rest {
            self.a.rest_of(n);
        }
    }

    /// Two reals ready for real_math or real_compare.
    fn reals(&mut self, a: &Ex, b: &Ex, rt: Option<&Program>) {
        if let Ex::Real(n) = b {
            self.ex(a, rt);
            self.a.set(SECOND, n.to_bits() as i64);
        } else {
            self.pair(a, b, rt);
        }
        self.a.take_reals();
    }

    fn same(&mut self, yes: bool, a: &Ex, b: &Ex, rt: Option<&Program>) {
        let t = self.type_of(a);
        let mine = self.look(a, rt);
        self.a.push(VALUE);
        let also = self.look(b, rt);
        self.a.push(VALUE);
        match &t {
            Type::Text => self.call("rt_text_same", 0),
            Type::List(_) | Type::Table(..) | Type::Shape(_) => {
                let name = format!("t{}_same", self.type_id(&t));
                self.call(&name, 0);
            }
            _ => {
                self.a.math_mem(Math::Compare, VALUE, TOP, 8);
                self.flag(E);
            }
        }
        for owned in [also, mine] {
            if owned { self.drop_top(&t) } else { self.a.discard(1) }
        }
        if !yes {
            self.a.flip_truth();
        }
    }

    /// Look at values, call a runtime function with them, then let them go.
    fn call_looking(&mut self, name: &str, args: &[Ex]) {
        let owned: Vec<bool> = args
            .iter()
            .map(|a| {
                let owned = self.look(a, None);
                self.a.push(VALUE);
                owned
            })
            .collect();
        self.call(name, 0);
        for (a, owned) in args.iter().zip(owned).rev() {
            if owned { self.drop_top(&self.type_of(a)) } else { self.a.discard(1) }
        }
    }

    /// Use a file, stopping with the reason if that fails.
    fn files(&mut self, dock: Dock, args: &[Ex], pos: Pos) {
        let owned = self.file_call(dock, args);
        let deed = self.text(&format!("\" can't be {}: ", dock.deed()));
        let place = self.place(pos);
        let place = self.text(&place);
        let bad = self.stub(Stub::File((args.len() as i32 - 1) * 8, deed, place));
        self.a.test(VALUE);
        self.a.jump_if(S, bad);
        self.let_go(args, &owned);
    }

    /// Push the values for a file action and do it. A negative VALUE is a problem.
    fn file_call(&mut self, dock: Dock, args: &[Ex]) -> Vec<bool> {
        let name = match dock {
            Dock::Phone(name, _) => name,
            Dock::FilesRead => "rt_file_read",
            Dock::FilesSave => "rt_file_save",
            Dock::FilesAppend => "rt_file_append",
            Dock::FilesRemove => "os_remove",
            Dock::FilesList => "rt_file_list",
            Dock::FilesFolder => "os_make_folder",
            Dock::FilesMove => "os_move",
            _ => unreachable!("not about files"),
        };
        let mut owned = vec![];
        for a in args {
            owned.push(self.look(a, None));
            self.a.push(VALUE);
        }
        self.call(name, 0);
        owned
    }

    /// Drop values that were pushed, leaving VALUE alone.
    fn let_go(&mut self, args: &[Ex], owned: &[bool]) {
        for (a, owned) in args.iter().zip(owned).rev() {
            if *owned { self.drop_top(&self.type_of(a)) } else { self.a.discard(1) }
        }
    }

    /// Work out something that can fail. If it does, tidy up and jump away,
    /// leaving a message in global 200 if someone wants to know.
    fn attempt(&mut self, e: &Ex, failed: Label) {
        let (bad, end) = (self.a.label(), self.a.label());
        match e {
            Ex::Index(x, i, _) => {
                let from = self.type_of(x);
                if x.can_fail() { self.attempt(x, failed) } else { self.ex(x, None) }
                self.a.push(VALUE);
                let owned = self.look(i, None);
                self.a.push(VALUE);
                let (key, found) = match &from {
                    Type::Table(key, found) => {
                        self.call(find_key(key), 0);
                        self.a.test(VALUE);
                        self.a.jump_if(S, bad);
                        self.a.move_reg(SECOND, VALUE);
                        self.a.load(VALUE, TOP, 8);
                        self.a.load(VALUE, VALUE, 24);
                        ((**key).clone(), (**found).clone())
                    }
                    Type::List(found) => {
                        self.a.move_reg(SECOND, VALUE);
                        self.a.load(VALUE, TOP, 8);
                        self.a.math_mem(Math::Compare, SECOND, VALUE, 8);
                        self.a.jump_if(AE, bad);
                        (Type::Nothing, (**found).clone())
                    }
                    _ => unreachable!("checked: list or table"),
                };
                self.a.load_item(LIST);
                if counted(&found) {
                    self.keep_rax();
                }
                let tidy = |g: &mut Self| {
                    if owned && counted(&key) { g.drop_top(&key) } else { g.a.discard(1) }
                    g.drop_top(&from);
                };
                tidy(self);
                self.a.jump(end);
                self.a.here(bad);
                if self.tell {
                    self.a.push_mem(TOP, 0);
                    match key {
                        Type::Text => self.call("rt_say_key_text", 1),
                        Type::Whole => self.call("rt_say_key_whole", 1),
                        _ => {
                            self.a.load(VALUE, TOP, 16);
                            self.a.push_mem(VALUE, 8);
                            self.call("rt_say_index", 2);
                        }
                    }
                }
                tidy(self);
            }
            Ex::Member(x, n) => {
                let (whole, part) = (self.type_of(x), self.type_of(e));
                self.attempt(x, failed);
                self.a.push(VALUE);
                self.a.load(VALUE, VALUE, 8 + *n as i32 * 8);
                if counted(&part) {
                    self.keep_rax();
                }
                return self.drop_top(&whole);
            }
            Ex::Call(f, args, pos, _) => {
                if self.p.fns[*f].name.starts_with("lib_read_") && args[0].can_fail() {
                    // 'read A from files.read(b) else c' is about both.
                    self.attempt(&args[0], failed);
                    self.a.push(VALUE);
                } else {
                    // The values of the call may have calls of their own.
                    for a in args {
                        self.push_value(a, None);
                    }
                }
                let full = self.too_deep(&self.p.fns[*f].name, *pos);
                self.a.compare_stack_limit();
                self.a.jump_if(B, full);
                self.call(&format!("fn {f}"), args.len());
                self.jump_failed(bad);
                self.a.jump(end);
                self.a.here(bad);
                if !self.tell {
                    self.call("rt_unsay", 0);
                }
            }
            Ex::Builtin(b, args, _) => {
                let (read, what) = if *b == Builtin::TextToWhole {
                    ("rt_read_whole", "\" isn't a whole number")
                } else {
                    ("rt_read_real", "\" isn't a number")
                };
                let owned = self.look(&args[0], None);
                self.a.push(VALUE);
                self.call(read, 0);
                self.a.test_truth();
                self.a.jump_if(E, bad);
                self.a.global_address(12 * 8);
                self.a.load(VALUE, VALUE, 0);
                let tidy = |g: &mut Self| if owned { g.drop_top(&Type::Text) } else { g.a.discard(1) };
                tidy(self);
                self.a.jump(end);
                self.a.here(bad);
                if self.tell {
                    self.a.push_mem(TOP, 0);
                    self.push_text(what);
                    self.call("rt_say_text", 2);
                }
                tidy(self);
            }
            Ex::Dock(Dock::KeyboardAsk, args, _) => {
                self.print(&args[0], false);
                self.call("rt_ask", 0);
                let odd = self.a.label();
                self.a.compare_small(VALUE, 1);
                self.a.jump_if(B, bad);
                self.a.jump_if(NE, end);
                self.a.here(odd);
                if self.tell {
                    self.push_text("the keyboard could not be read: stream did not contain valid UTF-8");
                    self.call("rt_say", 1);
                }
                self.a.jump(failed);
                self.a.here(bad);
                if self.tell {
                    self.push_text("the keyboard input ended before an answer came");
                    self.call("rt_say", 1);
                }
            }
            Ex::Dock(Dock::Phone(f, _), args, _) if GIVES_REASON.contains(f) => {
                self.call_looking(f, args);
                self.jump_failed(bad);
                self.a.jump(end);
                self.a.here(bad);
                if !self.tell {
                    self.call("rt_unsay", 0);
                }
            }
            Ex::Dock(d, args, _) => {
                let owned = self.file_call(*d, args);
                self.a.test(VALUE);
                self.a.jump_if(S, bad);
                self.let_go(args, &owned);
                self.a.jump(end);
                self.a.here(bad);
                if self.tell {
                    self.a.push_mem(TOP, (args.len() as i32 - 1) * 8);
                    self.a.push(VALUE);
                    self.push_text(&format!("\" can't be {}: ", d.deed()));
                    self.call("rt_say_file", 3);
                }
                self.let_go(args, &owned);
            }
            _ => unreachable!("checked: can fail"),
        }
        self.a.jump(failed);
        self.a.here(end);
    }

    fn builtin(&mut self, b: Builtin, args: &[Ex], pos: Pos, rt: Option<&Program>) {
        match b {
            Builtin::Length if self.type_of(&args[0]) == Type::Text => self.call_looking("rt_text_length", args),
            Builtin::Length => {
                let t = self.type_of(&args[0]);
                let owned = self.look(&args[0], rt);
                self.a.push(VALUE);
                self.a.load(VALUE, VALUE, 8);
                if owned { self.drop_top(&t) } else { self.a.discard(1) }
            }
            Builtin::Has => match self.type_of(&args[0]) {
                Type::Table(key, _) => {
                    self.call_looking(find_key(&key), args);
                    self.a.compare_small(VALUE, 0);
                    self.flag(GE);
                }
                list => {
                    let has = self.tool(&list, "has");
                    self.call_looking(&has, args);
                }
            },
            Builtin::Keys => self.call_looking("rt_keys", args),
            Builtin::Code => self.call_looking("rt_code", args),
            Builtin::Letter => self.call_looking("rt_letter", args),
            Builtin::Find => self.call_looking("rt_find_letters", args),
            Builtin::Trim => self.call_looking("rt_trim", args),
            Builtin::Starts => self.call_looking("rt_starts", args),
            Builtin::Ends => self.call_looking("rt_ends", args),
            Builtin::Part => self.call_looking("rt_part", args),
            Builtin::Letters => self.call_looking("rt_letters", args),
            Builtin::Split => {
                let mine = self.look(&args[0], rt);
                self.a.push(VALUE);
                let also = self.look(&args[1], rt);
                self.a.push(VALUE);
                let empty = self.problem(err_hint(
                    pos,
                    "split needs something to split on",
                    "to get single letters, use letters(...)",
                ));
                self.a.compare_mem_zero(VALUE, 8); // cmp length, 0
                self.a.jump_if(E, empty);
                self.call("rt_split", 0);
                for owned in [also, mine] {
                    if owned { self.drop_top(&Type::Text) } else { self.a.discard(1) }
                }
            }
            Builtin::Join => self.call_looking("rt_join", args),
            Builtin::IsWhole => self.call_looking("rt_read_whole", args),
            Builtin::IsNumber => self.call_looking("rt_read_real", args),
            Builtin::TextToWhole | Builtin::TextToReal => {
                let (read, what, hint) = if b == Builtin::TextToWhole {
                    ("rt_read_whole", "isn't a whole number", "check it first with is_whole(...)")
                } else {
                    ("rt_read_real", "isn't a number", "check it first with is_number(...)")
                };
                let owned = self.look(&args[0], rt);
                self.a.push(VALUE);
                self.call(read, 0);
                let rest = format!("\" {what}{}\nTry: {hint}\n", self.place(pos));
                let at = self.text(&rest);
                let bad = self.stub(Stub::Read(at));
                self.a.test_truth();
                self.a.jump_if(E, bad);
                self.a.global_address(12 * 8);
                self.a.load(VALUE, VALUE, 0);
                if owned { self.drop_top(&Type::Text) } else { self.a.discard(1) }
            }
            Builtin::RealToWhole | Builtin::Round => {
                self.push_value(&args[0], rt);
                self.call("rt_fits", 0);
                let big = self.too_big(pos);
                self.a.test_truth();
                self.a.jump_if(E, big);
                if b == Builtin::Round {
                    self.call("rt_round", 1);
                } else {
                    self.a.pop(VALUE);
                    self.a.real_to_whole();
                }
            }
            Builtin::WholeToReal => {
                self.ex(&args[0], rt);
                self.a.whole_to_real();
            }
            Builtin::Sqrt => {
                self.ex(&args[0], rt);
                let negative = self.problem(err(pos, "a negative number has no square root"));
                self.a.square_root(negative);
            }
            Builtin::Sin | Builtin::Cos => {
                self.push_value(&args[0], rt);
                self.call(if b == Builtin::Sin { "rt_sin" } else { "rt_cos" }, 1);
            }
            Builtin::AbsWhole => {
                self.ex(&args[0], rt);
                let (big, end) = (self.too_big(pos), self.a.label());
                self.a.test(VALUE);
                self.a.jump_if(NS, end);
                self.a.negate();
                self.a.jump_overflow(big);
                self.a.here(end);
            }
            Builtin::AbsReal => {
                self.ex(&args[0], rt);
                self.a.clear_sign();
            }
            Builtin::MinWhole | Builtin::MaxWhole => {
                self.pair(&args[0], &args[1], rt);
                self.a.choose(b == Builtin::MinWhole);
            }
            Builtin::MinReal | Builtin::MaxReal => {
                self.push_value(&args[0], rt);
                self.push_value(&args[1], rt);
                self.call(if b == Builtin::MinReal { "rt_min_real" } else { "rt_max_real" }, 2);
            }
            Builtin::Raw(_) => unreachable!("handled earlier"),
        }
    }

    /// Call a Windows function by its rules: four values in registers, the
    /// others on the stack above 32 spare bytes, and the stack lined up to 16.
    fn windows_call(&mut self, name: &str, args: &[Ex], rt: Option<&Program>) {
        for a in args {
            self.push_value(a, rt);
        }
        self.a.call_windows(name, args.len());
        self.a.discard(args.len());
    }

    fn raw(&mut self, name: &str, args: &[Ex], rt: Option<&Program>) {
        if let Some(import) = name.strip_prefix("win_") {
            return self.windows_call(import, args, rt);
        }
        if let Some(import) = name.strip_prefix("ndk_").or(name.strip_prefix("ndkf_")) {
            for a in args {
                self.push_value(a, rt);
            }
            return self.a.call_android(import, args.len(), name.starts_with("ndkf_"));
        }
        if name == "raw_call" {
            for a in args {
                self.push_value(a, rt);
            }
            return self.a.call_address(args.len() - 1);
        }
        if name.starts_with("entry_") {
            let l = self.name(name);
            return self.a.code_address(l);
        }
        if let "raw_title" | "raw_packed" | "raw_fence" = name {
            let at = match name {
                "raw_title" => self.title,
                "raw_packed" => self.packed,
                _ => self.fence,
            };
            return self.a.data_address(at);
        }
        if name == "raw_font" {
            let at = self.font;
            return self.a.data_address(at);
        }
        if let ("raw_global", Ex::Whole(n)) = (name, &args[0]) {
            return self.a.global_address(*n as usize * 8);
        }
        if args.len() == 2 {
            self.pair(&args[0], &args[1], rt);
        } else {
            for a in &args[..args.len() - 1] {
                self.push_value(a, rt);
            }
            self.ex(&args[args.len() - 1], rt);
        }
        match name {
            "raw_load" => self.a.load(VALUE, VALUE, 0),
            "raw_byte" => self.a.load_byte(),
            "raw_store" => self.a.store(VALUE, 0, SECOND),
            "raw_set_byte" => self.a.store_byte(),
            "raw_four" => self.a.load_four(),
            "raw_set_four" => self.a.store_four(),
            "raw_and" => self.a.and_pair(),
            "raw_xor" => self.a.xor_pair(),
            "raw_shl" => self.a.shift_pair(true),
            "raw_shr" => self.a.shift_pair(false),
            "raw_bits" | "raw_real" | "raw_addr" => {}
            "raw_trunc" => self.a.real_to_whole(),
            "raw_copy" => self.a.copy(),
            "raw_run" => {
                // Values: code, body, message. The body goes in SELF meanwhile.
                self.a.pop(SECOND);
                self.a.pop(THIRD);
                self.a.push(SELF);
                self.a.move_reg(SELF, SECOND);
                self.a.push(VALUE);
                self.a.call_reg(THIRD);
                self.a.discard(1);
                self.a.pop(SELF);
            }
            "raw_syscall" => self.a.system_call(),
            "raw_jump" => self.a.jump_away(),
            _ => unreachable!("raw: {name}"),
        }
    }

    // ---- bodies ----

    fn launch(&mut self, id: usize, given: &[(usize, Ex)]) {
        let body = &self.p.bodies[id];
        let mut order = vec![];
        for (n, e) in given {
            self.push_value(e, None);
            order.push(*n);
        }
        for (n, f) in body.fields.iter().enumerate() {
            if !given.iter().any(|g| g.0 == n) {
                self.push_value(&f.start, None);
                order.push(n);
            }
        }
        let size = self.links_at(id, body.emits.len());
        self.a.set(VALUE, size as i64);
        self.a.push(VALUE);
        let clean = self.name(&format!("b{id}_clean"));
        self.a.code_address(clean);
        self.a.push(VALUE);
        self.call("rt_body", 2);
        for n in order.into_iter().rev() {
            self.a.pop(SECOND);
            self.a.store(VALUE, BODY + n as i32 * 8, SECOND);
        }
        for s in 0..body.emits.len() {
            let at = self.links_at(id, s);
            self.a.set(SECOND, 0);
            self.a.store(VALUE, at, SECOND);
        }
    }

    /// Push a body, stopping if its orbit has ended. Gives its kind.
    fn push_body(&mut self, e: &Ex, pos: Pos) -> usize {
        let Type::Body(id) = self.type_of(e) else { unreachable!("checked: body") };
        self.ex(e, None);
        self.a.push(VALUE);
        let what = if self.shown.is_some() { &self.p.bodies[id].name } else { "body" };
        let gone = self.problem(err_hint(
            pos,
            format!("this {what} is gone, because the orbit it was launched in has ended"),
            "launch it outside the orbit if it needs to last longer",
        ));
        self.a.compare_mem_zero(VALUE, 8); // cmp alive, 0
        self.a.jump_if(E, gone);
        id
    }

    fn end_orbit(&mut self, from: usize, to: usize) {
        self.call("rt_orbit_end", 0);
        for n in from..to {
            let t = self.slots[n].clone();
            if counted(&t) {
                let at = self.slot_at(n);
                self.a.load(VALUE, FRAME, at);
                self.a.set(SECOND, 0);
                self.a.store(FRAME, at, SECOND);
                self.drop_rax(&t, true);
            }
        }
    }

    // ---- statements ----

    fn code_in(&mut self, code: &Code, rt: Option<&Program>) {
        for s in code {
            self.st(s, rt);
        }
    }

    /// Store VALUE in a variable, letting go of what was there.
    fn replace(&mut self, place: Simple, t: &Type) {
        let (base, at) = match place {
            Simple::Slot(base, at) => (base, at),
            Simple::Reg(reg) => return self.a.math_reg(Math::Move, reg, VALUE),
            Simple::Number(_) => unreachable!("not a variable"),
        };
        if counted(t) {
            self.a.swap(VALUE, base, at); // xchg
            self.drop_rax(t, true);
        } else {
            self.a.store(base, at, VALUE);
        }
    }

    fn root(&self, r: &Root) -> (Simple, Type) {
        match r {
            Root::Local(n) => (self.places[*n], self.slots[*n].clone()),
            Root::Field(n) => (Simple::Slot(SELF, BODY + *n as i32 * 8), self.p.bodies[self.body.unwrap()].fields[*n].ty.clone()),
        }
    }

    /// VALUE holds the address of a list or shape's slot. Copy the list or shape
    /// if anything else uses it, then put its own address in VALUE.
    fn make_ours(&mut self, t: &Type) {
        let ours = self.a.label();
        self.a.move_reg(THIRD, VALUE);
        self.a.load(VALUE, VALUE, 0);
        self.a.compare_uses();
        self.a.jump_if(E, ours);
        self.a.push(THIRD);
        self.a.push(VALUE);
        let copy = format!("t{}_copy", self.type_id(t));
        self.call(&copy, 1);
        self.a.pop(THIRD);
        self.a.store(THIRD, 0, VALUE);
        self.a.here(ours);
    }

    /// Follow the first 'steps' steps to a place: VALUE = its address. All its
    /// positions and keys are pushed, and their types are given.
    fn find(&mut self, p: &Place, steps: usize, rt: Option<&Program>) -> (Type, Vec<Type>) {
        let mut keys = vec![];
        for s in &p.path {
            if let Step::Index(e, _) = s {
                self.push_value(e, rt);
                keys.push(self.type_of_in(e, rt));
            }
        }
        let count = keys.len();
        let (Simple::Slot(base, at), mut t) = self.root(&p.root) else { unreachable!("has parts") };
        self.a.address(VALUE, base, at);
        let mut n = 0;
        for s in &p.path[..steps] {
            self.make_ours(&t);
            match (s, t) {
                (Step::Index(_, pos), Type::Table(key, inner)) => {
                    let up = count - 1 - n;
                    let spot = self.tool(&Type::Table(key.clone(), inner.clone()), "spot");
                    self.a.push(VALUE);
                    self.a.push_mem(TOP, (up as i32 + 1) * 8);
                    self.call(&spot, 2);
                    let bad = self.bad_key(up, &key, *pos);
                    self.a.test(VALUE);
                    self.a.jump_if(E, bad);
                    n += 1;
                    t = *inner;
                }
                (Step::Member(i), Type::Shape(id)) => {
                    self.a.address(VALUE, VALUE, 8 + *i as i32 * 8);
                    t = self.p.shapes[id].fields[*i].1.clone();
                }
                (Step::Index(_, pos), Type::List(inner)) => {
                    self.a.load(SECOND, TOP, (count - 1 - n) as i32 * 8);
                    self.check_index(*pos);
                    self.a.item_address(LIST);
                    n += 1;
                    t = *inner;
                }
                _ => unreachable!("checked: has parts"),
            }
        }
        (t, keys)
    }

    /// Drop the positions and keys that find() pushed, leaving VALUE alone.
    fn drop_keys(&mut self, keys: &[Type]) {
        if keys.iter().any(counted) {
            for key in keys.iter().rev() {
                if counted(key) { self.drop_top(key) } else { self.a.discard(1) }
            }
        } else {
            self.a.discard(keys.len());
        }
    }

    /// The type of the list, table or shape that the last step of a place is in.
    fn holder(&self, p: &Place) -> Type {
        let mut t = self.root(&p.root).1;
        for s in &p.path[..p.path.len() - 1] {
            t = match (s, t) {
                (Step::Member(i), Type::Shape(id)) => self.p.shapes[id].fields[*i].1.clone(),
                (Step::Index(..), Type::List(inner) | Type::Table(_, inner)) => *inner,
                _ => unreachable!("checked: has parts"),
            };
        }
        t
    }

    /// Leave orbits back to the given depth, keeping VALUE.
    fn leave(&mut self, depth: usize) {
        let ends: Vec<(usize, usize)> = self.open[depth..]
            .iter()
            .rev()
            .filter_map(|o| if let Open::Orbit(a, b) = o { Some((*a, *b)) } else { None })
            .collect();
        if ends.is_empty() {
            return;
        }
        self.a.push(VALUE);
        for (from, to) in ends {
            self.end_orbit(from, to);
        }
        self.a.pop(VALUE);
    }

    fn looped(&mut self, again: Label, out: Label, code: &Code, rt: Option<&Program>) {
        self.open.push(Open::Loop { again, out });
        self.code_in(code, rt);
        self.open.pop();
    }

    fn st(&mut self, s: &St, rt: Option<&Program>) {
        match s {
            St::Create(n, e) => {
                self.ex(e, rt);
                let t = self.slots[*n].clone();
                self.replace(self.places[*n], &t);
            }
            St::Set(p, e) if p.path.is_empty() => {
                self.ex(e, rt);
                let (place, t) = self.root(&p.root);
                self.replace(place, &t);
            }
            St::Set(p, e) if matches!(self.holder(p), Type::Table(..)) => {
                self.push_value(e, rt);
                let (t, mut keys) = self.find(p, p.path.len() - 1, rt);
                self.make_ours(&t);
                let put = self.tool(&t, "put");
                self.a.push(VALUE);
                self.a.push_mem(TOP, 8);
                self.a.push_mem(TOP, (keys.len() as i32 + 2) * 8);
                self.call(&put, 3);
                // The table has the last key and the value now.
                keys.pop();
                self.a.discard(1);
                self.drop_keys(&keys);
                self.a.discard(1);
            }
            St::Remove(p) => {
                let (t, keys) = self.find(p, p.path.len() - 1, rt);
                self.make_ours(&t);
                if let (Type::List(_), Some(Step::Index(_, pos))) = (&t, p.path.last()) {
                    self.a.load(SECOND, TOP, 0);
                    self.check_index(*pos);
                }
                let cut = self.tool(&t, "cut");
                self.a.push(VALUE);
                self.a.push_mem(TOP, 8);
                self.call(&cut, 2);
                self.drop_keys(&keys);
            }
            St::Rescue(slot, e, problem, code) => {
                let (failed, end) = (self.a.label(), self.a.label());
                let tell = std::mem::replace(&mut self.tell, problem.is_some());
                self.attempt(e, failed);
                self.tell = tell;
                let t = self.type_of(e);
                match slot {
                    Some(n) => self.replace(self.places[*n], &t),
                    None => self.drop_rax(&t, false),
                }
                self.a.jump(end);
                self.a.here(failed);
                if let Some(n) = problem {
                    self.call("rt_said", 0);
                    self.replace(self.places[*n], &Type::Text);
                }
                self.code_in(code, rt);
                self.a.here(end);
            }
            St::Set(p, e) => {
                self.push_value(e, rt);
                let (t, keys) = self.find(p, p.path.len(), rt);
                self.drop_keys(&keys);
                self.a.pop(SECOND);
                if counted(&t) {
                    self.a.swap(SECOND, VALUE, 0);
                    self.a.move_reg(VALUE, SECOND);
                    self.drop_rax(&t, false);
                } else {
                    self.a.store(VALUE, 0, SECOND);
                }
            }
            St::Add(p, e) => {
                self.push_value(e, rt);
                let (t, keys) = self.find(p, p.path.len(), rt);
                self.drop_keys(&keys);
                self.make_ours(&t);
                // THIRD still holds the slot's address, which growing needs.
                let fits = self.a.label();
                self.a.load(SECOND, VALUE, 8);
                self.a.math_mem(Math::Compare, SECOND, VALUE, 16);
                self.a.jump_if(L, fits);
                self.a.push(THIRD);
                self.a.push(VALUE);
                self.call("rt_list_grow", 1);
                self.a.pop(THIRD);
                self.a.store(THIRD, 0, VALUE);
                self.a.load(SECOND, VALUE, 8);
                self.a.here(fits);
                self.a.pop(THIRD);
                self.a.store_item(LIST);
                self.a.count_up(VALUE, 8); // inc length
            }
            St::If(arms, last) => {
                let end = self.a.label();
                for (c, code) in arms {
                    let next = self.a.label();
                    self.jump_unless(c, next, rt);
                    self.code_in(code, rt);
                    self.a.jump(end);
                    self.a.here(next);
                }
                self.code_in(last, rt);
                self.a.here(end);
            }
            St::While(c, code) => {
                // Test once before the loop and again at its end, to jump less.
                let (top, again, out) = (self.a.label(), self.a.label(), self.a.label());
                self.jump_unless(c, out, rt);
                self.a.here(top);
                self.looped(again, out, code, rt);
                self.a.here(again);
                self.jump_when(c, top, rt);
                self.a.here(out);
            }
            St::ForRange(slot, first, last, code) => {
                let end_at = self.hidden_at(self.hidden);
                self.hidden += 2;
                let place = self.places[*slot];
                let (top, again, out) = (self.a.label(), self.a.label(), self.a.label());
                let end = match self.simple(last) {
                    Some(Simple::Number(n)) => {
                        self.ex(first, rt);
                        Simple::Number(n)
                    }
                    _ => {
                        self.push_value(first, rt);
                        self.ex(last, rt);
                        self.a.store(FRAME, end_at, VALUE);
                        self.a.pop(VALUE);
                        Simple::Slot(FRAME, end_at)
                    }
                };
                self.replace(place, &Type::Whole);
                self.with_simple(Math::Compare, end);
                self.a.jump_if(G, out);
                self.a.here(top);
                self.looped(again, out, code, rt);
                self.a.here(again);
                self.set_simple(VALUE, place);
                self.with_simple(Math::Compare, end);
                self.a.jump_if(GE, out); // checked before adding, so it can't overflow
                self.a.add_one();
                self.replace(place, &Type::Whole);
                self.a.jump(top);
                self.a.here(out);
            }
            St::ForEach(slot, e, code) => {
                let (list_at, count_at) = (self.hidden_at(self.hidden), self.hidden_at(self.hidden + 1));
                self.hidden += 2;
                let list = self.type_of(e);
                self.drops.push((list_at, list.clone()));
                let item = self.slots[*slot].clone();
                let place = self.places[*slot];
                let (again, out) = (self.a.label(), self.a.label());
                self.ex(e, rt);
                self.a.store(FRAME, list_at, VALUE);
                self.a.set(VALUE, 0);
                self.a.store(FRAME, count_at, VALUE);
                self.a.here(again);
                self.a.load(VALUE, FRAME, list_at);
                self.a.load(SECOND, FRAME, count_at);
                self.a.math_mem(Math::Compare, SECOND, VALUE, 8);
                self.a.jump_if(GE, out);
                self.a.count_up(FRAME, count_at); // inc
                self.a.load_item(LIST);
                if counted(&item) {
                    self.keep_rax();
                }
                self.replace(place, &item);
                self.looped(again, out, code, rt);
                self.a.jump(again);
                self.a.here(out);
                self.a.set(VALUE, 0);
                self.replace(Simple::Slot(FRAME, list_at), &list);
            }
            St::Orbit(from, to, code) => {
                self.call("rt_orbit_begin", 0);
                self.open.push(Open::Orbit(*from, *to));
                self.code_in(code, rt);
                self.open.pop();
                self.end_orbit(*from, *to);
            }
            St::Return(e) => {
                if let Some(e) = e {
                    self.ex(e, rt);
                }
                self.leave(0);
                let done = self.done;
                self.a.jump(done);
            }
            St::Fail(e, pos, in_function) => {
                self.ex(e, rt);
                self.a.push(VALUE);
                if *in_function {
                    self.call("rt_say", 1);
                    self.leave(0);
                    self.a.set(VALUE, 0);
                    let done = self.done;
                    self.a.jump(done);
                } else {
                    self.call("rt_say", 1);
                    let place = self.place(*pos);
                    self.push_text(&place);
                    self.call("rt_failed", 1);
                }
            }
            St::Stop | St::Skip => {
                let depth = self.open.iter().rposition(|o| matches!(o, Open::Loop { .. })).unwrap();
                self.leave(depth);
                let Open::Loop { again, out } = self.open[depth] else { unreachable!() };
                self.a.jump(if matches!(s, St::Stop) { out } else { again });
            }
            St::Link(from, signal, to, pos) => {
                let id = self.push_body(from, *pos);
                let code = match to {
                    Target::Handler(e, h) => {
                        let kind = self.push_body(e, *pos);
                        Ok(self.name(&format!("deliver {kind} {h}")))
                    }
                    Target::Screen(d) => {
                        self.on_screen.push((id, *signal));
                        self.a.set(VALUE, 0);
                        self.a.push(VALUE);
                        Err(if *d == Dock::ScreenShow { 1 } else { 2 })
                    }
                };
                // Stack: from, to. The link takes over our use of 'to'.
                self.a.load(VALUE, TOP, 8);
                let at = self.links_at(id, *signal);
                self.a.address(VALUE, VALUE, at);
                self.a.push(VALUE);
                match code {
                    Ok(l) => self.a.code_address(l),
                    Err(n) => self.a.set(VALUE, n),
                }
                self.a.push(VALUE);
                self.a.push_mem(TOP, 16);
                self.call("rt_link", 4);
                self.drop_top(&Type::Body(id));
            }
            St::LinkDock(signal, to, h, pos) => {
                let id = self.push_body(to, *pos);
                self.a.global_address((DOCK_LINKS + signal) * 8);
                self.a.push(VALUE);
                let l = self.name(&format!("deliver {id} {h}"));
                self.a.code_address(l);
                self.a.push(VALUE);
                self.a.push_mem(TOP, 16);
                self.call("rt_link", 4);
            }
            St::Send(to, h, args, pos) => {
                let id = self.push_body(to, *pos);
                for a in args {
                    self.push_value(a, rt);
                }
                self.a.push_mem(TOP, args.len() as i32 * 8);
                let l = self.name(&format!("deliver {id} {h}"));
                self.a.code_address(l);
                self.a.push(VALUE);
                self.a.set(VALUE, args.len() as i64);
                self.a.push(VALUE);
                self.call("rt_post", 3);
                for n in (0..args.len()).rev() {
                    self.a.pop(SECOND);
                    self.a.store(VALUE, n as i32 * 8, SECOND);
                }
                self.drop_top(&Type::Body(id));
            }
            St::Emit(signal, args) => {
                let id = self.body.unwrap();
                // The links are looked up after the values, but are pushed first.
                for a in args {
                    self.push_value(a, rt);
                }
                let at = self.links_at(id, *signal);
                self.a.push_mem(SELF, at);
                self.call(&format!("b{id}_emit{signal}"), args.len() + 1);
            }
            St::Do(e) => {
                let t = self.type_of_in(e, rt);
                self.ex(e, rt);
                self.drop_rax(&t, false);
            }
        }
    }

}
