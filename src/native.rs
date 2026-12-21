//! Turns Core into machine code for 64-bit Linux and Windows.
//!
//! How compiled code works:
//! - Every value is 8 bytes: a number, or the address of a text, list, shape or body.
//! - Those four count their uses and are freed when nothing uses them. Changing
//!   a list or shape that has other uses copies it first.
//! - Results arrive in rax. Values passed to a function are pushed in order and
//!   belong to that function. In a body's code rbx is the body; r15 is the end of
//!   the stack. Busy number variables live in r12 to r14, and in rbx elsewhere.
//!   Every function puts those registers back before it returns.
//! - runtime.peri supplies the rest, with linux.peri or windows.peri, and is
//!   compiled along with the program.

use crate::ast::BinOp;
use crate::check::check_runtime;
use crate::core::*;
use crate::error::{err_hint, err, location, Error, Pos, Res};
use crate::parser::parse;
use crate::x64::*;
use std::collections::HashMap;

const RUNTIME: &str = include_str!("runtime.peri");

/// The kind of computer a program is for.
#[derive(Clone, Copy, PartialEq)]
pub enum System {
    Linux,
    Windows,
}
/// Globals, then the output and input buffers; see runtime.peri.
const GLOBAL_BYTES: usize = 256 * 8 + 2 * 65536;
const STACK_BYTES: i64 = 512 << 20;
/// The sizes of the fixed parts of a list and a body.
const LIST: i32 = 24;
const BODY: i32 = 56;

/// `shown` is the file name and source to use in messages about problems.
/// Without it, nothing from the source goes in except what the program needs.
pub fn build(program: &Program, system: System, shown: Option<(&str, &str)>) -> Vec<u8> {
    let mut g = Gen {
        system,
        p: program,
        shown,
        a: Asm::default(),
        names: HashMap::new(),
        texts: HashMap::new(),
        types: vec![],
        visible: vec![],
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
    g.type_helpers();

    let os = match system {
        System::Linux => include_str!("linux.peri"),
        System::Windows => include_str!("windows.peri"),
    };
    let text = format!("{RUNTIME}\n{os}\n{}\nmission {{ }}\n", g.extra);
    let ready = |e: Vec<Error>| -> Program { panic!("runtime: {}", e[0].render("runtime.peri", &text)) };
    let runtime = parse(&text).map_err(|e| vec![*e]).and_then(|i| check_runtime(&i)).unwrap_or_else(ready);
    g.runtime(&runtime);
    let Gen { a, .. } = g;
    match system {
        System::Linux => a.linux_program(start, GLOBAL_BYTES),
        System::Windows => a.windows_program(start, GLOBAL_BYTES, STACK_BYTES as u64),
    }
}

#[derive(Clone, Copy)]
enum Simple {
    Number(i32),
    Slot(u8, i32),
    /// A variable that lives in a register: r12, r13, r14 or, outside bodies, rbx.
    Reg(u8),
}

/// Something 'return', 'stop' and 'skip' may have to leave.
enum Open {
    Loop { again: Label, out: Label },
    Orbit(usize, usize),
}

enum Stub {
    Text(usize),
    /// Position in rcx, list in rax.
    Index(usize),
    /// The unreadable text is on top of the stack.
    Read(usize),
    /// The problem is in rax, and the path this far up the stack.
    File(i32, usize, usize),
}

struct Gen<'p> {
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
    /// Signals linked to the screen somewhere: body, signal.
    on_screen: Vec<(usize, usize)>,
    /// Helper functions, written as Perigee source.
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

fn counted(t: &Type) -> bool {
    matches!(t, Type::Text | Type::List(_) | Type::Shape(_) | Type::Body(_))
}

/// Loops keep their place in extra slots; this many are needed.
fn loops(code: &Code) -> usize {
    code.iter()
        .map(|s| match s {
            St::If(arms, last) => arms.iter().map(|a| loops(&a.1)).sum::<usize>() + loops(last),
            St::While(_, c) | St::Orbit(_, _, c) => loops(c),
            St::ForRange(_, _, _, c) | St::ForEach(_, _, c) => 2 + loops(c),
            _ => 0,
        })
        .sum()
}

/// Look at each value directly inside another.
fn parts(e: &Ex, f: &mut dyn FnMut(&Ex)) {
    match e {
        Ex::Whole(_) | Ex::Real(_) | Ex::Truth(_) | Ex::Text(_) => {}
        Ex::Local(_) | Ex::Field(_) | Ex::SelfBody => {}
        Ex::Join(es) | Ex::List(_, es) | Ex::Call(_, es, _) | Ex::Builtin(_, es, _) | Ex::Dock(_, es, _) => {
            es.iter().for_each(f)
        }
        Ex::Shape(_, fs) | Ex::Launch(_, fs) => fs.iter().for_each(|x| f(&x.1)),
        Ex::NegWhole(x, _) | Ex::NegReal(x) | Ex::Not(x) | Ex::Member(x, _) => f(x),
        Ex::And(a, b) | Ex::Or(a, b) | Ex::Same(_, a, b) | Ex::Index(a, b, _) => {
            f(a);
            f(b);
        }
        Ex::WholeOp(_, a, b, _) | Ex::RealOp(_, a, b, _) | Ex::WholeCmp(_, a, b) | Ex::RealCmp(_, a, b) => {
            f(a);
            f(b);
        }
    }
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
        parts(e, &mut |x| self.ex(x, times));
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
                St::Return(Some(e)) | St::Do(e) => self.ex(e, times),
                St::Return(None) | St::Stop | St::Skip => {}
                St::Link(e, _, to, _) => {
                    self.ex(e, times);
                    if let Target::Handler(e, _) = to {
                        self.ex(e, times);
                    }
                }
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

    fn push_text(&mut self, s: &str) {
        let at = self.text(s);
        self.a.data_address(at);
        self.a.push(RAX);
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

    /// Perigee code that ends one use of a value.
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
            Type::List(_) | Type::Shape(_) => format!("t{}_same({a}, {b})", self.type_id(t)),
            _ => format!("{a} == {b}"),
        }
    }

    /// Write the helper functions for every type in use.
    fn type_helpers(&mut self) {
        let (mut i, mut v) = (0, 0);
        // Writing one helper can call for another.
        while i < self.types.len() || v < self.visible.len() {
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

    fn show_helper(&mut self, id: usize) {
        let show = match self.types[id].clone() {
            Type::List(inner) => {
                let one = self.show_name(&inner, true);
                format!("rt_put_byte(91)\nfor i in 0 to raw_load(p + 8) - 1 {{\nif i > 0 {{\nrt_put(raw_addr(\", \"))\n}}\n{one}(raw_load(p + 24 + i * 8))\n}}\nrt_put_byte(93)\n")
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
            let names: String = (0..sig.params.len()).map(|n| format!("v{n}: whole, ")).collect();
            let mut keep = String::new();
            let mut fill = String::new();
            let mut drop = String::new();
            for (n, t) in sig.params.iter().enumerate() {
                if counted(t) {
                    keep += &format!("rt_keep(v{n})\n");
                }
                fill += &format!("raw_store(m + {}, v{n})\n", n * 8);
                drop += &self.drop_source(t, &format!("v{n}"));
            }
            let screen = match &sig.params[..] {
                [t] if self.on_screen.contains(&(b, s)) => {
                    let show = self.show_name(t, false);
                    format!("if code <= 2 {{\nmark = raw_load(raw_global(3))\n{show}(v0)\nif code == 1 {{\nrt_print_line(mark)\n}} else {{\nrt_print(mark)\n}}\n}} else ")
                }
                _ => String::new(),
            };
            self.extra += &format!(
                "fn b{b}_emit{s}({names}links: whole) {{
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
                sig.params.len()
            );
        }
        self.extra += &format!("fn b{b}_clean(p: whole) {{\n{clean}}}\n");
    }

    // ---- routines ----

    /// Where the program begins: get a roomy stack, then run the mission.
    fn start(&mut self) -> Label {
        let start = self.a.label();
        self.a.here(start);
        match self.system {
            System::Linux => self.linux_stack(),
            System::Windows => {
                // Windows gives us the size asked for in the file: r15 = rsp - 508 MB
                self.a.put(&[0x4C, 0x8D, 0xBC, 0x24]);
                self.a.put(&(-(STACK_BYTES as i32 - (4 << 20))).to_le_bytes());
            }
        }
        self.a.set(RBX, 0);
        self.call("rt_start", 0);
        self.call("mission", 0);
        self.call("rt_finish", 0);
        start
    }

    /// Linux usually gives only 8 MB, so get a bigger stack and move there.
    fn linux_stack(&mut self) {
        // mmap(0, size, read and write, private + anonymous + no reserve, -1, 0)
        self.a.put(&[0x31, 0xFF, 0xBE]);
        self.a.put(&(STACK_BYTES as u32).to_le_bytes());
        self.a.put(&[0xBA, 3, 0, 0, 0, 0x41, 0xBA, 0x22, 0x40, 0, 0, 0x49, 0x83, 0xC8, 0xFF, 0x45, 0x31, 0xC9]);
        self.a.put(&[0xB8, 9, 0, 0, 0, 0x0F, 0x05]);
        let (small, ready) = (self.a.label(), self.a.label());
        self.a.put(&[0x48, 0x85, 0xC0]);
        self.a.jump_if(S, small); // negative: no room, so keep the stack we have
        self.a.put(&[0x48, 0x8D, 0xA0]); // rsp = rax + size
        self.a.put(&(STACK_BYTES as u32).to_le_bytes());
        self.a.put(&[0x4C, 0x8D, 0xB8, 0, 0, 0x10, 0]); // r15 = rax + 1 MB
        self.a.jump(ready);
        self.a.here(small);
        self.a.put(&[0x4C, 0x8D, 0xBC, 0x24]); // r15 = rsp - 6 MB
        self.a.put(&(-6i32 << 20).to_le_bytes());
        self.a.here(ready);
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
        // In a body, rbx is the body.
        let free: &[u8] = if self.body.is_some() { &[R12, R13, R14] } else { &[RBX, R12, R13, R14] };
        let used: Vec<u8> = free[..order.len().min(free.len())].to_vec();
        let params = r.params.len();
        self.places = vec![];
        self.in_frame = 0;
        for n in 0..self.slots.len() {
            self.places.push(if let Some(i) = order.iter().take(used.len()).position(|x| *x == n) {
                Simple::Reg(used[i])
            } else if n < params {
                Simple::Slot(RBP, 16 + (params - 1 - n) as i32 * 8)
            } else {
                self.in_frame += 1;
                Simple::Slot(RBP, -8 * self.in_frame as i32)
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
        self.a.put(&[0x55, 0x48, 0x89, 0xE5]); // push rbp; mov rbp, rsp
        let frame = self.in_frame + loops(&r.code);
        for _ in 0..frame {
            self.a.put(&[0x6A, 0]); // push 0
        }
        for reg in &used {
            self.a.push(*reg); // whoever called us may be using it
        }
        for n in 0..r.params.len() {
            if let Simple::Reg(reg) = self.places[n] {
                self.a.load(reg, RBP, 16 + (r.params.len() - 1 - n) as i32 * 8);
            }
        }
        self.in_runtime = runtime.is_some();
        self.code_in(&r.code, runtime);
        let done = self.done;
        self.a.here(done);
        let drops = std::mem::take(&mut self.drops);
        if !drops.is_empty() {
            self.a.push(RAX);
            for (at, t) in drops {
                self.a.load(RAX, RBP, at);
                self.drop_rax(&t, true);
            }
            self.a.pop(RAX);
        }
        for (n, reg) in used.iter().enumerate() {
            self.a.load(*reg, RBP, -8 * (frame + n + 1) as i32);
        }
        self.a.put(&[0xC9, 0xC3]); // leave; ret
        for (l, stub) in std::mem::take(&mut self.stubs) {
            self.a.here(l);
            match stub {
                Stub::Text(at) => {
                    self.a.data_address(at);
                    self.a.push(RAX);
                    self.call("rt_stop_with", 1);
                }
                Stub::Index(at) => {
                    self.a.push(RCX);
                    self.a.mem(&[0xFF], 6, RAX, 8); // push the length
                    self.a.data_address(at);
                    self.a.push(RAX);
                    self.call("rt_bad_index", 3);
                }
                Stub::File(path, deed, place) => {
                    self.a.mem(&[0xFF], 6, RSP, path);
                    self.a.push(RAX);
                    for at in [deed, place] {
                        self.a.data_address(at);
                        self.a.push(RAX);
                    }
                    self.call("rt_bad_file", 4);
                }
                Stub::Read(at) => {
                    self.a.data_address(at);
                    self.a.push(RAX);
                    self.call("rt_bad_text", 2);
                }
            }
        }
    }

    /// Unpacks a message and runs the 'on' block it is for.
    fn deliverer(&mut self, b: usize, h: usize, r: &Routine) {
        let l = self.name(&format!("deliver {b} {h}"));
        self.a.here(l);
        self.a.put(&[0x55, 0x48, 0x89, 0xE5]);
        let full = self.too_deep(&r.name, Pos::default());
        self.a.put(&[0x4C, 0x39, 0xFC]); // cmp rsp, r15
        self.a.jump_if(B, full);
        let count = r.params.len();
        for n in 0..count {
            self.a.load(RAX, RBP, 16);
            self.a.mem(&[0xFF], 6, RAX, 24 + n as i32 * 8);
        }
        self.a.mem(&[0xFF], 6, RBP, 16);
        self.a.set(RAX, 24 + count as i64 * 8);
        self.a.push(RAX);
        self.call("rt_free", 2);
        self.call(&format!("on {b} {h}"), count);
        self.a.put(&[0xC9, 0xC3]);
        for (l, stub) in std::mem::take(&mut self.stubs) {
            self.a.here(l);
            if let Stub::Text(at) = stub {
                self.a.data_address(at);
                self.a.push(RAX);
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
            "Problem: Perigee's own support code failed. This is a bug in Perigee.\n".into()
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
            None => format!("\n  at line {}, column {}\n", pos.line, pos.col),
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

    // ---- values in rax ----

    fn keep_rax(&mut self) {
        self.a.put(&[0x48, 0xFF, 0x00]); // inc qword [rax]
    }

    /// End one use of the value in rax.
    fn drop_rax(&mut self, t: &Type, maybe_empty: bool) {
        if !counted(t) {
            return;
        }
        let l = self.a.label();
        if maybe_empty {
            self.a.put(&[0x48, 0x85, 0xC0]); // test rax, rax
            self.a.jump_if(E, l);
        }
        self.a.put(&[0x48, 0xFF, 0x08]); // dec qword [rax]
        self.a.jump_if(NE, l);
        self.a.push(RAX);
        let free = self.free_name(t);
        self.call(&free, 1);
        self.a.here(l);
    }

    /// End one use of the value on top of the stack, leaving rax alone.
    fn drop_top(&mut self, t: &Type) {
        self.a.push(RAX);
        self.a.load(RAX, RSP, 8);
        self.drop_rax(t, false);
        self.a.pop(RAX);
        self.a.discard(1);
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
            Ex::Field(n) => self.p.bodies[self.body.unwrap()].fields[*n].ty.clone(),
            Ex::SelfBody => Type::Body(self.body.unwrap()),
            Ex::List(t, _) => Type::List(Box::new(t.clone())),
            Ex::Shape(id, _) => Type::Shape(*id),
            Ex::Launch(id, _) => Type::Body(*id),
            Ex::Call(f, ..) => self.p.fns[*f].ret.clone(),
            Ex::Member(x, n) => match self.type_of(x) {
                Type::Shape(id) => self.p.shapes[id].fields[*n].1.clone(),
                _ => unreachable!("checked: shape"),
            },
            Ex::Index(x, ..) => match self.type_of(x) {
                Type::List(t) => *t,
                _ => unreachable!("checked: list"),
            },
            Ex::Builtin(b, ..) => match b {
                Letters | Split => Type::List(Box::new(Type::Text)),
                Join => Type::Text,
                IsWhole | IsNumber => Type::Truth,
                TextToReal | WholeToReal | Sqrt | AbsReal | MinReal | MaxReal => Type::Real,
                _ => Type::Whole,
            },
            Ex::Dock(d, ..) => match d {
                Dock::KeyboardAsk => Type::Text,
                Dock::ClockNow => Type::Whole,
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
            Ex::Local(n) if !counted(&self.slots[*n]) => Some(self.places[*n]),
            Ex::Field(n) if !counted(&self.type_of(e)) => Some(Simple::Slot(RBX, BODY + *n as i32 * 8)),
            _ => None,
        }
    }

    fn set_simple(&mut self, reg: u8, s: Simple) {
        match s {
            Simple::Number(n) => self.a.set(reg, n as i64),
            Simple::Slot(base, at) => self.a.load(reg, base, at),
            Simple::Reg(from) => self.a.regs(&[0x8B], reg, from),
        }
    }

    /// An instruction like 'add rax, operand', given its three encodings.
    fn with_simple(&mut self, from_mem: &[u8], number_op: u8, s: Simple) {
        match s {
            Simple::Number(n) => {
                self.a.put(&[0x48, 0x81, 0xC0 | (number_op << 3)]);
                self.a.put(&n.to_le_bytes());
            }
            Simple::Slot(base, at) => self.a.mem(from_mem, RAX, base, at),
            Simple::Reg(from) => self.a.regs(from_mem, RAX, from),
        }
    }

    fn push_value(&mut self, e: &Ex, rt: Option<&Program>) {
        match self.simple(e) {
            Some(Simple::Number(n)) => {
                self.a.put(&[0x68]);
                self.a.put(&n.to_le_bytes());
            }
            Some(Simple::Slot(base, at)) => self.a.mem(&[0xFF], 6, base, at),
            Some(Simple::Reg(from)) => self.a.push(from),
            None => {
                self.ex(e, rt);
                self.a.push(RAX);
            }
        }
    }

    /// First value in rax, second in rcx.
    fn pair(&mut self, a: &Ex, b: &Ex, rt: Option<&Program>) {
        if let Some(s) = self.simple(b) {
            self.ex(a, rt);
            self.set_simple(RCX, s);
        } else if let Some(s) = self.simple(a) {
            // Nothing in b can change a variable, so a can wait.
            self.ex(b, rt);
            self.a.put(&[0x48, 0x89, 0xC1]); // mov rcx, rax
            self.set_simple(RAX, s);
        } else {
            self.push_value(a, rt);
            self.ex(b, rt);
            self.a.put(&[0x48, 0x89, 0xC1]); // mov rcx, rax
            self.a.pop(RAX);
        }
    }

    /// Compare two whole numbers, setting the processor's flags.
    fn compare(&mut self, a: &Ex, b: &Ex, rt: Option<&Program>) {
        if let Some(s) = self.simple(b) {
            self.ex(a, rt);
            self.with_simple(&[0x3B], 7, s);
        } else {
            self.pair(a, b, rt);
            self.a.put(&[0x48, 0x39, 0xC8]); // cmp rax, rcx
        }
    }

    /// rax = 1 if the condition holds, otherwise 0.
    fn flag(&mut self, cc: u8) {
        self.a.put(&[0x0F, 0x90 + cc, 0xC0, 0x0F, 0xB6, 0xC0]);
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
                self.a.put(&[0x85, 0xC0]); // test eax, eax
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
                self.a.put(&[0x85, 0xC0]);
                self.a.jump_if(NE, to);
            }
        }
    }

    /// Get a value just to look at. True means it must be dropped afterwards.
    fn look(&mut self, e: &Ex, rt: Option<&Program>) -> bool {
        if let Some(s) = self.simple(e) {
            self.set_simple(RAX, s);
            return false;
        }
        match e {
            Ex::Local(n) => {
                let at = self.slot_at(*n);
                self.a.load(RAX, RBP, at);
                false
            }
            Ex::Field(n) => {
                self.a.load(RAX, RBX, BODY + *n as i32 * 8);
                false
            }
            Ex::Member(x, n) if self.steady(x) => {
                self.look(x, rt);
                self.a.load(RAX, RAX, 8 + *n as i32 * 8);
                false
            }
            Ex::Index(x, i, pos) if self.steady(x) => {
                self.look(x, rt);
                self.item(i, *pos, rt);
                false
            }
            _ => {
                self.ex(e, rt);
                counted(&self.type_of_in(e, rt))
            }
        }
    }

    fn type_of_in(&self, e: &Ex, rt: Option<&Program>) -> Type {
        match (e, rt) {
            (Ex::Call(f, ..), Some(rt)) => rt.fns[*f].ret.clone(),
            _ => self.type_of(e),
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

    /// rax = item of the list in rax.
    fn item(&mut self, i: &Ex, pos: Pos, rt: Option<&Program>) {
        if let Some(s) = self.simple(i) {
            self.set_simple(RCX, s);
        } else {
            self.a.push(RAX);
            self.ex(i, rt);
            self.a.put(&[0x48, 0x89, 0xC1]);
            self.a.pop(RAX);
        }
        self.check_index(pos);
        self.a.put(&[0x48, 0x8B, 0x44, 0xC8, LIST as u8]); // mov rax, [rax + rcx*8 + 24]
    }

    /// Stop unless rcx is a position in the list in rax.
    fn check_index(&mut self, pos: Pos) {
        let bad = self.bad_index(pos);
        self.a.mem(&[0x3B], RCX, RAX, 8);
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
        self.a.push(RAX);
        let show = self.show_name(&t, false);
        self.call(&show, 0);
        if owned { self.drop_top(&t) } else { self.a.discard(1) }
    }

    /// Remember how much text has been built so far.
    fn push_mark(&mut self) {
        self.a.global_address(3 * 8);
        self.a.mem(&[0xFF], 6, RAX, 0);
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

    /// Work out a value; the result in rax is ours to keep or drop.
    fn ex(&mut self, e: &Ex, rt: Option<&Program>) {
        if let Some(s) = self.simple(e) {
            return self.set_simple(RAX, s);
        }
        match e {
            Ex::Whole(n) => self.a.set(RAX, *n),
            Ex::Real(n) => self.a.set(RAX, n.to_bits() as i64),
            Ex::Truth(b) => self.a.set(RAX, *b as i64),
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
                self.a.put(&[0x48, 0x89, 0xD8]); // mov rax, rbx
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
                self.a.push(RAX);
                match e {
                    Ex::Index(_, i, pos) => self.item(i, *pos, rt),
                    Ex::Member(_, n) => self.a.load(RAX, RAX, 8 + *n as i32 * 8),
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
                self.a.set(RAX, es.len() as i64);
                self.a.push(RAX);
                self.call("rt_list", 1);
                for n in (0..es.len()).rev() {
                    self.a.pop(RCX);
                    self.a.store(RAX, LIST + n as i32 * 8, RCX);
                }
            }
            Ex::Shape(id, fs) => {
                for (_, e) in fs {
                    self.push_value(e, rt);
                }
                let size = 8 + self.p.shapes[*id].fields.len() as i64 * 8;
                self.a.set(RAX, size);
                self.a.push(RAX);
                self.call("rt_shape", 1);
                for (n, _) in fs.iter().rev() {
                    self.a.pop(RCX);
                    self.a.store(RAX, 8 + *n as i32 * 8, RCX);
                }
            }
            Ex::Launch(id, given) => self.launch(*id, given),
            Ex::NegWhole(x, pos) => {
                self.ex(x, rt);
                let big = self.too_big(*pos);
                self.a.put(&[0x48, 0xF7, 0xD8]); // neg rax
                self.a.jump_if(O, big);
            }
            Ex::NegReal(x) => {
                self.ex(x, rt);
                self.a.put(&[0x48, 0x0F, 0xBA, 0xF8, 63]); // flip the sign bit
            }
            Ex::Not(x) => {
                self.ex(x, rt);
                self.a.put(&[0x83, 0xF0, 1]); // xor eax, 1
            }
            Ex::And(..) | Ex::Or(..) => {
                let (no, end) = (self.a.label(), self.a.label());
                self.jump_unless(e, no, rt);
                self.a.set(RAX, 1);
                self.a.jump(end);
                self.a.here(no);
                self.a.set(RAX, 0);
                self.a.here(end);
            }
            Ex::WholeCmp(op, a, b) => {
                self.compare(a, b, rt);
                self.flag(conditions(*op).0);
            }
            Ex::WholeOp(op, a, b, pos) => self.whole_op(*op, a, b, *pos, rt),
            Ex::RealCmp(op, a, b) => {
                self.reals(a, b, rt);
                self.real_compare(*op);
            }
            Ex::RealOp(op, a, b, pos) => {
                self.reals(a, b, rt);
                if matches!(op, BinOp::Div | BinOp::Mod) {
                    let zero = self.problem(err(*pos, "you can't divide by zero"));
                    self.a.put(&[0x48, 0x89, 0xCA, 0x48, 0xD1, 0xE2]); // rdx = rcx without its sign
                    self.a.jump_if(E, zero);
                }
                match op {
                    BinOp::Add => self.a.put(&[0xF2, 0x0F, 0x58, 0xC1]),
                    BinOp::Sub => self.a.put(&[0xF2, 0x0F, 0x5C, 0xC1]),
                    BinOp::Mul => self.a.put(&[0xF2, 0x0F, 0x59, 0xC1]),
                    BinOp::Div => self.a.put(&[0xF2, 0x0F, 0x5E, 0xC1]),
                    _ => {
                        self.a.push(RCX);
                        self.a.push(RAX);
                        // fld b; fld a; repeat fprem until done; keep the remainder
                        self.a.put(&[0xDD, 0x44, 0x24, 8, 0xDD, 0x04, 0x24, 0xD9, 0xF8, 0xDF, 0xE0, 0xF6, 0xC4, 4, 0x75, 0xF7]);
                        self.a.put(&[0xDD, 0xD9, 0xDD, 0x1C, 0x24]);
                        self.a.pop(RAX);
                        self.a.discard(1);
                        return;
                    }
                }
                self.a.put(&[0x66, 0x48, 0x0F, 0x7E, 0xC0]); // movq rax, xmm0
            }
            Ex::Same(yes, a, b) => self.same(*yes, a, b, rt),
            Ex::Call(f, args, pos) => {
                for a in args {
                    self.push_value(a, rt);
                }
                match rt {
                    Some(rt) => self.call(&rt.fns[*f].name, args.len()),
                    None => {
                        let full = self.too_deep(&self.p.fns[*f].name, *pos);
                        self.a.put(&[0x4C, 0x39, 0xFC]); // cmp rsp, r15
                        self.a.jump_if(B, full);
                        self.call(&format!("fn {f}"), args.len());
                    }
                }
            }
            Ex::Builtin(Builtin::Raw(name), args, _) => self.raw(name, args, rt),
            Ex::Builtin(b, args, pos) => self.builtin(*b, args, *pos, rt),
            Ex::Dock(d, args, pos) => match d {
                Dock::ScreenShow => self.print(&args[0], true),
                Dock::ScreenWrite => self.print(&args[0], false),
                Dock::ClockNow => self.call("os_now", 0),
                Dock::FilesExists => self.call_looking("os_exists", args),
                Dock::FilesRead => self.files("rt_file_read", *d, args, *pos),
                Dock::FilesSave => self.files("rt_file_save", *d, args, *pos),
                Dock::FilesAppend => self.files("rt_file_append", *d, args, *pos),
                Dock::FilesRemove => self.files("os_remove", *d, args, *pos),
                Dock::FilesList => self.files("rt_file_list", *d, args, *pos),
                Dock::KeyboardAsk => {
                    self.print(&args[0], false);
                    self.call("rt_ask", 0);
                    let ended = self.problem(err(*pos, "the keyboard input ended before an answer came"));
                    let odd = self.problem(err(*pos, "the keyboard could not be read: stream did not contain valid UTF-8"));
                    self.a.put(&[0x48, 0x83, 0xF8, 1]); // cmp rax, 1
                    self.a.jump_if(B, ended);
                    self.a.jump_if(E, odd);
                }
            },
        }
    }

    fn whole_op(&mut self, op: BinOp, a: &Ex, b: &Ex, pos: Pos, rt: Option<&Program>) {
        let quick = self.simple(b);
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                match (quick, op) {
                    (Some(s), BinOp::Add) => {
                        self.ex(a, rt);
                        self.with_simple(&[0x03], 0, s);
                    }
                    (Some(s), BinOp::Sub) => {
                        self.ex(a, rt);
                        self.with_simple(&[0x2B], 5, s);
                    }
                    _ => {
                        self.pair(a, b, rt);
                        self.a.put(match op {
                            BinOp::Add => &[0x48, 0x01, 0xC8],
                            BinOp::Sub => &[0x48, 0x29, 0xC8],
                            _ => &[0x48, 0x0F, 0xAF, 0xC1],
                        });
                    }
                }
                // The runtime only works with sizes and addresses, which always fit.
                if !self.in_runtime {
                    let big = self.too_big(pos);
                    self.a.jump_if(O, big);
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
                    self.a.put(&[0x48, 0x85, 0xC9]); // test rcx, rcx
                    self.a.jump_if(E, zero);
                    // Dividing the smallest number by -1 would crash the processor.
                    self.a.put(&[0x48, 0x83, 0xF9, 0xFF]); // cmp rcx, -1
                    self.a.jump_if(NE, divide);
                    if op == BinOp::Div {
                        let big = self.too_big(pos);
                        self.a.put(&[0x48, 0xF7, 0xD8]);
                        self.a.jump_if(O, big);
                    } else {
                        self.a.set(RAX, 0);
                    }
                    self.a.jump(end);
                }
                self.a.here(divide);
                self.a.put(&[0x48, 0x99, 0x48, 0xF7, 0xF9]); // cqo; idiv rcx
                if op == BinOp::Mod {
                    self.a.put(&[0x48, 0x89, 0xD0]); // mov rax, rdx
                }
                self.a.here(end);
            }
        }
    }

    /// Divide rax by a known number. Multiplying instead is several times faster.
    fn divide(&mut self, n: i32, rest: bool) {
        let (m, shift) = divide_by(n as i64);
        self.a.put(&[0x48, 0x89, 0xC1]); // mov rcx, rax
        self.a.set(RDX, m);
        self.a.put(&[0x48, 0xF7, 0xEA]); // rdx:rax = rax * rdx
        if n > 0 && m < 0 {
            self.a.put(&[0x48, 0x01, 0xCA]); // add rdx, rcx
        } else if n < 0 && m > 0 {
            self.a.put(&[0x48, 0x29, 0xCA]); // sub rdx, rcx
        }
        if shift > 0 {
            self.a.put(&[0x48, 0xC1, 0xFA, shift]); // sar rdx, shift
        }
        // Add one when negative, to round toward zero.
        self.a.put(&[0x48, 0x89, 0xD0, 0x48, 0xC1, 0xE8, 63, 0x48, 0x01, 0xD0]);
        if rest {
            self.a.put(&[0x48, 0x69, 0xC0]); // imul rax, rax, n
            self.a.put(&n.to_le_bytes());
            self.a.put(&[0x48, 0x29, 0xC1, 0x48, 0x89, 0xC8]); // sub rcx, rax; mov rax, rcx
        }
    }

    /// Two reals in xmm0 and xmm1, and still in rax and rcx.
    fn reals(&mut self, a: &Ex, b: &Ex, rt: Option<&Program>) {
        if let Ex::Real(n) = b {
            self.ex(a, rt);
            self.a.set(RCX, n.to_bits() as i64);
        } else {
            self.pair(a, b, rt);
        }
        self.a.put(&[0x66, 0x48, 0x0F, 0x6E, 0xC0, 0x66, 0x48, 0x0F, 0x6E, 0xC9]);
    }

    fn real_compare(&mut self, op: BinOp) {
        let forward: &[u8] = &[0x66, 0x0F, 0x2E, 0xC1]; // ucomisd xmm0, xmm1
        let backward: &[u8] = &[0x66, 0x0F, 0x2E, 0xC8];
        match op {
            BinOp::Lt | BinOp::Le => self.a.put(backward),
            _ => self.a.put(forward),
        }
        match op {
            BinOp::Lt | BinOp::Gt => self.flag(A),
            BinOp::Le | BinOp::Ge => self.flag(AE),
            // Not-a-number isn't equal to anything: sete al, setnp cl, and al, cl
            _ => {
                self.a.put(&[0x0F, 0x94, 0xC0, 0x0F, 0x9B, 0xC1, 0x20, 0xC8, 0x0F, 0xB6, 0xC0]);
                if op == BinOp::Ne {
                    self.a.put(&[0x83, 0xF0, 1]);
                }
            }
        }
    }

    fn same(&mut self, yes: bool, a: &Ex, b: &Ex, rt: Option<&Program>) {
        let t = self.type_of(a);
        let mine = self.look(a, rt);
        self.a.push(RAX);
        let also = self.look(b, rt);
        self.a.push(RAX);
        match &t {
            Type::Text => self.call("rt_text_same", 0),
            Type::List(_) | Type::Shape(_) => {
                let name = format!("t{}_same", self.type_id(&t));
                self.call(&name, 0);
            }
            _ => {
                self.a.mem(&[0x3B], RAX, RSP, 8);
                self.flag(E);
            }
        }
        for owned in [also, mine] {
            if owned { self.drop_top(&t) } else { self.a.discard(1) }
        }
        if !yes {
            self.a.put(&[0x83, 0xF0, 1]);
        }
    }

    /// Look at values, call a runtime function with them, then let them go.
    fn call_looking(&mut self, name: &str, args: &[Ex]) {
        let owned: Vec<bool> = args
            .iter()
            .map(|a| {
                let owned = self.look(a, None);
                self.a.push(RAX);
                owned
            })
            .collect();
        self.call(name, 0);
        for (a, owned) in args.iter().zip(owned).rev() {
            if owned { self.drop_top(&self.type_of(a)) } else { self.a.discard(1) }
        }
    }

    /// Use a file, stopping with the reason if that fails.
    fn files(&mut self, name: &str, dock: Dock, args: &[Ex], pos: Pos) {
        let owned: Vec<bool> = args
            .iter()
            .map(|a| {
                let owned = self.look(a, None);
                self.a.push(RAX);
                owned
            })
            .collect();
        self.call(name, 0);
        let deed = self.text(&format!("\" can't be {}: ", dock.deed()));
        let place = self.place(pos);
        let place = self.text(&place);
        let bad = self.stub(Stub::File((args.len() as i32 - 1) * 8, deed, place));
        self.a.put(&[0x48, 0x85, 0xC0]);
        self.a.jump_if(S, bad);
        for (a, owned) in args.iter().zip(owned).rev() {
            if owned { self.drop_top(&self.type_of(a)) } else { self.a.discard(1) }
        }
    }

    fn builtin(&mut self, b: Builtin, args: &[Ex], pos: Pos, rt: Option<&Program>) {
        match b {
            Builtin::Length if self.type_of(&args[0]) == Type::Text => self.call_looking("rt_text_length", args),
            Builtin::Length => {
                let t = self.type_of(&args[0]);
                let owned = self.look(&args[0], rt);
                self.a.push(RAX);
                self.a.load(RAX, RAX, 8);
                if owned { self.drop_top(&t) } else { self.a.discard(1) }
            }
            Builtin::Letters => self.call_looking("rt_letters", args),
            Builtin::Split => {
                let mine = self.look(&args[0], rt);
                self.a.push(RAX);
                let also = self.look(&args[1], rt);
                self.a.push(RAX);
                let empty = self.problem(err_hint(
                    pos,
                    "split needs something to split on",
                    "to get single letters, use letters(...)",
                ));
                self.a.mem(&[0x83], 7, RAX, 8); // cmp length, 0
                self.a.put(&[0]);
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
                self.a.push(RAX);
                self.call(read, 0);
                let rest = format!("\" {what}{}\nTry: {hint}\n", self.place(pos));
                let at = self.text(&rest);
                let bad = self.stub(Stub::Read(at));
                self.a.put(&[0x85, 0xC0]);
                self.a.jump_if(E, bad);
                self.a.global_address(12 * 8);
                self.a.load(RAX, RAX, 0);
                if owned { self.drop_top(&Type::Text) } else { self.a.discard(1) }
            }
            Builtin::RealToWhole | Builtin::Round => {
                self.push_value(&args[0], rt);
                self.call("rt_fits", 0);
                let big = self.too_big(pos);
                self.a.put(&[0x85, 0xC0]);
                self.a.jump_if(E, big);
                if b == Builtin::Round {
                    self.call("rt_round", 1);
                } else {
                    self.a.pop(RAX);
                    self.a.put(&[0x66, 0x48, 0x0F, 0x6E, 0xC0, 0xF2, 0x48, 0x0F, 0x2C, 0xC0]);
                }
            }
            Builtin::WholeToReal => {
                self.ex(&args[0], rt);
                // Clear xmm0 first, or the processor waits for whatever last used it.
                self.a.put(&[0x66, 0x0F, 0xEF, 0xC0]);
                self.a.put(&[0xF2, 0x48, 0x0F, 0x2A, 0xC0, 0x66, 0x48, 0x0F, 0x7E, 0xC0]);
            }
            Builtin::Sqrt => {
                self.ex(&args[0], rt);
                let negative = self.problem(err(pos, "a negative number has no square root"));
                // xmm1 = the number, xmm0 = 0; negative when 0 is above it
                self.a.put(&[0x66, 0x48, 0x0F, 0x6E, 0xC8, 0x66, 0x0F, 0xEF, 0xC0, 0x66, 0x0F, 0x2E, 0xC1]);
                self.a.jump_if(A, negative);
                self.a.put(&[0xF2, 0x0F, 0x51, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]);
            }
            Builtin::AbsWhole => {
                self.ex(&args[0], rt);
                let (big, end) = (self.too_big(pos), self.a.label());
                self.a.put(&[0x48, 0x85, 0xC0]);
                self.a.jump_if(NS, end);
                self.a.put(&[0x48, 0xF7, 0xD8]);
                self.a.jump_if(O, big);
                self.a.here(end);
            }
            Builtin::AbsReal => {
                self.ex(&args[0], rt);
                self.a.put(&[0x48, 0x0F, 0xBA, 0xF0, 63]); // clear the sign bit
            }
            Builtin::MinWhole | Builtin::MaxWhole => {
                self.pair(&args[0], &args[1], rt);
                let pick = if b == Builtin::MinWhole { G } else { L };
                self.a.put(&[0x48, 0x39, 0xC8, 0x48, 0x0F, 0x40 + pick, 0xC1]); // cmp, cmov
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
        let above = |n: usize| (args.len() - 1 - n) as i32 * 8;
        let extra = args.len().saturating_sub(4) as i32 * 8;
        let saved = 32 + extra;
        self.a.put(&[0x48, 0x89, 0xE0]); // mov rax, rsp
        self.a.put(&[0x48, 0x81, 0xEC]); // sub rsp, room
        self.a.put(&(saved + 16).to_le_bytes());
        self.a.put(&[0x48, 0x83, 0xE4, 0xF0]); // and rsp, -16
        self.a.store(RSP, saved, RAX);
        for n in 4..args.len() {
            self.a.load(RCX, RAX, above(n));
            self.a.store(RSP, 32 + (n as i32 - 4) * 8, RCX);
        }
        for (n, reg) in [RCX, RDX, R8, R9].into_iter().enumerate().take(args.len()) {
            self.a.load(reg, RAX, above(n));
        }
        self.a.call_import(name);
        self.a.load(RSP, RSP, saved);
        self.a.discard(args.len());
    }

    fn raw(&mut self, name: &str, args: &[Ex], rt: Option<&Program>) {
        if let Some(import) = name.strip_prefix("win_") {
            return self.windows_call(import, args, rt);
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
            "raw_load" => self.a.load(RAX, RAX, 0),
            "raw_byte" => self.a.put(&[0x0F, 0xB6, 0x00]),
            "raw_store" => self.a.store(RAX, 0, RCX),
            "raw_set_byte" => self.a.put(&[0x88, 0x08]),
            "raw_and" => self.a.put(&[0x48, 0x21, 0xC8]),
            "raw_shl" => self.a.put(&[0x48, 0xD3, 0xE0]),
            "raw_shr" => self.a.put(&[0x48, 0xD3, 0xE8]),
            "raw_bits" | "raw_real" | "raw_addr" => {}
            "raw_trunc" => self.a.put(&[0x66, 0x48, 0x0F, 0x6E, 0xC0, 0xF2, 0x48, 0x0F, 0x2C, 0xC0]),
            "raw_copy" => {
                // mov rcx, rax; pop rsi; pop rdi
                self.a.put(&[0x48, 0x89, 0xC1, 0x5E, 0x5F]);
                // The processor's own copy instruction is slow to get going, so
                // short copies go 8 bytes and then 1 byte at a time.
                let (long, eights, ones, end) = (self.a.label(), self.a.label(), self.a.label(), self.a.label());
                self.a.put(&[0x48, 0x83, 0xF9, 96]); // cmp rcx, 96
                self.a.jump_if(A, long);
                self.a.here(eights);
                self.a.put(&[0x48, 0x83, 0xF9, 8]);
                self.a.jump_if(B, ones);
                self.a.put(&[0x48, 0x8B, 0x06, 0x48, 0x89, 0x07]); // move 8 bytes
                self.a.put(&[0x48, 0x83, 0xC6, 8, 0x48, 0x83, 0xC7, 8, 0x48, 0x83, 0xE9, 8]);
                self.a.jump(eights);
                self.a.here(long);
                self.a.put(&[0xF3, 0xA4]); // rep movsb, which leaves rcx at 0
                self.a.here(ones);
                self.a.put(&[0x48, 0x85, 0xC9]);
                self.a.jump_if(E, end);
                self.a.put(&[0x8A, 0x06, 0x88, 0x07, 0x48, 0xFF, 0xC6, 0x48, 0xFF, 0xC7, 0x48, 0xFF, 0xC9]);
                self.a.jump(ones);
                self.a.here(end);
            }
            "raw_run" => {
                // Values: code, body, message. The body goes in rbx meanwhile.
                self.a.pop(RCX);
                self.a.pop(RDX);
                self.a.push(RBX);
                self.a.put(&[0x48, 0x89, 0xCB]); // mov rbx, rcx
                self.a.push(RAX);
                self.a.put(&[0xFF, 0xD2]); // call rdx
                self.a.discard(1);
                self.a.pop(RBX);
            }
            "raw_syscall" => {
                // mov r9, rax; pop r8, r10, rdx, rsi, rdi, rax; syscall
                self.a.put(&[0x49, 0x89, 0xC1, 0x41, 0x58, 0x41, 0x5A, 0x5A, 0x5E, 0x5F, 0x58, 0x0F, 0x05]);
            }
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
        self.a.set(RAX, size as i64);
        self.a.push(RAX);
        let clean = self.name(&format!("b{id}_clean"));
        self.a.code_address(clean);
        self.a.push(RAX);
        self.call("rt_body", 2);
        for n in order.into_iter().rev() {
            self.a.pop(RCX);
            self.a.store(RAX, BODY + n as i32 * 8, RCX);
        }
        for s in 0..body.emits.len() {
            let at = self.links_at(id, s);
            self.a.set(RCX, 0);
            self.a.store(RAX, at, RCX);
        }
    }

    /// Push a body, stopping if its orbit has ended. Gives its kind.
    fn push_body(&mut self, e: &Ex, pos: Pos) -> usize {
        let Type::Body(id) = self.type_of(e) else { unreachable!("checked: body") };
        self.ex(e, None);
        self.a.push(RAX);
        let what = if self.shown.is_some() { &self.p.bodies[id].name } else { "body" };
        let gone = self.problem(err_hint(
            pos,
            format!("this {what} is gone, because the orbit it was launched in has ended"),
            "launch it outside the orbit if it needs to last longer",
        ));
        self.a.mem(&[0x83], 7, RAX, 8); // cmp alive, 0
        self.a.put(&[0]);
        self.a.jump_if(E, gone);
        id
    }

    fn end_orbit(&mut self, from: usize, to: usize) {
        self.call("rt_orbit_end", 0);
        for n in from..to {
            let t = self.slots[n].clone();
            if counted(&t) {
                let at = self.slot_at(n);
                self.a.load(RAX, RBP, at);
                self.a.set(RCX, 0);
                self.a.store(RBP, at, RCX);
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

    /// Store rax in a variable, letting go of what was there.
    fn replace(&mut self, place: Simple, t: &Type) {
        let (base, at) = match place {
            Simple::Slot(base, at) => (base, at),
            Simple::Reg(reg) => return self.a.regs(&[0x8B], reg, RAX),
            Simple::Number(_) => unreachable!("not a variable"),
        };
        if counted(t) {
            self.a.mem(&[0x87], RAX, base, at); // xchg
            self.drop_rax(t, true);
        } else {
            self.a.store(base, at, RAX);
        }
    }

    fn root(&self, r: &Root) -> (Simple, Type) {
        match r {
            Root::Local(n) => (self.places[*n], self.slots[*n].clone()),
            Root::Field(n) => (Simple::Slot(RBX, BODY + *n as i32 * 8), self.p.bodies[self.body.unwrap()].fields[*n].ty.clone()),
        }
    }

    /// rax holds the address of a list or shape's slot. Copy the list or shape
    /// if anything else uses it, then put its own address in rax.
    fn make_ours(&mut self, t: &Type) {
        let ours = self.a.label();
        self.a.put(&[0x48, 0x89, 0xC2]); // mov rdx, rax
        self.a.load(RAX, RAX, 0);
        self.a.put(&[0x48, 0x83, 0x38, 1]); // cmp uses, 1
        self.a.jump_if(E, ours);
        self.a.push(RDX);
        self.a.push(RAX);
        let copy = format!("t{}_copy", self.type_id(t));
        self.call(&copy, 1);
        self.a.pop(RDX);
        self.a.store(RDX, 0, RAX);
        self.a.here(ours);
    }

    /// rax = address of the place. Its list positions are pushed; so is a value before them.
    fn find(&mut self, p: &Place, rt: Option<&Program>) -> (Type, usize) {
        let mut count = 0;
        for s in &p.path {
            if let Step::Index(e, _) = s {
                self.push_value(e, rt);
                count += 1;
            }
        }
        let (Simple::Slot(base, at), mut t) = self.root(&p.root) else { unreachable!("has parts") };
        self.a.mem(&[0x8D], RAX, base, at);
        let mut n = 0;
        for s in &p.path {
            self.make_ours(&t);
            match (s, t) {
                (Step::Member(i), Type::Shape(id)) => {
                    self.a.mem(&[0x8D], RAX, RAX, 8 + *i as i32 * 8);
                    t = self.p.shapes[id].fields[*i].1.clone();
                }
                (Step::Index(_, pos), Type::List(inner)) => {
                    self.a.load(RCX, RSP, (count - 1 - n) as i32 * 8);
                    self.check_index(*pos);
                    self.a.put(&[0x48, 0x8D, 0x44, 0xC8, LIST as u8]);
                    n += 1;
                    t = *inner;
                }
                _ => unreachable!("checked: has parts"),
            }
        }
        (t, count)
    }

    /// Leave orbits back to the given depth, keeping rax.
    fn leave(&mut self, depth: usize) {
        let ends: Vec<(usize, usize)> = self.open[depth..]
            .iter()
            .rev()
            .filter_map(|o| if let Open::Orbit(a, b) = o { Some((*a, *b)) } else { None })
            .collect();
        if ends.is_empty() {
            return;
        }
        self.a.push(RAX);
        for (from, to) in ends {
            self.end_orbit(from, to);
        }
        self.a.pop(RAX);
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
            St::Set(p, e) => {
                self.push_value(e, rt);
                let (t, count) = self.find(p, rt);
                self.a.discard(count);
                self.a.pop(RCX);
                if counted(&t) {
                    self.a.mem(&[0x87], RCX, RAX, 0);
                    self.a.put(&[0x48, 0x89, 0xC8]);
                    self.drop_rax(&t, false);
                } else {
                    self.a.store(RAX, 0, RCX);
                }
            }
            St::Add(p, e) => {
                self.push_value(e, rt);
                let (t, count) = self.find(p, rt);
                self.a.discard(count);
                self.make_ours(&t);
                // rdx still holds the slot's address, which growing needs.
                let fits = self.a.label();
                self.a.load(RCX, RAX, 8);
                self.a.mem(&[0x3B], RCX, RAX, 16);
                self.a.jump_if(L, fits);
                self.a.push(RDX);
                self.a.push(RAX);
                self.call("rt_list_grow", 1);
                self.a.pop(RDX);
                self.a.store(RDX, 0, RAX);
                self.a.load(RCX, RAX, 8);
                self.a.here(fits);
                self.a.pop(RDX);
                self.a.put(&[0x48, 0x89, 0x54, 0xC8, LIST as u8]); // mov [rax + rcx*8 + 24], rdx
                self.a.mem(&[0xFF], 0, RAX, 8); // inc length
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
                        self.a.store(RBP, end_at, RAX);
                        self.a.pop(RAX);
                        Simple::Slot(RBP, end_at)
                    }
                };
                self.replace(place, &Type::Whole);
                self.with_simple(&[0x3B], 7, end);
                self.a.jump_if(G, out);
                self.a.here(top);
                self.looped(again, out, code, rt);
                self.a.here(again);
                self.set_simple(RAX, place);
                self.with_simple(&[0x3B], 7, end);
                self.a.jump_if(GE, out); // checked before adding, so it can't overflow
                self.a.put(&[0x48, 0xFF, 0xC0]);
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
                self.a.store(RBP, list_at, RAX);
                self.a.set(RAX, 0);
                self.a.store(RBP, count_at, RAX);
                self.a.here(again);
                self.a.load(RAX, RBP, list_at);
                self.a.load(RCX, RBP, count_at);
                self.a.mem(&[0x3B], RCX, RAX, 8);
                self.a.jump_if(GE, out);
                self.a.mem(&[0xFF], 0, RBP, count_at); // inc
                self.a.put(&[0x48, 0x8B, 0x44, 0xC8, LIST as u8]);
                if counted(&item) {
                    self.keep_rax();
                }
                self.replace(place, &item);
                self.looped(again, out, code, rt);
                self.a.jump(again);
                self.a.here(out);
                self.a.set(RAX, 0);
                self.replace(Simple::Slot(RBP, list_at), &list);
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
                        self.a.set(RAX, 0);
                        self.a.push(RAX);
                        Err(if *d == Dock::ScreenShow { 1 } else { 2 })
                    }
                };
                // Stack: from, to. The link takes over our use of 'to'.
                self.a.load(RAX, RSP, 8);
                let at = self.links_at(id, *signal);
                self.a.mem(&[0x8D], RAX, RAX, at);
                self.a.push(RAX);
                match code {
                    Ok(l) => self.a.code_address(l),
                    Err(n) => self.a.set(RAX, n),
                }
                self.a.push(RAX);
                self.a.mem(&[0xFF], 6, RSP, 16);
                self.call("rt_link", 4);
                self.drop_top(&Type::Body(id));
            }
            St::Send(to, h, args, pos) => {
                let id = self.push_body(to, *pos);
                for a in args {
                    self.push_value(a, rt);
                }
                self.a.mem(&[0xFF], 6, RSP, args.len() as i32 * 8);
                let l = self.name(&format!("deliver {id} {h}"));
                self.a.code_address(l);
                self.a.push(RAX);
                self.a.set(RAX, args.len() as i64);
                self.a.push(RAX);
                self.call("rt_post", 3);
                for n in (0..args.len()).rev() {
                    self.a.pop(RCX);
                    self.a.store(RAX, n as i32 * 8, RCX);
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
                self.a.mem(&[0xFF], 6, RBX, at);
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
