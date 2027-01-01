//! The Core: Perigree's own compact form of a checked program.
//!
//! Every name is resolved to a numbered slot and every operation knows its
//! type, so nothing has to be looked up or guessed later. The structure and
//! names stay intact, which is what the decompiler will build on.

use crate::ast::BinOp;
use crate::error::Pos;
use crate::format::{escape, real_text};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    Whole,
    Real,
    Text,
    Truth,
    Nothing,
    List(Box<Type>),
    /// The types of its keys and of what they lead to.
    Table(Box<Type>, Box<Type>),
    Shape(usize),
    Body(usize),
    /// A field: a long row of small numbers.
    Numbers(Num),
}

/// How the numbers of a field are kept. fields.peri counts them in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Num {
    F32, F16, Bf16, I8, U8, U16, I32,
    /// Only for what actions take: whatever kind it is.
    Any,
}

pub const NUMS: [(&str, Num); 7] =
    [("f32", Num::F32), ("f16", Num::F16), ("bf16", Num::Bf16), ("i8", Num::I8), ("u8", Num::U8), ("u16", Num::U16), ("i32", Num::I32)];

impl Num {
    pub fn name(self) -> &'static str {
        NUMS.iter().find(|n| n.1 == self).map_or("any kind", |n| n.0)
    }
    /// What one of them is in a calculation.
    pub fn one(self) -> Type {
        if matches!(self, Num::F32 | Num::F16 | Num::Bf16) { Type::Real } else { Type::Whole }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Builtin {
    Length, Letters, Split, Join, IsWhole, IsNumber, TextToWhole, TextToReal, RealToWhole,
    WholeToReal, Round, Sqrt, AbsWhole, AbsReal, MinWhole, MinReal, MaxWhole, MaxReal, Sin, Cos,
    /// Whether a list or table holds something.
    Has,
    Keys,
    /// The number of a letter, and the other way around.
    Code,
    Letter,
    /// For the library: a byte of a text or -1, a piece between two bytes, and where JSON can't go on as it is.
    ByteAt,
    Cut,
    Stop,
    /// Where a text is in another, in letters, or -1.
    Find,
    Trim,
    Starts,
    Ends,
    Part,
    /// Direct memory and system access, for runtime.peri only.
    Raw(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dock {
    ScreenShow,
    ScreenWrite,
    KeyboardAsk,
    ClockNow,
    /// The time by the clocks where we are.
    ClockLocal,
    FilesFolder,
    FilesMove,
    FilesExists,
    FilesRead,
    FilesSave,
    FilesAppend,
    FilesRemove,
    FilesList,
    DiceRoll,
    /// Something only phones do: the function for it in canvas.peri or
    /// services.peri. The truth says whether it can fail to find a file.
    Phone(&'static str, bool),
}

impl Dock {
    /// What a file action was trying to do, for messages.
    pub fn deed(self) -> &'static str {
        match self {
            Dock::FilesRead => "read",
            Dock::FilesRemove => "removed",
            Dock::FilesList => "listed",
            Dock::FilesFolder => "made",
            Dock::FilesMove => "moved",
            Dock::Phone(..) => "used",
            _ => "saved",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Ex {
    Whole(i64),
    Real(f64),
    Truth(bool),
    Text(Rc<str>),
    Join(Vec<Ex>),
    Local(usize),
    Field(usize),
    SelfBody,
    /// The type of the items, then the items.
    List(Type, Vec<Ex>),
    Shape(usize, Vec<(usize, Ex)>),
    Launch(usize, Vec<(usize, Ex)>),
    NegWhole(Box<Ex>, Pos),
    NegReal(Box<Ex>),
    Not(Box<Ex>),
    And(Box<Ex>, Box<Ex>),
    Or(Box<Ex>, Box<Ex>),
    WholeOp(BinOp, Box<Ex>, Box<Ex>, Pos),
    RealOp(BinOp, Box<Ex>, Box<Ex>, Pos),
    WholeCmp(BinOp, Box<Ex>, Box<Ex>),
    RealCmp(BinOp, Box<Ex>, Box<Ex>),
    /// Equal (true) or different (false), for every other type.
    Same(bool, Box<Ex>, Box<Ex>),
    /// Whether the function may fail comes last.
    Call(usize, Vec<Ex>, Pos, bool),
    Builtin(Builtin, Vec<Ex>, Pos),
    Dock(Dock, Vec<Ex>, Pos),
    Member(Box<Ex>, usize),
    /// An item of a list, or what a key leads to in a table.
    Index(Box<Ex>, Box<Ex>, Pos),
    /// The types of keys and values, then each key and value.
    Table(Type, Type, Vec<(Ex, Ex)>),
    /// Something that can fail, and the value to use if it does.
    Else(Box<Ex>, Box<Ex>),
    /// Only made by inline.rs: work out one of two values, by a condition.
    Choose(Box<Ex>, Box<Ex>, Box<Ex>),
    /// Only made by inline.rs: fill some variables, then work out a value.
    With(Vec<(usize, Ex)>, Box<Ex>),
    /// Only in tests: whether an action was used, with these values if there are any.
    Did(Act, Option<Vec<Ex>>),
}

/// An action or a signal: its dock and its name.
pub type Act = (&'static str, &'static str);

/// Steps that only tests have.
#[derive(Clone, Debug)]
pub enum Trial {
    /// What should be true, and how it is written.
    Expect(Ex, String, Pos),
    /// The slots made inside, as for an orbit, then the steps.
    Cut(usize, usize, Code),
    Gives(Act, Vec<Ex>),
    Fails(Act, Ex),
    /// The number of a dock's signal, and what it brings.
    Comes(usize, Vec<Ex>, Pos),
}

#[derive(Clone, Debug)]
pub struct Test {
    pub name: String,
    pub pos: Pos,
    pub orders: bool,
    pub from: Option<String>,
    /// The values to make up are its parameters.
    pub code: Routine,
}

/// Whether values of a type count how many uses they have.
pub fn counted(t: &Type) -> bool {
    matches!(t, Type::Text | Type::List(_) | Type::Table(..) | Type::Shape(_) | Type::Body(_) | Type::Numbers(_))
}

macro_rules! visit_parts {
    ($e:expr, $f:expr, $iter:ident) => {
        match $e {
            Ex::Whole(_) | Ex::Real(_) | Ex::Truth(_) | Ex::Text(_) => {}
            Ex::Local(_) | Ex::Field(_) | Ex::SelfBody => {}
            Ex::Did(_, args) => {
                for x in args.$iter().flatten() {
                    $f(x);
                }
            }
            Ex::Join(es) | Ex::List(_, es) | Ex::Call(_, es, ..) | Ex::Builtin(_, es, _) | Ex::Dock(_, es, _) => {
                es.$iter().for_each($f)
            }
            Ex::Shape(_, fs) | Ex::Launch(_, fs) => {
                for (_, x) in fs {
                    $f(x);
                }
            }
            Ex::NegWhole(x, _) | Ex::NegReal(x) | Ex::Not(x) | Ex::Member(x, _) => $f(x),
            Ex::And(a, b) | Ex::Or(a, b) | Ex::Same(_, a, b) | Ex::Index(a, b, _) => {
                $f(a);
                $f(b);
            }
            Ex::WholeOp(_, a, b, _) | Ex::RealOp(_, a, b, _) | Ex::WholeCmp(_, a, b) | Ex::RealCmp(_, a, b) => {
                $f(a);
                $f(b);
            }
            Ex::Table(_, _, all) => {
                for (k, v) in all {
                    $f(k);
                    $f(v);
                }
            }
            Ex::Else(a, b) => {
                $f(a);
                $f(b);
            }
            Ex::Choose(c, a, b) => {
                $f(c);
                $f(a);
                $f(b);
            }
            Ex::With(first, x) => {
                for (_, e) in first {
                    $f(e);
                }
                $f(x);
            }
        }
    };
}

impl Ex {
    /// Whether this is something that can go wrong while running, in a way a
    /// program can deal with using 'else'.
    pub fn can_fail(&self) -> bool {
        match self {
            Ex::Index(..) | Ex::Call(.., true) => true,
            Ex::Member(x, _) => x.can_fail(),
            Ex::Builtin(b, ..) => matches!(b, Builtin::TextToWhole | Builtin::TextToReal),
            Ex::Dock(d, ..) => match d {
                Dock::Phone(name, file) => *file || crate::check::GIVES_REASON.contains(name),
                Dock::ScreenShow | Dock::ScreenWrite | Dock::ClockNow | Dock::ClockLocal | Dock::FilesExists | Dock::DiceRoll => false,
                _ => true,
            },
            _ => false,
        }
    }

    /// Look at each value directly inside this one.
    pub fn parts(&self, f: &mut dyn FnMut(&Ex)) {
        visit_parts!(self, f, iter)
    }

    /// The same, but they can be changed.
    pub fn parts_mut(&mut self, f: &mut dyn FnMut(&mut Ex)) {
        visit_parts!(self, f, iter_mut)
    }
}

#[derive(Clone, Debug)]
pub enum Root {
    Local(usize),
    Field(usize),
}

#[derive(Clone, Debug)]
pub enum Step {
    Member(usize),
    Index(Ex, Pos),
}

#[derive(Clone, Debug)]
pub struct Place {
    pub root: Root,
    pub path: Vec<Step>,
}

#[derive(Clone, Debug)]
pub enum Target {
    Handler(Ex, usize),
    Screen(Dock),
}

pub type Code = Vec<St>;

#[derive(Clone, Debug)]
pub enum St {
    Create(usize, Ex),
    Set(Place, Ex),
    Add(Place, Ex),
    /// Take an item out of a list, or a key out of a table.
    Remove(Place),
    /// Try something. If it works, keep the value in the first slot; if not,
    /// put what went wrong in the second and run the steps.
    Rescue(Option<usize>, Ex, Option<usize>, Code),
    If(Vec<(Ex, Code)>, Code),
    While(Ex, Code),
    /// The slots made inside (from, up to), then the steps.
    Orbit(usize, usize, Code),
    ForRange(usize, Ex, Ex, Code),
    ForEach(usize, Ex, Code),
    /// A function for each number in a range, on all cores.
    Crew(Box<Crew>),
    Return(Option<Ex>),
    /// Leave a function because something went wrong. Outside one, stop.
    Fail(Ex, Pos, bool),
    Stop,
    Skip,
    Link(Ex, usize, Target, Pos),
    /// A signal from a dock: which one, the body, and its 'on'.
    LinkDock(usize, Ex, usize, Pos),
    Send(Ex, usize, Vec<Ex>, Pos),
    Emit(usize, Vec<Ex>),
    Do(Ex),
    Trial(Box<Trial>),
    /// Only for profiling: the next steps are from here.
    Line(Pos),
}

#[derive(Clone, Debug)]
pub struct Crew {
    /// The slots for the finished list, and for the first and last number.
    pub out: usize,
    pub from: usize,
    pub to: usize,
    pub function: usize,
    /// Fills a list for each of the function's values, with one for each number.
    pub prepare: Code,
    pub lists: Vec<usize>,
    /// Empties those lists again.
    pub tidy: Code,
    /// The same work, one after the other. Where there is only one core, this is all.
    pub alone: Code,
}

/// Something that runs: its slots hold parameters first, then variables.
#[derive(Clone, Debug)]
pub struct Routine {
    pub name: String,
    pub params: Vec<Type>,
    pub ret: Type,
    pub slots: Vec<(String, Type)>,
    pub code: Code,
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub name: String,
    pub fields: Vec<(String, Type)>,
    /// Whether it is the library's Secret, which never shows what is inside.
    pub secret: bool,
}

#[derive(Clone, Debug)]
pub struct Signal {
    pub name: String,
    pub params: Vec<Type>,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub ty: Type,
    pub start: Ex,
}

#[derive(Clone, Debug)]
pub struct Body {
    pub name: String,
    pub fields: Vec<Field>,
    pub emits: Vec<Signal>,
    pub handlers: Vec<Routine>,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub shapes: Vec<Shape>,
    pub fns: Vec<Routine>,
    pub bodies: Vec<Body>,
    pub mission: Routine,
    /// Whether it uses the canvas dock.
    pub canvas: bool,
    /// The docks it uses that need more than a terminal: canvas, sound, music
    /// and phone.
    pub phone: Vec<&'static str>,
    /// Which of their actions it uses, by the name of the function for it.
    pub uses: std::collections::BTreeSet<&'static str>,
    /// Whether it has to be compiled, because the interpreter can't do it all.
    pub native: bool,
    /// Every dock it names.
    pub docks: Vec<String>,
    pub tests: Vec<Test>,
}

// ---- readable listing ----

impl Program {
    pub fn type_name(&self, t: &Type) -> String {
        match t {
            Type::Whole => "whole".into(),
            Type::Real => "real".into(),
            Type::Text => "text".into(),
            Type::Truth => "truth".into(),
            Type::Nothing => "nothing".into(),
            Type::List(i) => format!("list of {}", self.type_name(i)),
            Type::Table(k, v) => format!("table of {} to {}", self.type_name(k), self.type_name(v)),
            Type::Shape(i) => self.shapes[*i].name.clone(),
            Type::Body(i) => self.bodies[*i].name.clone(),
            Type::Numbers(n) => format!("field of {}", n.name()),
        }
    }

    pub fn listing(&self) -> String {
        let mut o = String::from("perigree-core 3\n");
        for (i, s) in self.shapes.iter().enumerate() {
            o += &format!("\nshape #{i} {}\n", s.name);
            for (n, (name, t)) in s.fields.iter().enumerate() {
                o += &format!("  field {n} {name}: {}\n", self.type_name(t));
            }
        }
        for (i, b) in self.bodies.iter().enumerate() {
            o += &format!("\nbody #{i} {}\n", b.name);
            for (n, f) in b.fields.iter().enumerate() {
                o += &format!("  field {n} {}: {} = {}\n", f.name, self.type_name(&f.ty), self.ex(&f.start));
            }
            for (n, s) in b.emits.iter().enumerate() {
                o += &format!("  emits {n} {}({})\n", s.name, self.types(&s.params));
            }
            for (n, h) in b.handlers.iter().enumerate() {
                self.routine(&mut o, &format!("on {n}"), h, 1);
            }
        }
        for (i, f) in self.fns.iter().enumerate() {
            o.push('\n');
            self.routine(&mut o, &format!("fn #{i}"), f, 0);
        }
        o.push('\n');
        self.routine(&mut o, "start", &self.mission, 0);
        o
    }

    fn types(&self, ts: &[Type]) -> String {
        ts.iter().map(|t| self.type_name(t)).collect::<Vec<_>>().join(", ")
    }

    fn routine(&self, o: &mut String, head: &str, r: &Routine, d: usize) {
        let pad = "  ".repeat(d);
        *o += &format!("{pad}{head} {}({}) -> {}\n", r.name, self.types(&r.params), self.type_name(&r.ret));
        for (n, (name, t)) in r.slots.iter().enumerate() {
            *o += &format!("{pad}  slot ${n} {name}: {}\n", self.type_name(t));
        }
        self.code(o, &r.code, d + 1);
    }

    fn code(&self, o: &mut String, code: &Code, d: usize) {
        for s in code {
            self.st(o, s, d);
        }
    }

    fn st(&self, o: &mut String, s: &St, d: usize) {
        let pad = "  ".repeat(d);
        *o += &pad;
        match s {
            St::Create(n, e) => *o += &format!("create ${n} {}\n", self.ex(e)),
            St::Set(p, e) => *o += &format!("set {} {}\n", self.place(p), self.ex(e)),
            St::Add(p, e) => *o += &format!("add {} {}\n", self.place(p), self.ex(e)),
            St::Remove(p) => *o += &format!("remove {}\n", self.place(p)),
            St::Rescue(slot, e, problem, code) => {
                let name = |s: &Option<usize>| s.map_or("_".into(), |n| format!("${n}"));
                *o += &format!("try {} {} else {}\n", name(slot), self.ex(e), name(problem));
                self.code(o, code, d + 1);
            }
            St::If(arms, last) => {
                for (i, (c, code)) in arms.iter().enumerate() {
                    if i > 0 {
                        *o += &pad;
                    }
                    *o += &format!("{} {}\n", if i > 0 { "else-if" } else { "if" }, self.ex(c));
                    self.code(o, code, d + 1);
                }
                if !last.is_empty() {
                    *o += &format!("{pad}else\n");
                    self.code(o, last, d + 1);
                }
            }
            St::While(c, code) => {
                *o += &format!("while {}\n", self.ex(c));
                self.code(o, code, d + 1);
            }
            St::Orbit(from, to, code) => {
                *o += &format!("orbit {from} {to}\n");
                self.code(o, code, d + 1);
            }
            St::ForRange(n, a, z, code) => {
                *o += &format!("count ${n} {} {}\n", self.ex(a), self.ex(z));
                self.code(o, code, d + 1);
            }
            St::ForEach(n, e, code) => {
                *o += &format!("each ${n} {}\n", self.ex(e));
                self.code(o, code, d + 1);
            }
            St::Crew(c) => {
                *o += &format!("crew ${}\n", c.out);
                self.code(o, &c.alone, d + 1);
            }
            St::Return(None) => *o += "return\n",
            St::Return(Some(e)) => *o += &format!("return {}\n", self.ex(e)),
            St::Fail(e, ..) => *o += &format!("fail {}\n", self.ex(e)),
            St::Stop => *o += "stop\n",
            St::Skip => *o += "skip\n",
            St::Link(e, sig, Target::Handler(t, h), _) => {
                *o += &format!("link {} {sig} {} {h}\n", self.ex(e), self.ex(t))
            }
            St::Link(e, sig, Target::Screen(k), _) => *o += &format!("link {} {sig} dock.{k:?}\n", self.ex(e)),
            St::LinkDock(sig, to, h, _) => *o += &format!("link dock {sig} {} {h}\n", self.ex(to)),
            St::Send(e, h, args, _) => *o += &format!("send {} {h}{}\n", self.ex(e), self.all(args)),
            St::Emit(sig, args) => *o += &format!("emit {sig}{}\n", self.all(args)),
            St::Do(e) => *o += &format!("do {}\n", self.ex(e)),
            St::Trial(_) | St::Line(_) => unreachable!("only in tests and for profiling"),
        }
    }

    fn place(&self, p: &Place) -> String {
        let mut s = match p.root {
            Root::Local(n) => format!("${n}"),
            Root::Field(n) => format!("@{n}"),
        };
        for step in &p.path {
            match step {
                Step::Member(n) => s += &format!(".{n}"),
                Step::Index(e, _) => s += &format!("[{}]", self.ex(e)),
            }
        }
        s
    }

    fn all(&self, es: &[Ex]) -> String {
        es.iter().map(|e| format!(" {}", self.ex(e))).collect()
    }

    fn ex(&self, e: &Ex) -> String {
        let two = |name: &str, a: &Ex, b: &Ex| format!("({name} {} {})", self.ex(a), self.ex(b));
        let pairs = |fs: &[(usize, Ex)]| -> String {
            fs.iter().map(|(n, e)| format!(" {n}={}", self.ex(e))).collect()
        };
        match e {
            Ex::Whole(n) => n.to_string(),
            Ex::Real(n) => real_text(*n),
            Ex::Truth(b) => b.to_string(),
            Ex::Text(s) => format!("\"{}\"", escape(s)),
            Ex::Join(es) => format!("(text{})", self.all(es)),
            Ex::Local(n) => format!("${n}"),
            Ex::Field(n) => format!("@{n}"),
            Ex::SelfBody => "self".into(),
            Ex::List(t, es) if es.is_empty() => format!("(list of {})", self.type_name(t)),
            Ex::List(_, es) => format!("(list{})", self.all(es)),
            Ex::Shape(i, fs) => format!("(shape #{i}{})", pairs(fs)),
            Ex::Launch(i, fs) => format!("(launch #{i}{})", pairs(fs)),
            Ex::NegWhole(x, _) => format!("(whole.neg {})", self.ex(x)),
            Ex::NegReal(x) => format!("(real.neg {})", self.ex(x)),
            Ex::Not(x) => format!("(not {})", self.ex(x)),
            Ex::And(a, b) => two("and", a, b),
            Ex::Or(a, b) => two("or", a, b),
            Ex::WholeOp(op, a, b, _) | Ex::WholeCmp(op, a, b) => two(&format!("whole.{}", op.word()), a, b),
            Ex::RealOp(op, a, b, _) | Ex::RealCmp(op, a, b) => two(&format!("real.{}", op.word()), a, b),
            Ex::Same(yes, a, b) => two(if *yes { "same" } else { "differs" }, a, b),
            Ex::Call(i, args, ..) => format!("(call #{i}{})", self.all(args)),
            Ex::Builtin(b, args, _) => format!("({b:?}{})", self.all(args)),
            Ex::Dock(k, args, _) => format!("(dock.{k:?}{})", self.all(args)),
            Ex::Member(x, n) => format!("(member {} {n})", self.ex(x)),
            Ex::Index(x, i, _) => two("index", x, i),
            Ex::Else(a, b) => two("else", a, b),
            Ex::Table(k, v, all) => {
                let all: String = all.iter().map(|(k, v)| format!(" {} {}", self.ex(k), self.ex(v))).collect();
                format!("(table of {} to {}{all})", self.type_name(k), self.type_name(v))
            }
            Ex::Choose(..) | Ex::With(..) | Ex::Did(..) => unreachable!("made after this, or only in tests"),
        }
    }
}
