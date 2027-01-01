//! Makes compiled programs faster by writing small functions out where they are
//! used, instead of calling them. The interpreter doesn't do this, so tests
//! still compare two different ways of running a program.
//!
//! A function qualifies if it only works out a value: 'return', 'if' with
//! returns, and variables that never change. Functions that call themselves
//! are written out a few levels deep, which saves most of the calls.

use crate::core::*;

/// The largest function to write out, in parts of its calculation.
const SMALL: usize = 40;
/// How much one routine may grow in total.
const GROWTH: usize = 500;
/// How many times a function may appear inside itself.
const LEVELS: usize = 3;

pub fn improve(p: &Program) -> Program {
    // Making a secret stays a call, because a recording hides what goes into it.
    let secret = |r: &Routine| matches!(r.ret, Type::Shape(s) if p.shapes[s].secret);
    let ready: Vec<Option<Ready>> = p.fns.iter().map(|r| if secret(r) { None } else { Ready::from(r) }).collect();
    let mut out = p.clone();
    let mut routines: Vec<&mut Routine> = out.fns.iter_mut().collect();
    routines.extend(out.bodies.iter_mut().flat_map(|b| b.handlers.iter_mut()));
    routines.push(&mut out.mission);
    for r in routines {
        let mut code = std::mem::take(&mut r.code);
        let mut w = Writer { ready: &ready, slots: &mut r.slots, room: GROWTH, inside: vec![] };
        each_value(&mut code, &mut |e| w.expand(e));
        r.code = code;
    }
    out
}

/// Empty the functions that are never called, so they take no room.
pub fn only_used(p: &Program) -> Program {
    let mut out = p.clone();
    let mut used = vec![false; p.fns.len()];
    let mut todo = vec![];
    let mut look = |code: &mut Code, todo: &mut Vec<usize>| {
        each_value(code, &mut |e| calls(e, &mut |f| if !std::mem::replace(&mut used[f], true) { todo.push(f) }))
    };
    look(&mut out.mission.code, &mut todo);
    for b in &mut out.bodies {
        for f in &mut b.fields {
            look(&mut vec![St::Do(f.start.clone())], &mut todo);
        }
        b.handlers.iter_mut().for_each(|h| look(&mut h.code, &mut todo));
    }
    while let Some(f) = todo.pop() {
        look(&mut out.fns[f].code, &mut todo);
    }
    for (f, used) in out.fns.iter_mut().zip(used) {
        if !used {
            f.code = vec![];
            f.slots.truncate(f.params.len());
        }
    }
    out
}

fn calls(e: &Ex, found: &mut dyn FnMut(usize)) {
    if let Ex::Call(f, ..) = e {
        found(*f);
    }
    e.parts(&mut |x| calls(x, found));
}

/// A function as one calculation.
struct Ready {
    params: usize,
    slots: Vec<(String, Type)>,
    value: Ex,
    size: usize,
}

impl Ready {
    fn from(r: &Routine) -> Option<Ready> {
        // Those only say where steps are from, so without them it is the same function.
        let mut code = r.code.clone();
        without_lines(&mut code);
        let value = match &code[..] {
            // A function that only does one thing gives nothing back.
            [St::Do(e)] if r.ret == Type::Nothing => e.clone(),
            code => as_value(code, &r.slots)?,
        };
        let size = size(&value);
        (size <= SMALL).then(|| Ready { params: r.params.len(), slots: r.slots.clone(), value, size })
    }
}

fn without_lines(code: &mut Code) {
    code.retain(|s| !matches!(s, St::Line(_)));
    for s in code {
        if let St::If(arms, last) = s {
            arms.iter_mut().for_each(|a| without_lines(&mut a.1));
            without_lines(last);
        }
    }
}

fn as_value(code: &[St], slots: &[(String, Type)]) -> Option<Ex> {
    match code {
        [St::Return(Some(e)), ..] => Some(e.clone()),
        [St::Create(n, e), rest @ ..] if !counted(&slots[*n].1) => {
            Some(Ex::With(vec![(*n, e.clone())], Box::new(as_value(rest, slots)?)))
        }
        [St::If(arms, last), rest @ ..] => {
            let mut value = as_value(if last.is_empty() { rest } else { last }, slots)?;
            for (c, code) in arms.iter().rev() {
                value = Ex::Choose(Box::new(c.clone()), Box::new(as_value(code, slots)?), Box::new(value));
            }
            Some(value)
        }
        _ => None,
    }
}

fn size(e: &Ex) -> usize {
    let mut n = 1;
    e.parts(&mut |x| n += size(x));
    n
}

/// Values that can be repeated freely: they cost nothing and can't change
/// while a calculation runs.
fn repeatable(e: &Ex) -> bool {
    match e {
        Ex::Whole(_) | Ex::Real(_) | Ex::Truth(_) | Ex::Text(_) | Ex::Local(_) | Ex::Field(_) | Ex::SelfBody => true,
        Ex::Member(x, _) => repeatable(x),
        _ => false,
    }
}

struct Writer<'a> {
    ready: &'a [Option<Ready>],
    slots: &'a mut Vec<(String, Type)>,
    room: usize,
    /// The functions we are in the middle of writing out.
    inside: Vec<usize>,
}

impl Writer<'_> {
    fn expand(&mut self, e: &mut Ex) {
        e.parts_mut(&mut |x| self.expand(x));
        let Ex::Call(f, args, ..) = e else { return };
        let f = *f;
        let Some(ready) = &self.ready[f] else { return };
        let levels = self.inside.iter().filter(|i| **i == f).count();
        if ready.size > self.room || levels >= LEVELS {
            return;
        }
        // Counted values may only be repeated, never kept in a new variable.
        let fine = |(n, a): (usize, &Ex)| repeatable(a) || !counted(&ready.slots[n].1);
        if !args.iter().enumerate().all(fine) {
            return;
        }
        self.room -= ready.size;
        let mut first = vec![];
        let mut now: Vec<Ex> = vec![];
        for (n, (name, t)) in ready.slots.iter().enumerate() {
            if n < ready.params && repeatable(&args[n]) {
                now.push(args[n].clone());
                continue;
            }
            self.slots.push((name.clone(), t.clone()));
            let new = self.slots.len() - 1;
            now.push(Ex::Local(new));
            if n < ready.params {
                first.push((new, args[n].clone()));
            }
        }
        let mut value = ready.value.clone();
        rename(&mut value, &now);
        self.inside.push(f);
        value.parts_mut(&mut |x| self.expand(x));
        // The whole value may itself be a call.
        self.expand_top(&mut value);
        self.inside.pop();
        *e = if first.is_empty() { value } else { Ex::With(first, Box::new(value)) };
    }

    fn expand_top(&mut self, e: &mut Ex) {
        if matches!(e, Ex::Call(..)) {
            self.expand(e);
        }
    }
}

/// Swap a function's own variables for the ones they become.
fn rename(e: &mut Ex, now: &[Ex]) {
    if let Ex::With(first, _) = e {
        for (n, _) in first {
            let Ex::Local(new) = now[*n] else { unreachable!("made above") };
            *n = new;
        }
    }
    if let Ex::Local(n) = e {
        *e = now[*n].clone();
        return;
    }
    e.parts_mut(&mut |x| rename(x, now));
}

/// Whether some step, or one inside it, is like that.
pub fn any_step(code: &Code, like: &dyn Fn(&St) -> bool) -> bool {
    code.iter().any(|s| {
        like(s)
            || match s {
                St::Rescue(_, _, _, c) | St::While(_, c) | St::Orbit(_, _, c) | St::ForRange(_, _, _, c) | St::ForEach(_, _, c) => any_step(c, like),
                St::If(arms, last) => arms.iter().any(|a| any_step(&a.1, like)) || any_step(last, like),
                St::Crew(c) => any_step(&c.alone, like),
                _ => false,
            }
    })
}

/// Visit every calculation in some code.
pub fn each_value(code: &mut Code, f: &mut dyn FnMut(&mut Ex)) {
    for s in code {
        match s {
            St::Create(_, e) | St::Do(e) | St::Return(Some(e)) | St::Fail(e, ..) => f(e),
            St::Remove(p) => {
                for step in &mut p.path {
                    if let Step::Index(e, _) = step {
                        f(e);
                    }
                }
            }
            St::Rescue(_, e, _, code) => {
                f(e);
                each_value(code, f);
            }
            St::Set(p, e) | St::Add(p, e) => {
                f(e);
                for step in &mut p.path {
                    if let Step::Index(e, _) = step {
                        f(e);
                    }
                }
            }
            St::If(arms, last) => {
                for (c, code) in arms {
                    f(c);
                    each_value(code, f);
                }
                each_value(last, f);
            }
            St::While(c, code) | St::ForEach(_, c, code) => {
                f(c);
                each_value(code, f);
            }
            St::Orbit(_, _, code) => each_value(code, f),
            St::ForRange(_, a, z, code) => {
                f(a);
                f(z);
                each_value(code, f);
            }
            St::Crew(c) => {
                each_value(&mut c.prepare, f);
                each_value(&mut c.alone, f);
                each_value(&mut c.tidy, f);
            }
            St::Return(None) | St::Stop | St::Skip => {}
            St::Link(from, _, to, _) => {
                f(from);
                if let Target::Handler(e, _) = to {
                    f(e);
                }
            }
            St::LinkDock(_, to, _, _) => f(to),
            St::Send(e, _, args, _) => {
                f(e);
                args.iter_mut().for_each(&mut *f);
            }
            St::Emit(_, args) => args.iter_mut().for_each(&mut *f),
            St::Trial(_) | St::Line(_) => {}
        }
    }
}
