//! Loops that look at the same row of a list of lists, or at the same shape of a list, again and again. Each of those
//! is found once and then held in a register: for the whole loop, or for one round of it. This is where it is decided
//! what can be held; native.rs makes the code.

use crate::ast::BinOp;
use crate::core::*;

/// A list in a variable of its own: whether that is a field, and which.
pub type List = (bool, usize);

/// Something worth holding in a loop.
#[derive(Clone, Debug)]
pub struct Wish {
    pub list: List,
    /// Which item of it, or the list itself.
    pub index: Option<Ex>,
    /// It gets changed, so it has to be ours alone.
    pub ours: bool,
    /// It is another one in each round.
    pub each: bool,
    /// The first step that needs it always runs.
    pub direct: bool,
    /// The items of this row that are looked at, as far as they go with the loop: the first and last, counted from the
    /// loop's variable. If a row has all of those in each round, one look at its length is enough.
    pub reach: Option<(i64, i64)>,
}

pub fn list_of(x: &Ex) -> Option<List> {
    match x {
        Ex::Local(n) => Some((false, *n)),
        Ex::Field(n) => Some((true, *n)),
        _ => None,
    }
}

/// How far from a loop's variable a position can be for what is done here.
pub const REACH: std::ops::RangeInclusive<i64> = -3..=8;

/// A variable, and a number on top of it.
pub fn counted_from(i: &Ex) -> Option<(usize, i64)> {
    match i {
        Ex::Local(n) => Some((*n, 0)),
        Ex::WholeOp(op @ (BinOp::Add | BinOp::Sub), a, b, _) => match (&**a, &**b) {
            (Ex::Local(n), Ex::Whole(m)) if (0..1000).contains(m) => Some((*n, if *op == BinOp::Add { *m } else { -m })),
            _ => None,
        },
        _ => None,
    }
}

/// Whether two positions are always the same, written in the same way.
pub fn same_index(a: &Ex, b: &Ex) -> bool {
    match (a, b) {
        (Ex::Local(a), Ex::Local(b)) => a == b,
        (Ex::Whole(a), Ex::Whole(b)) => a == b,
        (Ex::WholeOp(o, a, b, _), Ex::WholeOp(p, c, d, _)) => o == p && same_index(a, c) && same_index(b, d),
        _ => false,
    }
}

struct Key {
    list: List,
    index: Ex,
    uses: usize,
    direct: bool,
    /// Positions in it.
    inside: Vec<(usize, i64)>,
}

#[derive(Default)]
struct Scan {
    keys: Vec<Key>,
    /// Lists that are looked at, and how often.
    looked: Vec<(List, usize)>,
    /// Lists that get another length, other items, or are replaced.
    altered: Vec<List>,
    /// Lists with items that change inside, and whether that always happens.
    written: Vec<(List, bool)>,
    /// Lists or items of them that get another name.
    shared: Vec<List>,
    /// Variables with a new value.
    assigned: Vec<usize>,
    /// Something in the loop that this doesn't follow.
    lost: bool,
}

/// What is worth holding in a loop without loops in it. 'counts' says of a list what its items are: true for lists and
/// shapes, false for numbers, and none if it isn't a list or shape at all.
pub fn wishes(code: &Code, condition: Option<&Ex>, var: Option<usize>, kind: &dyn Fn(List) -> Option<bool>, counted: &dyn Fn(&Ex) -> bool) -> Vec<Wish> {
    let mut s = Scan::default();
    s.altered.extend(var.map(|n| (false, n)));
    if let Some(c) = condition {
        s.ex(c, false, counted);
    }
    s.code(code, false, counted);
    if s.lost {
        return vec![];
    }
    s.assigned.extend(var);
    let mut out = vec![];
    for k in &s.keys {
        if s.altered.contains(&k.list) || kind(k.list) != Some(true) {
            continue;
        }
        let writes: Vec<bool> = s.written.iter().filter(|w| w.0 == k.list).map(|w| w.1).collect();
        // Making it ours costs something, so that has to be needed for sure.
        if !writes.is_empty() && (s.shared.contains(&k.list) || !writes.contains(&true)) {
            continue;
        }
        let (mut each, mut fits) = (false, true);
        fixed(&k.index, &mut |n| match n {
            Some(n) if Some(n) == var => each = true,
            Some(n) => fits &= !s.assigned.contains(&n),
            None => fits = false,
        });
        if fits && (!each || k.uses > 1) {
            let with: Vec<i64> = k.inside.iter().filter(|i| Some(i.0) == var && REACH.contains(&i.1)).map(|i| i.1).collect();
            let reach = with.iter().min().zip(with.iter().max()).filter(|_| !each).map(|(a, b)| (*a, *b));
            out.push(Wish { list: k.list, index: Some(k.index.clone()), ours: !writes.is_empty(), each, direct: k.direct, reach });
        }
    }
    for (list, _) in &s.looked {
        let this = |w: &(List, bool)| w.0 == *list;
        if !s.altered.contains(list) && !s.written.iter().any(this) && kind(*list).is_some() {
            out.push(Wish { list: *list, index: None, ours: false, each: false, direct: true, reach: None });
        }
    }
    out
}

/// Each variable in a position, or nothing for what this doesn't follow.
fn fixed(i: &Ex, f: &mut dyn FnMut(Option<usize>)) {
    match i {
        Ex::Local(n) => f(Some(*n)),
        Ex::Whole(_) => {}
        Ex::WholeOp(_, a, b, _) => {
            fixed(a, f);
            fixed(b, f);
        }
        _ => f(None),
    }
}

impl Scan {
    fn key(&mut self, list: List, index: &Ex, maybe: bool) {
        match self.keys.iter_mut().find(|k| k.list == list && same_index(&k.index, index)) {
            Some(k) => k.uses += 1,
            None => self.keys.push(Key { list, index: index.clone(), uses: 1, direct: !maybe, inside: vec![] }),
        }
    }

    /// A position in a row of a list.
    fn inside(&mut self, list: List, row: &Ex, i: &Ex) {
        if let (Some(at), Some(k)) = (counted_from(i), self.keys.iter_mut().find(|k| k.list == list && same_index(&k.index, row))) {
            k.inside.push(at);
        }
    }

    fn look(&mut self, list: List) {
        match self.looked.iter_mut().find(|l| l.0 == list) {
            Some(l) => l.1 += 1,
            None => self.looked.push((list, 1)),
        }
    }

    /// A part of something, only to look at it or at a part of it.
    fn part(&mut self, e: &Ex, maybe: bool, counted: &dyn Fn(&Ex) -> bool) {
        match e {
            Ex::Local(_) | Ex::Field(_) => self.look(list_of(e).unwrap()),
            Ex::Index(x, i, _) => {
                self.ex(i, maybe, counted);
                if let Some(list) = list_of(x) {
                    self.key(list, i, maybe);
                }
                self.part(x, maybe, counted);
            }
            Ex::Member(x, _) => self.part(x, maybe, counted),
            _ => self.ex(e, maybe, counted),
        }
        self.row(e, maybe);
    }

    fn row(&mut self, e: &Ex, maybe: bool) {
        // What only sometimes happens may well be for positions that aren't there in all rounds.
        if maybe {
            return;
        }
        if let Ex::Index(x, i, _) = e {
            if let Ex::Index(list, row, _) = &**x {
                if let Some(list) = list_of(list) {
                    self.inside(list, row, i);
                }
            }
        }
    }

    fn ex(&mut self, e: &Ex, maybe: bool, counted: &dyn Fn(&Ex) -> bool) {
        match e {
            Ex::Local(_) | Ex::Field(_) => {
                if counted(e) {
                    self.shared.push(list_of(e).unwrap());
                    self.look(list_of(e).unwrap());
                }
            }
            Ex::Index(x, i, _) => {
                self.ex(i, maybe, counted);
                if let Some(list) = list_of(x) {
                    if counted(e) {
                        self.shared.push(list);
                        self.key(list, i, maybe);
                    }
                }
                self.part(x, maybe, counted);
                self.row(e, maybe);
            }
            Ex::Member(x, _) => self.part(x, maybe, counted),
            Ex::Builtin(Builtin::Length, args, _) => self.part(&args[0], maybe, counted),
            Ex::And(a, b) | Ex::Or(a, b) => {
                self.ex(a, maybe, counted);
                self.ex(b, true, counted);
            }
            Ex::Choose(c, a, b) => {
                self.ex(c, maybe, counted);
                self.ex(a, true, counted);
                self.ex(b, true, counted);
            }
            Ex::Else(a, b) => {
                self.ex(a, true, counted);
                self.ex(b, true, counted);
            }
            Ex::With(first, x) => {
                for (n, e) in first {
                    self.assigned.push(*n);
                    self.ex(e, maybe, counted);
                }
                self.ex(x, maybe, counted);
            }
            _ => e.parts(&mut |x| self.ex(x, maybe, counted)),
        }
    }

    fn place(&mut self, p: &Place, maybe: bool, taken: usize, counted: &dyn Fn(&Ex) -> bool) {
        let list = match p.root {
            Root::Local(n) => (false, n),
            Root::Field(n) => (true, n),
        };
        for (n, s) in p.path.iter().enumerate() {
            if let Step::Index(i, _) = s {
                self.ex(i, maybe, counted);
                if n == 0 && p.path.len() > 1 {
                    self.key(list, i, maybe);
                }
            }
        }
        if let ([Step::Index(row, _), Step::Index(i, _), ..], false) = (&p.path[..], maybe) {
            self.inside(list, row, i);
        }
        if p.path.len() < taken {
            self.altered.push(list);
        } else {
            self.written.push((list, !maybe));
        }
    }

    fn code(&mut self, code: &Code, maybe: bool, counted: &dyn Fn(&Ex) -> bool) {
        for s in code {
            match s {
                St::Create(n, e) => {
                    self.ex(e, maybe, counted);
                    self.assigned.push(*n);
                    self.altered.push((false, *n));
                }
                St::Set(p, e) => {
                    self.ex(e, maybe, counted);
                    if let (Root::Local(n), true) = (&p.root, p.path.is_empty()) {
                        self.assigned.push(*n);
                    }
                    // Another value for a whole item, or for a number in a list of numbers.
                    self.place(p, maybe, 2, counted);
                }
                // Growing can move a list, so one that is an item must not be held.
                St::Add(p, e) => {
                    self.ex(e, maybe, counted);
                    self.place(p, maybe, 2, counted);
                }
                St::Remove(p) => self.place(p, maybe, 3, counted),
                St::Rescue(slot, e, problem, code) => {
                    self.ex(e, true, counted);
                    for n in slot.iter().chain(problem) {
                        self.assigned.push(*n);
                        self.altered.push((false, *n));
                    }
                    self.code(code, true, counted);
                }
                St::If(arms, last) => {
                    for (n, (c, code)) in arms.iter().enumerate() {
                        self.ex(c, maybe || n > 0, counted);
                        self.code(code, true, counted);
                    }
                    self.code(last, true, counted);
                }
                St::Return(Some(e)) | St::Do(e) | St::Fail(e, ..) => self.ex(e, maybe, counted),
                St::Send(to, _, args, _) => {
                    self.ex(to, maybe, counted);
                    args.iter().for_each(|a| self.ex(a, maybe, counted));
                }
                St::Emit(_, args) => args.iter().for_each(|a| self.ex(a, maybe, counted)),
                St::Return(None) | St::Stop | St::Skip | St::Line(_) => {}
                _ => self.lost = true,
            }
        }
    }
}
