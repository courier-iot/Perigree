//! The fourth form of machine code: for the older ESP32, whose Xtensa processor has a
//! language of its own. riscv.rs writes the program first, for a chip with 32 registers.
//! This turns each of those instructions into ones for the ESP32, which shows 16.
//!
//! a0 is the way back and a1 the stack, as the chip's makers do it. The most used registers
//! have one of their own here. The others live in memory, right before the real registers, at
//! a15. Both a14, the frame, and a15 point lower than riscv.rs thinks, because this chip can
//! only reach what is above an address.

use crate::asm::{Asm, Goal};
use crate::riscv::MIDDLE;
use std::collections::{HashMap, HashSet};

/// The memory for code, and that for the rest.
pub const CODE: usize = 0x40080000;
pub const CODE_END: usize = 0x400A0000;
pub const DATA: usize = 0x3FFB0000;
pub const DATA_END: i32 = 0x3FFE0000;
/// The stack doesn't get below this.
pub const STACK_END: i32 = DATA_END - 0x8000;

/// The same for a program with Wi-Fi: its code stays in the flash, where the chip sees it at
/// CODE. See radio/esp32/main/main.c, which has the same numbers.
pub const AIR_CODE: usize = 0x40300010;
/// Big numbers are at most 256 KB before what needs them.
const AIR_CODE_END: usize = AIR_CODE + (256 << 10);
pub const AIR_PAGES: usize = 16;
pub const AIR: usize = 0x3FFE4400;
pub const AIR_END: i32 = 0x40000000;
pub const AIR_STACK: i32 = 0x3FFD8000;
/// Above this FreeRTOS keeps what it knows about the task.
pub const AIR_STACK_END: i32 = 0x3FFDFC00;

/// How much memory is before the globals: registers in memory, real registers, and more.
pub const BEFORE: usize = 512;

/// How much lower a15 and a14 are than registers gp and fp.
const GP_LOWER: i32 = MIDDLE + BEFORE as i32;
const FP_LOWER: i32 = 512;

// Registers of riscv.rs that are special here.
const ZERO: u32 = 0;
const RA: u32 = 1;
const SP: u32 = 2;
const GP: u32 = 3;
const FP: u32 = 8;

// Spare ones for a moment, and where the globals are.
const S0: u32 = 8;
const S1: u32 = 9;
const X_FP: u32 = 14;
const X_GP: u32 = 15;

/// Things that riscv.rs asks for in a way that no real RISC-V chip knows.
pub const ORDER: u32 = 0x0B;
pub const BEGIN: u32 = 0;
pub const FAULT: u32 = 1;
pub const REST: u32 = 2;
/// Call something written elsewhere, whose place is in register t2.
pub const DOOR: u32 = 3;
/// From here on: a function in the ROM.
pub const ROM: u32 = 16;

/// __adddf3, __divdf3, __divdi3, __eqdf2, __fixdfdi, __floatdidf, __gedf2, __gtdf2, __ledf2,
/// __ltdf2, __moddi3, __muldf3, __subdf3: as in Rom of riscv.rs, but this chip's places.
fn rom(theirs: u32) -> u32 {
    match theirs {
        0x4000076C => 0x40002590,
        0x400007B0 => 0x40002954,
        0x400007B4 => 0x4000CA84,
        0x400007C4 => 0x400636A8,
        0x400007D8 => 0x40002AC4,
        0x400007F4 => 0x4000C988,
        0x40000818 => 0x40063768,
        0x40000820 => 0x400636DC,
        0x40000828 => 0x40063704,
        0x40000834 => 0x40063790,
        0x4000083C => 0x4000CD4C,
        0x40000848 => 0x4006358C,
        0x40000894 => 0x400026E4,
        _ => unreachable!("ROM function {theirs:#x}"),
    }
}

/// Where a register is: one of this chip's, or a place in memory from a15.
#[derive(Clone, Copy, PartialEq)]
enum Home {
    Reg(u32),
    Memory(u32),
}

fn home(reg: u32) -> Home {
    match reg {
        RA => Home::Reg(0),
        SP => Home::Reg(1),
        10..=15 => Home::Reg(reg - 8), // a2 to a7
        5..=7 => Home::Reg(reg + 5),   // a10 to a12
        28 => Home::Reg(13),
        FP => Home::Reg(X_FP),
        GP => Home::Reg(X_GP),
        9 => Home::Memory(0),
        18..=27 => Home::Memory((reg - 17) * 4),
        29..=31 => Home::Memory((reg - 18) * 4),
        _ => unreachable!("register {reg}"),
    }
}

/// A number that needs four bytes of its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Big {
    Number(u32),
    Label(usize),
    Data(usize),
    Global(usize),
}

enum Item {
    Code(Vec<u8>),
    /// Load a big number.
    Big(u32, usize),
    /// Condition as RISC-V numbers them, two registers (the second may be missing: zero), and
    /// where to, in the bytes of riscv.rs.
    Branch(u32, u32, Option<u32>, usize),
    Jump(usize),
    Call(usize),
    /// Here something may be called from elsewhere, which needs a multiple of four.
    Even,
}

struct Writer {
    items: Vec<Item>,
    big: Vec<Big>,
    known: HashMap<Big, usize>,
}

impl Writer {
    fn bytes(&mut self, b: &[u8]) {
        if let Some(Item::Code(c)) = self.items.last_mut() {
            return c.extend(b);
        }
        self.items.push(Item::Code(b.to_vec()));
    }
    fn long(&mut self, i: u32) {
        self.bytes(&i.to_le_bytes()[..3]);
    }
    fn short(&mut self, i: u32) {
        self.bytes(&i.to_le_bytes()[..2]);
    }
    /// An instruction with three registers.
    fn regs(&mut self, code: u32, r: u32, s: u32, t: u32) {
        self.long(code << 16 | r << 12 | s << 8 | t << 4);
    }
    fn mov(&mut self, to: u32, from: u32) {
        if to != from {
            self.short(from << 8 | to << 4 | 0xD);
        }
    }
    fn load_big(&mut self, to: u32, n: Big) {
        let count = self.big.len();
        let at = *self.known.entry(n).or_insert(count);
        if at == count {
            self.big.push(n);
        }
        self.items.push(Item::Big(to, at));
    }
    fn set(&mut self, to: u32, n: i32) {
        let u = n as u32;
        if (-32..96).contains(&n) {
            self.short((u & 15) << 12 | to << 8 | (u >> 4 & 7) << 4 | 0xC);
        } else if (-2048..2048).contains(&n) {
            self.long((u & 0xFF) << 16 | 0xA000 | (u >> 8 & 15) << 8 | to << 4 | 2);
        } else {
            self.load_big(to, Big::Number(u));
        }
    }
    fn add_number(&mut self, to: u32, from: u32, n: i32) {
        if n == 0 {
            return self.mov(to, from);
        }
        if n == -1 || (1..16).contains(&n) {
            return self.short(to << 12 | from << 8 | (n.max(0) as u32) << 4 | 0xB);
        }
        let low = (n + 128 & 255) - 128;
        let high = n - low;
        assert!((-128..128).contains(&(high >> 8)), "{n} is a small step");
        let mut from = from;
        if high != 0 {
            self.long((high as u32 >> 8 & 0xFF) << 16 | 0xD000 | from << 8 | to << 4 | 2);
            from = to;
        }
        if low != 0 {
            self.long((low as u32 & 0xFF) << 16 | 0xC000 | from << 8 | to << 4 | 2);
        }
    }
    fn load(&mut self, to: u32, base: u32, at: i32) {
        if at < 64 {
            return self.short((at as u32 / 4) << 12 | base << 8 | to << 4 | 8);
        }
        self.long((at as u32 / 4) << 16 | 0x2000 | base << 8 | to << 4 | 2);
    }
    fn store(&mut self, from: u32, base: u32, at: i32) {
        if at < 64 {
            return self.short((at as u32 / 4) << 12 | base << 8 | from << 4 | 9);
        }
        self.long((at as u32 / 4) << 16 | 0x6000 | base << 8 | from << 4 | 2);
    }

    /// Have a register ready for reading, maybe in the spare one given.
    fn read(&mut self, reg: u32, spare: u32) -> u32 {
        match reg {
            ZERO => self.set(spare, 0),
            GP => self.add_number(spare, X_GP, GP_LOWER),
            FP => self.add_number(spare, X_FP, FP_LOWER),
            _ => match home(reg) {
                Home::Reg(r) => return r,
                Home::Memory(at) => self.load(spare, X_GP, at as i32),
            },
        }
        spare
    }
    /// Where to write a register, and afterwards 'wrote' puts it where it belongs.
    fn target(&self, reg: u32) -> u32 {
        match home(reg) {
            Home::Reg(r) => r,
            Home::Memory(_) => S0,
        }
    }
    fn wrote(&mut self, reg: u32) {
        match reg {
            GP => self.add_number(X_GP, X_GP, -GP_LOWER),
            FP => self.add_number(X_FP, X_FP, -FP_LOWER),
            _ => {
                if let Home::Memory(at) = home(reg) {
                    self.store(S0, X_GP, at as i32);
                }
            }
        }
    }
    /// The same place in memory as a register and a step that a load or store can take.
    fn reach(&mut self, base: u32, at: i32, size: i32, spare: u32) -> (u32, i32) {
        let (from, at) = match base {
            GP => (X_GP, at + GP_LOWER),
            FP => (X_FP, at + FP_LOWER),
            _ => (self.read(base, spare), at),
        };
        if at >= 0 && at % size == 0 && at / size < 256 {
            return (from, at);
        }
        if at >= 0 && at % size == 0 {
            // Most of the step, in one instruction.
            let high = at / 256 * 256;
            if high < 32768 {
                self.long((high as u32 >> 8) << 16 | 0xD000 | from << 8 | spare << 4 | 2);
                return (spare, at - high);
            }
        }
        self.add_number(spare, from, at);
        (spare, 0)
    }

    fn number(&mut self, kind: u32, to: u32, from: u32, n: i32) {
        if kind == 0 {
            // The special ones are only moved by a number, or set.
            let d = self.target(to);
            let less = match to {
                GP => GP_LOWER,
                FP => FP_LOWER,
                _ => 0,
            };
            if from == ZERO {
                self.set(d, n.wrapping_sub(less));
            } else {
                let (s, more) = match from {
                    GP => (X_GP, GP_LOWER),
                    FP => (X_FP, FP_LOWER),
                    _ => (self.read(from, S0), 0),
                };
                self.add_number(d, s, n + more - less);
            }
            if less == 0 {
                self.wrote(to);
            }
            return;
        }
        let s = self.read(from, S0);
        let d = self.target(to);
        let u = n as u32;
        match kind {
            1 => {
                let n = u & 31;
                if n == 0 {
                    self.mov(d, s);
                } else {
                    let less = 32 - n;
                    self.long((less >> 4) << 20 | 1 << 16 | d << 12 | s << 8 | (less & 15) << 4);
                }
            }
            5 => {
                let n = u & 31;
                if u & 0x400 != 0 {
                    self.long((2 | n >> 4) << 20 | 1 << 16 | d << 12 | (n & 15) << 8 | s << 4);
                } else if n < 16 {
                    self.long(0x410000 | d << 12 | n << 8 | s << 4);
                } else {
                    self.field(d, s, n, 32 - n);
                }
            }
            7 if n > 0 && (u + 1).is_power_of_two() && u < 0x10000 => self.field(d, s, 0, (u + 1).trailing_zeros()),
            3 if n == 1 => return self.truth(to, EQ, s, None),
            2 | 3 => {
                self.set(S1, n);
                return self.truth(to, if kind == 2 { LT } else { LTU }, s, Some(S1));
            }
            4 | 6 | 7 => {
                self.set(S1, n);
                self.regs([0x30, 0, 0x20, 0x10][kind as usize - 4], d, s, S1);
            }
            _ => unreachable!("number {kind}"),
        }
        self.wrote(to);
    }

    /// Some bits of a register, moved down: extui
    fn field(&mut self, to: u32, from: u32, first: u32, count: u32) {
        self.long((count - 1) << 20 | (4 | first >> 4) << 16 | to << 12 | (first & 15) << 8 | from << 4);
    }

    /// to = 1 if a condition holds, otherwise 0. The chip can only jump on conditions.
    fn truth(&mut self, to: u32, condition: u32, a: u32, b: Option<u32>) {
        let mut d = self.target(to);
        if d == a || Some(d) == b {
            d = if a != S0 && b != Some(S0) { S0 } else { S1 };
            if d == a || Some(d) == b {
                // Both spare ones are in use, so look first and write then.
                let c = branch(condition, a, b, 4);
                self.long(c); // to the 1
                self.set(S0, 0);
                self.long(jump_bytes(2)); // over it
                self.set(S0, 1);
                return self.put(to, S0);
            }
        }
        self.set(d, 1);
        let c = branch(condition, a, b, 1);
        self.long(c); // over the next, which has two bytes
        self.set(d, 0);
        self.put(to, d);
    }
    fn put(&mut self, to: u32, from: u32) {
        let d = self.target(to);
        self.mov(d, from);
        self.wrote(to);
    }

    fn math(&mut self, i: u32) {
        let (to, kind, a, b, more) = (i >> 7 & 31, i >> 12 & 7, i >> 15 & 31, i >> 20 & 31, i >> 25);
        let d = self.target(to);
        if more == 0 && kind == 0 {
            if a == ZERO || b == ZERO {
                return self.number(0, to, a + b, 0);
            }
            let (x, y) = (self.read(a, S0), self.read(b, S1));
            self.short(d << 12 | x << 8 | y << 4 | 0xA);
            return self.wrote(to);
        }
        if more == 32 && kind == 0 && a == ZERO {
            let y = self.read(b, S0);
            self.regs(0x60, d, 0, y);
            return self.wrote(to);
        }
        if more == 0 && matches!(kind, 2 | 3) {
            if a == ZERO && kind == 3 {
                let y = self.read(b, S0);
                return self.truth(to, NE, y, None);
            }
            if b == ZERO && kind == 2 {
                let x = self.read(a, S0);
                return self.truth(to, LT, x, None);
            }
            let (x, y) = (self.read(a, S0), self.read(b, S1));
            return self.truth(to, if kind == 2 { LT } else { LTU }, x, Some(y));
        }
        let (x, y) = (self.read(a, S0), self.read(b, S1));
        match (more, kind) {
            (32, 0) => self.regs(0xC0, d, x, y),
            (0, 4) => self.regs(0x30, d, x, y),
            (0, 6) => self.regs(0x20, d, x, y),
            (0, 7) => self.regs(0x10, d, x, y),
            (0, 1) => {
                self.regs(0x40, 1, y, 0); // how far: ssl
                self.regs(0xA1, d, x, 0);
            }
            (0 | 32, 5) => {
                self.regs(0x40, 0, y, 0); // ssr
                self.regs(if more == 0 { 0x91 } else { 0xB1 }, d, 0, x);
            }
            (1, _) => self.regs([0x82, 0xB2, 0, 0xA2, 0xD2, 0xC2, 0xF2, 0xE2][kind as usize], d, x, y),
            _ => unreachable!("math {i:#x}"),
        }
        self.wrote(to);
    }
}

// Conditions, as RISC-V numbers them.
const EQ: u32 = 0;
const NE: u32 = 1;
const LT: u32 = 4;
const LTU: u32 = 6;

/// A jump on a condition over so many bytes, counted from 4 after it.
fn branch(condition: u32, a: u32, b: Option<u32>, step: i32) -> u32 {
    match b {
        None => {
            let kind = [0x16, 0x56, 0, 0, 0x96, 0xD6][condition as usize];
            (step as u32 & 0xFFF) << 12 | a << 8 | kind
        }
        Some(b) => {
            let kind = [1, 9, 0, 0, 2, 0xA, 3, 0xB][condition as usize];
            (step as u32 & 0xFF) << 16 | kind << 12 | a << 8 | b << 4 | 7
        }
    }
}

fn jump_bytes(over: i32) -> u32 {
    ((over - 1) as u32 & 0x3FFFF) << 6 | 6
}

impl Asm {
    /// Turn the finished program into one for this chip, with all addresses filled in. Gives
    /// where a label is, or nothing if it is too large. With 'air', another program that has the
    /// Wi-Fi began before it, and more run at the same time.
    pub fn translate(&mut self, start: usize, fault: usize, air: bool) -> Option<usize> {
        let (code_at, code_end, data_at) = if air { (AIR_CODE, AIR_CODE_END, AIR) } else { (CODE, CODE_END, DATA) };
        let old = std::mem::take(&mut self.code);
        let fixes: HashMap<usize, Goal> = std::mem::take(&mut self.fixes).into_iter().collect();
        let word = |at: usize| u32::from_le_bytes(old[at..at + 4].try_into().unwrap());
        let place = |g: &Goal| match g {
            Goal::Label(l) => self.place_of(*l),
            _ => unreachable!("jumps go to labels"),
        };
        // What gets called has to begin at a multiple of four.
        let mut called: HashSet<usize> = fixes.iter().filter(|f| word(*f.0) & 0xFFF == 0xEF).map(|f| place(f.1)).collect();
        called.insert(self.place_of(start));

        let mut w = Writer { items: vec![], big: vec![], known: HashMap::new() };
        // Which item comes first for each instruction.
        let mut first = vec![0usize; old.len() / 4 + 1];
        let mut at = 0;
        while at < old.len() {
            if called.contains(&at) {
                w.items.push(Item::Even);
            }
            // Begin a new item, because something may jump here.
            w.items.push(Item::Code(vec![]));
            first[at / 4] = w.items.len() - 1;
            let i = word(at);
            let (to, kind, a, b) = (i >> 7 & 31, i >> 12 & 7, i >> 15 & 31, i >> 20 & 31);
            let n = i as i32 >> 20;
            let goal = fixes.get(&at);
            match i & 0x7F {
                0x37 => {
                    // A number, often in two steps.
                    let next = if at + 4 < old.len() { word(at + 4) } else { 0 };
                    let two = next & 0x7F == 0x13 && next >> 12 & 7 == 0 && next >> 7 & 31 == to && next >> 15 & 31 == to;
                    let d = w.target(to);
                    let big = match goal {
                        Some(Goal::Label(l)) => Some(Big::Label(*l)),
                        Some(Goal::Data(n)) => Some(Big::Data(*n)),
                        Some(Goal::Global(n)) => Some(Big::Global(*n)),
                        Some(_) => unreachable!("a chip has no imports"),
                        None => None,
                    };
                    let mut n = (i & 0xFFFFF000) as i32;
                    if two {
                        n = n.wrapping_add(next as i32 >> 20);
                    }
                    match big {
                        Some(big) => w.load_big(d, big),
                        None => w.set(d, n),
                    }
                    w.wrote(to);
                    if two {
                        at += 4;
                        first[at / 4] = usize::MAX;
                    }
                }
                0x13 => w.number(kind, to, a, if kind == 1 || kind == 5 { (i >> 20) as i32 } else { n }),
                0x33 => w.math(i),
                0x03 => {
                    let size = 1 << (kind & 3);
                    let (base, step) = w.reach(a, n, size, S1);
                    let d = w.target(to);
                    match kind {
                        2 => w.load(d, base, step),
                        4 => w.long((step as u32) << 16 | base << 8 | d << 4 | 2),
                        _ => unreachable!("load {kind}"),
                    }
                    // The frame is saved and brought back as it is.
                    if to != FP {
                        w.wrote(to);
                    }
                }
                0x23 => {
                    let n = (i as i32 >> 25 << 5) | to as i32;
                    let size = 1 << kind;
                    let (base, step) = w.reach(a, n, size, S1);
                    let s = if b == FP { X_FP } else { w.read(b, S0) };
                    match kind {
                        2 => w.store(s, base, step),
                        0 => w.long((step as u32) << 16 | 0x4000 | base << 8 | s << 4 | 2),
                        _ => unreachable!("store {kind}"),
                    }
                }
                0x63 => {
                    let far = match goal {
                        Some(g) => place(g),
                        None => {
                            let n = (i as i32 >> 31 << 12) | ((i >> 7 & 1) << 11 | (i >> 25 & 0x3F) << 5 | (i >> 8 & 15) << 1) as i32;
                            (at as i32 + n) as usize
                        }
                    };
                    let item = match (kind, a, b) {
                        (0 | 1 | 4 | 5, _, ZERO) => Item::Branch(kind, w.read(a, S0), None, far),
                        (0 | 1, ZERO, _) => Item::Branch(kind, w.read(b, S0), None, far),
                        // Below or above zero without signs is the same as being zero or not.
                        (6, ZERO, _) => Item::Branch(NE, w.read(b, S0), None, far),
                        (7, ZERO, _) => Item::Branch(EQ, w.read(b, S0), None, far),
                        _ => Item::Branch(kind, w.read(a, S0), Some(w.read(b, S1)), far),
                    };
                    w.items.push(item);
                }
                0x6F => {
                    let far = place(goal.expect("a jump goes somewhere"));
                    w.items.push(if to == RA { Item::Call(far) } else { Item::Jump(far) });
                }
                0x67 => match (to, a) {
                    (0, RA) => w.short(0xF00D),
                    (RA, _) => {
                        let r = w.read(a, S0);
                        w.long(0xC0 | r << 8);
                    }
                    _ => unreachable!("jump to a register"),
                },
                // Finish what went to the chip's parts before anything else.
                0x0F => w.long(0x20C0),
                ORDER => match i >> 7 {
                    BEGIN => {
                        // No interruptions, and the first window of registers.
                        w.long(0x6F20); // rsil a2, 15
                        w.set(0, 0);
                        w.long(0x134800); // wsr a0, windowbase
                        w.long(0x2010); // rsync
                        w.set(0, 1);
                        w.long(0x134900); // wsr a0, windowstart
                        w.long(0x2010);
                        w.vectors();
                    }
                    FAULT => {
                        w.long(0x03E820); // rsr a2, exccause
                        w.long(0x03B140); // rsr a4, epc1
                        w.ready();
                    }
                    REST if air => w.long(0x7000), // waiti 0, so that others go on
                    REST => w.long(0x7F00),        // waiti 15
                    DOOR => {
                        w.room_for_window();
                        w.mov(S0, 12);
                        for n in 0..4 {
                            w.mov(10 + n, 2 + n);
                        }
                        for (own, taken) in [(X_FP, 6), (X_GP, 7)] {
                            w.mov(S1, own);
                            w.mov(own, taken);
                            w.mov(taken, S1);
                        }
                        w.long(0xE0 | S0 << 8); // callx8
                        w.mov(2, 10);
                        w.mov(X_FP, 6);
                        w.mov(X_GP, 7);
                        w.add_number(1, 1, WINDOW);
                    }
                    n => {
                        // The ROM's functions turn the window of registers by eight.
                        if air {
                            w.room_for_window();
                        }
                        for n in 0..4 {
                            w.mov(10 + n, 2 + n);
                        }
                        w.mov(6, X_FP);
                        w.mov(7, X_GP);
                        w.load_big(S0, Big::Number(rom((n - ROM) + 0x40000000)));
                        w.long(0xE0 | S0 << 8); // callx8
                        w.mov(2, 10);
                        w.mov(3, 11);
                        w.mov(X_FP, 6);
                        w.mov(X_GP, 7);
                        if air {
                            w.add_number(1, 1, WINDOW);
                        }
                    }
                },
                _ => unreachable!("{i:#010x} at {at:#x}"),
            }
            at += 4;
        }
        // The big numbers come first, then the places where the chip goes when something is wrong.
        let vectors = (w.big.len() * 4).next_multiple_of(1024);
        let from = vectors + 1024;
        w.items.push(Item::Code(vec![]));
        first[old.len() / 4] = w.items.len() - 1;

        // Jumps on conditions reach only 128 bytes, or 2 KB for those with zero. Give more room to
        // those that need it, until all is well.
        let mut wide = vec![false; w.items.len()];
        let mut places = vec![0usize; w.items.len()];
        loop {
            let mut at = from;
            for (n, item) in w.items.iter().enumerate() {
                if matches!(item, Item::Even) {
                    // No instruction has only one byte.
                    at = (at + if at % 4 == 3 { 2 } else { 0 }).next_multiple_of(4);
                }
                places[n] = at;
                at += match item {
                    Item::Code(c) => c.len(),
                    Item::Even => 0,
                    Item::Branch(..) if wide[n] => 6,
                    _ => 3,
                };
            }
            let mut again = false;
            for (n, item) in w.items.iter().enumerate() {
                if let (Item::Branch(_, _, b, far), false) = (item, wide[n]) {
                    let step = places[first[*far / 4]] as i64 - places[n] as i64 - 4;
                    let most = if b.is_some() { 128 } else { 2048 };
                    if !(-most..most).contains(&step) {
                        wide[n] = true;
                        again = true;
                    }
                }
            }
            if !again {
                break;
            }
        }
        let size = *places.last().unwrap();
        if code_at + size > code_end {
            return None;
        }

        let mut out = vec![0u8; from];
        let put = |out: &mut Vec<u8>, i: u32| out.extend(&i.to_le_bytes()[..3]);
        for (n, item) in w.items.iter().enumerate() {
            match item {
                Item::Code(c) => out.extend(c),
                Item::Even => {
                    // Two or three bytes that do nothing, or both.
                    let left = places[n] - out.len();
                    out.extend(match left {
                        0 => &[][..],
                        5 => &[0x3D, 0xF0, 0xF0, 0x20, 0][..],
                        2 => &[0x3D, 0xF0][..],
                        _ => &[0xF0, 0x20, 0][..],
                    });
                }
                Item::Big(to, which) => {
                    let step = (which * 4) as i64 - (out.len() as i64 + 3 & !3);
                    put(&mut out, ((step >> 2) as u32 & 0xFFFF) << 8 | to << 4 | 1);
                }
                Item::Branch(c, a, b, far) => {
                    let mut step = places[first[*far / 4]] as i32 - out.len() as i32 - 4;
                    if wide[n] {
                        put(&mut out, branch(c ^ 1, *a, *b, 2));
                        step -= 3;
                        put(&mut out, (step as u32 & 0x3FFFF) << 6 | 6);
                    } else {
                        put(&mut out, branch(*c, *a, *b, step));
                    }
                }
                Item::Jump(far) => {
                    let step = places[first[*far / 4]] as i32 - out.len() as i32 - 4;
                    assert!((-131072..131072).contains(&step));
                    put(&mut out, (step as u32 & 0x3FFFF) << 6 | 6);
                }
                Item::Call(far) => {
                    let step = places[first[*far / 4]] as i32 - (out.len() as i32 & !3) - 4;
                    assert!(step % 4 == 0);
                    put(&mut out, ((step >> 2) as u32 & 0x3FFFF) << 6 | 5);
                }
            }
        }
        let place = |l: usize| code_at + places[first[self.place_of(l) / 4]];
        for (n, big) in w.big.iter().enumerate() {
            let value = match big {
                Big::Number(n) => *n,
                Big::Label(l) => place(*l) as u32,
                Big::Data(n) => (data_at + n) as u32,
                Big::Global(n) => (data_at + self.data.len() + n) as u32,
            };
            out[n * 4..n * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        // For ordinary programs, for the one who is in charge, and for a problem in a problem.
        for at in [0x300, 0x340, 0x3C0] {
            let at = vectors + at;
            let step = (place(fault) - code_at) as i32 - at as i32 - 4;
            out[at..at + 3].copy_from_slice(&((step as u32 & 0x3FFFF) << 6 | 6).to_le_bytes()[..3]);
        }
        // Where they are goes where 'vectors' left room.
        if let Some(mark) = w.known.get(&Big::Number(VECTORS)) {
            out[mark * 4..mark * 4 + 4].copy_from_slice(&((code_at + vectors) as u32).to_le_bytes());
        }
        let start = place(start);
        self.code = out;
        Some(start)
    }
}

/// How much of the stack a call to a function with windows needs: see room_for_window.
const WINDOW: i32 = 48;

/// Stands for the place of the vectors until that is known.
const VECTORS: u32 = 0x5EED_0001;

impl Writer {
    /// If the chip runs out of registers, it puts our first eight away: four right below the stack
    /// of the one we call, and four below the stack of the one who called us. It looks for that
    /// place right below our own stack. Nobody called us that way, so give it one: a10 and a11 are
    /// free here.
    fn room_for_window(&mut self) {
        self.add_number(1, 1, -WINDOW);
        self.add_number(10, 1, 32);
        self.add_number(11, 1, -16);
        self.store(10, 11, 4);
    }
    fn vectors(&mut self) {
        self.load_big(2, Big::Number(VECTORS));
        self.long(0x13E720); // wsr a2, vecbase
        self.ready();
    }
    /// Ordinary work: windows of registers may turn, and nothing interrupts.
    fn ready(&mut self) {
        self.load_big(S0, Big::Number(0x4000F));
        self.long(0x13E600 | S0 << 4); // wsr a8, ps
        self.long(0x2010);
    }
}
