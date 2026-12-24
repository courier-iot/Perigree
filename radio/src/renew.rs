//! A new program over Wi-Fi or from a card, without a cable. radio/esp32/main/renew.c does the same
//! for the older chip, and explains it.
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use embedded_storage::{ReadStorage, nor_flash::NorFlash};
use esp_storage::FlashStorage;

const RECORDS: u32 = 0x9000;
const HALF_A: u32 = 0x1_0000;
const HALF: u32 = 0x19_0000;
/// How far the Perigree program is in its half.
pub const PROGRAM: u32 = include!("../program_at.txt") - HALF_A;
const PIECE: u32 = 4096;
const STARTS: usize = 3;
/// A new program has this long to be reachable, in seconds.
const PATIENCE: u32 = if cfg!(feature = "pretend") { 40 } else { 240 };
const FULL: u32 = u32::MAX;
/// The fifth of our words, when the record is one of ours. The chip's first program makes one itself,
/// and that has nothing to go back to.
const OURS: u32 = 0x5745_4E50;

/// Which half runs, the number of its record and which of the two that is, plus one.
static RUNNING: AtomicU32 = AtomicU32::new(HALF_A);
static NUMBER: AtomicU32 = AtomicU32::new(0);
static WHICH: AtomicU32 = AtomicU32::new(0);
/// Whether the program still has to say that it is well.
static UNSURE: AtomicU32 = AtomicU32::new(0);
/// When we first looked at the time.
static FIRST: AtomicU32 = AtomicU32::new(FULL);
/// What is being written: its size, how much of it is there, and the sum of that.
static SIZE: AtomicU32 = AtomicU32::new(0);
static AT: AtomicU32 = AtomicU32::new(0);
static SUM: AtomicU32 = AtomicU32::new(0);

fn flash() -> FlashStorage<'static> {
    // SAFETY: one task at a time uses it, and what is read and written has a place of its own.
    FlashStorage::new(unsafe { esp_hal::peripherals::FLASH::steal() })
}

fn half_of(number: u32) -> u32 {
    HALF_A + (number - 1) % 2 * HALF
}

/// The usual CRC-32, which goes on from an earlier one.
fn sum(before: u32, bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!before, |mut sum, b| {
        sum ^= *b as u32;
        for _ in 0..8 {
            sum = sum >> 1 ^ if sum & 1 == 1 { 0xEDB8_8320 } else { 0 };
        }
        sum
    })
}

/// The newest record that is right: which, and its eight words.
fn newest() -> Option<(u32, [u32; 8])> {
    let mut best: Option<(u32, [u32; 8])> = None;
    for i in 0..2 {
        let mut bytes = [0u8; 32];
        if ReadStorage::read(&mut flash(), RECORDS + i * 0x1000, &mut bytes).is_err() {
            continue;
        }
        let words: [u32; 8] = core::array::from_fn(|n| u32::from_le_bytes(core::array::from_fn(|k| bytes[n * 4 + k])));
        let right = words[0] != FULL && words[0] != 0 && words[7] == sum(FULL, &words[0].to_le_bytes());
        if right && best.is_none_or(|b| words[0] > b.1[0]) {
            best = Some((i, words));
        }
    }
    best
}

fn erase(which: u32) {
    let _ = NorFlash::erase(&mut flash(), RECORDS + which * 0x1000, RECORDS + (which + 1) * 0x1000);
}

fn mark(which: u32, n: usize) {
    let _ = NorFlash::write(&mut flash(), RECORDS + which * 0x1000 + 4 + n as u32 * 4, &[0; 4]);
}

fn go_back(which: u32) -> ! {
    erase(which);
    esp_hal::system::software_reset()
}

/// Before the program starts. Gives where its half begins.
pub fn begin() -> u32 {
    // The chip's own table says which part of the flash the code that runs now is from.
    // SAFETY: only looks at it.
    let page = unsafe { (0x600C_5000 as *const u32).read_volatile() } & 0xFF;
    let running = if page << 16 >= HALF_A + HALF { HALF_A + HALF } else { HALF_A };
    RUNNING.store(running, Relaxed);
    let mut now = newest();
    if let Some((which, words)) = now
        && half_of(words[0]) != running
    {
        // What the record leads to wasn't whole, so the chip took the other half by itself.
        erase(which);
        now = newest();
    }
    if let Some((which, words)) = now {
        NUMBER.store(words[0], Relaxed);
        WHICH.store(which + 1, Relaxed);
        if words[5] == OURS && words[1 + STARTS] != 0 {
            match (0..STARTS).find(|n| words[1 + n] != 0) {
                Some(n) => mark(which, n),
                None => go_back(which),
            }
            UNSURE.store(1, Relaxed);
        }
    }
    running
}

/// Now and then, with the time in seconds. That may have begun before this start of the chip.
pub fn look(seconds: u32) {
    if FIRST.load(Relaxed) == FULL {
        FIRST.store(seconds, Relaxed);
    }
    if seconds.wrapping_sub(FIRST.load(Relaxed)) > PATIENCE && UNSURE.load(Relaxed) == 1 {
        go_back(WHICH.load(Relaxed) - 1);
    }
}

/// The program works and can be reached.
pub extern "C" fn well() {
    if UNSURE.load(Relaxed) == 1 {
        UNSURE.store(0, Relaxed);
        mark(WHICH.load(Relaxed) - 1, STARTS);
    }
}

/// It grows with each new program, and is the old one again when the chip went back.
pub extern "C" fn number() -> u32 {
    NUMBER.load(Relaxed)
}

fn target() -> u32 {
    if RUNNING.load(Relaxed) == HALF_A { HALF_A + HALF } else { HALF_A }
}

/// Begin with a new one of this size, without the first 64 KB of a file. 1 if it fits.
pub extern "C" fn open(all: u32) -> i32 {
    SIZE.store(all, Relaxed);
    AT.store(0, Relaxed);
    SUM.store(0, Relaxed);
    (all > PROGRAM && all <= HALF) as i32
}

/// The next 4 KB, or less for the last. 1 if all is well, -1 if it isn't for this chip, 0 if the
/// flash didn't take it.
pub extern "C" fn put(p: *const u8, count: u32) -> i32 {
    // SAFETY: the program gives a real place and size.
    let bytes = unsafe { core::slice::from_raw_parts(p, count as usize) };
    let at = AT.load(Relaxed);
    if at % PIECE != 0 || count > PIECE || at + count > SIZE.load(Relaxed) {
        return 0;
    }
    if at == 0 && (count < 16 || bytes[0] != 0xE9 || bytes[12..14] != [5, 0]) {
        return -1;
    }
    if at == PROGRAM && !bytes.starts_with(b"PERI") {
        return -1;
    }
    let to = target() + at;
    let mut flash = flash();
    if NorFlash::erase(&mut flash, to, to + PIECE).is_err() || NorFlash::write(&mut flash, to, bytes).is_err() {
        return 0;
    }
    SUM.store(sum(SUM.load(Relaxed), bytes), Relaxed);
    AT.store(at + count, Relaxed);
    1
}

/// All of it is there. Look whether the flash has it right, and start from it the next time.
pub extern "C" fn done() -> i32 {
    let size = SIZE.load(Relaxed);
    if AT.load(Relaxed) != size {
        return 0;
    }
    let mut found = 0;
    let mut room = [0u8; 512];
    for from in (0..size).step_by(room.len()) {
        let part = &mut room[..(size - from).min(512) as usize];
        if ReadStorage::read(&mut flash(), target() + from, part).is_err() {
            return 0;
        }
        found = sum(found, part);
    }
    if found != SUM.load(Relaxed) {
        return 0;
    }
    let mut number = NUMBER.load(Relaxed) + 1;
    while half_of(number) != target() {
        number += 1;
    }
    let mut record = [0xFFu8; 32];
    record[..4].copy_from_slice(&number.to_le_bytes());
    record[20..24].copy_from_slice(&OURS.to_le_bytes());
    record[28..].copy_from_slice(&sum(FULL, &number.to_le_bytes()).to_le_bytes());
    let which = (WHICH.load(Relaxed) == 1) as u32;
    let place = RECORDS + which * 0x1000;
    (NorFlash::erase(&mut flash(), place, place + 0x1000).is_ok() && NorFlash::write(&mut flash(), place, &record).is_ok()) as i32
}

pub extern "C" fn restart() {
    esp_hal::system::software_reset()
}
