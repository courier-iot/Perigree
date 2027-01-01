//! Runs tests. Nothing of them is real: files, time, dice and everything else that docks do is pretended here, so a test
//! gives the same each time, can't break anything, and can have the power cut in the middle.

use super::*;
use crate::check::{action_named, phone_result, DOCK_SIGNALS};
use crate::core::{Act, Test, Trial, Type};
use crate::error::Error;
use std::collections::{BTreeMap, BTreeSet};

/// How long one run of a test may go on before it counts as never ending.
const MOST_STEPS: u64 = 20_000_000;
/// How many orders or power cuts one test tries at most.
const MOST_WAYS: usize = 5_000;
/// Milliseconds since 1970 at the start of each test: the first moment of 2027.
const BEGIN: i64 = 1_798_761_600_000;

/// What can't be dealt with by an 'else', because it isn't the program's.
pub(super) fn loud(e: &Error) -> bool {
    matches!(e.kind, "cut" | "test" | "expect")
}

/// The world around a program that is tested.
#[derive(Default)]
pub(super) struct World {
    /// Billionths of a second since the start.
    time: i64,
    rings: Vec<(i64, Rc<str>)>,
    disk: BTreeMap<String, Vec<u8>>,
    folders: BTreeSet<String>,
    /// How many lines of a file were read.
    lines: HashMap<String, usize>,
    kept: HashMap<String, Rc<str>>,
    pins: HashMap<i64, bool>,
    gives: HashMap<Act, VecDeque<Result<Value, Rc<str>>>>,
    did: Vec<(Act, Vec<Value>)>,
    links: Vec<(usize, Handle, usize)>,
    pub(super) screen: String,
    expects: usize,
    steps: u64,
    /// Each signal from outside is its own sender, because those can come in any order.
    senders: usize,
    orders: Option<Orders>,
    /// Inside 'cut': what can go wrong at each change of the disk, how many there were, and when the power goes in this run.
    cutting: bool,
    changes: Vec<u8>,
    at: usize,
    cut: Option<(usize, u8)>,
    was_cut: bool,
    lost: String,
}

#[derive(Default)]
struct Orders {
    /// What was chosen each time, and from how many.
    path: Vec<(usize, usize)>,
    at: usize,
    came: Vec<String>,
}

pub struct Tries {
    pub seed: Option<u64>,
    pub count: Option<usize>,
    pub only: Option<String>,
}

/// How a test went.
pub struct Outcome {
    pub name: String,
    pub pos: Pos,
    /// Why it went wrong, and what to know about that.
    pub bad: Option<(Error, Vec<String>)>,
    pub note: String,
}

fn told<T>(pos: Pos, message: String, hint: &str) -> Res<T> {
    crate::error::kind("test", if hint.is_empty() { err(pos, message) } else { err_hint(pos, message, hint) })
}

fn act_of(d: Dock) -> Act {
    match d {
        Dock::ScreenShow => ("screen", "show"),
        Dock::ScreenWrite => ("screen", "write"),
        Dock::KeyboardAsk => ("keyboard", "ask"),
        Dock::ClockNow => ("clock", "now"),
        Dock::ClockLocal => ("clock", "local"),
        Dock::FilesFolder => ("files", "make_folder"),
        Dock::FilesMove => ("files", "move"),
        Dock::FilesExists => ("files", "exists"),
        Dock::FilesRead => ("files", "read"),
        Dock::FilesSave => ("files", "save"),
        Dock::FilesAppend => ("files", "append"),
        Dock::FilesRemove => ("files", "remove"),
        Dock::FilesList => ("files", "list"),
        Dock::DiceRoll => ("dice", "roll"),
        Dock::Phone(f, _) => action_named(f).unwrap_or(("forge", f)),
    }
}

fn tidy_path(p: &str) -> String {
    let p = p.trim_start_matches("./");
    if p.len() > 1 { p.trim_end_matches('/').into() } else { p.into() }
}

impl World {
    fn is_folder(&self, p: &str) -> bool {
        ["", ".", "/"].contains(&p) || self.folders.contains(p)
    }

    /// Whether something can be written there.
    fn has_place(&self, p: &str) -> bool {
        p.rsplit_once('/').is_none_or(|(folder, _)| self.is_folder(folder))
    }

    /// The disk is about to change. Says how, if the power goes now: 0 is before, others are ways to be halfway.
    fn change(&mut self, ways: u8, what: String) -> Option<u8> {
        if !self.cutting {
            return None;
        }
        if self.at == self.changes.len() {
            self.changes.push(ways);
        }
        self.at += 1;
        let how = self.cut.filter(|c| c.0 + 1 == self.at)?.1;
        self.lost = format!("the power went {} {what}", if how == 0 { "right before" } else { "in the middle of" });
        self.was_cut = true;
        Some(how)
    }
}

fn power<T>(pos: Pos) -> Res<T> {
    crate::error::kind("cut", err(pos, "the power is gone"))
}

impl<'p> Machine<'p> {
    fn w(&mut self) -> &mut World {
        self.world.as_mut().expect("only in tests")
    }

    /// Notice programs that never end.
    pub(super) fn step(&mut self, pos: Pos) -> Res<()> {
        let Some(w) = &mut self.world else { return Ok(()) };
        w.steps += 1;
        if w.steps > MOST_STEPS {
            return told(pos, "this goes on and on, so the test never ends".into(), "look for a loop, or for bodies that keep sending each other signals");
        }
        Ok(())
    }

    /// Who sends something now. 'usize::MAX' and below are senders outside.
    pub(super) fn sender(&mut self) -> usize {
        if self.current != usize::MAX {
            return self.current;
        }
        match &mut self.world {
            Some(w) => {
                w.senders += 1;
                usize::MAX - w.senders
            }
            None => usize::MAX,
        }
    }

    /// Which of the waiting signals comes now. From one body to another, they stay in order.
    pub(super) fn choose(&mut self, orbit: usize) -> usize {
        let queue = &self.orbits[orbit].queue;
        if self.world.as_ref().is_none_or(|w| w.orders.is_none()) {
            return 0;
        }
        let mut can: Vec<usize> = vec![];
        for (i, a) in queue.iter().enumerate() {
            // Its pledges come first, before anything else for a new body.
            if self.launching(a.0, a.1) {
                return i;
            }
            if !queue.iter().take(i).any(|b| (a.0, a.3) == (b.0, b.3)) {
                can.push(i);
            }
        }
        let o = self.world.as_mut().unwrap().orders.as_mut().unwrap();
        if can.len() == 1 {
            return can[0];
        }
        if o.at == o.path.len() {
            o.path.push((0, can.len()));
        }
        let pick = o.path[o.at].0;
        o.at += 1;
        can[pick.min(can.len() - 1)]
    }

    fn launching(&self, b: usize, h: usize) -> bool {
        self.program.bodies[self.bodies[b].kind].handlers[h].name.starts_with('(')
    }

    /// Remember what came, to show the order later.
    pub(super) fn came(&mut self, b: usize, h: usize, args: &[Value]) {
        if self.world.as_ref().is_none_or(|w| w.orders.is_none()) || self.launching(b, h) {
            return;
        }
        let body = &self.program.bodies[self.bodies[b].kind];
        let mut s = format!("{}.{}(", body.name, body.handlers[h].name);
        for (i, a) in args.iter().enumerate() {
            s += if i > 0 { ", " } else { "" };
            self.write(&mut s, a, true);
        }
        self.w().orders.as_mut().unwrap().came.push(s + ")");
    }

    pub(super) fn link_dock(&mut self, signal: usize, to: Handle, handler: usize) {
        self.w().links.push((signal, to, handler));
    }

    fn comes(&mut self, signal: usize, args: Vec<Value>, pos: Pos) -> Res<()> {
        let links = self.w().links.clone();
        let mut heard = false;
        for (_, to, h) in links.into_iter().filter(|l| l.0 == signal) {
            if self.alive(to) {
                heard = true;
                let from = self.sender();
                self.post(to, h, args.clone(), from);
            }
        }
        let (dock, name, _) = DOCK_SIGNALS[signal];
        if !heard && pos.line > 0 {
            return told(pos, format!("nobody listens to {dock}.{name} here"), &format!("link it first: link {dock}.{name} -> ..."));
        }
        Ok(())
    }

    /// Let time pass. What rings in between comes at its own moment.
    fn wait(&mut self, seconds: f64) -> Res<()> {
        if self.current == usize::MAX {
            self.deliver()?;
        }
        let end = self.w().time.saturating_add((seconds.clamp(0.0, 1e9) * 1e9) as i64);
        let rang = DOCK_SIGNALS.iter().position(|s| (s.0, s.1) == ("clock", "rang")).unwrap();
        loop {
            let w = self.w();
            let Some(n) = (0..w.rings.len()).filter(|n| w.rings[*n].0 <= end).min_by_key(|n| w.rings[*n].0) else { break };
            let (at, name) = w.rings.remove(n);
            w.time = w.time.max(at);
            self.comes(rang, vec![Value::Text(name)], Pos::default())?;
            self.step(Pos::default())?;
            // Inside an 'on', signals wait until it is done.
            if self.current == usize::MAX {
                self.deliver()?;
            }
        }
        self.w().time = end;
        Ok(())
    }

    pub(super) fn did(&self, act: Act, args: Option<&[Value]>) -> bool {
        self.world.as_ref().unwrap().did.iter().any(|(a, had)| {
            *a == act
                && args.is_none_or(|args| {
                    // The screen shows any kind of value, as text.
                    if act.0 == "screen" {
                        let words = |v: &Value| {
                            let mut s = String::new();
                            self.write(&mut s, v, false);
                            s
                        };
                        return words(&args[0]) == words(&had[0]);
                    }
                    args == &had[..]
                })
        })
    }

    /// A signal went straight to the screen.
    pub(super) fn showed(&mut self, d: Dock, v: &Value) {
        self.w().did.push((act_of(d), vec![v.clone()]));
    }

    pub(super) fn trial(&mut self, t: &'p Trial) -> Res<()> {
        match t {
            Trial::Expect(e, words, pos) => {
                self.deliver()?;
                self.w().expects += 1;
                if self.truth(e)? {
                    return Ok(());
                }
                let mut message = format!("this isn't so: {words}");
                if let Ex::Same(_, a, b) | Ex::WholeCmp(_, a, b) | Ex::RealCmp(_, a, b) = e {
                    let fixed = |e: &Ex| matches!(e, Ex::Whole(_) | Ex::Real(_) | Ex::Truth(_) | Ex::Text(_));
                    for (side, e) in [("left", a), ("right", b)] {
                        if !fixed(e) {
                            let v = self.ex(e)?;
                            message += &format!("\n  {side}: ");
                            self.write(&mut message, &v, true);
                        }
                    }
                }
                crate::error::kind("expect", err(*pos, message))
            }
            Trial::Gives(act, all) => {
                let all = self.all(all)?.into_iter().map(Ok).collect();
                self.w().gives.insert(*act, all);
                Ok(())
            }
            Trial::Fails(act, why) => {
                let why = text(self.ex(why)?);
                self.w().gives.insert(*act, VecDeque::from([Err(why)]));
                Ok(())
            }
            Trial::Comes(signal, args, pos) => {
                let args = self.all(args)?;
                self.comes(*signal, args, *pos)
            }
            Trial::Cut(from, to, code) => {
                let (orbits, before) = (self.orbits.len(), (self.current, self.orbit));
                self.w().cutting = true;
                let done = self.orbit(*from, *to, code);
                self.w().cutting = false;
                match done {
                    Err(e) if e.kind != "cut" => return Err(e),
                    _ => {}
                }
                // Whether the power went or not: what ran is over, and only the disk stays.
                self.orbits.truncate(orbits);
                (self.current, self.orbit) = before;
                self.orbits.iter_mut().for_each(|o| o.queue.clear());
                self.bodies.iter_mut().for_each(|b| b.serial = 0);
                let w = self.w();
                w.links.clear();
                w.rings.clear();
                w.lines.clear();
                w.pins.clear();
                Ok(())
            }
        }
    }

    /// Do what a dock would do, without touching anything.
    pub(super) fn pretend(&mut self, d: Dock, args: Vec<Value>, pos: Pos) -> Res<Value> {
        let act = act_of(d);
        if act.0 == "forge" || matches!(d, Dock::Phone("fd_map" | "fd_save" | "fd_append", _)) {
            return told(pos, "tests can't work with fields yet".into(), "put what this test is about in a function that uses lists or numbers");
        }
        let w = self.world.as_mut().expect("only in tests");
        // Those are slower than other steps.
        w.steps += 50;
        w.did.push((act, args.clone()));
        if let Some(all) = w.gives.get_mut(&act) {
            let one = if all.len() > 1 { all.pop_front().unwrap() } else { all[0].clone() };
            return one.or_else(|why| err(pos, &*why));
        }
        let word = |n: usize| -> String { args.get(n).map_or(String::new(), |v| if let Value::Text(t) = v { t.to_string() } else { String::new() }) };
        let number = |n: usize| -> i64 { if let Some(Value::Whole(n)) = args.get(n) { *n } else { 0 } };
        let share = |n: usize| -> f64 { if let Some(Value::Real(n)) = args.get(n) { *n } else { 0.0 } };
        let t = |s: String| Ok(Value::Text(s.into()));
        match act {
            ("screen", how) => {
                self.print(&args[0], how == "show");
                Ok(Value::Nothing)
            }
            ("keyboard", _) => told(pos, "nobody types an answer in this test".into(), "add before it: pretend keyboard.ask gives \"yes\""),
            ("clock", "now" | "local") => Ok(Value::Whole(BEGIN + w.time / 1_000_000)),
            ("clock", "ticks") => Ok(Value::Whole(w.time + 1)),
            ("clock", "wait") => self.wait(share(0)).map(|_| Value::Nothing),
            ("clock", "ring" | "forget") => {
                let Value::Text(name) = args[0].clone() else { unreachable!() };
                w.rings.retain(|r| r.1 != name);
                if act.1 == "ring" {
                    w.rings.push((w.time.saturating_add((share(1).clamp(0.0, 1e9) * 1e9) as i64), name));
                }
                Ok(Value::Nothing)
            }
            ("dice", "roll") if number(0) > number(1) => bad_roll(pos),
            ("dice", "roll") => Ok(Value::Whole(self.roll(number(0), number(1)))),
            ("dice", "share") => Ok(Value::Real((self.next_number() >> 10) as f64 / 9007199254740992.0)),
            ("dice", "place") => Ok(Value::Whole(self.dice_place())),
            ("dice", "seed") => {
                self.dice = if number(0) == 0 { 2862933555777941757 } else { number(0) };
                Ok(Value::Nothing)
            }
            ("pins", "turn") => {
                w.pins.insert(number(0), args[1] == Value::Truth(true));
                Ok(Value::Nothing)
            }
            ("pins", "read") => Ok(Value::Truth(w.pins.get(&number(0)).copied().unwrap_or(false))),
            ("vault", "lock") => t(format!("locked|{}|{}", word(1), word(0))),
            ("vault", "unlock") => match word(0).strip_prefix(&format!("locked|{}|", word(1))) {
                Some(inside) => t(inside.into()),
                None => err(pos, "the password is wrong, or this was changed"),
            },
            ("vault", "keep") => {
                w.kept.insert(word(0), word(1).into());
                Ok(Value::Truth(true))
            }
            ("vault", "kept") => t(w.kept.get(&word(0)).map_or(String::new(), |t| t.to_string())),
            ("vault", "drop") => {
                w.kept.remove(&word(0));
                Ok(Value::Nothing)
            }
            ("files", what) => {
                let path = tidy_path(&word(0));
                let bad = |deed: &str, why: &str| err(pos, format!("\"{path}\" can't be {deed}: {why}"));
                match what {
                    "exists" => Ok(Value::Truth(w.is_folder(&path) || w.disk.contains_key(&path))),
                    "size" => Ok(Value::Whole(w.disk.get(&path).map_or(-1, |b| b.len() as i64))),
                    "full" => t(path),
                    "room" => Ok(Value::Whole(1 << 40)),
                    "allow" => Ok(Value::Nothing),
                    "read" | "more" | "line" => {
                        if w.is_folder(&path) {
                            return bad("read", "it is a folder");
                        }
                        let Some(bytes) = w.disk.get(&path) else { return bad("read", "it doesn't exist") };
                        if what == "read" {
                            return match std::str::from_utf8(bytes) {
                                Ok(s) => t(s.into()),
                                Err(_) => bad("read", "it isn't text"),
                            };
                        }
                        let ends = bytes.ends_with(b"\n") as usize;
                        let all: Vec<&[u8]> = if bytes.is_empty() { vec![] } else { bytes[..bytes.len() - ends].split(|b| *b == b'\n').collect() };
                        let at = w.lines.entry(path.clone()).or_default();
                        if *at >= all.len() {
                            *at = 0;
                            return if what == "more" { Ok(Value::Truth(false)) } else { bad("read", "it has no more lines") };
                        }
                        if what == "more" {
                            return Ok(Value::Truth(true));
                        }
                        *at += 1;
                        match std::str::from_utf8(all[*at - 1]) {
                            Ok(s) => t(s.trim_end_matches('\r').into()),
                            Err(_) => bad("read", "it isn't text"),
                        }
                    }
                    "close" => {
                        w.lines.remove(&path);
                        Ok(Value::Nothing)
                    }
                    "save" | "append" => {
                        if w.is_folder(&path) {
                            return bad("saved", "it is a folder");
                        }
                        if !w.has_place(&path) {
                            return bad("saved", "it doesn't exist");
                        }
                        let new = word(1).into_bytes();
                        let save = what == "save";
                        let long = !new.is_empty();
                        let ways = 1 + save as u8 + 2 * long as u8;
                        let how = w.change(ways, format!("files.{what}(\"{path}\", ...)"));
                        let part = match how {
                            Some(0) => return power(pos),
                            Some(1) if save => 0,
                            Some(n) if n + 1 == ways => new.len() - 1,
                            Some(_) => new.len() / 2,
                            None => new.len(),
                        };
                        let file = w.disk.entry(path).or_default();
                        if save {
                            file.clear();
                        }
                        file.extend(&new[..part]);
                        if how.is_some() { power(pos) } else { Ok(Value::Nothing) }
                    }
                    "remove" | "make_folder" | "move" => {
                        let to = tidy_path(&word(1));
                        let file = w.disk.contains_key(&path);
                        let folder = w.is_folder(&path);
                        let inside = format!("{path}/");
                        match what {
                            "make_folder" if file || folder => return bad("made", "it exists already"),
                            "make_folder" if !w.has_place(&path) => return bad("made", "it doesn't exist"),
                            "make_folder" => {}
                            _ if !file && !folder => return bad(if what == "move" { "moved" } else { "removed" }, "it doesn't exist"),
                            "remove" if folder && w.disk.keys().chain(&w.folders).any(|k| k.starts_with(&inside)) => return bad("removed", "the folder isn't empty"),
                            "move" if !w.has_place(&to) => return bad("moved", "it doesn't exist"),
                            _ => {}
                        }
                        let shown = if what == "move" { format!("\"{path}\", \"{to}\"") } else { format!("\"{path}\"") };
                        if w.change(1, format!("files.{what}({shown})")).is_some() {
                            return power(pos);
                        }
                        match what {
                            "make_folder" => {
                                w.folders.insert(path);
                            }
                            "remove" => {
                                w.disk.remove(&path);
                                w.folders.remove(&path);
                            }
                            _ if file => {
                                let had = w.disk.remove(&path).unwrap();
                                w.disk.insert(to, had);
                            }
                            _ => {
                                let new = |k: &String| if *k == path { to.clone() } else { k.strip_prefix(&inside).map_or(k.clone(), |r| format!("{to}/{r}")) };
                                w.disk = std::mem::take(&mut w.disk).into_iter().map(|(k, v)| (new(&k), v)).collect();
                                w.folders = w.folders.iter().map(new).collect();
                            }
                        }
                        Ok(Value::Nothing)
                    }
                    "list" => {
                        if !w.is_folder(&path) {
                            return bad("listed", if w.disk.contains_key(&path) { "it isn't in a folder, or isn't one" } else { "it doesn't exist" });
                        }
                        let inside = if ["", "."].contains(&&*path) { String::new() } else { format!("{}/", path.trim_end_matches('/')) };
                        let names: BTreeSet<&str> = w.disk.keys().chain(&w.folders).filter_map(|k| k.strip_prefix(&inside)).filter(|k| !k.contains('/')).collect();
                        Ok(Value::List(Rc::new(names.into_iter().map(|n| Value::Text(n.into())).collect())))
                    }
                    _ => self.unknown(d, act, pos),
                }
            }
            _ => self.unknown(d, act, pos),
        }
    }

    fn unknown(&self, d: Dock, act: Act, pos: Pos) -> Res<Value> {
        let Dock::Phone(f, _) = d else { unreachable!("each has its own") };
        if phone_result(f) == Type::Nothing {
            return Ok(Value::Nothing);
        }
        let name = format!("{}.{}", act.0, act.1);
        told(pos, format!("this test doesn't say what {name} gives"), &format!("add before it: pretend {name} gives ..."))
    }

    pub(super) fn gone_dark(&self) -> bool {
        self.world.as_ref().is_some_and(|w| !w.cutting && w.at > 0)
    }
}

// ---- made-up values ----

struct Maker<'p> {
    program: &'p Program,
    at: u64,
}

impl Maker<'_> {
    fn next(&mut self, below: u64) -> u64 {
        self.at = self.at.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut n = self.at;
        n = (n ^ (n >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        n = (n ^ (n >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (n ^ (n >> 31)) % below
    }

    /// Something of this type. Early tries are small.
    fn make(&mut self, t: &Type, size: u64) -> Value {
        match t {
            Type::Whole => Value::Whole(match self.next(40) {
                0 => [i64::MAX, i64::MIN, 1 << 31, 1 << 53, -(1 << 31)][self.next(5) as usize],
                1..=8 => [0, 1, -1, 2, 10, 100, 255, 256][self.next(8) as usize],
                _ => self.next(size * 2 + 1) as i64 - size as i64,
            }),
            Type::Real => Value::Real(match self.next(8) {
                0 => [0.0, 1.0, -1.0, 0.5, 0.1, 1e9, -1e9, 0.000001][self.next(8) as usize],
                _ => (self.next(size * 2000 + 1) as f64 - size as f64 * 1000.0) / 1000.0,
            }),
            Type::Truth => Value::Truth(self.next(2) == 1),
            Type::Text => {
                let long = self.next(size.min(40) + 1);
                let odd = [' ', '\n', '"', '\\', '{', '}', ',', '.', '-', '0', '9', 'A', 'Z', 'é', 'ß', '漢', '🚀', '\t', '/', ':'];
                let s: String = (0..long)
                    .map(|_| if self.next(3) == 0 { odd[self.next(odd.len() as u64) as usize] } else { (b'a' + self.next(26) as u8) as char })
                    .collect();
                Value::Text(s.into())
            }
            Type::List(i) => {
                let long = self.next(size.min(30) + 1);
                Value::List(Rc::new((0..long).map(|_| self.make(i, size / 2 + 1)).collect()))
            }
            Type::Table(k, v) => {
                let mut table = Table::default();
                for _ in 0..self.next(size.min(20) + 1) {
                    let key = self.make(k, size / 2 + 1);
                    table.put(key, self.make(v, size / 2 + 1));
                }
                Value::Table(Rc::new(table))
            }
            Type::Shape(n) => {
                let p = self.program;
                Value::Shape(*n, Rc::new(p.shapes[*n].fields.iter().map(|f| self.make(&f.1, size / 2 + 1)).collect()))
            }
            _ => unreachable!("checked: can be made up"),
        }
    }
}

/// Simpler values that may go wrong in the same way, the simplest first.
fn simpler(v: &Value) -> Vec<Value> {
    fn fewer<T: Clone>(all: &[T]) -> Vec<Vec<T>> {
        let n = all.len();
        if n == 0 {
            return vec![];
        }
        let mut out = vec![vec![], all[..n / 2].to_vec(), all[n / 2..].to_vec()];
        out.extend((0..n.min(60)).map(|i| [&all[..i], &all[i + 1..]].concat()));
        out.retain(|o| o.len() < n);
        out
    }
    let whole = |n: i64| -> Vec<i64> {
        let mut out = vec![0, n / 2, n - n.signum()];
        if n < 0 {
            out.insert(1, n.checked_neg().unwrap_or(i64::MAX));
        }
        out.retain(|o| *o != n && (o.unsigned_abs() < n.unsigned_abs() || n < 0 && *o > 0));
        out
    };
    match v {
        Value::Whole(n) => whole(*n).into_iter().map(Value::Whole).collect(),
        Value::Real(n) => {
            let mut out = vec![0.0, n.trunc(), (n / 2.0).trunc(), n - n.signum(), (n * 10.0).trunc() / 10.0];
            out.retain(|o| o.abs() < n.abs());
            out.into_iter().map(Value::Real).collect()
        }
        Value::Truth(true) => vec![Value::Truth(false)],
        Value::Text(t) => {
            let all: Vec<char> = t.chars().collect();
            let mut out = fewer(&all);
            for (i, c) in all.iter().enumerate().take(40) {
                if *c != 'a' {
                    let mut one = all.clone();
                    one[i] = 'a';
                    out.push(one);
                }
            }
            out.into_iter().map(|o| Value::Text(o.into_iter().collect::<String>().into())).collect()
        }
        Value::List(l) => {
            let mut out: Vec<Value> = fewer(l).into_iter().map(|o| Value::List(Rc::new(o))).collect();
            for (i, x) in l.iter().enumerate().take(40) {
                for y in simpler(x) {
                    let mut one = l.to_vec();
                    one[i] = y;
                    out.push(Value::List(Rc::new(one)));
                }
            }
            out
        }
        Value::Table(t) => {
            let table = |items: Vec<(Value, Value)>| {
                let mut out = Table::default();
                items.into_iter().for_each(|(k, v)| out.put(k, v));
                Value::Table(Rc::new(out))
            };
            let mut out: Vec<Value> = fewer(&t.items).into_iter().map(table).collect();
            for (i, (_, x)) in t.items.iter().enumerate().take(20) {
                for y in simpler(x) {
                    let mut one = t.items.clone();
                    one[i].1 = y;
                    out.push(table(one));
                }
            }
            out
        }
        Value::Shape(id, l) => {
            let mut out = vec![];
            for (i, x) in l.iter().enumerate() {
                for y in simpler(x) {
                    let mut one = l.to_vec();
                    one[i] = y;
                    out.push(Value::Shape(*id, Rc::new(one)));
                }
            }
            out
        }
        _ => vec![],
    }
}

// ---- running them ----

struct Bad {
    error: Error,
    /// What else to know: when the power went, or in what order signals came, and what was on the screen.
    more: Vec<String>,
}

fn once(program: &Program, test: &Test, args: Vec<Value>, world: World) -> (Res<()>, World) {
    let marker = 0u8;
    let mut m = Machine::new(program, &marker as *const u8 as usize);
    // The same dice each time.
    m.dice = 2862933555777941757;
    m.world = Some(Box::new(world));
    m.stack = args;
    let done = m.enter(&test.code, 0, test.pos).and_then(|_| m.deliver());
    (done, *m.world.take().unwrap())
}

fn bad(mut error: Box<Error>, test: &Test, w: &World) -> Bad {
    if error.pos.line == 0 {
        error.pos = test.pos;
    }
    let mut more = vec![];
    if w.was_cut {
        more.push(w.lost.clone());
    }
    if let Some(o) = &w.orders {
        if !o.came.is_empty() {
            let n = o.came.len();
            let shown = o.came.iter().take(12).cloned().collect::<Vec<_>>().join(", then ");
            more.push(format!("in this order: {shown}{}", if n > 12 { ", ..." } else { "" }));
        }
    }
    if !w.screen.is_empty() {
        let lines: Vec<&str> = w.screen.lines().collect();
        let from = lines.len().saturating_sub(5);
        more.push(format!("on the screen: {}", lines[from..].join("\n                ")));
    }
    Bad { error: *error.or_kind("running"), more }
}

/// Run a test with these values, in every order or with every power cut if it wants that. Gives how many ways there
/// were, whether those were all, and how often something was expected.
fn every_way(program: &Program, test: &Test, args: &[Value]) -> Result<(usize, bool, usize), Bad> {
    let mut ways = 0;
    let mut path = vec![];
    loop {
        let world = World { orders: test.orders.then(|| Orders { path, ..Orders::default() }), ..World::default() };
        let (done, w) = once(program, test, args.to_vec(), world);
        ways += 1;
        if let Err(e) = done {
            return Err(bad(e, test, &w));
        }
        let expects = w.expects;
        if let Some(o) = w.orders {
            path = o.path;
            // The next order: the last choice that has another one left.
            while let Some((pick, of)) = path.pop() {
                if pick + 1 < of {
                    path.push((pick + 1, of));
                    break;
                }
            }
            if path.is_empty() || ways >= MOST_WAYS {
                return Ok((ways, path.is_empty(), expects));
            }
            continue;
        }
        for (n, kinds) in w.changes.iter().enumerate() {
            for how in 0..*kinds {
                if ways >= MOST_WAYS {
                    return Ok((ways, false, expects));
                }
                let world = World { cut: Some((n, how)), ..World::default() };
                let (done, w) = once(program, test, args.to_vec(), world);
                ways += 1;
                if let Err(e) = done {
                    return Err(bad(e, test, &w));
                }
            }
        }
        return Ok((ways, true, expects));
    }
}

fn one(program: &Program, test: &Test, how: &Tries) -> Outcome {
    let mut out = Outcome { name: test.name.clone(), pos: test.pos, bad: None, note: String::new() };
    let cuts = crate::inline::any_step(&test.code.code, &|s| matches!(s, St::Trial(t) if matches!(**t, Trial::Cut(..))));
    let ways = |n: usize, all: bool| {
        let n = if all { format!("all {n}") } else { format!("the first {n}") };
        if test.orders { format!("{n} orders") } else { format!("{n} power cuts") }
    };
    if test.code.params.is_empty() {
        match every_way(program, test, &[]) {
            Ok((n, all, _)) if test.orders => out.note = ways(n, all),
            Ok((n, all, _)) if cuts => out.note = ways(n - 1, all),
            Ok(_) => {}
            Err(b) => out.bad = Some((b.error, b.more)),
        }
        return out;
    }
    // The name decides what is made up, so that a test does the same each time.
    let seed = how.seed.unwrap_or_else(|| test.name.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) % 1_000_000);
    let mut maker = Maker { program, at: seed };
    let count = how.count.unwrap_or(if cuts || test.orders { 30 } else { 300 });
    let mut expects = 0;
    for n in 0..count {
        let size = 1 + n as u64 * 100 / count as u64;
        let mut args: Vec<Value> = test.code.params.iter().map(|t| maker.make(t, size)).collect();
        let mut found = match every_way(program, test, &args) {
            Ok((_, _, e)) => {
                expects += e;
                continue;
            }
            Err(b) => b,
        };
        // Look for something simpler that goes wrong at the same place.
        let place = (found.error.kind, found.error.pos);
        let mut room = 3000;
        'again: loop {
            for i in 0..args.len() {
                for s in simpler(&args[i]) {
                    room -= 1;
                    if room == 0 {
                        break 'again;
                    }
                    let mut try_ = args.clone();
                    try_[i] = s;
                    if let Err(b) = every_way(program, test, &try_) {
                        if (b.error.kind, b.error.pos) == place {
                            (args, found) = (try_, b);
                            continue 'again;
                        }
                    }
                }
            }
            break;
        }
        let m = Machine::new(program, 0);
        let mut shown = String::from("with ");
        for (i, a) in args.iter().enumerate() {
            shown += &format!("{}{} = ", if i > 0 { ", " } else { "" }, test.code.slots[i].0);
            m.write(&mut shown, a, true);
        }
        let mut more = vec![shown];
        more.append(&mut found.more);
        more.push(format!("found at try {} of {count}, seed {seed}", n + 1));
        out.bad = Some((found.error, more));
        return out;
    }
    if expects == 0 {
        let e = err_hint::<()>(test.pos, format!("none of the {count} tries got to an 'expect', so this says nothing"), "see whether it returns too early");
        out.bad = Some((*e.unwrap_err().or_kind("test"), vec![]));
    }
    out.note = format!("{count} made-up tries");
    out
}

/// Run all tests of a program, except those that play a recording.
pub fn all(program: &Program, how: &Tries, each: &mut dyn FnMut(&Test) -> Option<Outcome>) -> Vec<Outcome> {
    let wanted = |t: &&Test| how.only.as_ref().is_none_or(|w| t.name.to_lowercase().contains(&w.to_lowercase()));
    program.tests.iter().filter(wanted).map(|t| each(t).unwrap_or_else(|| one(program, t, how))).collect()
}
