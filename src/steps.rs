//! What building and writing a program is doing right now, for whoever shows it: with
//! --steps, lines of a number from 0 to 100 and what comes next.

use std::sync::atomic::{AtomicU32, Ordering};

/// The last number and one more. 0 means that nobody asked.
static LAST: AtomicU32 = AtomicU32::new(0);

pub fn begin() {
    LAST.store(1, Ordering::Relaxed);
}

pub fn wanted() -> bool {
    LAST.load(Ordering::Relaxed) > 0
}

/// Say how far it is. It never goes back.
pub fn say(done: usize, words: &str) {
    if wanted() && LAST.fetch_max(done as u32 + 1, Ordering::Relaxed) <= done as u32 + 1 {
        println!("{done:3} {words}");
    }
}

/// Something to know in between, at the number where it is.
pub fn note(words: &str) {
    if wanted() {
        println!("{:3} {words}", LAST.load(Ordering::Relaxed) - 1);
    } else {
        println!("{words}");
    }
}

/// The same for one of many, when that makes the number larger.
pub fn part(from: usize, to: usize, n: usize, all: usize, words: impl FnOnce() -> String) {
    let done = from + (to - from) * n / all.max(1);
    if wanted() && LAST.load(Ordering::Relaxed) <= done as u32 {
        say(done, &words());
    }
}

/// Do something without saying its steps.
pub fn quietly<T>(what: impl FnOnce() -> T) -> T {
    let last = LAST.swap(0, Ordering::Relaxed);
    let result = what();
    LAST.store(last, Ordering::Relaxed);
    result
}
