//! The third form of the instructions in asm.rs: for small 32-bit RISC-V chips such
//! as the ESP32-C3, which have no operating system, no real numbers and few registers.
//!
//! Perigree's numbers keep their 64 bits here too, so most registers of asm.rs are two
//! of the chip's: the lower half and the upper half. Addresses need only the lower one.
//! The chip has no flags either. A comparison is only remembered here, and the jump
//! after it does the comparing.
//!
//! Register gp stays at the middle of the program's globals. Real registers are places
//! in memory just before those. The chip's built-in memory (its ROM) has functions for
//! calculating with reals, made for that purpose.

use crate::asm::*;
use crate::ast::BinOp;
use crate::xtensa;

const ZERO: u32 = 0;
const RA: u32 = 1;
const SP: u32 = 2;
const GP: u32 = 3;
const LIMIT: u32 = 26; // the stack's limit
const T0: u32 = 5;
const T1: u32 = 6;
const T2: u32 = 7;
const FP: u32 = 8;
const T3: u32 = 28;
const T4: u32 = 29;
const T5: u32 = 30;
const T6: u32 = 31;
const A0: u32 = 10;
const A1: u32 = 11;
const A2: u32 = 12;
const A3: u32 = 13;
const A4: u32 = 14;
const A5: u32 = 15;

/// The chip's memory seen as data; as code it has other addresses.
pub const MEMORY: i32 = 0x3FC80000;
pub const MEMORY_CODE: i32 = 0x40380000;
/// Above this the chip's own functions in the ROM keep things.
pub const MEMORY_END: i32 = 0x3FCDE700;
/// The stack doesn't get below this.
pub const STACK_END: i32 = 0x3FCD6700;

/// The memory that is left for a program with Wi-Fi; see radio/room.txt and radio/src/main.rs.
pub const AIR: i32 = 0x3FCB5000;
/// Where its code is seen in the flash, and how many pages of 64 KB it and its data can have.
pub const AIR_CODE: i32 = 0x42700000;
pub const AIR_PAGES: usize = 16;
pub const AIR_END: i32 = 0x3FCDE700;
/// How much of it is for the stack.
pub const AIR_STACK: i32 = 0x8000;
/// The global that has the place of the doors; see wifi.peri.
const DOORS: usize = 752;

/// What gp points at, counted from the start of the globals.
pub const MIDDLE: i32 = 1024;
/// How much memory before the globals is for real registers and for saving things.
pub const BEFORE: usize = 256;
/// Where that starts, from gp: first 16 real registers of 8 bytes, then these.
const REALS: i32 = -MIDDLE - BEFORE as i32;
const SAVED: i32 = REALS + 128;

/// The lower and upper half of a register of asm.rs.
fn pair(reg: u8) -> (u32, u32) {
    match reg {
        VALUE => (A0, A1),
        SECOND => (A2, A3),
        THIRD => (A4, A5),
        SELF => (9, 27),
        TOP => (SP, ZERO),
        FRAME => (FP, ZERO),
        KEPT1 => (18, 19),
        KEPT2 => (20, 21),
        KEPT3 => (22, 23),
        16 => (24, 25),
        _ => unreachable!("register {reg}"),
    }
}

/// What was compared last.
#[derive(Clone, Copy, Debug)]
pub enum Compared {
    /// Nothing, or a register changed since.
    Nothing,
    Pairs((u32, u32), (u32, u32)),
    Number((u32, u32), i32),
    /// Two addresses.
    Halves(u32, u32),
}

/// The last sum, in case a check follows for whether it fit.
#[derive(Clone, Copy)]
pub struct Sum {
    from: usize,
    to: usize,
    what: What,
}

#[derive(Clone, Copy)]
enum What {
    Regs(Math, (u32, u32), (u32, u32), (u32, u32)),
    Number((u32, u32), i32),
    Negate,
    Multiply,
}

/// Functions in the chip's ROM, which work as the usual ones for C do.
#[derive(Clone, Copy, PartialEq)]
enum Rom {
    Add = 0x4000076C,
    Divide = 0x400007B0,
    DivideWhole = 0x400007B4,
    Equal = 0x400007C4,
    ToWhole = 0x400007D8,
    FromWhole = 0x400007F4,
    AtLeast = 0x40000818,
    Above = 0x40000820,
    AtMost = 0x40000828,
    Below = 0x40000834,
    RestWhole = 0x4000083C,
    Multiply = 0x40000848,
    Subtract = 0x40000894,
}

/// Longer pieces of code that programs share. Each is added when first used.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shared {
    Multiply,
    MultiplyChecked,
    Divide,
    ShiftUp,
    ShiftDown,
    Copy,
    /// Real registers at the addresses in t0 and t1: t0's changes.
    Real(u32),
    /// The same, with the answer in t0.
    RealCompare(u32),
    /// The real register at t0 = the whole number in VALUE.
    FromWhole,
    /// VALUE = the real whose bits are in VALUE, as a whole number.
    ToWhole,
}

// Conditions of the chip's own jumps.
const EQ: u32 = 0;
const NEQ: u32 = 1;
const LT: u32 = 4;
const GTE: u32 = 5;
const LTU: u32 = 6;
const GEU: u32 = 7;

impl Asm {
    pub fn riscv(&self) -> bool {
        matches!(self.chip, Chip::Riscv | Chip::Xtensa)
    }
    /// Whether xtensa.rs translates this afterwards.
    fn older(&self) -> bool {
        self.chip == Chip::Xtensa
    }
    /// Something that only xtensa.rs knows.
    fn rv_order(&mut self, what: u32) {
        self.compared = Compared::Nothing;
        self.rv_long(what << 7 | xtensa::ORDER);
    }

    // ---- instructions ----

    /// One instruction, in its short form if it has one.
    fn rv(&mut self, i: u32) {
        let (op, to) = (i & 0x7F, i >> 7 & 31);
        if op != 0x23 && op != 0x63 && to != 0 {
            let used = |p: (u32, u32)| p.0 == to || p.1 == to;
            let changed = match self.compared {
                Compared::Nothing => false,
                Compared::Pairs(a, b) => used(a) || used(b),
                Compared::Number(a, _) => used(a),
                Compared::Halves(a, b) => a == to || b == to,
            };
            if changed {
                self.compared = Compared::Nothing;
            }
        }
        match if self.older() { None } else { short(i) } {
            Some(half) => self.code.extend(half.to_le_bytes()),
            None => self.code.extend(i.to_le_bytes()),
        }
    }

    /// An instruction that gets an address later, so it keeps its size.
    fn rv_long(&mut self, i: u32) {
        self.code.extend(i.to_le_bytes());
    }

    fn rv_regs(&mut self, code: u32, to: u32, a: u32, b: u32) {
        self.rv(code | b << 20 | a << 15 | to << 7 | 0x33);
    }
    fn rv_add(&mut self, to: u32, a: u32, b: u32) {
        self.rv_regs(0, to, a, b);
    }
    fn rv_sub(&mut self, to: u32, a: u32, b: u32) {
        self.rv_regs(0x40000000, to, a, b);
    }
    fn rv_and(&mut self, to: u32, a: u32, b: u32) {
        self.rv_regs(7 << 12, to, a, b);
    }
    fn rv_or(&mut self, to: u32, a: u32, b: u32) {
        self.rv_regs(6 << 12, to, a, b);
    }
    fn rv_xor(&mut self, to: u32, a: u32, b: u32) {
        self.rv_regs(4 << 12, to, a, b);
    }
    /// to = 1 if a is below b, without signs
    fn rv_below(&mut self, to: u32, a: u32, b: u32) {
        self.rv_regs(3 << 12, to, a, b);
    }
    fn rv_less(&mut self, to: u32, a: u32, b: u32) {
        self.rv_regs(2 << 12, to, a, b);
    }
    fn rv_number(&mut self, code: u32, to: u32, a: u32, n: i32) {
        debug_assert!((-2048..2048).contains(&n));
        self.rv((n as u32) << 20 | a << 15 | code << 12 | to << 7 | 0x13);
    }
    fn rv_plus(&mut self, to: u32, a: u32, n: i32) {
        if (-2048..2048).contains(&n) {
            if to != a || n != 0 {
                self.rv_number(0, to, a, n);
            }
        } else {
            debug_assert!(a != T2);
            self.rv_set(T2, n);
            self.rv_add(to, a, T2);
        }
    }
    fn rv_move(&mut self, to: u32, from: u32) {
        if to != from {
            self.rv_number(0, to, from, 0);
        }
    }
    fn rv_up(&mut self, to: u32, a: u32, n: u32) {
        self.rv_number(1, to, a, n as i32);
    }
    fn rv_down(&mut self, to: u32, a: u32, n: u32) {
        self.rv_number(5, to, a, n as i32);
    }
    /// The same, with copies of the sign coming in.
    fn rv_down_sign(&mut self, to: u32, a: u32, n: u32) {
        self.rv_number(5, to, a, n as i32 | 0x400);
    }
    fn rv_set(&mut self, to: u32, n: i32) {
        let low = n << 20 >> 20;
        let high = n.wrapping_sub(low) as u32;
        if high == 0 {
            return self.rv_number(0, to, ZERO, low);
        }
        self.rv(high | to << 7 | 0x37);
        if low != 0 {
            self.rv_number(0, to, to, low);
        }
    }

    /// Bring a place within reach of a load or store, 'span' bytes long.
    fn rv_reach(&mut self, base: u32, at: i32, span: i32) -> (u32, i32) {
        if at >= -2048 && at + span <= 2048 {
            return (base, at);
        }
        self.rv_set(T2, at);
        self.rv_add(T2, T2, base);
        (T2, 0)
    }
    fn rv_load(&mut self, to: u32, base: u32, at: i32) {
        self.rv((at as u32) << 20 | base << 15 | 2 << 12 | to << 7 | 0x03);
    }
    fn rv_store(&mut self, from: u32, base: u32, at: i32) {
        self.rv_store_size(2, from, base, at);
    }
    fn rv_store_size(&mut self, size: u32, from: u32, base: u32, at: i32) {
        let at = at as u32;
        self.rv((at >> 5 & 0x7F) << 25 | from << 20 | base << 15 | size << 12 | (at & 31) << 7 | 0x23);
    }
    fn rv_load_pair(&mut self, to: (u32, u32), base: u32, at: i32) {
        let (base, at) = self.rv_reach(base, at, 8);
        if to.0 == base {
            self.rv_load(to.1, base, at + 4);
            return self.rv_load(to.0, base, at);
        }
        self.rv_load(to.0, base, at);
        if to.1 != ZERO {
            self.rv_load(to.1, base, at + 4);
        }
    }
    fn rv_store_pair(&mut self, from: (u32, u32), base: u32, at: i32) {
        let (base, at) = self.rv_reach(base, at, 8);
        self.rv_store(from.0, base, at);
        self.rv_store(from.1, base, at + 4);
    }
    fn rv_copy_pair(&mut self, to: (u32, u32), from: (u32, u32)) {
        debug_assert!(to.0 != from.1);
        self.rv_move(to.0, from.0);
        if to.1 != ZERO {
            self.rv_move(to.1, from.1);
        }
    }

    // ---- jumps and addresses ----

    /// One of the chip's own jumps on a condition.
    fn rv_jump_if(&mut self, condition: u32, a: u32, b: u32, l: Label) {
        let form = |condition: u32| b << 20 | a << 15 | condition << 12 | 0x63;
        if self.far {
            // Skip an ordinary jump when the condition doesn't hold.
            self.rv_long(form(condition ^ 1) | 8 << 7);
            return self.rv_jump(ZERO, l);
        }
        self.later_here(l);
        self.rv_long(form(condition));
    }

    fn rv_jump(&mut self, back: u32, l: Label) {
        self.later_here(l);
        self.rv_long(back << 7 | 0x6F);
    }

    pub fn r_jump(&mut self, l: Label) {
        self.rv_jump(ZERO, l);
    }
    pub fn r_call(&mut self, l: Label) {
        self.compared = Compared::Nothing;
        self.rv_jump(RA, l);
    }

    /// VALUE = an address, which is known when everything has its place
    pub fn r_address_later(&mut self) {
        self.compared = Compared::Nothing;
        self.rv_long(A0 << 7 | 0x37);
        self.rv_long(A0 << 15 | A0 << 7 | 0x13);
        self.rv_set(A1, 0);
    }

    pub fn r_global_address(&mut self, offset: usize) {
        let at = offset as i32 - MIDDLE;
        if at < 2048 {
            self.rv_plus(A0, GP, at);
        } else {
            self.rv_set(A0, at);
            self.rv_add(A0, A0, GP);
        }
        self.rv_set(A1, 0);
    }

    /// Fill in a jump or an address. Gives false if a jump can't reach.
    pub fn r_connect(&mut self, at: usize, from: i64, to: i64) -> bool {
        let first = u32::from_le_bytes(self.code[at..at + 4].try_into().unwrap());
        let n = (to - from) as i32 as u32;
        let new = match first & 0x7F {
            0x6F => {
                assert!((to - from).abs() < 1 << 20, "the program is under 1 MB");
                first | (n >> 20 & 1) << 31 | (n >> 1 & 0x3FF) << 21 | (n >> 11 & 1) << 20 | (n >> 12 & 0xFF) << 12
            }
            0x63 => {
                if (to - from).abs() >= 1 << 12 {
                    return false;
                }
                first | (n >> 12 & 1) << 31 | (n >> 5 & 0x3F) << 25 | (n >> 1 & 0xF) << 8 | (n >> 11 & 1) << 7
            }
            _ => {
                let to = to as u32;
                let low = to & 0xFFF;
                let second = u32::from_le_bytes(self.code[at + 4..at + 8].try_into().unwrap()) | low << 20;
                self.code[at + 4..at + 8].copy_from_slice(&second.to_le_bytes());
                first | to.wrapping_add(0x800) & 0xFFFFF000
            }
        };
        self.code[at..at + 4].copy_from_slice(&new.to_le_bytes());
        true
    }

    // ---- comparing ----

    /// Jump if a condition holds for what was compared last.
    pub fn r_jump_if(&mut self, cc: u8, l: Label) {
        let (a, b) = match self.compared {
            Compared::Nothing => panic!("nothing was compared"),
            Compared::Halves(a, b) => {
                let c = match cc {
                    E => EQ,
                    NE => NEQ,
                    B => LTU,
                    AE => GEU,
                    _ => unreachable!("condition {cc} on addresses"),
                };
                return self.rv_jump_if(c, a, b, l);
            }
            Compared::Number(a, 0) if matches!(cc, S | L | NS | GE) => {
                return self.rv_jump_if(if matches!(cc, S | L) { LT } else { GTE }, a.1, ZERO, l);
            }
            Compared::Number(a, 0) if matches!(cc, E | NE) => {
                let mut one = a.0;
                if a.1 != ZERO {
                    self.rv_or(T0, a.0, a.1);
                    one = T0;
                }
                return self.rv_jump_if(if cc == E { EQ } else { NEQ }, one, ZERO, l);
            }
            Compared::Number(a, n) => {
                if matches!(cc, E | NE) && (-2047..2048).contains(&n) {
                    self.rv_plus(T0, a.0, -n);
                    if n < 0 {
                        self.rv_number(4, T1, a.1, -1);
                        self.rv_or(T0, T0, T1);
                    } else {
                        self.rv_or(T0, T0, a.1);
                    }
                    return self.rv_jump_if(if cc == E { EQ } else { NEQ }, T0, ZERO, l);
                }
                self.r_number_aside(n, a)
            }
            Compared::Pairs(a, b) => (a, b),
        };
        assert!(cc != S && cc != NS, "a sign needs a comparison with 0");
        if matches!(cc, E | NE) {
            self.rv_xor(T0, a.0, b.0);
            self.rv_xor(T1, a.1, b.1);
            self.rv_or(T0, T0, T1);
            return self.rv_jump_if(if cc == E { EQ } else { NEQ }, T0, ZERO, l);
        }
        let (a, b) = if matches!(cc, LE | G | A) { (b, a) } else { (a, b) };
        let less = if matches!(cc, L | G | GE | LE) { LT } else { LTU };
        let no = self.label();
        if matches!(cc, L | G | B | A) {
            self.rv_jump_if(less, a.1, b.1, l);
            self.rv_jump_if(NEQ, a.1, b.1, no);
            self.rv_jump_if(LTU, a.0, b.0, l);
        } else {
            self.rv_jump_if(less, a.1, b.1, no);
            self.rv_jump_if(NEQ, a.1, b.1, l);
            self.rv_jump_if(GEU, a.0, b.0, l);
        }
        self.place(no);
    }

    /// Put a number in two spare registers, or use the one that is always zero.
    fn r_number_aside(&mut self, n: i32, a: (u32, u32)) -> ((u32, u32), (u32, u32)) {
        let mut b = (ZERO, ZERO);
        if n != 0 {
            self.rv_set(T5, n);
            b.0 = T5;
        }
        if n < 0 {
            self.rv_set(T6, -1);
            b.1 = T6;
        }
        (a, b)
    }

    /// VALUE = 1 if the condition holds, otherwise 0
    pub fn r_flag(&mut self, cc: u8) {
        match self.compared {
            Compared::Number(a, 0) if matches!(cc, S | L | NS | GE) => {
                self.rv_down(A0, a.1, 31);
                if matches!(cc, NS | GE) {
                    self.rv_number(4, A0, A0, 1);
                }
            }
            Compared::Halves(a, b) => {
                assert!(matches!(cc, E | NE));
                self.rv_xor(A0, a, b);
                self.r_zero_flag(cc);
            }
            Compared::Nothing => panic!("nothing was compared"),
            Compared::Pairs(..) | Compared::Number(..) => {
                assert!(cc != S && cc != NS, "a sign needs a comparison with 0");
                let (a, b) = match self.compared {
                    Compared::Number(a, n) => self.r_number_aside(n, a),
                    Compared::Pairs(a, b) => (a, b),
                    _ => unreachable!(),
                };
                if matches!(cc, E | NE) {
                    self.rv_xor(T0, a.0, b.0);
                    self.rv_xor(T1, a.1, b.1);
                    self.rv_or(A0, T0, T1);
                    self.r_zero_flag(cc);
                } else {
                    let (a, b) = if matches!(cc, LE | G | A) { (b, a) } else { (a, b) };
                    // The upper halves decide, unless they are the same.
                    self.rv_below(T0, a.0, b.0);
                    self.rv_long(b.1 << 20 | a.1 << 15 | EQ << 12 | 8 << 7 | 0x63);
                    let kind = if matches!(cc, L | G | GE | LE) { 2 } else { 3 };
                    self.rv_long(b.1 << 20 | a.1 << 15 | kind << 12 | T0 << 7 | 0x33);
                    if matches!(cc, L | G | B | A) {
                        self.rv_move(A0, T0);
                    } else {
                        self.rv_number(4, A0, T0, 1);
                    }
                }
            }
        }
        self.rv_set(A1, 0);
    }

    fn r_zero_flag(&mut self, cc: u8) {
        if cc == E {
            self.rv_number(3, A0, A0, 1);
        } else {
            self.rv_below(A0, ZERO, A0);
        }
    }

    pub fn r_compare_number(&mut self, reg: u8, n: i32) {
        self.compared = Compared::Number(pair(reg), n);
    }
    pub fn r_compare_pair(&mut self) {
        self.compared = Compared::Pairs(pair(VALUE), pair(SECOND));
    }
    pub fn r_compare_mem_zero(&mut self, base: u8, at: i32) {
        self.rv_load_pair((T3, T4), pair(base).0, at);
        self.compared = Compared::Number((T3, T4), 0);
    }
    /// A truth needs only its lower half.
    pub fn r_test_truth(&mut self) {
        self.compared = Compared::Number((A0, ZERO), 0);
    }
    pub fn r_compare_stack_limit(&mut self) {
        self.compared = Compared::Halves(SP, LIMIT);
    }

    // ---- registers and memory ----

    pub fn r_load(&mut self, reg: u8, base: u8, at: i32) {
        self.rv_load_pair(pair(reg), pair(base).0, at);
    }
    pub fn r_store(&mut self, base: u8, at: i32, reg: u8) {
        self.rv_store_pair(pair(reg), pair(base).0, at);
    }
    pub fn r_swap(&mut self, reg: u8, base: u8, at: i32) {
        let base = pair(base).0;
        self.rv_load_pair((T3, T4), base, at);
        self.rv_store_pair(pair(reg), base, at);
        self.rv_copy_pair(pair(reg), (T3, T4));
    }
    pub fn r_address(&mut self, reg: u8, base: u8, at: i32) {
        let (to, from) = (pair(reg), pair(base));
        if to.0 != from.0 || at != 0 {
            self.rv_plus(to.0, from.0, at);
        }
        if to.1 != ZERO {
            self.rv_set(to.1, 0);
        }
    }
    pub fn r_move_reg(&mut self, to: u8, from: u8) {
        self.rv_copy_pair(pair(to), pair(from));
    }
    pub fn r_set(&mut self, reg: u8, n: i64) {
        let to = pair(reg);
        self.rv_set(to.0, n as i32);
        self.rv_set(to.1, (n >> 32) as i32);
    }
    fn r_push_pair(&mut self, from: (u32, u32)) {
        self.rv_plus(SP, SP, -8);
        self.rv_store_pair(from, SP, 0);
    }
    pub fn r_push(&mut self, reg: u8) {
        self.r_push_pair(pair(reg));
    }
    fn r_pop_pair(&mut self, to: (u32, u32)) {
        self.rv_load_pair(to, SP, 0);
        self.rv_plus(SP, SP, 8);
    }
    pub fn r_pop(&mut self, reg: u8) {
        self.r_pop_pair(pair(reg));
    }
    pub fn r_push_mem(&mut self, base: u8, at: i32) {
        self.rv_load_pair((T3, T4), pair(base).0, at);
        self.r_push_pair((T3, T4));
    }
    pub fn r_push_number(&mut self, n: i32) {
        if n == 0 {
            return self.r_push_pair((ZERO, ZERO));
        }
        self.rv_set(T3, n);
        if n < 0 {
            self.rv_set(T4, -1);
        }
        self.r_push_pair((T3, if n < 0 { T4 } else { ZERO }));
    }
    pub fn r_discard(&mut self, count: usize) {
        self.rv_plus(SP, SP, count as i32 * 8);
    }
    pub fn r_reserve(&mut self, count: usize) {
        self.rv_plus(SP, SP, count as i32 * -8);
    }
    pub fn r_enter(&mut self) {
        self.rv_plus(SP, SP, -16);
        self.rv_store(FP, SP, 0);
        self.rv_store(RA, SP, 8);
        self.rv_move(FP, SP);
    }
    pub fn r_leave(&mut self) {
        self.rv_move(SP, FP);
        self.rv_load(RA, SP, 8);
        self.rv_load(FP, SP, 0);
        self.rv_plus(SP, SP, 16);
        self.rv(RA << 15 | 0x67);
    }
    /// Where the program begins: there is nothing yet but the chip itself. The stack
    /// is at the top of memory, and the globals come right after the program. What is
    /// between them is free.
    /// With Wi-Fi another program has begun already. It gives the place of its doors in a0, keeps
    /// the rest of the memory for itself, and has cleared ours.
    fn r_begin_after(&mut self, global_bytes: usize) {
        // Where the stack begins and ends, and where the memory for everything else ends.
        let (top, low, end) = if self.older() {
            (xtensa::AIR_STACK_END, xtensa::AIR_STACK, xtensa::AIR_END)
        } else {
            (AIR_END, AIR_END - AIR_STACK, AIR_END - AIR_STACK)
        };
        self.rv_plus(T2, A0, 0);
        self.address_of(Goal::Global(0));
        self.rv_plus(GP, A0, MIDDLE);
        self.rv_set(SP, top);
        self.rv_set(LIMIT, low + 4096);
        self.rv_set(FP, 0);
        self.rv_set(T0, global_bytes as i32);
        self.rv_add(T0, T0, A0);
        self.rv_store(T0, GP, -MIDDLE);
        self.rv_set(T0, end);
        self.rv_store(T0, GP, 8 - MIDDLE);
        self.address_of(Goal::Global(DOORS * 8));
        self.rv_store(T2, A0, 0);
    }

    pub fn r_begin(&mut self, global_bytes: usize, fault: Label, air: bool) {
        if air {
            return self.r_begin_after(global_bytes);
        }
        if self.older() {
            self.rv_order(xtensa::BEGIN);
            self.address_of(Goal::Global(0));
            self.rv_plus(GP, A0, MIDDLE);
            self.rv_set(SP, xtensa::DATA_END);
            self.rv_set(LIMIT, xtensa::STACK_END + 2048);
            self.rv_set(FP, 0);
            return self.r_clear(global_bytes, xtensa::STACK_END);
        }
        self.rv(0x300 << 20 | 8 << 15 | 7 << 12 | 0x73); // no interruptions: csrci mstatus, 8
        self.rv_set(SP, MEMORY_END);
        self.rv_set(LIMIT, STACK_END + 2048);
        self.rv_set(FP, 0);
        self.code_address(fault);
        self.rv_plus(A0, A0, 1);
        self.rv(0x305 << 20 | A0 << 15 | 1 << 12 | 0x73); // csrw mtvec, a0
        self.address_of(Goal::Global(0));
        self.rv_plus(GP, A0, MIDDLE);
        self.r_clear(global_bytes, STACK_END);
    }

    /// The globals start as zero, and the rest of the memory is for use.
    fn r_clear(&mut self, global_bytes: usize, end: i32) {
        self.rv_set(T0, global_bytes as i32);
        self.rv_add(T0, T0, A0);
        let again = self.label();
        self.here(again);
        self.rv_store(ZERO, A0, 0);
        self.rv_plus(A0, A0, 4);
        self.rv_jump_if(LTU, A0, T0, again);
        self.rv_store(A0, GP, -MIDDLE);
        self.rv_set(T0, end);
        self.rv_store(T0, GP, 8 - MIDDLE);
    }

    // ---- whole numbers ----

    pub fn r_math(&mut self, op: Math, reg: u8, other: (u32, u32)) {
        let to = pair(reg);
        match op {
            Math::Move => self.rv_copy_pair(to, other),
            Math::Compare => self.compared = Compared::Pairs(to, other),
            _ => self.r_sum(What::Regs(op, to, to, other)),
        }
    }
    pub fn r_math_reg(&mut self, op: Math, reg: u8, other: u8) {
        self.r_math(op, reg, pair(other));
    }
    pub fn r_math_mem(&mut self, op: Math, reg: u8, base: u8, at: i32) {
        if op == Math::Move {
            return self.r_load(reg, base, at);
        }
        self.rv_load_pair((T3, T4), pair(base).0, at);
        self.r_math(op, reg, (T3, T4));
    }
    pub fn r_math_number(&mut self, op: Math, reg: u8, n: i32) {
        match op {
            Math::Compare => self.r_compare_number(reg, n),
            Math::Subtract if n != i32::MIN => self.r_math_number(Math::Add, reg, -n),
            Math::Add if (-2048..2048).contains(&n) => self.r_sum(What::Number(pair(reg), n)),
            _ => {
                self.rv_set(T3, n);
                self.rv_set(T4, n >> 31);
                self.r_math(op, reg, (T3, T4));
            }
        }
    }
    pub fn r_pair_math(&mut self, op: BinOp) {
        match op {
            BinOp::Add => self.r_math_reg(Math::Add, VALUE, SECOND),
            BinOp::Sub => self.r_math_reg(Math::Subtract, VALUE, SECOND),
            _ => self.r_sum(What::Multiply),
        }
    }
    pub fn r_negate(&mut self) {
        self.r_sum(What::Negate);
    }

    /// Write a sum, and remember where in case it has to be checked.
    fn r_sum(&mut self, what: What) {
        let from = self.code.len();
        self.r_write_sum(what, None);
        self.sum = Some(Sum { from, to: self.code.len(), what });
    }

    pub fn r_jump_overflow(&mut self, l: Label) {
        let sum = self.sum.take().filter(|s| s.to == self.code.len()).expect("a sum comes just before its check");
        self.code.truncate(sum.from);
        self.drop_fixes_from(sum.from);
        self.r_write_sum(sum.what, Some(l));
    }

    fn r_write_sum(&mut self, what: What, check: Option<Label>) {
        let checked = check.is_some();
        // When checking, the sign of T1 will tell.
        match what {
            What::Regs(Math::Add, to, a, b) => {
                let (a, b) = if to == b { (b, a) } else { (a, b) };
                if checked {
                    self.rv_xor(T0, a.1, b.1);
                    self.rv_move(T1, a.1);
                }
                if a == b {
                    self.rv_down(T2, a.0, 31);
                    self.rv_add(to.0, a.0, a.0);
                } else {
                    self.rv_add(to.0, a.0, b.0);
                    self.rv_below(T2, to.0, b.0);
                }
                self.rv_add(to.1, a.1, b.1);
                self.rv_add(to.1, to.1, T2);
                if checked {
                    self.rv_xor(T1, T1, to.1);
                    self.rv_number(4, T0, T0, -1);
                    self.rv_and(T1, T1, T0);
                }
            }
            What::Regs(_, to, a, b) => {
                assert!(to == a);
                if checked {
                    self.rv_xor(T0, a.1, b.1);
                    self.rv_move(T1, a.1);
                }
                self.rv_below(T2, a.0, b.0);
                self.rv_sub(to.0, a.0, b.0);
                self.rv_sub(to.1, a.1, b.1);
                self.rv_sub(to.1, to.1, T2);
                if checked {
                    self.rv_xor(T1, T1, to.1);
                    self.rv_and(T1, T1, T0);
                }
            }
            What::Number(to, n) => {
                if checked {
                    self.rv_move(T1, to.1);
                }
                if n != 0 {
                    self.rv_plus(to.0, to.0, n);
                    self.rv_number(3, T2, to.0, n);
                    self.rv_add(to.1, to.1, T2);
                    if n < 0 {
                        self.rv_plus(to.1, to.1, -1);
                    }
                }
                if checked && n < 0 {
                    self.rv_number(4, T0, to.1, -1);
                    self.rv_and(T1, T1, T0);
                } else if checked {
                    self.rv_number(4, T1, T1, -1);
                    self.rv_and(T1, T1, to.1);
                }
            }
            What::Negate => {
                if checked {
                    self.rv_move(T1, A1);
                }
                self.rv_below(T2, ZERO, A0);
                self.rv_sub(A0, ZERO, A0);
                self.rv_sub(A1, ZERO, A1);
                self.rv_sub(A1, A1, T2);
                if checked {
                    // Only the lowest number keeps its sign.
                    self.rv_and(T1, T1, A1);
                }
            }
            What::Multiply => {
                self.shared(if checked { Shared::MultiplyChecked } else { Shared::Multiply });
            }
        }
        if let Some(l) = check {
            self.rv_jump_if(LT, T1, ZERO, l);
        }
    }

    pub fn r_flip_truth(&mut self) {
        self.rv_number(4, A0, A0, 1);
    }
    pub fn r_add_one(&mut self) {
        self.r_write_sum(What::Number(pair(VALUE), 1), None);
    }
    pub fn r_choose(&mut self, smaller: bool) {
        let end = self.label();
        self.r_compare_pair();
        self.r_jump_if(if smaller { LE } else { GE }, end);
        self.r_move_reg(VALUE, SECOND);
        self.place(end);
    }
    pub fn r_bits_pair(&mut self, xor: bool) {
        let code = if xor { 4 << 12 } else { 7 << 12 };
        self.rv_regs(code, A0, A0, A2);
        self.rv_regs(code, A1, A1, A3);
    }
    pub fn r_shift_pair(&mut self, left: bool) {
        self.shared(if left { Shared::ShiftUp } else { Shared::ShiftDown });
    }
    pub fn r_shift_by(&mut self, left: bool, n: u32) {
        let (from, to) = if left { (A0, A1) } else { (A1, A0) };
        let (with, against) = if left { (1, 5) } else { (5, 1) };
        if n < 32 {
            self.rv_number(with, to, to, n as i32);
            self.rv_number(against, T0, from, 32 - n as i32);
            self.rv_or(to, to, T0);
            self.rv_number(with, from, from, n as i32);
        } else {
            self.rv_number(with, to, from, n as i32 - 32);
            self.rv_set(from, 0);
        }
    }
    pub fn r_divide_pair(&mut self) {
        self.shared(Shared::Divide);
    }

    // ---- real numbers ----

    /// Where a real register is, counted from gp.
    fn real_at(real: u8) -> i32 {
        REALS + real as i32 * 8
    }
    pub fn r_real_move(&mut self, to: u8, from: u8) {
        if to != from {
            self.rv_load_pair((T3, T4), GP, Self::real_at(from));
            self.rv_store_pair((T3, T4), GP, Self::real_at(to));
        }
    }
    pub fn r_real_from(&mut self, real: u8, reg: u8) {
        self.rv_store_pair(pair(reg), GP, Self::real_at(real));
    }
    pub fn r_real_to(&mut self, reg: u8, real: u8) {
        self.rv_load_pair(pair(reg), GP, Self::real_at(real));
    }
    pub fn r_real_load(&mut self, real: u8, base: u8, at: i32) {
        self.rv_load_pair((T3, T4), pair(base).0, at);
        self.rv_store_pair((T3, T4), GP, Self::real_at(real));
    }
    pub fn r_real_store(&mut self, base: u8, at: i32, real: u8) {
        self.rv_load_pair((T3, T4), GP, Self::real_at(real));
        self.rv_store_pair((T3, T4), pair(base).0, at);
    }
    pub fn r_real_load_item(&mut self, real: u8, fixed: i32) {
        self.r_item();
        self.rv_load_pair((T3, T4), T0, fixed);
        self.rv_store_pair((T3, T4), GP, Self::real_at(real));
    }
    pub fn r_real_zero(&mut self, real: u8) {
        self.rv_store_pair((ZERO, ZERO), GP, Self::real_at(real));
    }
    fn r_two_reals(&mut self, a: u8, b: u8) {
        self.rv_plus(T0, GP, Self::real_at(a));
        self.rv_plus(T1, GP, Self::real_at(b));
    }
    pub fn r_real_op(&mut self, op: BinOp, to: u8, other: u8) {
        self.r_two_reals(to, other);
        self.r_real_shared(op);
    }
    fn r_real_shared(&mut self, op: BinOp) {
        let rom = match op {
            BinOp::Add => Rom::Add,
            BinOp::Sub => Rom::Subtract,
            BinOp::Mul => Rom::Multiply,
            _ => Rom::Divide,
        };
        self.shared(Shared::Real(rom as u32));
    }
    pub fn r_real_op_mem(&mut self, op: BinOp, to: u8, base: u8, at: i32) {
        self.rv_plus(T1, pair(base).0, at);
        self.rv_plus(T0, GP, Self::real_at(to));
        self.r_real_shared(op);
    }
    /// T0 = something to compare with 0 in the way that this gives.
    fn r_real_compared(&mut self, op: BinOp, a: u8, b: u8) -> (u32, u32, u32) {
        self.r_two_reals(a, b);
        // Each of these answers so that not-a-number never fits its question.
        let (rom, jump) = match op {
            BinOp::Eq => (Rom::Equal, (EQ, T0, ZERO)),
            BinOp::Ne => (Rom::Equal, (NEQ, T0, ZERO)),
            BinOp::Lt => (Rom::Below, (LT, T0, ZERO)),
            BinOp::Le => (Rom::AtMost, (GTE, ZERO, T0)),
            BinOp::Gt => (Rom::Above, (LT, ZERO, T0)),
            _ => (Rom::AtLeast, (GTE, T0, ZERO)),
        };
        self.shared(Shared::RealCompare(rom as u32));
        jump
    }
    pub fn r_real_jump(&mut self, op: BinOp, a: u8, b: u8, when: bool, to: Label) {
        let (c, a, b) = self.r_real_compared(op, a, b);
        self.rv_jump_if(c ^ !when as u32, a, b, to);
    }
    /// Compare the reals whose bits are in the first two real registers.
    pub fn r_real_compare(&mut self, op: BinOp) {
        let (c, a, b) = self.r_real_compared(op, 0, 1);
        match c {
            EQ | NEQ => {
                self.rv_move(A0, T0);
                self.r_zero_flag(if c == EQ { E } else { NE });
            }
            _ => {
                self.rv_less(A0, a, b);
                if c == GTE {
                    self.r_flip_truth();
                }
            }
        }
        self.rv_set(A1, 0);
    }
    pub fn r_test_real_zero(&mut self) {
        self.rv_up(T3, A3, 1);
        self.rv_or(T3, T3, A2);
        self.compared = Compared::Number((T3, ZERO), 0);
    }
    pub fn r_flip_sign(&mut self) {
        self.rv_set(T0, i32::MIN);
        self.rv_xor(A1, A1, T0);
    }
    pub fn r_clear_sign(&mut self) {
        self.rv_up(A1, A1, 1);
        self.rv_down(A1, A1, 1);
    }
    pub fn r_whole_to_real(&mut self, real: u8) {
        self.rv_plus(T0, GP, Self::real_at(real));
        self.shared(Shared::FromWhole);
    }
    pub fn r_real_to_whole(&mut self) {
        self.shared(Shared::ToWhole);
    }

    // ---- lists and use counts ----

    /// T0 = VALUE + SECOND * 8
    fn r_item(&mut self) {
        self.rv_up(T0, A2, 3);
        self.rv_add(T0, T0, A0);
    }
    pub fn r_load_item(&mut self, fixed: i32) {
        self.r_item();
        self.rv_load_pair((A0, A1), T0, fixed);
    }
    pub fn r_item_address(&mut self, fixed: i32) {
        self.r_item();
        self.rv_plus(A0, T0, fixed);
        self.rv_set(A1, 0);
    }
    pub fn r_store_item(&mut self, fixed: i32) {
        self.r_item();
        self.rv_store_pair((A4, A5), T0, fixed);
    }
    // Counts stay so low that only their lower half matters.
    pub fn r_count_up(&mut self, base: u8, at: i32) {
        let (base, at) = self.rv_reach(pair(base).0, at, 4);
        self.rv_load(T3, base, at);
        self.rv_plus(T3, T3, 1);
        self.rv_store(T3, base, at);
    }
    pub fn r_unkeep(&mut self) {
        self.rv_load(T3, A0, 0);
        self.rv_plus(T3, T3, -1);
        self.rv_store(T3, A0, 0);
        self.compared = Compared::Number((T3, ZERO), 0);
    }
    pub fn r_compare_uses(&mut self) {
        self.rv_load(T3, A0, 0);
        self.compared = Compared::Number((T3, ZERO), 1);
    }

    // ---- for the runtime ----

    fn r_spot(&mut self, s: Spot, size: i32) -> (u32, i32) {
        let mut base = pair(s.base).0;
        if let Some(index) = s.eights {
            self.rv_up(T1, pair(index).0, 3);
            self.rv_add(T1, T1, base);
            base = T1;
        }
        self.rv_reach(base, s.at, size)
    }
    pub fn r_load_spot(&mut self, size: i32, reg: u8, s: Spot) {
        let to = pair(reg);
        let (base, at) = self.r_spot(s, size);
        if size == 8 {
            return self.rv_load_pair(to, base, at);
        }
        if size == 4 {
            self.r_in_turn();
            self.rv_load(to.0, base, at);
        } else {
            self.rv((at as u32) << 20 | base << 15 | 4 << 12 | to.0 << 7 | 0x03);
        }
        self.rv_set(to.1, 0);
    }
    pub fn r_store_spot(&mut self, size: i32, reg: u8, s: Spot) {
        let from = pair(reg);
        let (base, at) = self.r_spot(s, size);
        match size {
            8 => self.rv_store_pair(from, base, at),
            4 => {
                self.r_in_turn();
                self.rv_store(from.0, base, at);
            }
            _ => self.rv_store_size(0, from.0, base, at),
        }
    }
    pub fn r_real_spot(&mut self, load: bool, real: u8, s: Spot) {
        let (base, at) = self.r_spot(s, 8);
        if load {
            self.rv_load_pair((T3, T4), base, at);
            self.rv_store_pair((T3, T4), GP, Self::real_at(real));
        } else {
            self.rv_load_pair((T3, T4), GP, Self::real_at(real));
            self.rv_store_pair((T3, T4), base, at);
        }
    }
    /// Things of 4 bytes are mostly parts of the chip, and those have to be reached in order.
    /// Only the older chip needs to be told.
    fn r_in_turn(&mut self) {
        if self.older() {
            self.rv_long(0x0F);
        }
    }
    pub fn r_store_small(&mut self, size: i32) {
        if size == 4 {
            self.r_in_turn();
        }
        self.rv_store_size(if size == 4 { 2 } else { 0 }, A2, A0, 0);
    }
    pub fn r_call_reg(&mut self, reg: u8) {
        self.compared = Compared::Nothing;
        self.rv(pair(reg).0 << 15 | RA << 7 | 0x67);
    }
    /// Call something written elsewhere. Its address and what it takes are on the stack, and it
    /// gives a number with 32 bits. The stack may have to be moved a little for it.
    pub fn r_call_address(&mut self, count: usize) {
        self.compared = Compared::Nothing;
        self.rv_load(T2, SP, count as i32 * 8);
        for (n, reg) in [A0, A1, A2, A3, A4, A5].into_iter().enumerate().take(count) {
            self.rv_load(reg, SP, (count - 1 - n) as i32 * 8);
        }
        self.rv_plus(T0, SP, 0);
        self.rv(((-16i32 as u32) & 0xFFF) << 20 | SP << 15 | 7 << 12 | SP << 7 | 0x13); // andi sp, sp, -16
        self.rv_plus(SP, SP, -16);
        self.rv_store(T0, SP, 0);
        if self.older() {
            self.rv_order(xtensa::DOOR);
        } else {
            self.rv(T2 << 15 | RA << 7 | 0x67);
        }
        self.rv_load(SP, SP, 0);
        self.rv(0x41F << 20 | A0 << 15 | 5 << 12 | A1 << 7 | 0x13); // srai a1, a0, 31
        self.r_discard(count + 1);
    }
    pub fn r_copy(&mut self) {
        self.r_pop_pair((A2, A3)); // from
        self.r_pop_pair((A4, A5)); // to
        self.shared(Shared::Copy);
    }

    // ---- shared pieces ----

    fn shared(&mut self, what: Shared) {
        let l = match self.pieces.iter().find(|p| p.0 == what) {
            Some(p) => p.1,
            None => {
                let l = self.label();
                self.pieces.push((what, l));
                l
            }
        };
        self.r_call(l);
    }

    /// Call a function in the chip's ROM.
    fn r_rom(&mut self, address: u32) {
        if self.older() {
            return self.rv_order(xtensa::ROM + address - 0x40000000);
        }
        let low = (address << 20) as i32 >> 20;
        self.rv(address.wrapping_sub(low as u32) | T2 << 7 | 0x37);
        self.rv_long((low as u32) << 20 | T2 << 15 | RA << 7 | 0x67);
    }

    fn r_return(&mut self) {
        self.rv(RA << 15 | 0x67);
    }

    /// Write the shared pieces that were used, after everything else.
    pub fn r_finish(&mut self) {
        let mut n = 0;
        while n < self.pieces.len() {
            let (what, l) = self.pieces[n];
            n += 1;
            self.here(l);
            match what {
                Shared::Multiply => {
                    // The lower 64 bits of (a1:a0) * (a3:a2)
                    self.rv_mul(0, T0, A1, A2);
                    self.rv_mul(0, T1, A0, A3);
                    self.rv_mul(3, T2, A0, A2);
                    self.rv_mul(0, A0, A0, A2);
                    self.rv_add(A1, T0, T1);
                    self.rv_add(A1, A1, T2);
                    self.r_return();
                }
                Shared::MultiplyChecked => self.r_multiply_checked(),
                Shared::Divide => self.r_divide(),
                Shared::ShiftUp | Shared::ShiftDown => {
                    let left = what == Shared::ShiftUp;
                    let (from, to) = if left { (A0, A1) } else { (A1, A0) };
                    let (with, against) = if left { (1 << 12, 5 << 12) } else { (5 << 12, 1 << 12) };
                    let far = self.label();
                    self.rv_number(7, T0, A2, 32);
                    self.rv_jump_if(NEQ, T0, ZERO, far);
                    // Moving by 32 in two steps, because the chip can't at once.
                    self.rv_number(4, T0, A2, -1);
                    self.rv_number(if left { 5 } else { 1 }, T1, from, 1);
                    self.rv_regs(against, T1, T1, T0);
                    self.rv_regs(with, to, to, A2);
                    self.rv_or(to, to, T1);
                    self.rv_regs(with, from, from, A2);
                    self.r_return();
                    self.here(far);
                    self.rv_regs(with, to, from, A2);
                    self.rv_set(from, 0);
                    self.r_return();
                }
                Shared::Copy => self.r_copy_piece(),
                Shared::Real(rom) | Shared::RealCompare(rom) => {
                    self.r_save(what == Shared::Real(rom));
                    self.rv_load_pair((A0, A1), T0, 0);
                    self.rv_load_pair((A2, A3), T1, 0);
                    self.r_rom(rom);
                    if what == Shared::Real(rom) {
                        self.rv_load(T0, GP, SAVED + 28);
                        self.rv_store_pair((A0, A1), T0, 0);
                    } else {
                        self.rv_move(T0, A0);
                    }
                    self.r_restore(false);
                }
                Shared::FromWhole => {
                    self.r_save(true);
                    self.r_rom(Rom::FromWhole as u32);
                    self.rv_load(T0, GP, SAVED + 28);
                    self.rv_store_pair((A0, A1), T0, 0);
                    self.r_restore(false);
                }
                Shared::ToWhole => {
                    self.r_save(false);
                    self.r_rom(Rom::ToWhole as u32);
                    self.r_restore(true);
                }
            }
        }
    }

    /// Keep the registers that ROM functions change. Nothing can interrupt us.
    fn r_save(&mut self, place: bool) {
        for (n, reg) in [A0, A1, A2, A3, A4, A5, RA].into_iter().enumerate() {
            self.rv_store(reg, GP, SAVED + n as i32 * 4);
        }
        if place {
            self.rv_store(T0, GP, SAVED + 28);
        }
    }
    /// Bring them back, maybe except VALUE, and return.
    fn r_restore(&mut self, answer: bool) {
        for (n, reg) in [A0, A1, A2, A3, A4, A5, RA].into_iter().enumerate().skip(if answer { 2 } else { 0 }) {
            self.rv_load(reg, GP, SAVED + n as i32 * 4);
        }
        self.r_return();
    }

    /// 0: the lower half of a product, 1: the upper half with signs, 3: without, and
    /// 4 and 6: divide with signs, and the rest
    fn rv_mul(&mut self, kind: u32, to: u32, a: u32, b: u32) {
        self.rv_regs(1 << 25 | kind << 12, to, a, b);
    }

    /// VALUE = VALUE * SECOND; T1 is negative if that doesn't fit.
    fn r_multiply_checked(&mut self) {
        let (long, bad, plus) = (self.label(), self.label(), self.label());
        self.rv_down_sign(T0, A0, 31);
        self.rv_down_sign(T1, A2, 31);
        self.rv_jump_if(NEQ, T0, A1, long);
        self.rv_jump_if(NEQ, T1, A3, long);
        // Both are small, so it always fits.
        self.rv_mul(1, A1, A0, A2);
        self.rv_mul(0, A0, A0, A2);
        self.rv_set(T1, 0);
        self.r_return();

        // Multiply the sizes, without signs, and keep the sign in T6.
        self.here(long);
        self.rv_xor(T6, A1, A3);
        for (low, high, to) in [(A0, A1, (T2, T3)), (A2, A3, (T4, T5))] {
            // size = (n ^ sign) - sign, where the sign is 0 or -1
            self.rv_down_sign(T0, high, 31);
            self.rv_xor(to.0, low, T0);
            self.rv_xor(to.1, high, T0);
            self.rv_below(T1, to.0, T0);
            self.rv_sub(to.0, to.0, T0);
            self.rv_sub(to.1, to.1, T0);
            self.rv_sub(to.1, to.1, T1);
        }
        // (T3:T2) * (T5:T4): with two upper halves it can't fit.
        let one = self.label();
        self.rv_jump_if(EQ, T3, ZERO, one);
        self.rv_jump_if(NEQ, T5, ZERO, bad);
        self.here(one);
        self.rv_mul(3, T0, T3, T4);
        self.rv_mul(3, T1, T2, T5);
        self.rv_or(T0, T0, T1);
        self.rv_jump_if(NEQ, T0, ZERO, bad);
        self.rv_mul(0, T0, T3, T4);
        self.rv_mul(0, T1, T2, T5);
        self.rv_add(T0, T0, T1); // one of them is 0
        self.rv_mul(3, T1, T2, T4);
        self.rv_mul(0, A0, T2, T4);
        self.rv_add(A1, T0, T1);
        self.rv_jump_if(LTU, A1, T0, bad);
        // The size fits if it is below 2^63, or just that for a negative answer.
        self.rv_jump_if(GTE, T6, ZERO, plus);
        self.rv_below(T0, ZERO, A0);
        self.rv_sub(A0, ZERO, A0);
        self.rv_sub(A1, ZERO, A1);
        self.rv_sub(A1, A1, T0);
        self.rv_or(T0, A0, A1);
        self.rv_set(T1, 0);
        let good = self.label();
        self.rv_jump_if(EQ, T0, ZERO, good);
        self.rv_number(4, T1, A1, -1); // must be negative now
        self.here(good);
        self.r_return();
        self.here(plus);
        self.rv_move(T1, A1);
        self.r_return();
        self.here(bad);
        self.rv_set(T1, -1);
        self.r_return();
    }

    /// VALUE = VALUE / SECOND, and THIRD = the rest.
    fn r_divide(&mut self) {
        let long = self.label();
        self.rv_down_sign(T0, A0, 31);
        self.rv_down_sign(T1, A2, 31);
        self.rv_jump_if(NEQ, T0, A1, long);
        self.rv_jump_if(NEQ, T1, A3, long);
        self.rv_set(T0, -1);
        self.rv_jump_if(EQ, A2, T0, long); // the lowest number / -1 needs more bits
        self.rv_mul(6, A4, A0, A2);
        self.rv_mul(4, A0, A0, A2);
        self.rv_down_sign(A1, A0, 31);
        self.rv_down_sign(A5, A4, 31);
        self.r_return();
        self.here(long);
        self.r_save(false);
        self.r_rom(Rom::DivideWhole as u32);
        self.rv_store_pair((A0, A1), GP, SAVED + 32);
        for (n, reg) in [A0, A1, A2, A3].into_iter().enumerate() {
            self.rv_load(reg, GP, SAVED + n as i32 * 4);
        }
        self.r_rom(Rom::RestWhole as u32);
        self.rv_copy_pair((A4, A5), (A0, A1));
        self.rv_load_pair((A0, A1), GP, SAVED + 32);
        for (n, reg) in [(2, A2), (3, A3), (6, RA)] {
            self.rv_load(reg, GP, SAVED + n * 4);
        }
        self.r_return();
    }

    /// Copy A0 bytes from A2 to A4.
    fn r_copy_piece(&mut self) {
        let (many, few) = (self.label(), self.label());
        let (fours, ones, one, end) = (self.label(), self.label(), self.label(), self.label());
        self.rv_or(T0, A2, A4);
        self.rv_number(7, T0, T0, 3);
        self.rv_jump_if(NEQ, T0, ZERO, ones);
        // Four at a time first: parts such as the lights are waiting for it.
        self.rv_set(T1, 16);
        self.here(many);
        self.rv_jump_if(LTU, A0, T1, few);
        for at in [0, 4, 8, 12] {
            self.rv_load(T0, A2, at);
            self.rv_store(T0, A4, at);
        }
        self.rv_plus(A2, A2, 16);
        self.rv_plus(A4, A4, 16);
        self.rv_plus(A0, A0, -16);
        self.r_jump(many);
        self.here(few);
        self.rv_set(T1, 4);
        self.here(fours);
        self.rv_jump_if(LTU, A0, T1, ones);
        self.rv_load(T0, A2, 0);
        self.rv_store(T0, A4, 0);
        self.rv_plus(A2, A2, 4);
        self.rv_plus(A4, A4, 4);
        self.rv_plus(A0, A0, -4);
        self.r_jump(fours);
        self.here(ones);
        self.rv_add(T1, A2, A0);
        self.here(one);
        self.rv_jump_if(EQ, A2, T1, end);
        self.rv(A2 << 15 | 4 << 12 | T0 << 7 | 0x03);
        self.rv_store_size(0, T0, A4, 0);
        self.rv_plus(A2, A2, 1);
        self.rv_plus(A4, A4, 1);
        self.r_jump(one);
        self.here(end);
        self.r_return();
    }

    /// Where the chip goes when an instruction can't be done, such as reading memory
    /// that isn't there. VALUE = why, and the place on the stack.
    pub fn r_fault(&mut self, fault: Label, stop: Label) {
        if self.older() {
            self.here(fault);
            self.rv_order(xtensa::FAULT);
        } else {
            while !self.code.len().is_multiple_of(256) {
                self.code.push(0);
            }
            self.here(fault);
            self.rv(0x342 << 20 | 2 << 12 | A0 << 7 | 0x73); // csrr a0, mcause
            self.rv(0x341 << 20 | 2 << 12 | A2 << 7 | 0x73); // csrr a2, mepc
        }
        self.rv_set(A1, 0);
        self.rv_set(A3, 0);
        self.r_push(SECOND);
        self.r_push(VALUE);
        self.r_call(stop);
    }

    /// Sleep until something wakes the chip, which nothing does.
    pub fn r_rest(&mut self) {
        let again = self.label();
        self.here(again);
        if self.older() {
            self.rv_order(xtensa::REST);
        } else {
            self.rv_long(0x10500073); // wfi
        }
        self.r_jump(again);
    }

}

/// The 16-bit form of an instruction, if it has one.
fn short(i: u32) -> Option<u16> {
    let (op, to, kind, a, b, more) = (i & 0x7F, i >> 7 & 31, i >> 12 & 7, i >> 15 & 31, i >> 20 & 31, i >> 25);
    let n = i as i32 >> 20;
    let small = |r: u32| (8..16).contains(&r);
    let six = |n: i32| (n as u32 >> 5 & 1) << 12 | (n as u32 & 31) << 2;
    let bits = match (op, kind) {
        (0x13, 0) if to != 0 && n == 0 && a != 0 => 0x8002 | to << 7 | a << 2,
        (0x13, 0) if to != 0 && a == 0 && (-32..32).contains(&n) => 0x4001 | to << 7 | six(n),
        (0x13, 0) if to != 0 && a == to && n != 0 && (-32..32).contains(&n) => 0x0001 | to << 7 | six(n),
        (0x13, 0) if to == SP && a == SP && n != 0 && n % 16 == 0 && (-512..512).contains(&n) => {
            let n = n as u32;
            0x6101 | (n >> 9 & 1) << 12 | (n >> 4 & 1) << 6 | (n >> 6 & 1) << 5 | (n >> 7 & 3) << 3 | (n >> 5 & 1) << 2
        }
        (0x13, 0) if small(to) && a == SP && n > 0 && n < 1024 && n % 4 == 0 => {
            let n = n as u32;
            (n >> 4 & 3) << 11 | (n >> 6 & 15) << 7 | (n >> 2 & 1) << 6 | (n >> 3 & 1) << 5 | (to - 8) << 2
        }
        (0x13, 1) if to != 0 && a == to && b != 0 => 0x0002 | to << 7 | six(b as i32),
        (0x13, 5) if small(to) && a == to && b != 0 => {
            0x8001 | (more >> 5 & 1) << 10 | (to - 8) << 7 | six(b as i32)
        }
        (0x13, 7) if small(to) && a == to && (-32..32).contains(&n) => 0x8801 | (to - 8) << 7 | six(n),
        (0x37, _) if to != 0 && to != SP => {
            let n = i as i32 >> 12;
            if n == 0 || !(-32..32).contains(&n) {
                return None;
            }
            0x6001 | to << 7 | six(n)
        }
        (0x33, 0) if more == 0 && to != 0 && b != 0 && a == 0 => 0x8002 | to << 7 | b << 2,
        (0x33, 0) if more == 0 && to != 0 && b != 0 && a == to => 0x9002 | to << 7 | b << 2,
        (0x33, 0) if more == 0 && to != 0 && a != 0 && b == to => 0x9002 | to << 7 | a << 2,
        (0x33, 0) if more == 32 && small(to) && a == to && small(b) => 0x8C01 | (to - 8) << 7 | (b - 8) << 2,
        (0x33, 4 | 6 | 7) if more == 0 && small(to) && (a == to && small(b) || b == to && small(a)) => {
            let other = if a == to { b } else { a };
            let which = [1, 0, 2, 3][kind as usize - 4];
            0x8C01 | (to - 8) << 7 | which << 5 | (other - 8) << 2
        }
        (0x03, 2) if a == SP && to != 0 && (0..256).contains(&n) && n % 4 == 0 => {
            let n = n as u32;
            0x4002 | (n >> 5 & 1) << 12 | to << 7 | (n >> 2 & 7) << 4 | (n >> 6 & 3) << 2
        }
        (0x03, 2) if small(to) && small(a) && (0..128).contains(&n) && n % 4 == 0 => {
            let n = n as u32;
            0x4000 | (n >> 3 & 7) << 10 | (a - 8) << 7 | (n >> 2 & 1) << 6 | (n >> 6 & 1) << 5 | (to - 8) << 2
        }
        (0x23, 2) => {
            let n = (i as i32 >> 25 << 5) as u32 | to;
            if a == SP && n < 256 && n % 4 == 0 {
                0xC002 | (n >> 2 & 15) << 9 | (n >> 6 & 3) << 7 | b << 2
            } else if small(a) && small(b) && n < 128 && n % 4 == 0 {
                0xC000 | (n >> 3 & 7) << 10 | (a - 8) << 7 | (n >> 2 & 1) << 6 | (n >> 6 & 1) << 5 | (b - 8) << 2
            } else {
                return None;
            }
        }
        (0x67, 0) if n == 0 && a != 0 && to <= 1 => 0x8002 | to << 12 | a << 7,
        _ => return None,
    };
    Some(bits as u16)
}

#[cfg(test)]
mod tests {
    /// Prints pairs of an instruction and its short form, for checking with another tool.
    #[test]
    #[ignore]
    fn short_forms() {
        let mut x = 88172645463325252u64;
        for _ in 0..400000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let r = |n: u32| (x >> n) as u32 & 31;
            let op = [0x13, 0x13, 0x33, 0x33, 0x03, 0x23, 0x37, 0x67][(x >> 40) as usize & 7];
            let kind = if op == 0x03 || op == 0x23 { 2 } else if op == 0x67 { 0 } else { (x >> 43) as u32 & 7 };
            let (to, mut a, b) = (r(0), r(5), r(10));
            if x >> 46 & 3 != 0 && op != 0x23 && op != 0x03 {
                a = to;
            }
            if x >> 60 & 3 == 0 {
                a = 2;
            }
            let mut n = (x >> 20) as u32 & 0xFFF;
            if x >> 48 & 1 == 1 {
                n = (n as i32 % 64 - 32) as u32 & 0xFFF;
            }
            let i = match op {
                0x33 => (if x >> 50 & 1 == 1 && kind == 0 { 0x40000000 } else { 0 }) | b << 20 | a << 15 | kind << 12 | to << 7 | op,
                0x23 => (n >> 5) << 25 | b << 20 | a << 15 | 2 << 12 | (n & 31) << 7 | op,
                0x37 => n << 12 | to << 7 | op,
                0x13 if kind == 1 || kind == 5 => (if kind == 5 { (x >> 51) as u32 & 1 } else { 0 }) << 30 | (n & 31) << 20 | a << 15 | kind << 12 | to << 7 | op,
                _ => n << 20 | a << 15 | kind << 12 | to << 7 | op,
            };
            if let Some(s) = super::short(i) {
                println!("PAIR {i:08x} {s:04x}");
            }
        }
    }
}
