//! 'perigree profile': runs a program just as it is, looks a thousand times a second where it is, and says which lines
//! that was. The program doesn't take part in this and isn't changed for it, so what is measured is the real one.
//! A second run counts what each line asks memory for. So far this is only for Linux.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use crate::core::Program;
use crate::error::{built_in, json_text, whose, Pos};
use crate::native::{self, Extras, Mark};
use std::collections::HashMap;
use std::path::Path;

pub struct How {
    /// Stop the program after so many seconds.
    pub seconds: Option<f64>,
    /// Run it this many times, and count the quickest.
    pub times: usize,
    /// Remember this for the next time.
    pub keep: bool,
    pub json: bool,
}

/// What a run was like.
#[derive(Default)]
struct Run {
    /// Seconds: from start to end, and working.
    whole: f64,
    work: f64,
    /// The most memory at once, in bytes.
    most: u64,
    /// How often it was at a place: the line, and what it was doing there.
    seen: HashMap<(Place, &'static str), u64>,
    waits: u64,
    /// Bytes and pieces that each line asked for.
    asked: HashMap<Place, (u64, u64)>,
    all_asked: bool,
    code: Option<i32>,
}

/// A line of the program, or none for what belongs to no line. The number of the file comes first.
type Place = (u32, u32);
const NOWHERE: Place = (0, 0);

/// What a part of the runtime does, in words.
fn doing(name: &str) -> &'static str {
    let is = |all: &[&str]| all.iter().any(|a| name.starts_with(a));
    if is(&["rt_alloc", "rt_free", "rt_more", "rt_map", "rt_room", "os_map", "os_unmap", "os_piece", "rt_drop"]) || name.ends_with("_free") || name.ends_with("_drop") {
        "getting and giving back memory"
    } else if is(&["rt_list_grow", "rt_copy", "raw_copy", "rt_list_copy", "rt_ours"]) || name.ends_with("_ours") || name.ends_with("_copy") || name.ends_with("_own") {
        "copying"
    } else if is(&["rt_put", "rt_take", "rt_make_room", "rt_text"]) || name.ends_with("_show") {
        "making text"
    } else if is(&["rt_find", "rt_key", "rt_table", "rt_hash"]) || name.ends_with("_put") || name.ends_with("_cut") {
        "looking things up in tables"
    } else if is(&["fd_", "forge", "quick"]) {
        "fields"
    } else if is(&["cv_", "ui_", "wk_"]) {
        "drawing"
    } else if is(&["os_", "rt_write", "rt_flush", "rt_file"]) {
        "the system"
    } else {
        "the runtime"
    }
}

/// Where the code of a program is, and which line each part of it is from.
struct Map {
    spots: Vec<Mark>,
    from: u64,
    to: u64,
}

impl Map {
    fn at(&self, pc: u64) -> Option<&Mark> {
        if !(self.from..self.to).contains(&pc) {
            return None;
        }
        let n = self.spots.partition_point(|s| self.from + s.at as u64 <= pc);
        n.checked_sub(1).map(|n| &self.spots[n])
    }

    /// The line of the program that this is for, given where it is and who called whom, and what it was doing.
    fn whose(&self, stack: &[u64]) -> (Place, &'static str) {
        let mut what = "";
        for (n, pc) in stack.iter().enumerate() {
            // A return address is behind the call.
            let Some(spot) = self.at(if n > 0 { pc - 1 } else { *pc }) else { continue };
            if spot.pos.line == 0 || built_in(spot.pos) {
                if what.is_empty() {
                    what = if spot.pos.line > 0 { "Perigree's library" } else { doing(&spot.name) };
                }
                continue;
            }
            return ((spot.pos.file, spot.pos.line), what);
        }
        (NOWHERE, what)
    }
}

/// Profile a program and say how it went. Gives the code to end with.
pub fn profile(program: &Program, file: &str, source: &str, extras: &Extras, how: &How) -> Result<u8, String> {
    if !cfg!(target_os = "linux") {
        return Err("profile only works on Linux so far\n\nTry: measure with clock.ticks() around the part that you wonder about".into());
    }
    let (bytes, spots) = native::build_mapped(program, Some((file, source)), extras);
    let map = Map { from: native::CODE_FROM, to: native::CODE_FROM + bytes.len() as u64, spots };
    let out = std::env::temp_dir().join(format!("perigree-profile-{}", std::process::id()));
    crate::save_program(&out, &bytes).map_err(|e| format!("I can't write the program: {e}"))?;
    let done = measured(&out, &map, how);
    let _ = std::fs::remove_file(&out);
    let run = done?;
    let kept = Path::new(file).with_extension("speed");
    let before = read_kept(&kept);
    let now = (run.work, run.most);
    if how.json {
        println!("{}", as_json(&run, file, before));
    } else {
        say(&run, file, source, before, &kept, how.keep);
    }
    if how.keep {
        std::fs::write(&kept, format!("perigree-speed 1\nwork {:.4}\nmemory {}\n", now.0, now.1)).map_err(|e| format!("I can't write {}: {e}", kept.display()))?;
        if !how.json {
            println!("\nkept in {}, to compare the next version with", kept.display());
        }
    }
    let slower = before.is_some_and(|b| is_slower(run.work, b.0));
    Ok(if run.code != Some(0) && how.seconds.is_none() { 3 } else { slower as u8 })
}

/// Small differences come from the computer, not from the program.
fn is_slower(now: f64, before: f64) -> bool {
    now > before * 1.15 && now > before + 0.02
}

fn read_kept(path: &Path) -> Option<(f64, u64)> {
    let all = std::fs::read_to_string(path).ok()?;
    let mut lines = all.strip_prefix("perigree-speed 1\n")?.lines();
    Some((lines.next()?.strip_prefix("work ")?.parse().ok()?, lines.next()?.strip_prefix("memory ")?.parse().ok()?))
}

fn size(bytes: u64) -> String {
    match bytes {
        0..10_000 => format!("{bytes} bytes"),
        10_000..10_000_000 => format!("{} KB", bytes / 1000),
        _ => format!("{} MB", bytes / 1_000_000),
    }
}

/// The lines that took most, with what they were doing most of the time.
fn busiest(run: &Run) -> Vec<(Place, u64, &'static str)> {
    let mut lines: HashMap<Place, (u64, HashMap<&'static str, u64>)> = HashMap::new();
    for ((place, what), n) in &run.seen {
        let one = lines.entry(*place).or_default();
        one.0 += n;
        *one.1.entry(what).or_default() += n;
    }
    let mut out: Vec<(Place, u64, &'static str)> = lines
        .into_iter()
        .map(|(place, (n, what))| {
            let (most, times) = what.into_iter().max_by_key(|w| (w.1, w.0)).unwrap();
            (place, n, if times * 2 > n { most } else { "" })
        })
        .collect();
    out.sort_by_key(|l| (std::cmp::Reverse(l.1), l.0));
    out
}

fn line_of(place: Place, file: &str, source: &str) -> String {
    if place == NOWHERE {
        return "      (starting, ending, and between lines)".into();
    }
    let (name, source) = whose(Pos { file: place.0, line: place.1, col: 1 }, file, source);
    let words: String = source.lines().nth(place.1 as usize - 1).unwrap_or("").trim().chars().take(64).collect();
    let name = if place.0 > 0 { format!("{} ", Path::new(&name).file_name().unwrap_or_default().to_string_lossy()) } else { String::new() };
    format!("{name}{:>5} | {words}", place.1)
}

fn say(run: &Run, file: &str, source: &str, before: Option<(f64, u64)>, kept: &Path, keep: bool) {
    println!("\n{file} ran for {:.2} seconds and worked for {:.2} of them. It had at most {} of memory at once.", run.whole, run.work, size(run.most));
    let all: u64 = run.seen.values().sum();
    if all < 20 {
        println!("\nThat was too quick to say which lines took the time. Give it more to do.");
    } else {
        println!("\n  time    line");
        for (place, n, what) in busiest(run).into_iter().take(12).filter(|l| l.1 * 200 >= all) {
            let what = if what.is_empty() { String::new() } else { format!("   ({what})") };
            println!("{:>5.1} %  {}{what}", n as f64 * 100.0 / all as f64, line_of(place, file, source));
        }
    }
    let total: u64 = run.asked.values().map(|a| a.0).sum();
    if total > 0 {
        let first = if run.all_asked { "" } else { ", as far as it was counted" };
        println!("\n  memory  line, of {} it asked for in all{first}", size(total));
        let mut asked: Vec<(&Place, &(u64, u64))> = run.asked.iter().collect();
        asked.sort_by_key(|a| (std::cmp::Reverse(a.1 .0), *a.0));
        for (place, (bytes, pieces)) in asked.into_iter().take(8).filter(|a| a.1 .0 * 100 >= total) {
            println!("{:>5.1} %  {}   ({pieces} pieces)", *bytes as f64 * 100.0 / total as f64, line_of(*place, file, source));
        }
    }
    let Some((work, most)) = before else {
        if !keep {
            println!("\nAdd --keep to compare the next version with this one.");
        }
        return;
    };
    let change = (run.work / work.max(0.0001) - 1.0) * 100.0;
    if is_slower(run.work, work) {
        println!("\nSLOWER than in {}: {:.2} seconds of work instead of {work:.2}, {change:.0} % more", kept.display(), run.work);
    } else if is_slower(work, run.work) {
        println!("\nfaster than in {}: {:.2} seconds of work instead of {work:.2}, {:.0} % less", kept.display(), run.work, -change);
    } else {
        println!("\nas fast as in {}: {work:.2} seconds of work then", kept.display());
    }
    if run.most > most + most / 4 + 1_000_000 {
        println!("MORE MEMORY than then: {} instead of {}", size(run.most), size(most));
    }
}

fn as_json(run: &Run, file: &str, before: Option<(f64, u64)>) -> String {
    let all: u64 = run.seen.values().sum::<u64>().max(1);
    let name = |p: Place| json_text(&whose(Pos { file: p.0, line: p.1, col: 1 }, file, "").0);
    let lines: Vec<String> = busiest(run)
        .iter()
        .take(40)
        .map(|(p, n, what)| format!("\n    {{\"file\": {}, \"line\": {}, \"share\": {:.4}, \"doing\": {}}}", name(*p), p.1, *n as f64 / all as f64, json_text(what)))
        .collect();
    let mut asked: Vec<(&Place, &(u64, u64))> = run.asked.iter().collect();
    asked.sort_by_key(|a| (std::cmp::Reverse(a.1 .0), *a.0));
    let asked: Vec<String> = asked.iter().take(40).map(|(p, (b, n))| format!("\n    {{\"file\": {}, \"line\": {}, \"bytes\": {b}, \"pieces\": {n}}}", name(**p), p.1)).collect();
    let before = before.map_or("null".into(), |b| format!("{{\"work\": {:.4}, \"memory\": {}, \"slower\": {}}}", b.0, b.1, is_slower(run.work, b.0)));
    format!(
        "{{\n  \"perigree\": {},\n  \"seconds\": {:.4},\n  \"work\": {:.4},\n  \"memory\": {},\n  \"waiting\": {:.4},\n  \"lines\": [{}\n  ],\n  \"asked\": [{}\n  ],\n  \"all_counted\": {},\n  \"before\": {before}\n}}",
        json_text(env!("CARGO_PKG_VERSION")),
        run.whole,
        run.work,
        run.most,
        run.waits as f64 / (all + run.waits) as f64,
        lines.join(","),
        asked.join(","),
        run.all_asked
    )
}

#[cfg(not(target_os = "linux"))]
fn measured(_: &Path, _: &Map, _: &How) -> Result<Run, String> {
    unreachable!("said before")
}

#[cfg(target_os = "linux")]
use linux::measured;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    #[repr(C)]
    struct Piece {
        base: *mut u8,
        len: usize,
    }

    extern "C" {
        fn ptrace(request: i64, pid: i32, addr: usize, data: usize) -> i64;
        fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut i64) -> i32;
        fn kill(pid: i32, signal: i32) -> i32;
        fn process_vm_readv(pid: i32, to: *const Piece, tos: u64, from: *const Piece, froms: u64, flags: u64) -> isize;
    }

    const TRACEME: i64 = 0;
    const POKE: i64 = 5;
    const GO_ON: i64 = 7;
    const GET_REGS: i64 = 0x4204;
    const SET_REGS: i64 = 0x4205;
    const ALL_KINDS: i32 = 0x4000_0000;
    const STOP: i32 = 19;
    const KILL: i32 = 9;
    const TRAP: i32 = 5;

    /// Which registers matter: where it is, its frame, its stack, and whether it is in a system call.
    #[cfg(target_arch = "x86_64")]
    const REGS: (usize, usize, usize) = (16, 4, 19);
    #[cfg(not(target_arch = "x86_64"))]
    const REGS: (usize, usize, usize) = (32, 29, 28);

    struct Child {
        pid: i32,
        ended: Option<i32>,
        usage: [i64; 18],
    }

    impl Child {
        /// Start a program and stop it at its first instruction, then watch it from outside.
        fn start(path: &Path, quiet: bool) -> Result<Child, String> {
            let mut c = Command::new(path);
            if quiet {
                c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            }
            // Safe: it only asks to be stopped once the program is loaded.
            unsafe {
                c.pre_exec(|| {
                    if ptrace(TRACEME, 0, 0, 0) < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
                });
            }
            let child = c.spawn().map_err(|e| format!("I can't watch a program here: {e}"))?;
            let mut me = Child { pid: child.id() as i32, ended: None, usage: [0; 18] };
            me.wait();
            Ok(me)
        }

        /// Wait until it stops or ends. Gives the signal.
        fn wait(&mut self) -> Option<i32> {
            let mut status = 0;
            let got = unsafe { wait4(self.pid, &mut status, ALL_KINDS, self.usage.as_mut_ptr()) };
            if got < 0 || status & 0x7F == 0 || (status & 0xFF) != 0x7F {
                self.ended = Some(if status & 0x7F == 0 { status >> 8 & 0xFF } else { -(status & 0x7F) });
                return None;
            }
            Some(status >> 8 & 0xFF)
        }

        fn go_on(&self, signal: i32) {
            unsafe { ptrace(GO_ON, self.pid, 0, signal as usize) };
        }

        fn regs(&self) -> [u64; 40] {
            let mut regs = [0u64; 40];
            let piece = Piece { base: regs.as_mut_ptr() as *mut u8, len: 320 };
            unsafe { ptrace(GET_REGS, self.pid, 1, &piece as *const Piece as usize) };
            regs
        }

        fn read(&self, at: u64, out: &mut [u64]) -> bool {
            let to = Piece { base: out.as_mut_ptr() as *mut u8, len: out.len() * 8 };
            let from = Piece { base: at as *mut u8, len: out.len() * 8 };
            unsafe { process_vm_readv(self.pid, &to, 1, &from, 1, 0) == to.len as isize }
        }

        /// Where it is, and who called whom.
        fn stack(&self, regs: &[u64; 40], map: &Map) -> Vec<u64> {
            let mut out = vec![regs[REGS.0]];
            let mut frame = regs[REGS.1];
            for _ in 0..64 {
                let mut two = [0; 2];
                if !frame.is_multiple_of(8) || !self.read(frame, &mut two) || !(map.from..map.to).contains(&two[1]) {
                    break;
                }
                out.push(two[1]);
                if two[0] <= frame {
                    break;
                }
                frame = two[0];
            }
            out
        }
    }

    /// Whether it waits inside the system rather than works: its state, as the system shows it.
    fn sleeps(pid: i32) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|s| s.rsplit_once(") ").map(|r| r.1.starts_with(['S', 'D']))).unwrap_or(false)
    }

    pub fn measured(path: &Path, map: &Map, how: &How) -> Result<Run, String> {
        let mut best = timed(path, map, how)?;
        for _ in 1..how.times {
            let run = timed(path, map, how)?;
            if run.work < best.work {
                best = run;
            }
        }
        // Programs that ask or wait for people shouldn't have to go through it twice.
        if cfg!(target_arch = "x86_64") && best.waits == 0 && best.whole < 60.0 && how.seconds.is_none() {
            counted(path, map, &mut best)?;
        }
        Ok(best)
    }

    fn timed(path: &Path, map: &Map, how: &How) -> Result<Run, String> {
        let mut run = Run { all_asked: true, ..Run::default() };
        let start = Instant::now();
        let mut child = Child::start(path, false)?;
        child.go_on(0);
        let mut asked = false;
        let mut waited = false;
        loop {
            if !asked {
                std::thread::sleep(Duration::from_micros(900));
                waited = sleeps(child.pid);
                unsafe { kill(child.pid, STOP) };
                asked = true;
            }
            let Some(signal) = child.wait() else { break };
            if signal != STOP {
                // One of its own.
                child.go_on(signal);
                continue;
            }
            asked = false;
            if waited {
                run.waits += 1;
            } else {
                let stack = child.stack(&child.regs(), map);
                *run.seen.entry(map.whose(&stack)).or_default() += 1;
            }
            child.go_on(0);
            if how.seconds.is_some_and(|s| start.elapsed().as_secs_f64() > s) {
                unsafe { kill(child.pid, KILL) };
                while child.wait().is_some() {
                    child.go_on(0);
                }
                break;
            }
        }
        run.whole = start.elapsed().as_secs_f64();
        let u = &child.usage;
        run.work = (u[0] + u[2]) as f64 + (u[1] + u[3]) as f64 / 1e6;
        run.most = u[4] as u64 * 1024;
        run.code = child.ended;
        Ok(run)
    }

    /// Run it again with a trap where it asks for memory, and write down who does.
    fn counted(path: &Path, map: &Map, run: &mut Run) -> Result<(), String> {
        let Some(at) = map.spots.iter().find(|s| s.name == "rt_alloc").map(|s| map.from + s.at as u64) else { return Ok(()) };
        let mut child = Child::start(path, true)?;
        let mut word = [0u64];
        if !child.read(at, &mut word) || word[0] & 0xFF != 0x55 {
            unsafe { kill(child.pid, KILL) };
            while child.wait().is_some() {}
            return Ok(());
        }
        let poke = |pid: i32, what: u64| unsafe { ptrace(POKE, pid, at as usize, what as usize) };
        poke(child.pid, word[0] & !0xFF | 0xCC);
        child.go_on(0);
        let start = Instant::now();
        while let Some(signal) = child.wait() {
            let mut regs = child.regs();
            if signal != TRAP || regs[REGS.0] != at + 1 {
                child.go_on(if signal == TRAP { 0 } else { signal });
                continue;
            }
            // [the return address, how much]
            let mut two = [0u64; 2];
            child.read(regs[REGS.2], &mut two);
            let mut stack = vec![at, two[0]];
            stack.extend(child.stack(&regs, map).into_iter().skip(1));
            let one = run.asked.entry(map.whose(&stack).0).or_default();
            one.0 += two[1];
            one.1 += 1;
            // Do what was under the trap: push the frame.
            regs[REGS.2] -= 8;
            let long = start.elapsed().as_secs_f64() > 5.0;
            unsafe {
                ptrace(POKE, child.pid, regs[REGS.2] as usize, regs[REGS.1] as usize);
                let piece = Piece { base: regs.as_mut_ptr() as *mut u8, len: 27 * 8 };
                ptrace(SET_REGS, child.pid, 1, &piece as *const Piece as usize);
            }
            if long {
                // Enough to know. What it still does isn't needed.
                run.all_asked = false;
                unsafe { kill(child.pid, KILL) };
                while child.wait().is_some() {}
                return Ok(());
            }
            child.go_on(0);
        }
        Ok(())
    }
}

/// What is measured has to be the program as it always is.
#[test]
fn measuring_changes_nothing() {
    for file in ["examples/primes.peri", "examples/word_count.peri", "examples/speed.peri", "examples/core.peri"] {
        let source = std::fs::read_to_string(file).unwrap();
        let (items, _) = crate::load::load(file, &source, false).map_err(|_| file).unwrap();
        let (one, two) = (crate::check::check(&items).map_err(|_| file).unwrap(), crate::check::check_lines(&items).map_err(|_| file).unwrap());
        let shown = Some((file, &*source));
        let plain = native::build(&one, native::System::here(), shown, &Extras::default());
        assert!(plain == native::build_mapped(&two, shown, &Extras::default()).0, "{file}");
    }
}
