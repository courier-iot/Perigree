//! Machine code for the small chip of an Arduino Uno, the ATmega328P.
//!
//! It works with one byte at a time, and has 2 KB of memory for what changes and 32 KB for the
//! program. So this doesn't share the way of the other chips (see asm.rs), where every value has 8
//! bytes. Here each whole number gets as many bytes as it can ever need: 'scan' follows all numbers
//! through the program to find out how large they get. Those without a limit keep their 8 bytes, so
//! programs still give the same answers as everywhere.
//!
//! Registers: a value is in r18 to r25, lowest byte first, and a second one in r10 to r17. r2 is
//! always 0, r8 and r9 have the body whose turn it is, Y is just below the variables of a routine.
//! X, Z, r0, r1 and r3 to r7 are for a moment only. avr.asm has the longer pieces.

use crate::ast::BinOp;
use crate::check::{check_runtime, GIVES_REASON};
use crate::core::*;
use crate::error::Pos;
use crate::inline::only_used;
use crate::kept;
use crate::parser::parse;
use std::collections::{BTreeMap, HashMap};

const PIECES: &str = include_str!("avr.asm");

/// Where our own things in memory begin. uno.peri and uno_parts.peri tell what they are.
const GLOBALS: i32 = 0x100;
const BUILD: i32 = GLOBALS;
const FAILED: i32 = GLOBALS + 2;
const READ: i32 = GLOBALS + 28;
/// The program's room in the flash; the loader that gets it over the cable is above.
pub const ROOM: usize = 32256;
/// In the lists of a text or list: after how many uses it has, and its length.
const ITEMS: i32 = 3;

const Y: u8 = 28;
const SELF: u8 = 8;

type Label = usize;

// ---- the assembler ----

#[derive(Clone, Copy, Debug)]
enum Half {
    /// Of a place in the data, with the sign for the flash.
    DataLow(usize),
    DataHigh(usize),
    CodeLow(Label),
    CodeHigh(Label),
}

#[derive(Clone, Copy, Debug)]
enum Item {
    Word(u16),
    Here(Label),
    /// If a flag is as wanted: the bits of the instruction, and where to.
    Branch(u16, Label),
    Go(Label),
    Call(Label),
    /// Always as long.
    Far(Label),
    Half(u8, Half),
    /// The address of something in the data, as a word.
    Data(usize),
}

/// What is needed to get to somewhere, in words.
fn long(item: &Item, wide: bool) -> usize {
    match item {
        Item::Here(_) => 0,
        Item::Word(_) | Item::Half(..) | Item::Data(_) => 1,
        Item::Far(_) => 2,
        Item::Branch(..) if wide => 3,
        Item::Go(_) | Item::Call(_) if wide => 2,
        _ => 1,
    }
}

const FLAGS: [(&str, u16); 14] = [
    ("brcs", 0xF000), ("brlo", 0xF000), ("breq", 0xF001), ("brmi", 0xF002), ("brvs", 0xF003), ("brlt", 0xF004), ("brts", 0xF006),
    ("brcc", 0xF400), ("brsh", 0xF400), ("brne", 0xF401), ("brpl", 0xF402), ("brvc", 0xF403), ("brge", 0xF404), ("brtc", 0xF406),
];

/// The bits of an instruction without places to go to.
fn bits(name: &str, a: i32, b: i32) -> Vec<u16> {
    let two = |base: u16, d: i32, r: i32| vec![base | (r as u16 & 16) << 5 | (d as u16) << 4 | r as u16 & 15];
    let number = |base: u16, d: i32, k: i32| {
        assert!((16..32).contains(&d), "{name} needs r16 or later, not r{d}");
        vec![base | (k as u16 & 0xF0) << 4 | (d as u16 - 16) << 4 | k as u16 & 15]
    };
    let one = |base: u16| vec![base | (a as u16) << 4];
    let pair = |base: u16| vec![base | (b as u16 & 0x30) << 2 | (a as u16 - 24) / 2 << 4 | b as u16 & 15];
    match name {
        "add" => two(0x0C00, a, b),
        "adc" => two(0x1C00, a, b),
        "sub" => two(0x1800, a, b),
        "sbc" => two(0x0800, a, b),
        "and" => two(0x2000, a, b),
        "or" => two(0x2800, a, b),
        "eor" => two(0x2400, a, b),
        "clr" => two(0x2400, a, a),
        "tst" => two(0x2000, a, a),
        "mov" => two(0x2C00, a, b),
        "cp" => two(0x1400, a, b),
        "cpc" => two(0x0400, a, b),
        "cpse" => two(0x1000, a, b),
        "mul" => two(0x9C00, a, b),
        "movw" => vec![0x0100 | (a as u16 / 2) << 4 | b as u16 / 2],
        "ldi" => number(0xE000, a, b),
        "cpi" => number(0x3000, a, b),
        "subi" => number(0x5000, a, b),
        "sbci" => number(0x4000, a, b),
        "andi" => number(0x7000, a, b),
        "ori" => number(0x6000, a, b),
        "com" => one(0x9400),
        "neg" => one(0x9401),
        "inc" => one(0x9403),
        "asr" => one(0x9405),
        "lsr" => one(0x9406),
        "ror" => one(0x9407),
        "dec" => one(0x940A),
        "push" => one(0x920F),
        "pop" => one(0x900F),
        "ld X" => one(0x900C),
        "ld X+" => one(0x900D),
        "ld -X" => one(0x900E),
        "ld Z" => one(0x8000),
        "ld Z+" => one(0x9001),
        "lpm Z" => one(0x9004),
        "lpm Z+" => one(0x9005),
        "st X" => one(0x920C),
        "st X+" => one(0x920D),
        "st Z" => one(0x8200),
        "st Z+" => one(0x9201),
        // With a distance from Y or Z: that is 0 to 63 in b, and 64 more for Y.
        "ldd" | "std" => {
            let (q, y) = (b as u16 & 63, (b as u16 & 64) >> 3);
            let store = if name == "std" { 0x0200 } else { 0 };
            vec![0x8000 | store | (q & 32) << 8 | (q & 24) << 7 | q & 7 | y | (a as u16) << 4]
        }
        "lds" => vec![0x9000 | (a as u16) << 4, b as u16],
        "sts" => vec![0x9200 | (a as u16) << 4, b as u16],
        "in" => vec![0xB000 | (b as u16 & 0x30) << 5 | (a as u16) << 4 | b as u16 & 15],
        "out" => vec![0xB800 | (b as u16 & 0x30) << 5 | (a as u16) << 4 | b as u16 & 15],
        "adiw" => pair(0x9600),
        "sbiw" => pair(0x9700),
        "sbrc" => vec![0xFC00 | (a as u16) << 4 | b as u16],
        "sbrs" => vec![0xFE00 | (a as u16) << 4 | b as u16],
        "sbis" => vec![0x9B00 | (a as u16) << 3 | b as u16],
        "bst" => vec![0xFA00 | (a as u16) << 4 | b as u16],
        "ijmp" => vec![0x9409],
        "icall" => vec![0x9509],
        "ret" => vec![0x9508],
        "reti" => vec![0x9518],
        "sec" => vec![0x9408],
        "clc" => vec![0x9488],
        "set" => vec![0x9468],
        "clt" => vec![0x94E8],
        "cli" => vec![0x94F8],
        "sei" => vec![0x9478],
        "sleep" => vec![0x9588],
        "nop" => vec![0],
        _ => panic!("no instruction {name}"),
    }
}

// ---- how large numbers get ----

/// From the smallest to the largest that a number can be, or nothing if it never is anything.
type Range = Option<(i64, i64)>;
const FULL: Range = Some((i64::MIN, i64::MAX));
const PLACE: Range = Some((-32768, 32767));

fn both(a: Range, b: Range) -> Range {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
        _ => a.or(b),
    }
}

/// How many bytes hold a number: 1, 2, 4 or 8.
fn bytes(r: Range) -> usize {
    let (low, high) = r.unwrap_or((0, 0));
    [1usize, 2, 4].into_iter().find(|w| {
        let end = 1i64 << (w * 8 - 1);
        low >= -end && high < end
    }).unwrap_or(8)
}

/// The largest range with as many bytes.
fn widened(r: Range) -> Range {
    let w = bytes(r);
    if w == 8 { FULL } else { Some((-(1 << (w * 8 - 1)), (1 << (w * 8 - 1)) - 1)) }
}

/// Something that runs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum Who {
    Mission,
    Fn(usize),
    /// A function of uno.peri.
    Own(usize),
    On(usize, usize),
}

/// All that is known about the sizes of numbers.
#[derive(Default)]
struct Known {
    slots: HashMap<(Who, usize), Range>,
    gives: HashMap<Who, Range>,
    fields: HashMap<(usize, usize), Range>,
    parts: HashMap<(usize, usize), Range>,
    /// Of whole numbers in lists; all lists together.
    items: Range,
}

/// What a number goes into.
#[derive(Clone, Copy)]
enum Into_ {
    Slot(Who, usize),
    Gives(Who),
    Field(usize, usize),
    Part(usize, usize),
    Items,
}

struct Gen<'p> {
    p: &'p Program,
    own: Program,
    names: HashMap<String, usize>,
    known: Known,
    /// While looking for sizes: whether something changed, how often we looked, and who runs.
    changed: bool,
    round: usize,
    runs: Vec<Who>,
    // ---- code ----
    out: Vec<Item>,
    labels: usize,
    data: Vec<u8>,
    /// Places in the data that hold an address: where, and of what.
    joins: Vec<(usize, Half)>,
    texts: HashMap<String, usize>,
    kinds: HashMap<(Type, usize), usize>,
    who_at: HashMap<Who, Label>,
    piece_at: BTreeMap<String, Label>,
    drops: HashMap<Type, Label>,
    todo: Vec<Todo>,
    // ---- the routine being made ----
    who: Who,
    slots: Vec<Type>,
    places: Vec<i32>,
    size: i32,
    exit: Label,
    /// Loops: where the next round begins, where they end, how many bytes are on the stack there.
    open: Vec<(Label, Label)>,
    stubs: Vec<(Label, Stub)>,
    /// Whether someone wants to know why something failed.
    tell: bool,
    /// Variables without a name that have to be dropped at the end.
    hidden: Vec<(i32, Type)>,
    problem: Option<String>,
}

enum Todo {
    Routine(Who),
    Piece(String),
    Drop(Type, Label),
}

#[derive(Clone, PartialEq)]
enum Stub {
    Problem(String, Pos),
    /// An item that isn't there; its number has this many bytes.
    Item(usize, Pos),
    /// A function failed, and nobody deals with it.
    Failed(Pos),
}

/// Where a value is: at a distance from Y, or in the body whose turn it is.
#[derive(Clone, Copy, Debug)]
struct Spot {
    own: bool,
    at: i32,
}

pub fn build(p: &Program) -> Result<Vec<u8>, String> {
    let ready = |e: Vec<crate::error::Error>| -> Program { panic!("uno.peri: {}", e[0].render("uno.peri", kept::text("uno.peri uno_parts.peri root.peri"))) };
    let own = parse(&format!("{}\nmission {{ }}\n", kept::text("uno.peri uno_parts.peri root.peri"))).map_err(|e| vec![*e]).and_then(|i| check_runtime(&i)).unwrap_or_else(ready);
    let names = own.fns.iter().enumerate().map(|(n, f)| (f.name.clone(), n)).collect();
    let p = only_used(p);
    let mut g = Gen {
        p: &p,
        own,
        names,
        known: Known::default(),
        changed: false,
        round: 0,
        runs: vec![],
        out: vec![],
        labels: 0,
        data: vec![],
        joins: vec![],
        texts: HashMap::new(),
        kinds: HashMap::new(),
        who_at: HashMap::new(),
        piece_at: BTreeMap::new(),
        drops: HashMap::new(),
        todo: vec![],
        who: Who::Mission,
        slots: vec![],
        places: vec![],
        size: 0,
        exit: 0,
        open: vec![],
        stubs: vec![],
        tell: false,
        hidden: vec![],
        problem: None,
    };
    g.scan();
    if let Some(problem) = g.problem.take() {
        return Err(problem);
    }
    g.start();
    while let Some(todo) = g.todo.pop() {
        match todo {
            Todo::Routine(who) => g.routine(who),
            Todo::Piece(name) => g.piece(&name),
            Todo::Drop(t, l) => {
                let kind = g.kind(&t, 2);
                g.here(l);
                g.half(30, Half::DataLow(kind));
                g.half(31, Half::DataHigh(kind));
                g.go("drop");
            }
        }
    }
    if let Some(problem) = g.problem.take() {
        return Err(problem);
    }
    g.join()
}

/// As files for such chips are written: lines of numbers, each with a sum to check it by.
pub fn hex(program: &[u8]) -> String {
    let mut out = String::new();
    let mut line = |kind: u8, at: usize, data: &[u8]| {
        let mut all = vec![data.len() as u8, (at >> 8) as u8, at as u8, kind];
        all.extend(data);
        let sum = all.iter().fold(0u8, |s, b| s.wrapping_sub(*b));
        all.push(sum);
        out.push(':');
        all.iter().for_each(|b| out += &format!("{b:02X}"));
        out.push('\n');
    };
    for (n, part) in program.chunks(16).enumerate() {
        line(0, n * 16, part);
    }
    line(1, 0, &[]);
    out
}

/// The other way around.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let mut out = vec![];
    for line in text.lines().map(str::trim).filter(|l| l.starts_with(':')) {
        let all: Option<Vec<u8>> = (1..line.len()).step_by(2).map(|i| u8::from_str_radix(line.get(i..i + 2)?, 16).ok()).collect();
        let all = all?;
        if all.len() < 5 || all.len() != all[0] as usize + 5 || all.iter().fold(0u8, |s, b| s.wrapping_add(*b)) != 0 {
            return None;
        }
        match all[3] {
            0 => {
                let at = (all[1] as usize) << 8 | all[2] as usize;
                if at < out.len() {
                    return None;
                }
                out.resize(at, 0xFF);
                out.extend(&all[4..all.len() - 1]);
            }
            1 => return Some(out),
            _ => {}
        }
    }
    None
}

fn op(o: BinOp) -> &'static str {
    match o {
        BinOp::Add => "radd",
        BinOp::Sub => "rsub",
        BinOp::Mul => "rmul",
        BinOp::Div => "rdiv",
        _ => "rmod",
    }
}

/// A real that is known already.
fn steady(e: &Ex) -> Option<f64> {
    match e {
        Ex::Real(n) => Some(*n),
        Ex::NegReal(x) => steady(x).map(|n| -n),
        Ex::Builtin(Builtin::WholeToReal, args, _) => match &args[0] {
            Ex::Whole(n) => Some(*n as f64),
            _ => None,
        },
        Ex::RealOp(op, a, b, _) => {
            let (a, b) = (steady(a)?, steady(b)?);
            match op {
                BinOp::Add => Some(a + b),
                BinOp::Sub => Some(a - b),
                BinOp::Mul => Some(a * b),
                BinOp::Div if b != 0.0 => Some(a / b),
                _ => None,
            }
        }
        _ => None,
    }
}

impl<'p> Gen<'p> {
    fn label(&mut self) -> Label {
        self.labels += 1;
        self.labels
    }

    fn here(&mut self, l: Label) {
        self.out.push(Item::Here(l));
    }

    fn op(&mut self, name: &str, a: u8, b: i32) {
        let words = bits(name, a as i32, b);
        self.out.extend(words.into_iter().map(Item::Word));
    }

    fn half(&mut self, reg: u8, what: Half) {
        self.out.push(Item::Half(reg, what));
    }

    fn branch(&mut self, name: &str, to: Label) {
        let flag = FLAGS.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("no branch {name}")).1;
        self.out.push(Item::Branch(flag, to));
    }

    fn jump(&mut self, to: Label) {
        self.out.push(Item::Go(to));
    }

    fn piece_label(&mut self, name: &str) -> Label {
        if let Some(l) = self.piece_at.get(name) {
            return *l;
        }
        let l = self.label();
        self.piece_at.insert(name.into(), l);
        self.todo.push(Todo::Piece(name.into()));
        l
    }

    fn call(&mut self, name: &str) {
        let l = self.piece_label(name);
        self.out.push(Item::Call(l));
    }

    fn go(&mut self, name: &str) {
        let l = self.piece_label(name);
        self.jump(l);
    }

    fn who_label(&mut self, who: Who) -> Label {
        if let Some(l) = self.who_at.get(&who) {
            return *l;
        }
        let l = self.label();
        self.who_at.insert(who, l);
        self.todo.push(Todo::Routine(who));
        l
    }

    fn own(&self, name: &str) -> usize {
        *self.names.get(name).unwrap_or_else(|| panic!("uno.peri has no {name}"))
    }

    /// Add a piece from avr.asm.
    fn piece(&mut self, name: &str) {
        let l = self.piece_at[name];
        let head = format!("@ {name}\n");
        let start = PIECES.find(&head).unwrap_or_else(|| panic!("avr.asm has no {name}")) + head.len();
        let code = &PIECES[start..];
        let code = &code[..code.find("\n@ ").unwrap_or(code.len())];
        self.here(l);
        let mut near: HashMap<String, Label> = HashMap::new();
        for line in code.lines() {
            let line = line.split(';').next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            if let Some(name) = line.strip_suffix(':') {
                let l = *near.entry(name.into()).or_insert_with(|| {
                    self.labels += 1;
                    self.labels
                });
                self.here(l);
                continue;
            }
            let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
            let args: Vec<&str> = rest.split(',').map(str::trim).filter(|a| !a.is_empty()).collect();
            let jumps = FLAGS.iter().any(|f| f.0 == what) || ["rjmp", "jmp", "call"].contains(&what);
            if jumps {
                let to = if let Some(own) = args[0].strip_prefix("fn:") {
                    let own = self.own(own);
                    self.who_label(Who::Own(own))
                } else if args[0].starts_with('.') {
                    *near.entry(args[0].into()).or_insert_with(|| {
                        self.labels += 1;
                        self.labels
                    })
                } else {
                    self.piece_label(args[0])
                };
                match what {
                    "call" => self.out.push(Item::Call(to)),
                    "jmp" | "rjmp" => self.jump(to),
                    _ => self.branch(what, to),
                }
                continue;
            }
            let value = |a: &str| a.strip_prefix('r').unwrap_or(a).parse::<i32>().unwrap_or_else(|_| panic!("avr.asm: {line}"));
            match (what, &args[..]) {
                ("ld" | "lpm", [reg, way]) => self.op(&format!("{what} {way}"), value(reg) as u8, 0),
                ("st", [way, reg]) => self.op(&format!("st {way}"), value(reg) as u8, 0),
                ("out" | "sts" | "std", [place, reg]) => self.op(what, value(reg) as u8, value(place)),
                (_, [a, b]) => self.op(what, value(a) as u8, value(b)),
                (_, [a]) => self.op(what, value(a) as u8, 0),
                _ => self.op(what, 0, 0),
            }
        }
    }

    /// Give everything its place, and put the code and the data together.
    fn join(mut self) -> Result<Vec<u8>, String> {
        let mut wide = vec![false; self.out.len()];
        let mut at = vec![0usize; self.labels + 1];
        let end = loop {
            let mut place = 0;
            for (item, wide) in self.out.iter().zip(&wide) {
                if let Item::Here(l) = item {
                    at[*l] = place;
                }
                place += long(item, *wide);
            }
            let end = place;
            place = 0;
            let mut grew = false;
            for (item, wide) in self.out.iter().zip(&mut wide) {
                let next = place + long(item, *wide);
                let (to, most) = match item {
                    Item::Branch(_, to) => (*to, 63i64),
                    Item::Go(to) | Item::Call(to) => (*to, 2047),
                    _ => {
                        place = next;
                        continue;
                    }
                };
                let far = at[to] as i64 - (place as i64 + 1);
                if !*wide && !(-most..=most).contains(&far) {
                    (*wide, grew) = (true, true);
                }
                place = next;
            }
            if !grew {
                break end;
            }
        };
        let base = end * 2;
        let all = base + self.data.len();
        if all > ROOM {
            return Err(format!("it needs {all} bytes, and an Uno has room for {ROOM}\n\nTry: fewer or shorter parts. Decimals, texts put together and lists of texts take the most"));
        }
        let value = |half: Half| -> u16 {
            match half {
                Half::DataLow(n) => (base + n) as u16 & 0xFF,
                Half::DataHigh(n) => ((base + n) as u16 | 0x8000) >> 8,
                Half::CodeLow(l) => at[l] as u16 & 0xFF,
                Half::CodeHigh(l) => at[l] as u16 >> 8,
            }
        };
        let mut words: Vec<u16> = vec![];
        for (item, wide) in self.out.iter().zip(&wide) {
            let place = words.len();
            match item {
                Item::Here(_) => {}
                Item::Word(w) => words.push(*w),
                Item::Branch(flag, to) if !*wide => words.push(flag | ((at[*to] as i64 - place as i64 - 1) as u16 & 0x7F) << 3),
                // The other way around, over a jump.
                Item::Branch(flag, to) => words.extend([(flag ^ 0x0400) | 2 << 3, 0x940C, at[*to] as u16]),
                Item::Go(to) if !*wide => words.push(0xC000 | (at[*to] as i64 - place as i64 - 1) as u16 & 0xFFF),
                Item::Call(to) if !*wide => words.push(0xD000 | (at[*to] as i64 - place as i64 - 1) as u16 & 0xFFF),
                Item::Go(to) | Item::Far(to) => words.extend([0x940C, at[*to] as u16]),
                Item::Call(to) => words.extend([0x940E, at[*to] as u16]),
                Item::Half(reg, half) => words.extend(bits("ldi", *reg as i32, value(*half) as i32)),
                Item::Data(n) => words.push((base + n) as u16 | 0x8000),
            }
        }
        for (place, what) in &self.joins {
            self.data[*place] = value(*what) as u8;
        }
        if std::env::var_os("PERIGREE_MAP").is_some() {
            let mut all: Vec<(usize, String)> = self.who_at.iter().map(|(w, l)| (at[*l] * 2, match w {
                Who::Own(n) => self.own.fns[*n].name.clone(),
                Who::Fn(n) => format!("fn {}", self.p.fns[*n].name),
                w => format!("{w:?}"),
            })).collect();
            all.extend(self.piece_at.iter().map(|(n, l)| (at[*l] * 2, format!("@{n}"))));
            all.push((base, "data".into()));
            all.sort();
            all.iter().for_each(|(at, name)| eprintln!("{at:#06x} {name}"));
        }
        let mut program: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        program.extend(&self.data);
        if program.len() % 2 == 1 {
            program.push(0xFF);
        }
        Ok(program)
    }

    // ---- data in the flash ----

    /// A text: a byte for its uses, which don't count here, the length in 2 bytes, and what it says.
    fn text(&mut self, s: &str) -> usize {
        if let Some(n) = self.texts.get(s) {
            return *n;
        }
        let n = self.data.len();
        self.data.push(0);
        self.data.extend((s.len() as u16).to_le_bytes());
        self.data.extend(s.as_bytes());
        self.texts.insert(s.into(), n);
        n
    }

    /// The letters of the little screen: 0 are the small ones, 7 bytes for each, and 1 the large ones with 25.
    /// display.peri has them in rows, with 5 dots in each sign. Here they are in columns, as the screen wants
    /// them: first the upper 8 or 16 dots of each, then what is left of all.
    fn letters(&mut self, large: bool) -> usize {
        let name = if large { "\0large" } else { "\0small" };
        if let Some(n) = self.texts.get(name) {
            return *n;
        }
        let from = kept::text("display.peri").find(if large { "fn dp_large()" } else { "fn dp_small()" }).expect("letters");
        let all: Vec<u32> = kept::text("display.peri")[from..].split('"').nth(1).expect("letters").bytes().map(|b| if b == 126 { 52 } else { b as u32 - 40 }).collect();
        let (wide, high) = if large { (10, 20) } else { (6, 9) };
        let n = self.data.len();
        for letter in all.chunks(if large { 40 } else { 9 }) {
            let rows: Vec<u32> = if large { letter.chunks(2).map(|r| r[0] + r[1] * 32).collect() } else { letter.to_vec() };
            let columns: Vec<u32> = (0..wide).map(|x| (0..high).map(|y| (rows[y] >> x & 1) << y).sum()).collect();
            if large {
                columns.iter().for_each(|c| self.data.extend([*c as u8, (*c >> 8) as u8]));
                columns.chunks(2).for_each(|c| self.data.push((c[0] >> 16 | c[1] >> 16 << 4) as u8));
            } else {
                columns.iter().for_each(|c| self.data.push(*c as u8));
                self.data.push(columns.iter().enumerate().map(|(x, c)| (*c >> 8 << x) as u8).sum());
            }
        }
        self.texts.insert(name.into(), n);
        n
    }

    fn data_place(&mut self, at: usize, of: usize) {
        self.joins.push((at, Half::DataLow(of)));
        self.joins.push((at + 1, Half::DataHigh(of)));
    }

    /// A description of a type, for the support code: what it is, how many bytes it takes in a list
    /// or shape, and more for some. uno.peri says how it is read.
    fn kind(&mut self, t: &Type, size: usize) -> usize {
        if let Some(n) = self.kinds.get(&(t.clone(), size)) {
            return *n;
        }
        let (what, more) = match t {
            Type::Nothing | Type::Whole => (0, 0),
            Type::Real => (1, 0),
            Type::Truth => (2, 0),
            Type::Text => (3, 0),
            Type::List(_) => (4, 2),
            Type::Shape(id) => (5, 3 + self.p.shapes[*id].fields.len() * 4),
            Type::Body(_) => (6, 2),
            Type::Table(..) | Type::Numbers(_) => (0, 0),
        };
        let n = self.data.len();
        self.kinds.insert((t.clone(), size), n);
        self.data.extend([what, size as u8]);
        self.data.resize(n + 2 + more, 0);
        match t {
            Type::List(item) => {
                let size = self.item_size(item);
                let of = self.kind(item, size);
                self.data_place(n + 2, of);
            }
            Type::Shape(id) => {
                let shape = self.p.shapes[*id].clone();
                let name = self.text(&shape.name);
                self.data_place(n + 2, name);
                self.data[n + 4] = shape.fields.len() as u8;
                for (i, (name, t)) in shape.fields.iter().enumerate() {
                    let name = self.text(name);
                    self.data_place(n + 5 + i * 4, name);
                    let size = self.part_size(*id, i);
                    let of = self.kind(t, size);
                    self.data_place(n + 7 + i * 4, of);
                }
            }
            Type::Body(id) => {
                let name = self.p.bodies[*id].name.clone();
                let name = self.text(&name);
                self.data_place(n + 2, name);
            }
            _ => {}
        }
        n
    }

    /// The same for values on the stack, where the last one is the lowest.
    fn message_kind(&mut self, params: &[Type]) -> usize {
        let kinds: Vec<usize> = params.iter().rev().map(|t| self.kind(t, sent_size(t))).collect();
        let n = self.data.len();
        self.data.extend([5, 0, 0, 0, params.len() as u8]);
        self.data.resize(n + 5 + params.len() * 4, 0);
        for (i, of) in kinds.into_iter().enumerate() {
            self.data_place(n + 7 + i * 4, of);
        }
        n
    }

    // ---- sizes ----

    fn size_of(&self, t: &Type, r: Range) -> usize {
        match t {
            Type::Whole => bytes(r),
            t => sent_size(t),
        }
    }

    fn item_size(&self, t: &Type) -> usize {
        self.size_of(t, self.known.items)
    }

    fn part_size(&self, shape: usize, n: usize) -> usize {
        let r = self.known.parts.get(&(shape, n)).copied().flatten();
        self.size_of(&self.p.shapes[shape].fields[n].1, r)
    }

    fn field_size(&self, body: usize, n: usize) -> usize {
        let r = self.known.fields.get(&(body, n)).copied().flatten();
        self.size_of(&self.p.bodies[body].fields[n].ty, r)
    }

    /// Where a field of a body is: after its number, and 2 bytes for the links of each signal.
    fn field_at(&self, body: usize, n: usize) -> i32 {
        let before: usize = (0..n).map(|i| self.field_size(body, i)).sum();
        2 + self.p.bodies[body].emits.len() as i32 * 2 + before as i32
    }

    fn part_at(&self, shape: usize, n: usize) -> i32 {
        1 + (0..n).map(|i| self.part_size(shape, i)).sum::<usize>() as i32
    }

    fn slot_size(&self, who: Who, n: usize, t: &Type) -> usize {
        self.size_of(t, self.known.slots.get(&(who, n)).copied().flatten())
    }

    fn gives_size(&self, who: Who, t: &Type) -> usize {
        self.size_of(t, self.known.gives.get(&who).copied().flatten())
    }

    fn of(&self, who: Who) -> &Routine {
        match who {
            Who::Mission => &self.p.mission,
            Who::Fn(n) => &self.p.fns[n],
            Who::Own(n) => &self.own.fns[n],
            Who::On(b, h) => &self.p.bodies[b].handlers[h],
        }
    }

    fn put(&mut self, into: Into_, r: Range) {
        if r.is_none() {
            return;
        }
        let place = match into {
            Into_::Slot(who, n) => self.known.slots.entry((who, n)).or_default(),
            Into_::Gives(who) => self.known.gives.entry(who).or_default(),
            Into_::Field(b, n) => self.known.fields.entry((b, n)).or_default(),
            Into_::Part(s, n) => self.known.parts.entry((s, n)).or_default(),
            Into_::Items => &mut self.known.items,
        };
        let mut new = both(*place, r);
        if new != *place {
            // What keeps growing would take forever, so give it all that fits in its bytes.
            if self.round > 5 {
                new = widened(new);
            }
            *place = new;
            self.changed = true;
        }
    }

    fn runs(&mut self, who: Who) {
        if !self.runs.contains(&who) {
            self.runs.push(who);
            self.changed = true;
        }
    }

    /// Follow all numbers until nothing new turns up.
    fn scan(&mut self) {
        // These are called with places and numbers that only the pieces of machine code know.
        for name in ["rt_full", "rt_end", "rt_free", "rt_stop", "rt_stop_item", "rt_put_byte"] {
            let n = self.own(name);
            for i in 0..self.own.fns[n].params.len() {
                self.known.slots.insert((Who::Own(n), i), if name == "rt_stop_item" && i == 0 { FULL } else { PLACE });
            }
        }
        for b in 0..self.p.bodies.len() {
            for h in 0..self.p.bodies[b].handlers.len() {
                for i in 0..self.p.bodies[b].handlers[h].params.len() {
                    self.known.slots.insert((Who::On(b, h), i), FULL);
                }
            }
        }
        self.runs.push(Who::Mission);
        for name in ["rt_run", "rt_full", "rt_end", "rt_free", "rt_stop", "rt_stop_item", "rt_put_byte"] {
            let who = Who::Own(self.own(name));
            self.runs(who);
        }
        loop {
            self.changed = false;
            self.round += 1;
            let mut n = 0;
            while n < self.runs.len() {
                let who = self.runs[n];
                self.enter(who);
                let code = self.of(who).code.clone();
                self.scan_code(&code);
                n += 1;
            }
            if !self.changed || self.problem.is_some() {
                break;
            }
        }
    }

    /// Be in a routine, so that its variables are known.
    fn enter(&mut self, who: Who) {
        self.who = who;
        self.slots = self.of(who).slots.iter().map(|s| s.1.clone()).collect();
    }

    fn in_own(&self) -> bool {
        matches!(self.who, Who::Own(_))
    }

    fn cannot(&mut self, what: &str) {
        self.problem.get_or_insert_with(|| what.into());
    }

    fn scan_code(&mut self, code: &Code) {
        for s in code {
            self.scan_st(s);
        }
    }

    /// A value goes somewhere: note how large it can be.
    fn flow(&mut self, e: &Ex, into: Into_) {
        let r = self.scan_ex(e);
        if self.type_of(e) == Type::Whole {
            self.put(into, r);
        }
    }

    fn into_place(&self, p: &Place) -> Into_ {
        let mut into = match p.root {
            Root::Local(n) => Into_::Slot(self.who, n),
            Root::Field(n) => Into_::Field(self.body(), n),
        };
        let mut t = self.root_type(&p.root);
        for s in &p.path {
            (into, t) = match (s, t) {
                (Step::Member(i), Type::Shape(id)) => (Into_::Part(id, *i), self.p.shapes[id].fields[*i].1.clone()),
                (_, Type::List(item) | Type::Table(_, item)) => (Into_::Items, *item),
                _ => unreachable!("checked: has parts"),
            };
        }
        into
    }

    fn body(&self) -> usize {
        let Who::On(b, _) = self.who else { unreachable!("not in a body") };
        b
    }

    fn root_type(&self, r: &Root) -> Type {
        match r {
            Root::Local(n) => self.slots[*n].clone(),
            Root::Field(n) => self.p.bodies[self.body()].fields[*n].ty.clone(),
        }
    }

    fn scan_place(&mut self, p: &Place) {
        if !p.path.is_empty() {
            self.scan_own("rt_ours", &[PLACE; 2]);
        }
        for s in &p.path {
            if let Step::Index(e, _) = s {
                self.scan_ex(e);
            }
        }
    }

    fn scan_st(&mut self, s: &St) {
        match s {
            St::Create(n, e) => self.flow(e, Into_::Slot(self.who, *n)),
            St::Set(p, e) => {
                self.scan_place(p);
                let into = self.into_place(p);
                self.flow(e, into);
            }
            St::Add(p, e) => {
                self.scan_place(p);
                self.flow(e, Into_::Items);
                self.scan_own("rt_add", &[PLACE; 2]);
            }
            St::Remove(p) => {
                self.scan_place(p);
                self.scan_own("rt_cut", &[PLACE; 3]);
            }
            St::Rescue(slot, e, _, code) => {
                match slot {
                    Some(n) => self.flow(e, Into_::Slot(self.who, *n)),
                    None => {
                        self.scan_ex(e);
                    }
                }
                self.scan_code(code);
            }
            St::If(arms, last) => {
                for (c, code) in arms {
                    self.scan_ex(c);
                    self.scan_code(code);
                }
                self.scan_code(last);
            }
            St::While(c, code) => {
                self.scan_ex(c);
                self.scan_code(code);
            }
            St::Trial(_) | St::Line(_) => unreachable!("not made for an Uno"),
            St::Crew(_) => self.cannot("an Uno has only one core and little memory, so it can't use a crew\n\nTry: do the work in a 'for' loop"),
            St::Orbit(..) => self.cannot("an Uno has too little memory for orbits\n\nTry: launch what is needed at the beginning, and keep it"),
            St::ForRange(slot, first, last, code) => {
                let (first, last) = (self.scan_ex(first), self.scan_ex(last));
                if let (Some(a), Some(b)) = (first, last) {
                    self.put(Into_::Slot(self.who, *slot), both(Some(a), Some(b)));
                }
                self.scan_code(code);
            }
            St::ForEach(slot, e, code) => {
                self.scan_ex(e);
                if self.slots[*slot] == Type::Whole {
                    let r = self.known.items;
                    self.put(Into_::Slot(self.who, *slot), r);
                }
                self.scan_code(code);
            }
            St::Return(None) | St::Stop | St::Skip => {}
            St::Return(Some(e)) => self.flow(e, Into_::Gives(self.who)),
            St::Fail(e, ..) => {
                self.scan_ex(e);
            }
            St::Link(e, _, to, _) => {
                self.scan_ex(e);
                self.scan_own("rt_link", &[PLACE; 3]);
                if let Target::Handler(t, h) = to {
                    self.scan_ex(t);
                    if let Type::Body(b) = self.type_of(t) {
                        self.runs(Who::On(b, *h));
                    }
                }
            }
            St::LinkDock(signal, to, h, _) => {
                self.scan_ex(to);
                if link_place(*signal).is_none() {
                    self.cannot("an Uno has no signals but clock.rang, pins.changed, sensors.pressed and sensors.turned\n\nTry: look at the pin yourself, in a loop");
                }
                self.scan_own("rt_link", &[PLACE; 3]);
                if let Type::Body(b) = self.type_of(to) {
                    self.runs(Who::On(b, *h));
                }
            }
            St::Send(to, h, args, _) => {
                self.scan_ex(to);
                for a in args {
                    self.scan_ex(a);
                }
                self.scan_own("rt_send", &[PLACE; 4]);
                if let Type::Body(b) = self.type_of(to) {
                    self.runs(Who::On(b, *h));
                }
            }
            St::Emit(_, args) => {
                for a in args {
                    self.scan_ex(a);
                }
                self.scan_own("rt_emit", &[PLACE; 4]);
            }
            St::Do(e) if self.idle(e) => {}
            St::Do(e) => {
                self.scan_ex(e);
            }
        }
    }

    /// A function of uno.peri gets values of these sizes.
    fn scan_own(&mut self, name: &str, args: &[Range]) -> Range {
        let Some(n) = self.names.get(name).copied() else {
            self.cannot(&no_action(name));
            return FULL;
        };
        let who = Who::Own(n);
        self.runs(who);
        for (i, r) in args.iter().enumerate() {
            self.put(Into_::Slot(who, i), *r);
        }
        self.known.gives.get(&who).copied().flatten()
    }

    fn scan_ex(&mut self, e: &Ex) -> Range {
        if let Some((name, args)) = self.lower(e) {
            let all: Vec<Range> = args.iter().map(|a| {
                let r = self.scan_ex(a);
                if counted(&self.type_of(a)) { PLACE } else { r }
            }).collect();
            let gives = self.scan_own(name, &all);
            return if self.type_of(e) == Type::Whole { gives } else { None };
        }
        match e {
            Ex::Call(f, args, ..) => {
                let who = if self.in_own() { Who::Own(*f) } else { Who::Fn(*f) };
                self.runs(who);
                for (i, a) in args.iter().enumerate() {
                    self.flow(a, Into_::Slot(who, i));
                }
            }
            Ex::List(_, items) => {
                items.iter().for_each(|i| self.flow(i, Into_::Items));
                self.scan_own("rt_list", &[Some((0, items.len() as i64)), Some((0, 8))]);
                self.scan_own("rt_list_of", &[PLACE, PLACE, PLACE]);
            }
            Ex::Shape(id, parts) => {
                parts.iter().for_each(|(n, e)| self.flow(e, Into_::Part(*id, *n)));
                self.scan_own("rt_alloc", &[PLACE]);
            }
            Ex::Launch(id, given) => {
                given.iter().for_each(|(n, e)| self.flow(e, Into_::Field(*id, *n)));
                let fields = self.p.bodies[*id].fields.clone();
                for (n, f) in fields.iter().enumerate() {
                    if !given.iter().any(|g| g.0 == n) {
                        self.flow(&f.start, Into_::Field(*id, n));
                    }
                }
                self.scan_own("rt_body", &[PLACE]);
            }
            Ex::Table(..) => self.cannot("an Uno has too little memory for tables\n\nTry: two lists, one with the names and one with what they lead to"),
            e => {
                let mut inside = vec![];
                e.parts(&mut |x| inside.push(x.clone()));
                inside.iter().for_each(|x| {
                    self.scan_ex(x);
                });
            }
        }
        // What showing and comparing need depends on the type.
        match e {
            Ex::Join(parts) => {
                for x in parts {
                    self.scan_show(x);
                }
                self.scan_own("rt_fresh", &[]);
                self.scan_own("rt_done", &[]);
            }
            Ex::Dock(Dock::ScreenShow | Dock::ScreenWrite, args, _) => self.scan_show(&args[0]),
            Ex::Same(_, a, _) => match self.type_of(a) {
                Type::Text => {
                    self.scan_own("rt_text_same", &[PLACE; 2]);
                }
                Type::List(_) | Type::Shape(_) => {
                    self.scan_own("rt_same", &[PLACE; 3]);
                }
                _ => {}
            },
            Ex::Index(..) | Ex::Else(..) => {
                self.scan_own("rt_say_item", &[FULL, PLACE]);
            }
            Ex::Builtin(Builtin::Has, ..) => {
                self.scan_own("rt_has", &[PLACE; 3]);
            }
            Ex::Builtin(Builtin::TextToWhole | Builtin::TextToReal, ..) => {
                self.scan_own("rt_say_read", &[PLACE; 2]);
                self.scan_own("rt_read_whole", &[PLACE]);
                self.scan_own("rt_read_real", &[PLACE]);
            }
            Ex::Builtin(Builtin::Raw("raw_drop"), ..) => {}
            _ => {}
        }
        self.range(e)
    }

    fn scan_show(&mut self, e: &Ex) {
        if let Ex::Join(parts) = e {
            parts.iter().for_each(|x| self.scan_show(x));
            return;
        }
        let r = self.range(e);
        match self.type_of(e) {
            Type::Whole => self.scan_own("rt_put_whole", &[r]),
            Type::Real => self.scan_own("rt_put_real", &[]),
            Type::Truth => self.scan_own("rt_put_truth", &[]),
            Type::Text => self.scan_own("rt_put", &[PLACE]),
            _ => self.scan_own("rt_put_inside", &[PLACE; 2]),
        };
    }

    /// How large the answer of a calculation can be, or nothing if it may not fit at all.
    fn exact(op: BinOp, a: (i64, i64), b: (i64, i64)) -> (Range, bool) {
        let (a0, a1, b0, b1) = (a.0 as i128, a.1 as i128, b.0 as i128, b.1 as i128);
        let (low, high) = match op {
            BinOp::Add => (a0 + b0, a1 + b1),
            BinOp::Sub => (a0 - b1, a1 - b0),
            BinOp::Mul => {
                let all = [a0 * b0, a0 * b1, a1 * b0, a1 * b1];
                (*all.iter().min().unwrap(), *all.iter().max().unwrap())
            }
            BinOp::Div => {
                // Dividing by the smallest numbers gives the largest ones.
                let by: Vec<i128> = [b0, b1, -1, 1].into_iter().filter(|b| *b != 0 && (b0..=b1).contains(b)).collect();
                let all: Vec<i128> = by.iter().flat_map(|b| [a0 / b, a1 / b, 0i128.clamp(a0, a1) / b]).collect();
                (all.iter().copied().min().unwrap_or(0), all.iter().copied().max().unwrap_or(0))
            }
            _ => {
                let most = b0.abs().max(b1.abs()).max(1) - 1;
                ((-most).max(a0.min(0)), most.min(a1.max(0)))
            }
        };
        let fits = low >= i64::MIN as i128 && high <= i64::MAX as i128;
        (Some((low.max(i64::MIN as i128) as i64, high.min(i64::MAX as i128) as i64)), fits)
    }

    /// Whether nothing can go wrong or be shown while this is worked out.
    fn calm(&self, e: &Ex) -> bool {
        let fine = match e {
            Ex::Call(..) | Ex::Dock(..) | Ex::Launch(..) | Ex::Index(..) | Ex::Else(..) => false,
            Ex::Builtin(Builtin::TextToWhole | Builtin::TextToReal | Builtin::Split | Builtin::Sqrt, ..) => false,
            Ex::Builtin(Builtin::RealToWhole | Builtin::Round, ..) => false,
            Ex::NegWhole(x, _) => self.range(x).is_none_or(|r| r.0 > i64::MIN),
            Ex::Builtin(Builtin::AbsWhole, args, _) => self.range(&args[0]).is_none_or(|r| r.0 > i64::MIN),
            Ex::WholeOp(op, a, b, _) => {
                let (a, b) = (self.range(a).unwrap_or((0, 0)), self.range(b).unwrap_or((0, 0)));
                Self::exact(*op, a, b).1 && (!matches!(op, BinOp::Div | BinOp::Mod) || b.0 > 0 || b.1 < 0)
            }
            Ex::RealOp(BinOp::Div | BinOp::Mod, _, b, _) => steady(b).is_some_and(|n| n != 0.0),
            _ => true,
        };
        let mut all = fine;
        e.parts(&mut |x| all = all && self.calm(x));
        all
    }

    /// Whether this is a call that has nothing to do in this program, because nothing rings, say.
    fn idle(&self, e: &Ex) -> bool {
        let Ex::Call(f, ..) = e else { return false };
        let needs = match (self.in_own(), self.own.fns[*f.min(&(self.own.fns.len() - 1))].name.as_str()) {
            (true, "rt_rings") => "tm_ring",
            (true, "rt_changes") => "pn_watch",
            (true, "rt_deliver") => "rt_send",
            (true, "rt_remotes") => "sn_remote",
            (true, "rt_dials") => "sn_dial",
            _ => return false,
        };
        !self.runs.contains(&Who::Own(self.own(needs)))
    }

    /// What is known about how large a number gets.
    fn range(&self, e: &Ex) -> Range {
        use Builtin::*;
        if let Some((name, args)) = self.lower(e) {
            if name == "rt_roll" {
                return both(self.range(&args[0]), self.range(&args[1]));
            }
            return self.names.get(name).and_then(|n| self.known.gives.get(&Who::Own(*n)).copied().flatten());
        }
        match e {
            Ex::Whole(n) => Some((*n, *n)),
            Ex::Local(n) => self.known.slots.get(&(self.who, *n)).copied().flatten(),
            Ex::Field(n) => self.known.fields.get(&(self.body(), *n)).copied().flatten(),
            Ex::NegWhole(x, _) => self.range(x).map(|(a, b)| (b.saturating_neg(), a.saturating_neg())),
            Ex::WholeOp(op, a, b, _) => {
                let (a, b) = (self.range(a)?, self.range(b)?);
                let r = Self::exact(*op, a, b).0;
                // The support code only adds to places in memory, which have 16 bits.
                if self.near(*op, a, b, r) { PLACE } else { r }
            }
            Ex::Call(f, ..) => {
                let who = if self.in_own() { Who::Own(*f) } else { Who::Fn(*f) };
                self.known.gives.get(&who).copied().flatten()
            }
            Ex::Member(x, n) => match self.type_of(x) {
                Type::Shape(id) => self.known.parts.get(&(id, *n)).copied().flatten(),
                _ => None,
            },
            Ex::Index(..) => self.known.items,
            Ex::Else(x, other) => both(self.range(x), self.range(other)),
            Ex::Builtin(b, args, _) => match b {
                Length => Some((0, 2047)),
                AbsWhole => self.range(&args[0]).map(|(a, b)| (0, a.saturating_abs().max(b.saturating_abs()))),
                MinWhole => {
                    let (a, b) = (self.range(&args[0])?, self.range(&args[1])?);
                    Some((a.0.min(b.0), a.1.min(b.1)))
                }
                MaxWhole => {
                    let (a, b) = (self.range(&args[0])?, self.range(&args[1])?);
                    Some((a.0.max(b.0), a.1.max(b.1)))
                }
                Raw(name) => match *name {
                    "raw_byte" => Some((0, 255)),
                    "raw_tenfold" | "raw_hear" => Some((0, 255)),
                    "raw_beam" | "raw_slot" | "raw_air" => Some((0, 1)),
                    "raw_until" => Some((-1, 32767)),
                    "raw_letters" => PLACE,
                    "raw_two" | "raw_addr" | "raw_global" | "raw_here" => match (&**name, &args.first()) {
                        ("raw_global", Some(Ex::Whole(n))) => Some((GLOBALS as i64 + n, GLOBALS as i64 + n)),
                        _ => PLACE,
                    },
                    "raw_four" => Some((-(1 << 31), (1 << 31) - 1)),
                    "raw_steps" => Some((0, 1 << 47)),
                    "raw_and" => {
                        let (a, b) = (self.range(&args[0])?, self.range(&args[1])?);
                        match (a.0 >= 0, b.0 >= 0) {
                            (true, true) => Some((0, a.1.min(b.1))),
                            (true, false) => Some((0, a.1)),
                            (false, true) => Some((0, b.1)),
                            _ => FULL,
                        }
                    }
                    "raw_shl" => match (self.range(&args[0])?, self.range(&args[1])?) {
                        ((a, b), (c, d)) if a >= 0 && c >= 0 && d < 40 && b < 1 << 20 => Some((0, b << d)),
                        _ => FULL,
                    },
                    "raw_shr" => match (self.range(&args[0])?, &args[1]) {
                        ((a, b), Ex::Whole(n)) if a >= 0 => Some((a >> n, b >> n)),
                        (_, Ex::Whole(n)) if *n > 0 => Some((0, (u64::MAX >> n) as i64)),
                        ((a, b), _) if a >= 0 => Some((0, b)),
                        _ => FULL,
                    },
                    _ => FULL,
                },
                _ => FULL,
            },
            Ex::Dock(..) => FULL,
            _ => None,
        }
    }

    /// Whether this adds to a place in memory.
    fn near(&self, op: BinOp, a: (i64, i64), b: (i64, i64), r: Range) -> bool {
        self.in_own() && matches!(op, BinOp::Add | BinOp::Sub) && bytes(Some(a)) <= 2 && bytes(Some(b)) <= 2 && bytes(r) > 2
    }

    /// Actions that are done by a function of uno.peri: which, and with what.
    fn lower(&self, e: &Ex) -> Option<(&'static str, Vec<Ex>)> {
        use Builtin::*;
        Some(match e {
            Ex::Dock(Dock::Phone("tm_wait", _), args, _) => match steady(&args[0]) {
                Some(n) => ("rt_wait", vec![Ex::Whole((n.clamp(0.0, 1e9) * 250000.0) as i64)]),
                None => ("tm_wait", args.clone()),
            },
            // Large letters take much room, so they only come along if someone may need them.
            Ex::Dock(Dock::Phone("dp_write", _), args, _) if matches!(args[3], Ex::Whole(_)) => {
                let mut args = args.clone();
                if matches!(args[3], Ex::Whole(n) if n < 2) {
                    args.remove(3);
                    ("dp_write_small", args)
                } else {
                    ("dp_write_large", args)
                }
            }
            Ex::Dock(Dock::Phone(name, _), args, _) => (name, args.clone()),
            Ex::Dock(Dock::ClockNow, args, _) => ("os_now", args.clone()),
            Ex::Dock(Dock::DiceRoll, args, _) => ("rt_roll", args.clone()),
            Ex::Builtin(b, args, _) => {
                let name = match b {
                    Length if self.type_of(&args[0]) == Type::Text => "rt_text_length",
                    ByteAt => "rt_byte_at",
                    Cut => "rt_cut",
                    Stop => "rt_stop",
                    Letters => "rt_letters",
                    Split => "rt_split",
                    Join => "rt_join",
                    IsWhole => "rt_read_whole",
                    IsNumber => "rt_read_real",
                    Code => "rt_code",
                    Letter => "rt_letter",
                    Find => "rt_find_letters",
                    Trim => "rt_trim",
                    Starts => "rt_starts",
                    Ends => "rt_ends",
                    Part => "rt_part",
                    MinReal => "rt_min_real",
                    MaxReal => "rt_max_real",
                    Round => "rt_round",
                    Sqrt => "rt_square_root",
                    Sin => "rt_sin",
                    Cos => "rt_cos",
                    _ => return None,
                };
                (name, args.clone())
            }
            _ => return None,
        })
    }

    fn type_of(&self, e: &Ex) -> Type {
        use Builtin::*;
        match e {
            Ex::Whole(_) | Ex::NegWhole(..) | Ex::WholeOp(..) => Type::Whole,
            Ex::Real(_) | Ex::NegReal(_) | Ex::RealOp(..) => Type::Real,
            Ex::Truth(_) | Ex::Not(_) | Ex::And(..) | Ex::Or(..) => Type::Truth,
            Ex::WholeCmp(..) | Ex::RealCmp(..) | Ex::Same(..) => Type::Truth,
            Ex::Text(_) | Ex::Join(_) => Type::Text,
            Ex::Local(n) => self.slots[*n].clone(),
            Ex::Field(n) => self.p.bodies[self.body()].fields[*n].ty.clone(),
            Ex::SelfBody => Type::Body(self.body()),
            Ex::List(t, _) => Type::List(Box::new(t.clone())),
            Ex::Shape(id, _) => Type::Shape(*id),
            Ex::Launch(id, _) => Type::Body(*id),
            Ex::Call(f, ..) => if self.in_own() { &self.own } else { self.p }.fns[*f].ret.clone(),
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
            Ex::Builtin(Keys, ..) => Type::List(Box::new(Type::Text)),
            Ex::Builtin(b, ..) => match b {
                Letters | Split => Type::List(Box::new(Type::Text)),
                Join | Letter | Trim | Part | Cut => Type::Text,
                IsWhole | IsNumber | Has | Starts | Ends => Type::Truth,
                TextToReal | WholeToReal | Sin | Cos | Sqrt | AbsReal | MinReal | MaxReal | Raw("raw_real") => Type::Real,
                Raw("raw_store" | "raw_set_byte" | "raw_set_two" | "raw_copy" | "raw_drop" | "raw_quiet" | "raw_digits" | "raw_run" | "raw_rest" | "raw_paint" | "raw_wipe") => Type::Nothing,
                _ => Type::Whole,
            },
            Ex::Dock(d, ..) => match d {
                Dock::KeyboardAsk | Dock::FilesRead => Type::Text,
                Dock::ClockNow | Dock::ClockLocal | Dock::DiceRoll => Type::Whole,
                Dock::Phone(name, _) => crate::check::phone_result(name),
                Dock::FilesExists => Type::Truth,
                Dock::FilesList => Type::List(Box::new(Type::Text)),
                _ => Type::Nothing,
            },
            Ex::Choose(..) | Ex::With(..) | Ex::Did(..) => unreachable!("not made for an Uno"),
        }
    }
}

/// How many bytes a value has when it is sent, where a whole number always has all.
fn sent_size(t: &Type) -> usize {
    match t {
        Type::Whole | Type::Real => 8,
        Type::Truth => 1,
        Type::Nothing => 0,
        _ => 2,
    }
}

/// Where the links of a dock's signal are.
fn link_place(signal: usize) -> Option<i32> {
    match crate::check::DOCK_SIGNALS[signal] {
        ("clock", "rang", _) => Some(GLOBALS + 40),
        ("pins", "changed", _) => Some(GLOBALS + 42),
        ("sensors", "pressed", _) => Some(GLOBALS + 68),
        ("sensors", "turned", _) => Some(GLOBALS + 70),
        _ => None,
    }
}

/// Say that an Uno can't do something, by the name of the function for it.
fn no_action(name: &str) -> String {
    let found = crate::check::action_named(name);
    let (dock, action) = found.unwrap_or(("this", name));
    format!("an Uno has no {dock}.{action}\n\nIt has: pins.turn, read, watch, glow, volts, tone, servo and pulse, sensors without loud and claps, display, clock without frozen, cause or memory, dice and screen")
}

include!("avr_code.rs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_for_an_uno_come_back_the_same() {
        let program: Vec<u8> = (0..1000u32).map(|n| (n * 7) as u8).collect();
        let text = hex(&program);
        assert!(text.starts_with(":10000000000"));
        assert_eq!(unhex(&text).unwrap(), program);
        assert_eq!(unhex(&text.replacen("7", "8", 1)), None);
        assert_eq!(unhex("hello"), None);
    }

    #[test]
    fn numbers_get_the_bytes_they_need() {
        assert_eq!(bytes(Some((0, 127))), 1);
        assert_eq!(bytes(Some((0, 128))), 2);
        assert_eq!(bytes(Some((-32768, 5))), 2);
        assert_eq!(bytes(Some((-32769, 5))), 4);
        assert_eq!(bytes(FULL), 8);
        assert_eq!(Gen::exact(BinOp::Add, (0, 100), (1, 1)), (Some((1, 101)), true));
        assert!(!Gen::exact(BinOp::Add, (0, i64::MAX), (1, 1)).1);
        assert_eq!(Gen::exact(BinOp::Mod, (0, 1000), (6, 6)).0, Some((0, 5)));
        assert_eq!(Gen::exact(BinOp::Mod, (-1000, -1), (6, 6)).0, Some((-5, 0)));
        assert_eq!(Gen::exact(BinOp::Div, (-100, 50), (-1, 10)).0, Some((-100, 100)));
    }

    #[test]
    fn instructions_are_as_the_maker_of_the_chip_says() {
        for (name, a, b, want) in [
            ("add", 18, 10, 0x0D2Au16), ("adc", 25, 17, 0x1F91), ("ldi", 18, 0x5A, 0xE52A), ("subi", 31, 0xFF, 0x5FFF),
            ("movw", 18, 26, 0x019D), ("ldd", 18, 64 + 1, 0x8129), ("ldd", 25, 64 + 63, 0xAD9F), ("std", 0, 3, 0x8203),
            ("adiw", 26, 1, 0x9611), ("sbiw", 30, 63, 0x97FF), ("in", 28, 61, 0xB7CD), ("out", 29, 62, 0xBFDE), ("push", 31, 0, 0x93FF),
            ("sbrs", 27, 7, 0xFFB7), ("mul", 18, 11, 0x9D2B), ("ld X+", 18, 0, 0x912D), ("st Z", 24, 0, 0x8380), ("com", 25, 0, 0x9590),
        ] {
            assert_eq!(bits(name, a, b)[0], want, "{name} {a} {b}");
        }
    }
}
