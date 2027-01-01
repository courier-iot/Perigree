//! Runs Core directly. Later, compiled programs are checked against this.

use crate::ast::BinOp;
use crate::core::*;
use crate::error::{err, err_hint, Pos, Res};
use crate::format::{escape, real_text};
use std::collections::{HashMap, VecDeque};
use std::io::{self, BufRead, IsTerminal, Write};
use std::rc::Rc;

#[path = "trial.rs"]
pub mod trial;

/// The program runs on a thread with this much room; see main.rs.
pub const STACK_BYTES: usize = 512 << 20;
const MAX_CALLS: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Nothing,
    Whole(i64),
    Real(f64),
    Truth(bool),
    Text(Rc<str>),
    // Lists and shapes are shared until someone changes one, then copied.
    List(Rc<Vec<Value>>),
    Shape(usize, Rc<Vec<Value>>),
    Table(Rc<Table>),
    Body(Handle),
}

/// Keys keep the order they were added in.
#[derive(Clone, Debug, Default)]
struct Table {
    items: Vec<(Value, Value)>,
    places: HashMap<Key, usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Whole(i64),
    Text(Rc<str>),
}

impl Key {
    fn of(v: &Value) -> Key {
        match v {
            Value::Whole(n) => Key::Whole(*n),
            Value::Text(t) => Key::Text(t.clone()),
            _ => unreachable!("checked: a key"),
        }
    }
}

impl Table {
    fn find(&self, key: &Value) -> Option<usize> {
        self.places.get(&Key::of(key)).copied()
    }

    fn put(&mut self, key: Value, value: Value) {
        match self.find(&key) {
            Some(n) => self.items[n].1 = value,
            None => {
                self.places.insert(Key::of(&key), self.items.len());
                self.items.push((key, value));
            }
        }
    }

    fn remove(&mut self, key: &Value) {
        if let Some(n) = self.find(key) {
            self.items.remove(n);
            self.places = self.items.iter().enumerate().map(|(n, i)| (Key::of(&i.0), n)).collect();
        }
    }
}

/// Tables are the same if they lead from the same keys to the same values.
impl PartialEq for Table {
    fn eq(&self, other: &Table) -> bool {
        self.items.len() == other.items.len()
            && self.items.iter().all(|(k, v)| other.find(k).is_some_and(|n| other.items[n].1 == *v))
    }
}

fn no_key<T>(key: &Value, pos: Pos) -> Res<T> {
    let key = match key {
        Value::Text(t) => format!("\"{}\"", escape(t)),
        v => whole(v.clone()).to_string(),
    };
    err_hint(pos, format!("there is nothing for {key} in this table"), "check first with has(...), or add: else ...")
}

/// An item of a list, or what a key leads to in a table.
fn item(from: &Value, i: &Value, pos: Pos) -> Res<Value> {
    match from {
        Value::Table(t) => match t.find(i) {
            Some(n) => Ok(t.items[n].1.clone()),
            None => no_key(i, pos),
        },
        Value::List(l) => Ok(l[position(whole(i.clone()), l.len(), pos)?].clone()),
        _ => unreachable!("checked: list or table"),
    }
}

/// What to do at a place in a variable.
enum Change {
    Set(Value),
    Add(Value),
    Remove,
}

/// Which body, and which launch of it: spots are reused after an orbit ends.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Handle {
    kind: u32,
    spot: u32,
    serial: u64,
}

enum Flow {
    Next,
    Stop,
    Skip,
    Return(Value),
    Fail(Rc<str>),
}

#[derive(Clone, Copy)]
enum Dest {
    Handler(Handle, usize),
    Screen(Dock),
}

struct Live {
    kind: usize,
    fields: Vec<Value>,
    links: Vec<Vec<Dest>>,
    /// 0 once its orbit has ended.
    serial: u64,
    orbit: usize,
}

/// Bodies that end together, and the signals waiting for them, oldest first.
#[derive(Default)]
struct Orbit {
    bodies: Vec<usize>,
    /// The body, its 'on', the values, and who sent them.
    queue: VecDeque<(usize, usize, Vec<Value>, usize)>,
}

struct Machine<'p> {
    program: &'p Program,
    stack: Vec<Value>,
    base: usize,
    calls: usize,
    stack_start: usize,
    bodies: Vec<Live>,
    free: Vec<usize>,
    launched: u64,
    current: usize,
    /// Open orbits, outermost first. The first one is the whole program.
    orbits: Vec<Orbit>,
    /// The orbit that newly launched bodies join.
    orbit: usize,
    out: io::BufWriter<io::Stdout>,
    live_screen: bool,
    dice: i64,
    /// Why the function that just ended failed, if it did.
    failed: Option<Rc<str>>,
    /// What is around the program if this is a test.
    world: Option<Box<trial::World>>,
}

pub fn run(program: &Program) -> Res<()> {
    let marker = 0u8;
    let mut m = Machine::new(program, &marker as *const u8 as usize);
    let result = m.main();
    let _ = m.out.flush();
    result
}

fn whole(v: Value) -> i64 {
    match v {
        Value::Whole(n) => n,
        _ => unreachable!("checked: whole"),
    }
}
fn real(v: Value) -> f64 {
    match v {
        Value::Real(n) => n,
        _ => unreachable!("checked: real"),
    }
}
fn truth(v: Value) -> bool {
    match v {
        Value::Truth(b) => b,
        _ => unreachable!("checked: truth"),
    }
}
fn text(v: Value) -> Rc<str> {
    match v {
        Value::Text(s) => s,
        _ => unreachable!("checked: text"),
    }
}
fn items(v: Value) -> Rc<Vec<Value>> {
    match v {
        Value::List(l) | Value::Shape(_, l) => l,
        _ => unreachable!("checked: list or shape"),
    }
}
fn body(v: Value) -> Handle {
    match v {
        Value::Body(b) => b,
        _ => unreachable!("checked: body"),
    }
}

fn too_big<T>(pos: Pos) -> Res<T> {
    err_hint(pos, "this whole number got too large to hold", "use a real if you need bigger numbers")
}

fn position(i: i64, len: usize, pos: Pos) -> Res<usize> {
    if i >= 0 && (i as u64) < len as u64 {
        return Ok(i as usize);
    }
    if len == 0 {
        return err(pos, format!("there is no item {i}, because this list is empty"));
    }
    err_hint(
        pos,
        format!("there is no item {i} in this list"),
        format!("it has {len} item{}, numbered 0 to {}", if len == 1 { "" } else { "s" }, len - 1),
    )
}

impl<'p> Machine<'p> {
    fn new(program: &'p Program, stack_start: usize) -> Machine<'p> {
    Machine {
            program,
            stack: vec![],
            base: 0,
            calls: 0,
            stack_start,
            bodies: vec![],
            free: vec![],
            launched: 0,
            current: usize::MAX,
            orbits: vec![Orbit::default()],
            orbit: 0,
            out: io::BufWriter::new(io::stdout()),
            live_screen: io::stdout().is_terminal(),
            dice: 0,
            failed: None,
            world: None,
        }
    }

    fn main(&mut self) -> Res<()> {
        let p = self.program;
        self.enter(&p.mission, 0, Pos::default())?;
        self.deliver()
    }

    /// Deliver signals to the newest orbit's bodies until none are waiting.
    fn deliver(&mut self) -> Res<()> {
        let p = self.program;
        let id = self.orbits.len() - 1;
        let before = (self.current, self.orbit);
        while !self.orbits[id].queue.is_empty() {
            let next = if self.world.is_some() { self.choose(id) } else { 0 };
            let (b, h, args, _) = self.orbits[id].queue.remove(next).unwrap();
            if self.world.is_some() {
                self.came(b, h, &args);
                self.step(Pos::default())?;
            }
            self.current = b;
            self.orbit = id;
            let handler = &p.bodies[self.bodies[b].kind].handlers[h];
            let base = self.stack.len();
            self.stack.extend(args);
            self.enter(handler, base, Pos::default())?;
        }
        (self.current, self.orbit) = before;
        Ok(())
    }

    /// Run the steps, let the orbit's bodies finish, then free everything at once.
    fn orbit(&mut self, from: usize, to: usize, code: &'p Code) -> Res<Flow> {
        let outer = self.orbit;
        self.orbits.push(Orbit::default());
        self.orbit = self.orbits.len() - 1;
        let flow = self.code(code)?;
        self.deliver()?;
        for spot in self.orbits.pop().unwrap().bodies {
            let b = &mut self.bodies[spot];
            b.serial = 0;
            b.fields = vec![];
            b.links = vec![];
            self.free.push(spot);
        }
        self.orbit = outer;
        for slot in &mut self.stack[self.base + from..self.base + to] {
            *slot = Value::Nothing;
        }
        Ok(flow)
    }

    /// Forget a signal's links to bodies that are gone.
    fn tidy(&mut self, from: usize, signal: usize) {
        let mut links = std::mem::take(&mut self.bodies[from].links[signal]);
        links.retain(|d| !matches!(d, Dest::Handler(b, _) if !self.alive(*b)));
        self.bodies[from].links[signal] = links;
    }

    fn alive(&self, h: Handle) -> bool {
        self.bodies[h.spot as usize].serial == h.serial
    }

    /// Work out a body, making sure its orbit hasn't ended.
    fn body(&mut self, e: &'p Ex, pos: Pos) -> Res<Handle> {
        let h = body(self.ex(e)?);
        if self.alive(h) {
            return Ok(h);
        }
        let name = &self.program.bodies[h.kind as usize].name;
        if self.gone_dark() {
            return err_hint(pos, format!("this {name} is gone, because all that ran is over after a 'cut'"), "launch it anew, as the program would after it starts again");
        }
        err_hint(
            pos,
            format!("this {name} is gone, because the orbit it was launched in has ended"),
            "launch it outside the orbit if it needs to last longer",
        )
    }

    fn post(&mut self, to: Handle, handler: usize, args: Vec<Value>, from: usize) {
        let spot = to.spot as usize;
        let orbit = self.bodies[spot].orbit;
        self.orbits[orbit].queue.push_back((spot, handler, args, from));
    }

    /// Run a routine whose arguments are already on the stack, starting at `base`.
    fn enter(&mut self, r: &'p Routine, base: usize, pos: Pos) -> Res<Value> {
        let marker = 0u8;
        let used = self.stack_start.abs_diff(&marker as *const u8 as usize);
        if self.calls >= MAX_CALLS || used > STACK_BYTES - (32 << 20) {
            return err_hint(
                pos,
                format!("'{}' keeps calling itself and never finishes", r.name),
                "check that it has a case that returns without calling itself again",
            );
        }
        self.calls += 1;
        if self.world.is_some() {
            self.step(pos)?;
        }
        let old = self.base;
        self.base = base;
        self.stack.resize(base + r.slots.len(), Value::Nothing);
        let flow = self.code(&r.code);
        self.stack.truncate(base);
        self.base = old;
        self.calls -= 1;
        match flow? {
            Flow::Return(v) => Ok(v),
            Flow::Fail(why) => {
                self.failed = Some(why);
                Ok(Value::Nothing)
            }
            _ => Ok(Value::Nothing),
        }
    }

    fn code(&mut self, code: &'p Code) -> Res<Flow> {
        for s in code {
            match self.st(s)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    fn all(&mut self, es: &'p [Ex]) -> Res<Vec<Value>> {
        let mut out = Vec::with_capacity(es.len());
        for e in es {
            out.push(self.ex(e)?);
        }
        Ok(out)
    }

    fn st(&mut self, s: &'p St) -> Res<Flow> {
        match s {
            St::Create(slot, e) => {
                let v = self.ex(e)?;
                let base = self.base;
                self.stack[base + slot] = v;
            }
            St::Set(place, e) => {
                let v = self.ex(e)?;
                self.change(place, Change::Set(v))?;
            }
            St::Add(place, e) => {
                let v = self.ex(e)?;
                self.change(place, Change::Add(v))?;
            }
            St::Remove(place) => self.change(place, Change::Remove)?,
            St::Rescue(slot, e, problem, code) => {
                let base = self.base;
                match self.attempt(e)? {
                    Ok(v) => {
                        if let Some(slot) = slot {
                            self.stack[base + slot] = v;
                        }
                    }
                    Err(message) => {
                        if let Some(slot) = problem {
                            self.stack[base + slot] = Value::Text(message.into());
                        }
                        return self.code(code);
                    }
                }
            }
            St::If(arms, last) => {
                for (c, code) in arms {
                    if self.truth(c)? {
                        return self.code(code);
                    }
                }
                return self.code(last);
            }
            St::While(c, code) => {
                while self.truth(c)? {
                    self.step(Pos::default())?;
                    match self.code(code)? {
                        Flow::Stop => break,
                        r @ (Flow::Return(_) | Flow::Fail(_)) => return Ok(r),
                        _ => {}
                    }
                }
            }
            St::ForRange(slot, a, z, code) => {
                let a = self.whole(a)?;
                let z = self.whole(z)?;
                for n in a..=z {
                    let base = self.base;
                    self.stack[base + slot] = Value::Whole(n);
                    match self.code(code)? {
                        Flow::Stop => break,
                        r @ (Flow::Return(_) | Flow::Fail(_)) => return Ok(r),
                        _ => {}
                    }
                }
            }
            St::ForEach(slot, e, code) => {
                let list = items(self.ex(e)?);
                for v in list.iter() {
                    let base = self.base;
                    self.stack[base + slot] = v.clone();
                    match self.code(code)? {
                        Flow::Stop => break,
                        r @ (Flow::Return(_) | Flow::Fail(_)) => return Ok(r),
                        _ => {}
                    }
                }
            }
            St::Crew(c) => return self.code(&c.alone),
            St::Return(None) => return Ok(Flow::Return(Value::Nothing)),
            St::Return(Some(e)) => return Ok(Flow::Return(self.ex(e)?)),
            St::Fail(e, pos, in_function) => {
                let why = text(self.ex(e)?);
                return if *in_function { Ok(Flow::Fail(why)) } else { err(*pos, &*why) };
            }
            St::Stop => return Ok(Flow::Stop),
            St::Skip => return Ok(Flow::Skip),
            St::Orbit(from, to, code) => return self.orbit(*from, *to, code),
            St::Link(from, signal, to, pos) => {
                let from = self.body(from, *pos)?.spot as usize;
                let dest = match to {
                    Target::Handler(e, h) => Dest::Handler(self.body(e, *pos)?, *h),
                    Target::Screen(kind) => Dest::Screen(*kind),
                };
                let links = &self.bodies[from].links[*signal];
                if links.len() == links.capacity() {
                    self.tidy(from, *signal);
                }
                self.bodies[from].links[*signal].push(dest);
            }
            St::LinkDock(signal, to, h, pos) => {
                let to = self.body(to, *pos)?;
                self.link_dock(*signal, to, *h);
            }
            St::Trial(t) => self.trial(t)?,
            St::Line(_) => {}
            St::Send(to, h, args, pos) => {
                let to = self.body(to, *pos)?;
                let args = self.all(args)?;
                let from = self.sender();
                self.post(to, *h, args, from);
            }
            St::Emit(signal, args) => {
                let args = self.all(args)?;
                let mut i = 0;
                while let Some(&dest) = self.bodies[self.current].links[*signal].get(i) {
                    match dest {
                        Dest::Handler(b, _) if !self.alive(b) => {
                            // The receiver's orbit ended, so the link goes too.
                            self.tidy(self.current, *signal);
                            continue;
                        }
                        Dest::Handler(b, h) => self.post(b, h, args.clone(), self.current),
                        Dest::Screen(kind) => {
                            if self.world.is_some() {
                                self.showed(kind, &args[0]);
                            }
                            self.print(&args[0], kind == Dock::ScreenShow)
                        }
                    }
                    i += 1;
                }
            }
            St::Do(e) => {
                self.ex(e)?;
            }
        }
        Ok(Flow::Next)
    }

    fn change(&mut self, place: &'p Place, change: Change) -> Res<()> {
        enum At {
            Member(usize),
            Item(Value, Pos),
        }
        let mut path = Vec::with_capacity(place.path.len());
        for s in &place.path {
            path.push(match s {
                Step::Member(i) => At::Member(*i),
                Step::Index(e, pos) => At::Item(self.ex(e)?, *pos),
            });
        }
        let mut spot = match place.root {
            Root::Local(n) => &mut self.stack[self.base + n],
            Root::Field(n) => &mut self.bodies[self.current].fields[n],
        };
        // The last step may do more than find something that is there already.
        let last = path.pop();
        for at in path {
            spot = part(spot, at)?;
        }
        match (last, change) {
            (Some(At::Item(key, _)), Change::Set(v)) if matches!(spot, Value::Table(_)) => {
                let Value::Table(t) = spot else { unreachable!() };
                Rc::make_mut(t).put(key, v);
            }
            (Some(At::Item(i, pos)), Change::Remove) => match spot {
                Value::Table(t) => Rc::make_mut(t).remove(&i),
                Value::List(l) => {
                    let i = position(whole(i), l.len(), pos)?;
                    Rc::make_mut(l).remove(i);
                }
                _ => unreachable!("checked: list or table"),
            },
            (last, change) => {
                if let Some(at) = last {
                    spot = part(spot, at)?;
                }
                match (change, spot) {
                    (Change::Set(v), spot) => *spot = v,
                    (Change::Add(v), Value::List(l)) => Rc::make_mut(l).push(v),
                    _ => unreachable!("checked"),
                }
            }
        }
        return Ok(());

        fn part(spot: &mut Value, at: At) -> Res<&mut Value> {
            Ok(match (spot, at) {
                (Value::Shape(_, l), At::Member(i)) => &mut Rc::make_mut(l)[i],
                (Value::List(l), At::Item(i, pos)) => {
                    let i = position(whole(i), l.len(), pos)?;
                    &mut Rc::make_mut(l)[i]
                }
                (Value::Table(t), At::Item(key, pos)) => match t.find(&key) {
                    Some(n) => &mut Rc::make_mut(t).items[n].1,
                    None => return no_key(&key, pos),
                },
                _ => unreachable!("checked: has parts"),
            })
        }
    }

    /// Work out something that can fail: its value, or what went wrong. Problems
    /// in the values it uses still stop the program.
    fn attempt(&mut self, e: &'p Ex) -> Res<Result<Value, String>> {
        let done = match e {
            Ex::Index(x, i, pos) => {
                let from = if x.can_fail() { self.attempt(x)? } else { Ok(self.ex(x)?) };
                let from = match from {
                    Ok(v) => v,
                    problem => return Ok(problem),
                };
                let i = self.ex(i)?;
                item(&from, &i, *pos)
            }
            Ex::Call(f, args, pos, _) => {
                let v = if self.program.fns[*f].name.starts_with("lib_read_") && args[0].can_fail() {
                    // 'read A from files.read(b) else c' is about both.
                    match self.attempt(&args[0])? {
                        Ok(v) => {
                            let base = self.stack.len();
                            self.stack.push(v);
                            self.enter(&self.program.fns[*f], base, *pos)
                        }
                        problem => return Ok(problem),
                    }
                } else {
                    self.call(*f, args, *pos)
                };
                let v = v?;
                return Ok(self.failed.take().map_or(Ok(v), |why| Err(why.to_string())));
            }
            Ex::Member(x, n) => return Ok(self.attempt(x)?.map(|v| items(v)[*n].clone())),
            Ex::Builtin(b, args, pos) => builtin(*b, self.all(args)?, *pos),
            Ex::Dock(kind, args, pos) if self.world.is_some() => {
                let args = self.all(args)?;
                self.pretend(*kind, args, *pos)
            }
            Ex::Dock(Dock::KeyboardAsk, args, pos) => {
                let args = self.all(args)?;
                self.ask(args, *pos)
            }
            Ex::Dock(kind, args, pos) => files(*kind, self.all(args)?, *pos),
            _ => unreachable!("checked: can fail"),
        };
        match done {
            // The power goes, or the test is wrong: the program has no say in that.
            Err(e) if self.world.is_some() && trial::loud(&e) => Err(e),
            done => Ok(done.map_err(|e| e.message)),
        }
    }

    fn handle(&self, spot: usize) -> Value {
        let b = &self.bodies[spot];
        Value::Body(Handle { kind: b.kind as u32, spot: spot as u32, serial: b.serial })
    }

    fn launch(&mut self, kind: usize, given: &'p [(usize, Ex)]) -> Res<Value> {
        let b = &self.program.bodies[kind];
        let mut fields = vec![Value::Nothing; b.fields.len()];
        for (i, e) in given {
            fields[*i] = self.ex(e)?;
        }
        for (i, f) in b.fields.iter().enumerate() {
            if !given.iter().any(|g| g.0 == i) {
                fields[i] = self.ex(&f.start)?;
            }
        }
        self.launched += 1;
        let live = Live {
            kind,
            fields,
            links: vec![vec![]; b.emits.len()],
            serial: self.launched,
            orbit: self.orbit,
        };
        let spot = match self.free.pop() {
            Some(spot) => {
                self.bodies[spot] = live;
                spot
            }
            None => {
                self.bodies.push(live);
                self.bodies.len() - 1
            }
        };
        self.orbits[self.orbit].bodies.push(spot);
        Ok(self.handle(spot))
    }

    /// Whole numbers take this direct path, which skips building a Value.
    fn whole(&mut self, e: &'p Ex) -> Res<i64> {
        match e {
            Ex::Whole(n) => Ok(*n),
            Ex::Local(n) => match &self.stack[self.base + n] {
                Value::Whole(n) => Ok(*n),
                _ => unreachable!("checked: whole"),
            },
            Ex::WholeOp(op, a, b, pos) => {
                let a = self.whole(a)?;
                let b = self.whole(b)?;
                let r = match op {
                    BinOp::Add => a.checked_add(b),
                    BinOp::Sub => a.checked_sub(b),
                    BinOp::Mul => a.checked_mul(b),
                    _ if b == 0 => return err(*pos, "you can't divide by zero"),
                    BinOp::Div => a.checked_div(b),
                    _ => Some(a.wrapping_rem(b)),
                };
                match r {
                    Some(n) => Ok(n),
                    None => too_big(*pos),
                }
            }
            _ => Ok(whole(self.ex(e)?)),
        }
    }

    /// The same shortcut for conditions.
    fn truth(&mut self, e: &'p Ex) -> Res<bool> {
        Ok(match e {
            Ex::WholeCmp(op, a, b) => compare(*op, self.whole(a)?, self.whole(b)?),
            Ex::RealCmp(op, a, b) => {
                let a = real(self.ex(a)?);
                compare(*op, a, real(self.ex(b)?))
            }
            Ex::Not(x) => !self.truth(x)?,
            Ex::And(a, b) => self.truth(a)? && self.truth(b)?,
            Ex::Or(a, b) => self.truth(a)? || self.truth(b)?,
            _ => truth(self.ex(e)?),
        })
    }

    fn call(&mut self, f: usize, args: &'p [Ex], pos: Pos) -> Res<Value> {
        let base = self.stack.len();
        for a in args {
            let v = self.ex(a)?;
            self.stack.push(v);
        }
        self.enter(&self.program.fns[f], base, pos)
    }

    fn ex(&mut self, e: &'p Ex) -> Res<Value> {
        Ok(match e {
            Ex::Whole(n) => Value::Whole(*n),
            Ex::Local(n) => self.stack[self.base + n].clone(),
            Ex::Field(n) => self.bodies[self.current].fields[*n].clone(),
            Ex::WholeOp(..) => Value::Whole(self.whole(e)?),
            Ex::WholeCmp(..) | Ex::RealCmp(..) | Ex::Not(_) | Ex::And(..) | Ex::Or(..) => Value::Truth(self.truth(e)?),
            Ex::RealOp(op, a, b, pos) => {
                let a = real(self.ex(a)?);
                let b = real(self.ex(b)?);
                Value::Real(match op {
                    BinOp::Add => a + b,
                    BinOp::Sub => a - b,
                    BinOp::Mul => a * b,
                    _ if b == 0.0 => return err(*pos, "you can't divide by zero"),
                    BinOp::Div => a / b,
                    _ => a % b,
                })
            }
            Ex::Call(f, args, pos, _) => {
                let v = self.call(*f, args, *pos)?;
                if let Some(why) = self.failed.take() {
                    return err(*pos, &*why);
                }
                v
            }
            Ex::Choose(..) | Ex::With(..) => unreachable!("only for compiled programs"),
            Ex::Did(act, args) => {
                let args = match args {
                    Some(args) => Some(self.all(args)?),
                    None => None,
                };
                Value::Truth(self.did(*act, args.as_deref()))
            }
            Ex::Else(x, other) => match self.attempt(x)? {
                Ok(v) => v,
                Err(_) => return self.ex(other),
            },
            Ex::Table(_, _, all) => {
                let mut t = Table::default();
                for (k, v) in all {
                    let k = self.ex(k)?;
                    t.put(k, self.ex(v)?);
                }
                Value::Table(Rc::new(t))
            }
            Ex::Real(n) => Value::Real(*n),
            Ex::Truth(b) => Value::Truth(*b),
            Ex::Text(s) => Value::Text(s.clone()),
            Ex::Join(es) => {
                let mut s = String::new();
                for e in es {
                    let v = self.ex(e)?;
                    self.write(&mut s, &v, false);
                }
                Value::Text(s.into())
            }
            Ex::SelfBody => self.handle(self.current),
            Ex::List(_, es) => Value::List(Rc::new(self.all(es)?)),
            Ex::Shape(id, fs) => {
                let mut out = vec![Value::Nothing; fs.len()];
                for (i, e) in fs {
                    out[*i] = self.ex(e)?;
                }
                Value::Shape(*id, Rc::new(out))
            }
            Ex::Launch(id, fs) => return self.launch(*id, fs),
            Ex::NegWhole(x, pos) => match whole(self.ex(x)?).checked_neg() {
                Some(n) => Value::Whole(n),
                None => return too_big(*pos),
            },
            Ex::NegReal(x) => Value::Real(-real(self.ex(x)?)),
            Ex::Same(yes, a, b) => {
                let a = self.ex(a)?;
                Value::Truth((a == self.ex(b)?) == *yes)
            }
            Ex::Member(x, i) => match self.ex(x)? {
                // Only in tests.
                Value::Body(h) if self.alive(h) => self.bodies[h.spot as usize].fields[*i].clone(),
                Value::Body(_) => return err(Pos::default(), "this body is gone"),
                v => items(v)[*i].clone(),
            },
            Ex::Index(x, i, pos) => {
                let from = self.ex(x)?;
                let i = self.ex(i)?;
                return item(&from, &i, *pos);
            }
            Ex::Builtin(b, args, pos) => {
                let args = self.all(args)?;
                return builtin(*b, args, *pos);
            }
            Ex::Dock(kind, args, pos) => {
                let args = self.all(args)?;
                if self.world.is_some() {
                    return self.pretend(*kind, args, *pos);
                }
                match kind {
                    Dock::Phone("tm_wait", _) => {
                        let Value::Real(seconds) = args[0] else { unreachable!() };
                        let _ = self.out.flush();
                        std::thread::sleep(std::time::Duration::from_secs_f64(seconds.max(0.0).min(1e9)));
                        Value::Nothing
                    }
                    Dock::Phone("tm_ticks", _) => {
                        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
                        Value::Whole(START.get_or_init(std::time::Instant::now).elapsed().as_nanos() as i64 + 1)
                    }
                    Dock::Phone("di_seed", _) => {
                        let Value::Whole(number) = args[0] else { unreachable!() };
                        self.dice = if number == 0 { 2862933555777941757 } else { number };
                        Value::Nothing
                    }
                    Dock::Phone("di_place", _) => Value::Whole(self.dice_place()),
                    Dock::Phone("di_share", _) => Value::Real((self.next_number() >> 10) as f64 / 9007199254740992.0),
                    Dock::Phone(..) => unreachable!("checked before running"),
                    Dock::DiceRoll => {
                        let [Value::Whole(low), Value::Whole(high)] = args[..] else { unreachable!() };
                        if low > high {
                            return bad_roll(*pos);
                        }
                        Value::Whole(self.roll(low, high))
                    }
                    Dock::FilesExists
                    | Dock::FilesRead
                    | Dock::FilesSave
                    | Dock::FilesAppend
                    | Dock::FilesRemove
                    | Dock::FilesFolder
                    | Dock::FilesMove
                    | Dock::FilesList => return files(*kind, args, *pos),
                    Dock::ClockLocal => unreachable!("programs with it are compiled"),
                    Dock::ScreenShow | Dock::ScreenWrite => {
                        self.print(&args[0], *kind == Dock::ScreenShow);
                        Value::Nothing
                    }
                    Dock::ClockNow => {
                        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                        Value::Whole(now.map(|d| d.as_millis() as i64).unwrap_or(0))
                    }
                    Dock::KeyboardAsk => return self.ask(args, *pos),
                }
            }
        })
    }

    fn ask(&mut self, args: Vec<Value>, pos: Pos) -> Res<Value> {
        self.print(&args[0], false);
        let _ = self.out.flush();
        let mut line = String::new();
        match io::stdin().lock().read_line(&mut line) {
            Ok(0) => err(pos, "the keyboard input ended before an answer came"),
            Ok(_) => Ok(Value::Text(line.trim_end_matches(['\n', '\r']).into())),
            Err(e) => err(pos, format!("the keyboard could not be read: {e}")),
        }
    }

    /// See rt_roll in runtime.peri.
    fn roll(&mut self, low: i64, high: i64) -> i64 {
        let n = self.next_number();
        match high.wrapping_sub(low).wrapping_add(1) {
            span if span > 0 => low.wrapping_add(n % span),
            _ => n,
        }
    }

    fn dice_place(&mut self) -> i64 {
        if self.dice == 0 {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            self.dice = now.map_or(1, |d| d.as_nanos() as i64).wrapping_mul(2862933555777941757);
        }
        self.dice
    }

    fn next_number(&mut self) -> i64 {
        self.dice = self.dice_place().wrapping_add(7046029254386353131);
        let shifted = |n: i64, by: u32| n ^ (n as u64 >> by) as i64;
        let mut n = shifted(self.dice, 30).wrapping_mul(4354685564936845355);
        n = shifted(n, 27).wrapping_mul(3935559000370003845);
        (shifted(n, 31) as u64 >> 1) as i64
    }

    fn print(&mut self, v: &Value, end_line: bool) {
        let mut s = String::new();
        self.write(&mut s, v, false);
        if end_line {
            s.push('\n');
        }
        if let Some(w) = &mut self.world {
            w.screen += &s;
            return;
        }
        let ok = self.out.write_all(s.as_bytes()).and_then(|_| {
            if self.live_screen { self.out.flush() } else { Ok(()) }
        });
        if ok.is_err() {
            // Whoever was reading the output has gone away.
            std::process::exit(0);
        }
    }

    /// Text inside a list or shape gets quotes, so you can see where it ends.
    fn write(&self, s: &mut String, v: &Value, quoted: bool) {
        match v {
            Value::Nothing => {}
            Value::Whole(n) => *s += &n.to_string(),
            Value::Real(n) => *s += &real_text(*n),
            Value::Truth(b) => *s += if *b { "true" } else { "false" },
            Value::Text(t) if quoted => *s += &format!("\"{}\"", escape(t)),
            Value::Text(t) => *s += t,
            Value::Body(b) => *s += &format!("{} #{}", self.program.bodies[b.kind as usize].name, b.serial),
            Value::List(l) => {
                s.push('[');
                for (i, v) in l.iter().enumerate() {
                    if i > 0 {
                        *s += ", ";
                    }
                    self.write(s, v, true);
                }
                s.push(']');
            }
            Value::Table(t) => {
                s.push('[');
                for (i, (k, v)) in t.items.iter().enumerate() {
                    if i > 0 {
                        *s += ", ";
                    }
                    self.write(s, k, true);
                    *s += " to ";
                    self.write(s, v, true);
                }
                s.push(']');
            }
            Value::Shape(id, _) if self.program.shapes[*id].secret => *s += "<hidden>",
            Value::Shape(id, l) => {
                let shape = &self.program.shapes[*id];
                *s += &format!("{} {{ ", shape.name);
                for (i, v) in l.iter().enumerate() {
                    if i > 0 {
                        *s += ", ";
                    }
                    *s += &format!("{} = ", shape.fields[i].0);
                    self.write(s, v, true);
                }
                *s += if l.is_empty() { "}" } else { " }" };
            }
        }
    }
}

fn files(kind: Dock, args: Vec<Value>, pos: Pos) -> Res<Value> {
    let texts: Vec<Rc<str>> = args.into_iter().map(text).collect();
    let path = &*texts[0];
    let done = match kind {
        Dock::FilesExists => Ok(Value::Truth(std::path::Path::new(path).exists())),
        Dock::FilesRead => std::fs::read(path).and_then(|bytes| match String::from_utf8(bytes) {
            Ok(s) => Ok(Value::Text(s.into())),
            Err(_) => Err(io::ErrorKind::InvalidData.into()),
        }),
        Dock::FilesSave => std::fs::write(path, &*texts[1]).map(|_| Value::Nothing),
        Dock::FilesAppend => std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .and_then(|mut f| f.write_all(texts[1].as_bytes()))
            .map(|_| Value::Nothing),
        Dock::FilesRemove => {
            let folder = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
            if folder { std::fs::remove_dir(path) } else { std::fs::remove_file(path) }.map(|_| Value::Nothing)
        }
        Dock::FilesFolder => std::fs::create_dir(path).map(|_| Value::Nothing),
        Dock::FilesMove => std::fs::rename(path, &*texts[1]).map(|_| Value::Nothing),
        _ => list_folder(path),
    };
    done.or_else(|e| {
        // The compiled version of these reasons is in runtime.peri.
        let why = match e.kind() {
            io::ErrorKind::NotFound => "it doesn't exist".into(),
            io::ErrorKind::PermissionDenied => "permission was denied".into(),
            io::ErrorKind::IsADirectory => "it is a folder".into(),
            io::ErrorKind::NotADirectory => "it isn't in a folder, or isn't one".into(),
            io::ErrorKind::AlreadyExists => "it exists already".into(),
            io::ErrorKind::DirectoryNotEmpty => "the folder isn't empty".into(),
            io::ErrorKind::StorageFull => "the disk is full".into(),
            io::ErrorKind::InvalidData => "it isn't text".into(),
            io::ErrorKind::InvalidInput if e.raw_os_error().is_none() => "its name isn't allowed".into(),
            _ => format!("the system gave error {}", e.raw_os_error().unwrap_or(0)),
        };
        err(pos, format!("\"{path}\" can't be {}: {why}", kind.deed()))
    })
}

/// The names in a folder, in order. Names that aren't proper text are left out.
fn list_folder(path: &str) -> io::Result<Value> {
    let mut names = vec![];
    for entry in std::fs::read_dir(path)? {
        if let Ok(name) = entry?.file_name().into_string() {
            names.push(name);
        }
    }
    names.sort();
    Ok(Value::List(Rc::new(names.into_iter().map(|n| Value::Text(n.into())).collect())))
}

pub fn bad_roll<T>(pos: Pos) -> Res<T> {
    err(pos, "the first number for the dice must not be larger than the second")
}

/// Sine (or cosine, a quarter ahead) of an angle in degrees. rt_wave in
/// runtime.peri does the same steps, so answers match to the last digit.
fn wave(degrees: f64, ahead: i64) -> f64 {
    if degrees - degrees != 0.0 {
        return degrees - degrees;
    }
    let turn = degrees % 360.0;
    let quarter = (turn / 90.0 + if turn < 0.0 { -0.5 } else { 0.5 }) as i64;
    let a = (turn - quarter as f64 * 90.0) * 0.017453292519943295;
    let square = a * a;
    let which = (quarter + ahead + 8) % 4;
    let sum = |first: f64, rest: &[f64]| rest.iter().fold(first, |sum, r| sum * square + r);
    if which % 2 == 0 {
        let rest = [
            1.0 / 6227020800.0,
            -(1.0 / 39916800.0),
            1.0 / 362880.0,
            -(1.0 / 5040.0),
            1.0 / 120.0,
            -(1.0 / 6.0),
        ];
        let s = a + a * square * sum(1.0 / 1307674368000.0 * -1.0, &rest);
        return if which == 2 { 0.0 - s } else { s + 0.0 };
    }
    let rest = [
        -(1.0 / 87178291200.0),
        1.0 / 479001600.0,
        -(1.0 / 3628800.0),
        1.0 / 40320.0,
        -(1.0 / 720.0),
        1.0 / 24.0,
        -0.5,
    ];
    let s = 1.0 + square * sum(1.0 / 20922789888000.0, &rest);
    if which == 3 { 0.0 - s } else { s }
}

fn compare<T: PartialOrd>(op: BinOp, a: T, b: T) -> bool {
    match op {
        BinOp::Eq => a == b,
        BinOp::Ne => a != b,
        BinOp::Lt => a < b,
        BinOp::Le => a <= b,
        BinOp::Gt => a > b,
        _ => a >= b,
    }
}

fn parse_real(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|n| n.is_finite())
}

fn to_whole(n: f64, pos: Pos) -> Res<Value> {
    // 2^63 is the first real that no longer fits.
    if n >= -9223372036854775808.0 && n < 9223372036854775808.0 {
        Ok(Value::Whole(n as i64))
    } else {
        too_big(pos)
    }
}

fn builtin(b: Builtin, args: Vec<Value>, pos: Pos) -> Res<Value> {
    let mut args = args.into_iter();
    let a = args.next().unwrap();
    let mut second = || args.next().unwrap();
    let texts = |it: Vec<String>| Value::List(Rc::new(it.into_iter().map(|s| Value::Text(s.into())).collect()));
    Ok(match b {
        Builtin::Length => Value::Whole(match a {
            Value::Text(s) => s.chars().count() as i64,
            Value::Table(t) => t.items.len() as i64,
            v => items(v).len() as i64,
        }),
        Builtin::Has => {
            let what = second();
            Value::Truth(match a {
                Value::Table(t) => t.find(&what).is_some(),
                v => items(v).contains(&what),
            })
        }
        Builtin::Keys => match a {
            Value::Table(t) => Value::List(Rc::new(t.items.iter().map(|i| i.0.clone()).collect())),
            _ => unreachable!("checked: table"),
        },
        Builtin::Code => Value::Whole(text(a).chars().next().map_or(0, |c| c as i64)),
        Builtin::Letter => {
            let c = u32::try_from(whole(a)).ok().and_then(char::from_u32).unwrap_or('\u{FFFD}');
            Value::Text(c.to_string().into())
        }
        Builtin::Find => {
            let (a, b) = (text(a), text(second()));
            Value::Whole(a.find(&*b).map_or(-1, |at| a[..at].chars().count() as i64))
        }
        Builtin::Trim => Value::Text(text(a).trim().into()),
        Builtin::Starts => Value::Truth(text(a).starts_with(&*text(second()))),
        Builtin::Ends => Value::Truth(text(a).ends_with(&*text(second()))),
        Builtin::Part => {
            let (start, count) = (whole(second()), whole(args.next().unwrap()));
            // Whatever is outside the text is left out.
            let end = start.saturating_add(count.max(0)).max(0) as usize;
            let start = start.max(0) as usize;
            let t: String = text(a).chars().take(end).skip(start).collect();
            Value::Text(t.into())
        }
        Builtin::ByteAt => {
            let at = whole(second());
            Value::Whole(usize::try_from(at).ok().and_then(|at| text(a).as_bytes().get(at).map(|b| *b as i64)).unwrap_or(-1))
        }
        Builtin::Cut => {
            let (from, to) = (whole(second()), whole(args.next().unwrap()));
            let t = text(a);
            let all = t.as_bytes();
            let from = from.clamp(0, all.len() as i64) as usize;
            let to = to.clamp(from as i64, all.len() as i64) as usize;
            Value::Text(String::from_utf8_lossy(&all[from..to]).into())
        }
        Builtin::Stop => {
            let from = whole(second()).max(0) as usize;
            let t = text(a);
            let all = t.as_bytes();
            let more = all.iter().skip(from).position(|b| *b < 32 || *b == b'"' || *b == b'\\');
            Value::Whole(more.map_or(all.len(), |n| from + n) as i64)
        }
        Builtin::Letters => texts(text(a).chars().map(String::from).collect()),
        Builtin::Split => {
            let sep = text(second());
            if sep.is_empty() {
                return err_hint(pos, "split needs something to split on", "to get single letters, use letters(...)");
            }
            texts(text(a).split(&*sep).map(String::from).collect())
        }
        Builtin::Join => {
            let sep = text(second());
            let all: Vec<Rc<str>> = items(a).iter().map(|v| text(v.clone())).collect();
            Value::Text(all.join(&*sep).into())
        }
        Builtin::IsWhole => Value::Truth(text(a).trim().parse::<i64>().is_ok()),
        Builtin::IsNumber => Value::Truth(parse_real(&text(a)).is_some()),
        Builtin::TextToWhole => {
            let s = text(a);
            match s.trim().parse::<i64>() {
                Ok(n) => Value::Whole(n),
                Err(_) => return err_hint(pos, format!("\"{s}\" isn't a whole number"), "check it first with is_whole(...)"),
            }
        }
        Builtin::TextToReal => {
            let s = text(a);
            match parse_real(&s) {
                Some(n) => Value::Real(n),
                None => return err_hint(pos, format!("\"{s}\" isn't a number"), "check it first with is_number(...)"),
            }
        }
        Builtin::RealToWhole => return to_whole(real(a).trunc(), pos),
        Builtin::Round => return to_whole(real(a).round(), pos),
        Builtin::WholeToReal => Value::Real(whole(a) as f64),
        Builtin::Sqrt => {
            let n = real(a);
            if n < 0.0 {
                return err(pos, "a negative number has no square root");
            }
            Value::Real(n.sqrt())
        }
        Builtin::Sin => Value::Real(wave(real(a), 0)),
        Builtin::Cos => Value::Real(wave(real(a), 1)),
        Builtin::AbsWhole => match whole(a).checked_abs() {
            Some(n) => Value::Whole(n),
            None => return too_big(pos),
        },
        Builtin::AbsReal => Value::Real(real(a).abs()),
        Builtin::MinWhole => Value::Whole(whole(a).min(whole(second()))),
        Builtin::MaxWhole => Value::Whole(whole(a).max(whole(second()))),
        Builtin::MinReal => {
            let (a, b) = (real(a), real(second()));
            Value::Real(if a.is_nan() || b < a { b } else { a })
        }
        Builtin::MaxReal => {
            let (a, b) = (real(a), real(second()));
            Value::Real(if a.is_nan() || b > a { b } else { a })
        }
        Builtin::Raw(_) => unreachable!("checked: runtime only"),
    })
}
