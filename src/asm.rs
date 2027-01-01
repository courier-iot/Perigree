//! Machine code, written by hand. Each instruction the compiler needs has a
//! neutral name here, with its form for x86-64 and for 64-bit ARM side by side.
//!
//! Both chips use the same stack layout: 8 bytes per value, growing downward,
//! with a function's values above the caller's frame and return addresses.
//! ARM insists that its own stack register stays a multiple of 16, so there
//! the program's stack uses an ordinary register (x28) instead.
//!
//! Registers: VALUE holds results; SECOND and THIRD help. SELF, KEPT1 to KEPT3,
//! TOP (of the stack) and FRAME survive calls. Another holds the stack's limit.

use crate::ast::BinOp;
use crate::riscv::{Compared, Shared, Sum};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Chip {
    X64,
    Arm64,
    /// 32-bit RISC-V, in small chips; see riscv.rs.
    Riscv,
    /// The older ESP32; see xtensa.rs.
    Xtensa,
}

pub type Label = usize;

// Registers are numbered as x86-64 does; arm() has their ARM numbers.
pub const VALUE: u8 = 0; // rax, x0
pub const SECOND: u8 = 1; // rcx, x1
pub const THIRD: u8 = 2; // rdx, x2
pub const SELF: u8 = 3; // rbx, x19
pub const TOP: u8 = 4; // rsp, x28
pub const FRAME: u8 = 5; // rbp, x29
pub const KEPT1: u8 = 12; // r12, x20
pub const KEPT2: u8 = 13; // r13, x21
pub const KEPT3: u8 = 14; // r14, x22
/// Four more on each: r8 to r11, or x24 to x27. Linux and Windows change the first
/// four, so what asks them for something saves those.
pub const KEPT_X64: [u8; 4] = [8, 9, 10, 11];
pub const KEPT_ARM: [u8; 4] = [16, 17, 18, 19];
/// Small chips have room for only one more.
pub const KEPT_RISCV: [u8; 1] = [16];
/// Real numbers have registers of their own: xmm0 to xmm15, or d0 to d15. Those up to
/// this one are for calculating, and 8 to 15 survive calls.
pub const REAL_TEMPS: u8 = 6;
pub const KEPT_REALS: [u8; 8] = [8, 9, 10, 11, 12, 13, 14, 15];

fn arm(reg: u8) -> u32 {
    match reg {
        VALUE | SECOND | THIRD => reg as u32,
        SELF => 19,
        TOP => 28,
        FRAME => 29,
        KEPT1..=KEPT3 | 16..=19 => reg as u32 + 8,
        _ => unreachable!("register {reg}"),
    }
}

/// ARM registers for passing things within one instruction's worth of code.
const T1: u32 = 16;
const T2: u32 = 17;
const LIMIT: u32 = 23;
const ZERO: u32 = 31;

/// How much stack each worker of a crew has, and how much of it is kept for the last calls. Its globals need a page above that.
pub const WORKER_STACK: usize = 16 << 20;
const WORKER_SPARE: usize = 1 << 20;

/// Conditions, as x86-64 numbers them. 'B' and 'A' are below and above, for
/// numbers without a sign; 'S' is negative.
pub const B: u8 = 0x2;
pub const AE: u8 = 0x3;
pub const E: u8 = 0x4;
pub const NE: u8 = 0x5;
pub const A: u8 = 0x7;
pub const S: u8 = 0x8;
pub const NS: u8 = 0x9;
pub const L: u8 = 0xC;
pub const GE: u8 = 0xD;
pub const LE: u8 = 0xE;
pub const G: u8 = 0xF;

fn arm_condition(cc: u8) -> u32 {
    match cc {
        E => 0,
        NE => 1,
        AE => 2,
        B => 3,
        S => 4,
        NS => 5,
        A => 8,
        GE => 10,
        L => 11,
        G => 12,
        LE => 13,
        _ => unreachable!("condition {cc}"),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Math {
    Move,
    Add,
    Subtract,
    Compare,
}

impl Math {
    /// The x86-64 form that reads its operand from a register or memory.
    fn x64(self) -> u8 {
        match self {
            Math::Move => 0x8B,
            Math::Add => 0x03,
            Math::Subtract => 0x2B,
            Math::Compare => 0x3B,
        }
    }
}

/// A place in memory: the address in one register, maybe eight times another, and more.
#[derive(Clone, Copy)]
pub struct Spot {
    pub base: u8,
    pub eights: Option<u8>,
    pub at: i32,
}

/// Places in the code to fill in once everything has its address.
#[derive(Clone, Copy)]
pub(crate) enum Goal {
    Label(Label),
    Data(usize),
    Global(usize),
    Import(usize),
    /// The same, but in ARM register 16.
    ImportAside(usize),
}

pub struct Asm {
    pub chip: Chip,
    pub code: Vec<u8>,
    pub data: Vec<u8>,
    /// Whether this is the workers' copy of the code; see crew.peri.
    pub lent: bool,
    pub imports: Vec<String>,
    labels: Vec<Option<usize>>,
    pub(crate) fixes: Vec<(usize, Goal)>,
    /// Whether the last sum was a multiplication, whose overflow ARM shows differently.
    multiplied: bool,
    /// ARM's conditional jumps reach 1 MB. This makes them reach 128 MB, with an
    /// extra instruction each, for programs with an enormous function.
    pub(crate) far: bool,
    /// For RISC-V; see riscv.rs.
    pub(crate) compared: Compared,
    pub(crate) sum: Option<Sum>,
    pub(crate) pieces: Vec<(Shared, Label)>,
    /// Whether this is inside a loop, where it pays to put jumps where they are quick.
    pub hot: bool,
    /// Where the code begins in memory, beyond a multiple of 32.
    pub begins: usize,
    /// The last comparison, from where to where. It counts as one with a jump right after it.
    pair: (usize, usize),
    /// A place in the frame that has the same as VALUE, and the end of the code for which that is so.
    same: (i32, usize),
    /// Where code ends that never goes on, so that nothing can come right after it.
    dead: usize,
    /// For ARM: the last copy of a real (its end, to, from), and the last sum of reals (its end, where it is).
    copied: (usize, u32, u32),
    summed: (usize, u32),
}

impl Asm {
    pub fn new(chip: Chip, far: bool) -> Asm {
        Asm {
            chip,
            code: vec![],
            data: vec![],
            lent: false,
            imports: vec![],
            labels: vec![],
            fixes: vec![],
            multiplied: false,
            far,
            compared: Compared::Nothing,
            sum: None,
            pieces: vec![],
            hot: false,
            begins: 0,
            pair: (0, 0),
            same: (0, usize::MAX),
            dead: usize::MAX,
            copied: (usize::MAX, 0, 0),
            summed: (usize::MAX, 0),
        }
    }

    fn x64(&self) -> bool {
        self.chip == Chip::X64
    }

    fn put(&mut self, bytes: &[u8]) {
        self.code.extend(bytes);
    }

    /// Many Intel processors are slow with jumps that cross a multiple of 32 bytes or end there. So inside loops, such
    /// a jump of so many bytes moves up a little, and a comparison right before it comes along.
    fn make_quick(&mut self, bytes: usize) {
        if !self.hot || !self.x64() {
            return;
        }
        let from = if self.pair.1 == self.code.len() { self.pair.0 } else { self.code.len() };
        let at = (from + self.begins) % 32;
        if at + (self.code.len() - from) + bytes < 32 {
            return;
        }
        const NOTHING: [&[u8]; 9] = [
            &[0x90],
            &[0x66, 0x90],
            &[0x0F, 0x1F, 0x00],
            &[0x0F, 0x1F, 0x40, 0x00],
            &[0x0F, 0x1F, 0x44, 0x00, 0x00],
            &[0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
            &[0x0F, 0x1F, 0x80, 0x00, 0x00, 0x00, 0x00],
            &[0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
            &[0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
        ];
        let compare = self.code.split_off(from);
        let mut left = 32 - at;
        while left > 0 {
            let n = left.min(9);
            self.put(NOTHING[n - 1]);
            left -= n;
        }
        self.code.extend(compare);
    }

    /// One ARM instruction; they are all 4 bytes.
    fn a64(&mut self, instruction: u32) {
        assert!(self.chip == Chip::Arm64, "this has no form for RISC-V");
        self.put(&instruction.to_le_bytes());
    }

    /// An ARM instruction with registers in the usual places: to, first, second.
    fn a64_regs(&mut self, instruction: u32, to: u32, first: u32, second: u32) {
        self.a64(instruction | second << 16 | first << 5 | to);
    }

    // ---- labels and addresses ----

    pub fn label(&mut self) -> Label {
        self.labels.push(None);
        self.labels.len() - 1
    }

    pub fn here(&mut self, l: Label) {
        self.compared = Compared::Nothing;
        self.sum = None;
        self.place(l);
    }

    /// The same in the middle of something, where nothing jumps to from elsewhere.
    pub(crate) fn place(&mut self, l: Label) {
        assert!(self.labels[l].is_none());
        self.pair = (0, 0);
        self.same.1 = usize::MAX;
        self.dead = usize::MAX;
        self.copied.0 = usize::MAX;
        self.summed.0 = usize::MAX;
        self.labels[l] = Some(self.code.len());
    }

    /// The next instruction needs the place of a label.
    pub(crate) fn later_here(&mut self, l: Label) {
        self.fixes.push((self.code.len(), Goal::Label(l)));
    }

    /// Forget those for instructions that are taken back.
    pub(crate) fn drop_fixes_from(&mut self, at: usize) {
        self.fixes.retain(|f| f.0 < at);
    }

    pub fn place_of(&self, l: Label) -> usize {
        self.labels[l].expect("every label is placed")
    }

    /// Four bytes to fill in later on x86-64.
    fn later(&mut self, goal: Goal) {
        self.fixes.push((self.code.len(), goal));
        self.put(&[0; 4]);
    }

    pub fn jump(&mut self, l: Label) {
        if self.riscv() {
            return self.r_jump(l);
        }
        if self.dead == self.code.len() {
            return;
        }
        if self.x64() {
            self.make_quick(5);
            self.put(&[0xE9]);
            self.later(Goal::Label(l));
        } else {
            self.fixes.push((self.code.len(), Goal::Label(l)));
            self.a64(0x14000000);
        }
        self.dead = self.code.len();
    }

    pub fn jump_if(&mut self, cc: u8, l: Label) {
        if self.riscv() {
            return self.r_jump_if(cc, l);
        }
        let same = self.same.1 == self.code.len();
        if self.x64() {
            self.make_quick(6);
            self.put(&[0x0F, 0x80 + cc]);
            self.later(Goal::Label(l));
        } else {
            self.a64_jump_if(arm_condition(cc), l);
        }
        if same {
            self.same.1 = self.code.len();
        }
    }

    fn a64_jump_if(&mut self, condition: u32, l: Label) {
        if self.far {
            // Skip an ordinary jump when the condition doesn't hold.
            self.a64(0x54000000 | 2 << 5 | condition ^ 1);
            self.jump(l);
            // The code goes on when the condition doesn't hold.
            self.dead = usize::MAX;
            return;
        }
        self.fixes.push((self.code.len(), Goal::Label(l)));
        self.a64(0x54000000 | condition);
    }

    /// Jump if the last sum on whole numbers didn't fit.
    pub fn jump_overflow(&mut self, l: Label) {
        if self.riscv() {
            return self.r_jump_overflow(l);
        }
        if self.x64() {
            self.make_quick(6);
            self.put(&[0x0F, 0x80]);
            self.later(Goal::Label(l));
        } else {
            // After multiplying, 'not equal' means it didn't fit; see pair_math.
            self.a64_jump_if(if self.multiplied { 1 } else { 6 }, l);
        }
    }

    pub fn call(&mut self, l: Label) {
        if self.riscv() {
            return self.r_call(l);
        }
        if self.x64() {
            self.put(&[0xE8]);
            self.later(Goal::Label(l));
        } else {
            self.fixes.push((self.code.len(), Goal::Label(l)));
            self.a64(0x94000000);
        }
    }

    /// VALUE = an address
    pub(crate) fn address_of(&mut self, goal: Goal) {
        if self.x64() {
            self.put(&[0x48, 0x8D, 0x05]);
            self.later(goal);
        } else {
            self.fixes.push((self.code.len(), goal));
            if self.riscv() {
                return self.r_address_later();
            }
            self.a64(0x90000000); // adrp x0: the 4 KB page
            self.a64(0x91000000); // add x0: the place in it
        }
    }

    pub fn code_address(&mut self, l: Label) {
        self.address_of(Goal::Label(l));
    }
    pub fn data_address(&mut self, offset: usize) {
        self.address_of(Goal::Data(offset));
    }
    /// Globals follow the data and start out as zero.
    pub fn global_address(&mut self, offset: usize) {
        if self.riscv() {
            return self.r_global_address(offset);
        }
        self.address_of(Goal::Global(offset));
    }

    /// Say where in the table of addresses each imported function went.
    pub fn move_imports(&mut self, places: &[usize]) {
        for (_, goal) in &mut self.fixes {
            if let Goal::Import(n) = goal {
                *n = places[*n];
            }
        }
    }

    /// Fill in every address, now that it's known where the parts will be.
    /// Gives false if a jump can't reach; then the program needs 'far' jumps.
    #[must_use]
    pub fn connect(&mut self, code_at: usize, data_at: usize, imports_at: usize) -> bool {
        for (at, goal) in std::mem::take(&mut self.fixes) {
            let to = match goal {
                Goal::Label(l) => code_at + self.place_of(l),
                Goal::Data(offset) => data_at + offset,
                Goal::Global(offset) => data_at + self.data.len() + offset,
                Goal::Import(n) | Goal::ImportAside(n) => imports_at + n * 8,
            } as i64;
            let from = (code_at + at) as i64;
            if self.x64() {
                let n = i32::try_from(to - from - 4).expect("program is under 2 GB");
                self.code[at..at + 4].copy_from_slice(&n.to_le_bytes());
                continue;
            }
            if self.riscv() {
                if !self.r_connect(at, from, to) {
                    return false;
                }
                continue;
            }
            let old = |at: usize| u32::from_le_bytes(self.code[at..at + 4].try_into().unwrap());
            let first = old(at);
            let steps = (to - from) / 4;
            let new = match first >> 24 {
                0x14 | 0x94 => {
                    assert!(steps.abs() < 1 << 25, "program is under 128 MB");
                    first | steps as u32 & 0x3FFFFFF
                }
                0x54 => {
                    if steps.abs() >= 1 << 18 {
                        return false;
                    }
                    first | (steps as u32 & 0x7FFFF) << 5
                }
                _ => {
                    let pages = (to >> 12) - (from >> 12);
                    let add = old(at + 4) | (to as u32 & 0xFFF) << 10;
                    self.code[at + 4..at + 8].copy_from_slice(&add.to_le_bytes());
                    first | (pages as u32 & 3) << 29 | (pages as u32 >> 2 & 0x7FFFF) << 5
                }
            };
            self.code[at..at + 4].copy_from_slice(&new.to_le_bytes());
        }
        true
    }

    // ---- registers and memory ----

    /// An x86-64 instruction whose operand is memory at [base + at].
    fn mem(&mut self, op: &[u8], reg: u8, base: u8, at: i32) {
        self.put(&[0x48 | (reg >> 3) << 2]);
        self.put(op);
        let short = i8::try_from(at).is_ok();
        self.put(&[if short { 0x40 } else { 0x80 } | (reg & 7) << 3 | base]);
        if base == TOP {
            self.put(&[0x24]);
        }
        if short {
            self.put(&[at as u8]);
        } else {
            self.put(&at.to_le_bytes());
        }
    }

    /// Load (or store) an ARM register at [base + at].
    fn a64_mem(&mut self, load: bool, reg: u32, base: u32, at: i32) {
        let bit = (load as u32) << 22;
        if at >= 0 && at % 8 == 0 && at < 32768 {
            self.a64(0xF9000000 | bit | (at as u32 / 8) << 10 | base << 5 | reg);
        } else if (-256..256).contains(&at) {
            self.a64(0xF8000000 | bit | (at as u32 & 0x1FF) << 12 | base << 5 | reg);
        } else {
            self.a64_set(T2, at as i64);
            self.a64_regs(0xF8206800 | bit, reg, base, T2);
        }
    }

    pub fn load(&mut self, reg: u8, base: u8, at: i32) {
        if self.riscv() {
            return self.r_load(reg, base, at);
        }
        if (reg, base) == (VALUE, FRAME) && self.same == (at, self.code.len()) {
            return; // it was stored there just now
        }
        if self.x64() {
            self.mem(&[0x8B], reg, base, at);
        } else {
            self.a64_mem(true, arm(reg), arm(base), at);
        }
    }

    pub fn store(&mut self, base: u8, at: i32, reg: u8) {
        if self.riscv() {
            return self.r_store(base, at, reg);
        }
        if self.x64() {
            self.mem(&[0x89], reg, base, at);
        } else {
            self.a64_mem(false, arm(reg), arm(base), at);
        }
        if (reg, base) == (VALUE, FRAME) {
            self.same = (at, self.code.len());
        }
    }

    /// Exchange a register with memory.
    pub fn swap(&mut self, reg: u8, base: u8, at: i32) {
        if self.riscv() {
            return self.r_swap(reg, base, at);
        }
        if self.x64() {
            self.mem(&[0x87], reg, base, at);
        } else {
            self.a64_mem(true, T1, arm(base), at);
            self.a64_mem(false, arm(reg), arm(base), at);
            self.a64_move(arm(reg), T1);
        }
    }

    /// reg = base + at
    pub fn address(&mut self, reg: u8, base: u8, at: i32) {
        if self.riscv() {
            return self.r_address(reg, base, at);
        }
        if self.x64() {
            self.mem(&[0x8D], reg, base, at);
        } else {
            self.a64_add(arm(reg), arm(base), at);
        }
    }

    /// Add to a register without touching the flags.
    fn a64_add(&mut self, to: u32, from: u32, n: i32) {
        let size = n.unsigned_abs();
        if size < 4096 {
            self.a64(if n < 0 { 0xD1000000 } else { 0x91000000 } | size << 10 | from << 5 | to);
        } else {
            self.a64_set(T2, n as i64);
            self.a64_regs(0x8B000000, to, from, T2);
        }
    }

    fn a64_move(&mut self, to: u32, from: u32) {
        self.a64_regs(0xAA0003E0, to, 0, from);
    }

    pub fn move_reg(&mut self, to: u8, from: u8) {
        if self.riscv() {
            return self.r_move_reg(to, from);
        }
        if self.x64() {
            self.put(&[0x48, 0x89, 0xC0 | from << 3 | to]);
        } else {
            self.a64_move(arm(to), arm(from));
        }
    }

    pub fn set(&mut self, reg: u8, n: i64) {
        if self.riscv() {
            return self.r_set(reg, n);
        }
        if !self.x64() {
            return self.a64_set(arm(reg), n);
        }
        if n == 0 {
            self.put(&[0x31, 0xC0 | (reg << 3) | reg]);
        } else if let Ok(n) = u32::try_from(n) {
            self.put(&[0xB8 + reg]);
            self.put(&n.to_le_bytes());
        } else if let Ok(n) = i32::try_from(n) {
            self.put(&[0x48, 0xC7, 0xC0 + reg]);
            self.put(&n.to_le_bytes());
        } else {
            self.put(&[0x48, 0xB8 + reg]);
            self.put(&n.to_le_bytes());
        }
    }

    /// ARM sets 16 bits at a time, starting from all zeros or all ones.
    fn a64_set(&mut self, reg: u32, n: i64) {
        let part = |i: u32| (n >> (i * 16)) as u32 & 0xFFFF;
        let count = |x: u32| (0..4).filter(|i| part(*i) == x).count();
        let ones = count(0xFFFF) > count(0);
        let common = if ones { 0xFFFF } else { 0 };
        let mut first = true;
        for i in 0..4 {
            if part(i) == common {
                continue;
            }
            let (op, bits) = match (first, ones) {
                (true, true) => (0x92800000, part(i) ^ 0xFFFF),
                (true, false) => (0xD2800000, part(i)),
                _ => (0xF2800000, part(i)),
            };
            self.a64(op | i << 21 | bits << 5 | reg);
            first = false;
        }
        if first {
            self.a64(if ones { 0x92800000 } else { 0xD2800000 } | reg);
        }
    }

    // ---- the stack ----

    fn a64_push(&mut self, reg: u32) {
        self.a64(0xF81F8C00 | 28 << 5 | reg);
    }
    fn a64_pop(&mut self, reg: u32) {
        self.a64(0xF8408400 | 28 << 5 | reg);
    }

    pub fn push(&mut self, reg: u8) {
        if self.riscv() {
            return self.r_push(reg);
        }
        if !self.x64() {
            return self.a64_push(arm(reg));
        }
        if reg >= 8 {
            self.put(&[0x41]);
        }
        self.put(&[0x50 + (reg & 7)]);
    }

    pub fn pop(&mut self, reg: u8) {
        if self.riscv() {
            return self.r_pop(reg);
        }
        if self.x64() {
            self.put(&[0x58 + reg]);
        } else {
            self.a64_pop(arm(reg));
        }
    }

    pub fn push_mem(&mut self, base: u8, at: i32) {
        if self.riscv() {
            return self.r_push_mem(base, at);
        }
        if self.x64() {
            self.mem(&[0xFF], 6, base, at);
        } else {
            self.a64_mem(true, T1, arm(base), at);
            self.a64_push(T1);
        }
    }

    pub fn push_number(&mut self, n: i32) {
        if self.riscv() {
            return self.r_push_number(n);
        }
        if !self.x64() {
            if n == 0 {
                return self.a64_push(ZERO);
            }
            self.a64_set(T1, n as i64);
            return self.a64_push(T1);
        }
        if n == 0 {
            self.put(&[0x6A, 0]);
        } else {
            self.put(&[0x68]);
            self.put(&n.to_le_bytes());
        }
    }

    /// Make room on the stack without clearing it.
    pub fn reserve(&mut self, count: usize) {
        let bytes = count as i32 * 8;
        if count == 0 {
        } else if self.riscv() {
            self.r_reserve(count);
        } else if self.x64() {
            self.put(&[0x48, 0x81, 0xEC]);
            self.put(&bytes.to_le_bytes());
        } else {
            self.a64_add(28, 28, -bytes);
        }
    }

    /// Take values off the stack without reading them.
    pub fn discard(&mut self, count: usize) {
        if self.riscv() {
            return self.r_discard(count);
        }
        if count == 0 {
            return;
        }
        if self.x64() {
            self.put(&[0x48, 0x81, 0xC4]);
            self.put(&(count as u32 * 8).to_le_bytes());
        } else {
            self.a64_add(28, 28, count as i32 * 8);
        }
    }

    /// Begin a function: save the caller's frame and start our own.
    pub fn enter(&mut self) {
        if self.riscv() {
            return self.r_enter();
        }
        if self.x64() {
            self.put(&[0x55, 0x48, 0x89, 0xE5]);
        } else {
            self.a64(0xA9BF0000 | 30 << 10 | 28 << 5 | 29); // push the frame and return address
            self.a64_move(29, 28);
        }
    }

    /// Go back to the caller.
    pub fn leave(&mut self) {
        if self.riscv() {
            return self.r_leave();
        }
        if self.x64() {
            self.put(&[0xC9, 0xC3]);
        } else {
            self.a64_move(28, 29);
            self.a64(0xA8C10000 | 30 << 10 | 28 << 5 | 29);
            self.a64(0xD65F03C0);
        }
    }

    /// Afterwards, condition B means the stack is full.
    /// A worker's globals are right above its stack, a fixed way from its limit.
    pub fn worker_global(&mut self, offset: usize) {
        let at = (WORKER_STACK - WORKER_SPARE) as i32 + offset as i32;
        if self.x64() {
            self.put(&[0x49, 0x8D, 0x87]); // lea rax, [r15 + at]
            self.put(&at.to_le_bytes());
        } else {
            self.a64_add(0, LIMIT, at);
        }
    }

    /// The bits of a number of four bytes in VALUE become those of a real, and the other way around.
    pub fn from_single(&mut self) {
        if self.x64() {
            self.put(&[0x66, 0x0F, 0x6E, 0xC0, 0xF3, 0x0F, 0x5A, 0xC0, 0x66, 0x48, 0x0F, 0x7E, 0xC0]);
        } else {
            [0x1E270000, 0x1E22C000, 0x9E660000].into_iter().for_each(|i| self.a64(i));
        }
    }
    pub fn to_single(&mut self) {
        if self.x64() {
            self.put(&[0x66, 0x48, 0x0F, 0x6E, 0xC0, 0xF2, 0x0F, 0x5A, 0xC0, 0x66, 0x0F, 0x7E, 0xC0]);
        } else {
            [0x9E670000, 0x1E624000, 0x1E260000].into_iter().for_each(|i| self.a64(i));
        }
    }

    /// Add SECOND to the 8 bytes at VALUE while no other core can touch them. VALUE gets what was there before.
    pub fn take(&mut self) {
        if self.x64() {
            self.put(&[0xF0, 0x48, 0x0F, 0xC1, 0x08, 0x48, 0x89, 0xC8]);
        } else {
            self.a64(0xC85FFC00 | T1); // ldaxr x16, [x0]
            self.a64(0x8B000000 | 1 << 16 | T1 << 5 | T2); // add x17, x16, x1
            self.a64(0xC8000000 | THIRD as u32 * 0x10000 | 0xFC00 | T2); // stlxr w2, x17, [x0]
            self.a64(0x35000000 | ((-3i32 as u32) & 0x7FFFF) << 5 | THIRD as u32); // cbnz w2, again
            self.a64_move(0, T1);
        }
    }

    /// Begin a thread on Linux that runs a function which never returns. VALUE is memory for its stack, with its globals above.
    pub fn worker(&mut self, function: Label) {
        let parent = self.label();
        // It shares everything with us.
        const FLAGS: i32 = 0x50F00;
        if self.x64() {
            KEPT_X64.into_iter().for_each(|r| self.push(r));
            self.put(&[0x48, 0x8D, 0xB0]); // lea rsi, [rax + size]
            self.put(&(WORKER_STACK as i32).to_le_bytes());
            self.put(&[0xBF]); // mov edi, flags
            self.put(&FLAGS.to_le_bytes());
            self.put(&[0x31, 0xD2, 0x45, 0x31, 0xD2, 0x45, 0x31, 0xC0]); // rdx, r10 and r8 = 0
            self.put(&[0xB8, 56, 0, 0, 0, 0x0F, 0x05]);
            self.test(VALUE);
            self.jump_if(NE, parent);
            self.worker_begins();
            self.call(function);
            self.here(parent);
            for (n, reg) in KEPT_X64.into_iter().rev().enumerate() {
                self.load(reg, TOP, n as i32 * 8);
            }
            self.discard(4);
        } else {
            self.a64_add(1, 0, WORKER_STACK as i32);
            for (reg, n) in [(0, FLAGS as i64), (2, 0), (3, 0), (4, 0), (8, 220)] {
                self.a64_set(reg, n);
            }
            self.a64(0xD4000001);
            self.test(VALUE);
            self.jump_if(NE, parent);
            self.a64_move(28, 1);
            self.worker_begins();
            // Code that isn't ours, like forge.c, uses the processor's own stack. It gets the lower half of what is spare.
            self.a64_add(T1, LIMIT, -(WORKER_SPARE as i32) / 2);
            self.a64(0x91000000 | T1 << 5 | 31);
            self.call(function);
            self.here(parent);
        }
    }

    /// Where a new thread that the system made begins, on Windows and Android.
    pub fn worker_entry(&mut self, function: Label) {
        if self.x64() {
            // The globals go to the beginning of the stack, page by page.
            self.put(&[0x48, 0x81, 0xE4, 0, 0xF0, 0xFF, 0xFF]); // and rsp, -4096
            self.put(&[0x48, 0x81, 0xEC, 0, 0x10, 0, 0]); // sub rsp, 4096
            self.put(&[0x48, 0x83, 0x0C, 0x24, 0]); // or qword [rsp], 0
        } else {
            self.a64_add(28, 0, WORKER_STACK as i32);
        }
        self.worker_begins();
        self.call(function);
    }

    /// TOP is at the globals of a new worker, so everything else follows from that.
    fn worker_begins(&mut self) {
        let down = (WORKER_STACK - WORKER_SPARE) as i32;
        if self.x64() {
            self.limit_below_top(down);
        } else {
            self.a64_add(LIMIT, 28, -down);
        }
    }

    pub fn compare_stack_limit(&mut self) {
        if self.riscv() {
            return self.r_compare_stack_limit();
        }
        if self.x64() {
            self.put(&[0x4C, 0x39, 0xFC]);
        } else {
            self.a64_compare(28, LIMIT);
        }
    }

    /// The stack may grow by this much from here.
    pub fn limit_below_top(&mut self, size: i32) {
        assert!(self.x64());
        self.put(&[0x4C, 0x8D, 0xBC, 0x24]);
        self.put(&(-size).to_le_bytes());
    }

    /// Linux usually gives only 8 MB, so get a bigger stack and move there.
    pub fn linux_stack(&mut self, size: u32) {
        // mmap(0, size, read and write, private + anonymous + no reserve, -1, 0)
        // A negative answer means there's no room, so keep the stack we have.
        let (small, ready) = (self.label(), self.label());
        if self.x64() {
            self.put(&[0x31, 0xFF, 0xBE]);
            self.put(&size.to_le_bytes());
            self.put(&[0xBA, 3, 0, 0, 0, 0x41, 0xBA, 0x22, 0x40, 0, 0, 0x49, 0x83, 0xC8, 0xFF, 0x45, 0x31, 0xC9]);
            self.put(&[0xB8, 9, 0, 0, 0, 0x0F, 0x05]);
            self.test(VALUE);
            self.jump_if(S, small);
            self.put(&[0x48, 0x8D, 0xA0]); // rsp = rax + size
            self.put(&size.to_le_bytes());
            self.put(&[0x4C, 0x8D, 0xB8, 0, 0, 0x10, 0]); // r15 = rax + 1 MB
            self.jump(ready);
            self.here(small);
            self.limit_below_top(6 << 20);
        } else {
            for (reg, n) in [(0, 0), (1, size as i64), (2, 3), (3, 0x4022), (4, -1), (5, 0), (8, 222)] {
                self.a64_set(reg, n);
            }
            self.a64(0xD4000001);
            self.test(VALUE);
            self.jump_if(S, small);
            self.a64_add(28, 0, size as i32);
            self.a64_add(LIMIT, 0, 1 << 20);
            self.jump(ready);
            self.here(small);
            self.a64(0x91000000 | 31 << 5 | 28); // x28 = sp
            self.a64_add(LIMIT, 28, -6 << 20);
        }
        self.here(ready);
    }

    // ---- whole numbers ----

    fn a64_compare(&mut self, a: u32, b: u32) {
        self.a64_regs(0xEB000000, ZERO, a, b);
    }

    fn a64_compare_number(&mut self, reg: u32, n: i32) {
        self.a64_math_number(Math::Compare, reg, n);
    }

    fn a64_math(&mut self, op: Math, to: u32, first: u32, second: u32) {
        self.multiplied = false;
        match op {
            Math::Move => self.a64_move(to, second),
            Math::Add => self.a64_regs(0xAB000000, to, first, second),
            Math::Subtract => self.a64_regs(0xEB000000, to, first, second),
            Math::Compare => self.a64_compare(first, second),
        }
    }

    fn a64_math_number(&mut self, op: Math, reg: u32, n: i32) {
        self.multiplied = false;
        if n.unsigned_abs() >= 4096 {
            self.a64_set(T1, n as i64);
            return self.a64_math(op, reg, reg, T1);
        }
        // Adding a negative number is subtracting a positive one.
        let add = (op == Math::Add) != (n < 0);
        let to = if op == Math::Compare { ZERO } else { reg };
        let code = if add { 0xB1000000 } else { 0xF1000000 };
        self.a64(code | n.unsigned_abs() << 10 | reg << 5 | to);
    }

    pub fn math_reg(&mut self, op: Math, reg: u8, other: u8) {
        if self.riscv() {
            return self.r_math_reg(op, reg, other);
        }
        if self.x64() {
            let from = self.code.len();
            self.put(&[0x48 | (reg >> 3) << 2 | other >> 3, op.x64(), 0xC0 | (reg & 7) << 3 | other & 7]);
            self.compares(op, from);
        } else {
            self.a64_math(op, arm(reg), arm(reg), arm(other));
        }
    }

    pub fn math_mem(&mut self, op: Math, reg: u8, base: u8, at: i32) {
        if self.riscv() {
            return self.r_math_mem(op, reg, base, at);
        }
        if self.x64() {
            let from = self.code.len();
            self.mem(&[op.x64()], reg, base, at);
            self.compares(op, from);
        } else {
            self.a64_mem(true, T1, arm(base), at);
            self.a64_math(op, arm(reg), arm(reg), T1);
        }
    }

    /// The same for any register.
    pub fn math_reg_number(&mut self, op: Math, reg: u8, n: i32) {
        if self.riscv() {
            return self.r_math_number(op, reg, n);
        }
        if reg == VALUE {
            return self.math_number(op, n);
        }
        if !self.x64() {
            return self.a64_math_number(op, arm(reg), n);
        }
        let form = match op {
            Math::Add => 0xC0,
            Math::Subtract => 0xE8,
            Math::Compare => 0xF8,
            Math::Move => unreachable!("use set"),
        } | reg & 7;
        let from = self.code.len();
        self.put(&[0x48 | reg >> 3]);
        if let Ok(n) = i8::try_from(n) {
            self.put(&[0x83, form, n as u8]);
        } else {
            self.put(&[0x81, form]);
            self.put(&n.to_le_bytes());
        }
        self.compares(op, from);
    }

    fn compares(&mut self, op: Math, from: usize) {
        if matches!(op, Math::Compare) {
            self.pair = (from, self.code.len());
        }
    }

    pub fn math_number(&mut self, op: Math, n: i32) {
        if self.riscv() {
            return self.r_math_number(op, VALUE, n);
        }
        let same = matches!(op, Math::Compare) && self.same.1 == self.code.len();
        self.math_value(op, n);
        if same {
            self.same.1 = self.code.len();
        }
    }

    fn math_value(&mut self, op: Math, n: i32) {
        if !self.x64() {
            return self.a64_math_number(op, 0, n);
        }
        let number_form = match op {
            Math::Add => 0xC0,
            Math::Subtract => 0xE8,
            Math::Compare => 0xF8,
            Math::Move => unreachable!("use set"),
        };
        let from = self.code.len();
        if let Ok(n) = i8::try_from(n) {
            self.put(&[0x48, 0x83, number_form, n as u8]);
        } else {
            self.put(&[0x48, 0x81, number_form]);
            self.put(&n.to_le_bytes());
        }
        self.compares(op, from);
    }

    /// VALUE = VALUE with SECOND added, taken away or multiplied
    pub fn pair_math(&mut self, op: BinOp) {
        if self.riscv() {
            return self.r_pair_math(op);
        }
        if self.x64() {
            return self.put(match op {
                BinOp::Add => &[0x48, 0x01, 0xC8],
                BinOp::Sub => &[0x48, 0x29, 0xC8],
                _ => &[0x48, 0x0F, 0xAF, 0xC1],
            });
        }
        match op {
            BinOp::Add => self.a64_math(Math::Add, 0, 0, 1),
            BinOp::Sub => self.a64_math(Math::Subtract, 0, 0, 1),
            _ => {
                // It fits if the upper half only repeats the lower half's sign.
                self.a64_regs(0x9B407C00, T1, 0, 1); // smulh
                self.a64_regs(0x9B007C00, 0, 0, 1); // mul
                self.a64_regs(0xEB80FC00, ZERO, T1, 0); // cmp x16, x0, asr 63
                self.multiplied = true;
            }
        }
    }

    pub fn compare_pair(&mut self) {
        if self.riscv() {
            return self.r_compare_pair();
        }
        if self.x64() {
            self.put(&[0x48, 0x39, 0xC8]);
        } else {
            self.a64_compare(0, 1);
        }
    }

    pub fn compare_small(&mut self, reg: u8, n: i8) {
        if self.riscv() {
            return self.r_compare_number(reg, n as i32);
        }
        if self.x64() {
            self.put(&[0x48, 0x83, 0xF8 + reg, n as u8]);
        } else {
            self.a64_compare_number(arm(reg), n as i32);
        }
    }

    pub fn compare_mem_zero(&mut self, base: u8, at: i32) {
        if self.riscv() {
            return self.r_compare_mem_zero(base, at);
        }
        if self.x64() {
            self.mem(&[0x83], 7, base, at);
            self.put(&[0]);
        } else {
            self.a64_mem(true, T1, arm(base), at);
            self.a64_compare_number(T1, 0);
        }
    }

    /// Compare a register with zero.
    pub fn test(&mut self, reg: u8) {
        if self.riscv() {
            return self.r_compare_number(reg, 0);
        }
        if self.x64() {
            self.put(&[0x48, 0x85, 0xC0 | reg << 3 | reg]);
        } else {
            self.a64_compare_number(arm(reg), 0);
        }
    }

    /// The same for a truth in VALUE.
    pub fn test_truth(&mut self) {
        if self.riscv() {
            return self.r_test_truth();
        }
        if self.x64() {
            self.put(&[0x85, 0xC0]);
        } else {
            self.test(VALUE);
        }
    }

    /// VALUE = 1 if the condition holds, otherwise 0
    pub fn flag(&mut self, cc: u8) {
        if self.riscv() {
            return self.r_flag(cc);
        }
        if self.x64() {
            self.put(&[0x0F, 0x90 + cc, 0xC0, 0x0F, 0xB6, 0xC0]);
        } else {
            self.a64_flag(arm_condition(cc));
        }
    }

    fn a64_flag(&mut self, condition: u32) {
        // 'Set' is written as an increase of zero unless the opposite holds.
        self.a64(0x9A9F07E0 | (condition ^ 1) << 12);
    }

    /// Swap true and false in VALUE.
    pub fn flip_truth(&mut self) {
        if self.riscv() {
            return self.r_flip_truth();
        }
        if self.x64() {
            self.put(&[0x83, 0xF0, 1]);
        } else {
            self.a64(0xD2400000); // eor x0, x0, 1
        }
    }

    pub fn negate(&mut self) {
        if self.riscv() {
            return self.r_negate();
        }
        if self.x64() {
            self.put(&[0x48, 0xF7, 0xD8]);
        } else {
            self.a64_math(Math::Subtract, 0, ZERO, 0);
        }
    }

    pub fn add_one(&mut self) {
        if self.riscv() {
            return self.r_add_one();
        }
        if self.x64() {
            self.put(&[0x48, 0xFF, 0xC0]);
        } else {
            self.a64_add(0, 0, 1);
        }
    }

    /// VALUE = the smaller (or larger) of VALUE and SECOND
    pub fn choose(&mut self, smaller: bool) {
        if self.riscv() {
            return self.r_choose(smaller);
        }
        let swap = if smaller { G } else { L };
        self.compare_pair();
        if self.x64() {
            self.put(&[0x48, 0x0F, 0x40 + swap, 0xC1]);
        } else {
            self.a64_regs(0x9A800000 | arm_condition(swap) << 12, 0, 1, 0);
        }
    }

    pub fn and_pair(&mut self) {
        if self.riscv() {
            return self.r_bits_pair(false);
        }
        if self.x64() {
            self.put(&[0x48, 0x21, 0xC8]);
        } else {
            self.a64_regs(0x8A000000, 0, 0, 1);
        }
    }

    pub fn xor_pair(&mut self) {
        if self.riscv() {
            return self.r_bits_pair(true);
        }
        if self.x64() {
            self.put(&[0x48, 0x31, 0xC8]);
        } else {
            self.a64_regs(0xCA000000, 0, 0, 1);
        }
    }

    pub fn shift_pair(&mut self, left: bool) {
        if self.riscv() {
            return self.r_shift_pair(left);
        }
        if self.x64() {
            self.put(&[0x48, 0xD3, if left { 0xE0 } else { 0xE8 }]);
        } else {
            self.a64_regs(if left { 0x9AC02000 } else { 0x9AC02400 }, 0, 0, 1);
        }
    }

    /// Divide VALUE by SECOND, leaving the rest in THIRD.
    pub fn divide_pair(&mut self) {
        if self.riscv() {
            return self.r_divide_pair();
        }
        if self.x64() {
            self.put(&[0x48, 0x99, 0x48, 0xF7, 0xF9]);
        } else {
            self.a64_regs(0x9AC00C00, T1, 0, 1); // sdiv
            self.a64_regs(0x9B008000, 2, T1, 1); // msub: x2 = x0 - x16 * x1
            self.a64_move(0, T1);
        }
    }

    // Dividing by a known number; see divide() in native.rs.

    /// THIRD = the upper half of VALUE times THIRD
    pub fn multiply_high(&mut self) {
        if self.x64() {
            self.put(&[0x48, 0xF7, 0xEA]);
        } else {
            self.a64_regs(0x9B407C00, 2, 0, 2);
        }
    }

    /// Add SECOND to THIRD, or take it away.
    pub fn adjust_high(&mut self, add: bool) {
        if self.x64() {
            self.put(&[0x48, if add { 0x01 } else { 0x29 }, 0xCA]);
        } else {
            self.a64_regs(if add { 0x8B000000 } else { 0xCB000000 }, 2, 2, 1);
        }
    }

    /// Shift THIRD down into VALUE, adding one if negative to round toward zero.
    pub fn finish_divide(&mut self, shift: u8) {
        if self.x64() {
            if shift > 0 {
                self.put(&[0x48, 0xC1, 0xFA, shift]);
            }
            self.put(&[0x48, 0x89, 0xD0, 0x48, 0xC1, 0xE8, 63, 0x48, 0x01, 0xD0]);
        } else {
            if shift > 0 {
                self.a64(0x9340FC00 | (shift as u32) << 16 | 2 << 5 | 2);
            }
            self.a64_regs(0x8B400000 | 63 << 10, 0, 2, 2); // x0 = x2 + (x2 >> 63)
        }
    }

    /// VALUE = SECOND - VALUE * n
    pub fn rest_of(&mut self, n: i32) {
        if self.x64() {
            self.put(&[0x48, 0x69, 0xC0]);
            self.put(&n.to_le_bytes());
            self.put(&[0x48, 0x29, 0xC1, 0x48, 0x89, 0xC8]);
        } else {
            self.a64_set(T1, n as i64);
            self.a64_regs(0x9B008000 | 1 << 10, 0, 0, T1);
        }
    }

    // ---- real numbers ----

    /// An x86-64 instruction on two real registers.
    fn sse(&mut self, prefix: u8, op: u8, reg: u8, other: u8) {
        self.put(&[prefix]);
        let high = (reg >> 3) << 2 | other >> 3;
        if high != 0 {
            self.put(&[0x40 | high]);
        }
        self.put(&[0x0F, op, 0xC0 | (reg & 7) << 3 | other & 7]);
    }

    /// The same between a real register and memory at [base + at].
    fn sse_mem(&mut self, op: u8, reg: u8, base: u8, at: i32) {
        self.put(&[0xF2]);
        if reg >= 8 {
            self.put(&[0x44]);
        }
        let short = i8::try_from(at).is_ok();
        self.put(&[0x0F, op, if short { 0x40 } else { 0x80 } | (reg & 7) << 3 | base]);
        if base == TOP {
            self.put(&[0x24]);
        }
        if short {
            self.put(&[at as u8]);
        } else {
            self.put(&at.to_le_bytes());
        }
    }

    fn sse_code(op: BinOp) -> u8 {
        match op {
            BinOp::Add => 0x58,
            BinOp::Sub => 0x5C,
            BinOp::Mul => 0x59,
            _ => 0x5E,
        }
    }

    fn a64_real_mem(&mut self, load: bool, real: u32, base: u32, at: i32) {
        let bit = (load as u32) << 22;
        if at >= 0 && at % 8 == 0 && at < 32768 {
            self.a64(0xFD000000 | bit | (at as u32 / 8) << 10 | base << 5 | real);
        } else if (-256..256).contains(&at) {
            self.a64(0xFC000000 | bit | (at as u32 & 0x1FF) << 12 | base << 5 | real);
        } else {
            self.a64_set(T2, at as i64);
            self.a64_regs(0xFC206800 | bit, real, base, T2);
        }
    }

    pub fn real_move(&mut self, to: u8, from: u8) {
        if self.riscv() {
            return self.r_real_move(to, from);
        }
        if to == from {
            return;
        }
        if self.x64() {
            self.sse(0x66, 0x28, to, from);
        } else {
            self.a64(0x1E604000 | (from as u32) << 5 | to as u32);
            self.copied = (self.code.len(), to as u32, from as u32);
        }
    }

    /// Copy a real that nothing needs afterwards, so that it can also be worked out where it goes.
    pub fn real_give(&mut self, to: u8, from: u8) {
        if self.chip == Chip::Arm64 && self.summed == (self.code.len(), from as u32) {
            let at = self.code.len() - 4;
            self.code[at] = self.code[at] & !31 | to;
            return;
        }
        self.real_move(to, from);
    }

    /// A number that fits in an instruction, which only ARM has.
    pub fn real_number(&mut self, to: u8, n: f64) -> bool {
        let bits = n.to_bits();
        let power = (bits >> 52 & 0x7FF) as i64 - 1023;
        if self.chip != Chip::Arm64 || bits << 16 != 0 || !(-3..=4).contains(&power) {
            return false;
        }
        let short = (bits >> 56 & 0x80) | ((power + 7) as u64 & 7) << 4 | (bits >> 48 & 15);
        self.a64(0x1E601000 | (short as u32) << 13 | to as u32);
        true
    }

    /// Bring the bits of a real from an ordinary register.
    pub fn real_from(&mut self, real: u8, reg: u8) {
        if self.riscv() {
            return self.r_real_from(real, reg);
        }
        if self.x64() {
            self.put(&[0x66, 0x48 | (real >> 3) << 2 | reg >> 3, 0x0F, 0x6E, 0xC0 | (real & 7) << 3 | reg & 7]);
        } else {
            self.a64(0x9E670000 | arm(reg) << 5 | real as u32);
        }
    }

    /// Bring the bits of a real to an ordinary register.
    pub fn real_to(&mut self, reg: u8, real: u8) {
        if self.riscv() {
            return self.r_real_to(reg, real);
        }
        if self.x64() {
            self.put(&[0x66, 0x48 | (real >> 3) << 2 | reg >> 3, 0x0F, 0x7E, 0xC0 | (real & 7) << 3 | reg & 7]);
        } else {
            self.a64(0x9E660000 | (real as u32) << 5 | arm(reg));
        }
    }

    pub fn real_load(&mut self, real: u8, base: u8, at: i32) {
        if self.riscv() {
            return self.r_real_load(real, base, at);
        }
        if self.x64() {
            self.sse_mem(0x10, real, base, at);
        } else {
            self.a64_real_mem(true, real as u32, arm(base), at);
        }
    }

    pub fn real_store(&mut self, base: u8, at: i32, real: u8) {
        if self.riscv() {
            return self.r_real_store(base, at, real);
        }
        if self.x64() {
            self.sse_mem(0x11, real, base, at);
        } else {
            self.a64_real_mem(false, real as u32, arm(base), at);
        }
    }

    pub fn real_zero(&mut self, real: u8) {
        if self.riscv() {
            return self.r_real_zero(real);
        }
        if self.x64() {
            self.sse(0x66, 0xEF, real, real);
        } else {
            self.a64(0x9E670000 | ZERO << 5 | real as u32);
        }
    }

    /// Add to a real register, take away from it, multiply or divide it.
    pub fn real_op(&mut self, op: BinOp, to: u8, other: u8) {
        if self.riscv() {
            return self.r_real_op(op, to, other);
        }
        if self.x64() {
            return self.sse(0xF2, Self::sse_code(op), to, other);
        }
        let code = match op {
            BinOp::Add => 0x1E602800,
            BinOp::Sub => 0x1E603800,
            BinOp::Mul => 0x1E600800,
            _ => 0x1E601800,
        };
        let (to, mut first, mut other) = (to as u32, to as u32, other as u32);
        if self.copied.0 == self.code.len() && self.copied.1 == to {
            // Those need no copy before them.
            self.code.truncate(self.code.len() - 4);
            first = self.copied.2;
            other = if other == to { first } else { other };
            // The sum ends where the copy did, so it must not be taken for one.
            self.copied.0 = usize::MAX;
        }
        self.a64_regs(code, to, first, other);
        self.summed = (self.code.len(), to);
    }

    /// The same with a real in memory.
    pub fn real_op_mem(&mut self, op: BinOp, to: u8, base: u8, at: i32) {
        if self.riscv() {
            return self.r_real_op_mem(op, to, base, at);
        }
        if self.x64() {
            self.sse_mem(Self::sse_code(op), to, base, at);
        } else {
            self.a64_real_mem(true, 30, arm(base), at);
            self.real_op(op, to, 30);
        }
    }

    /// Go somewhere if a comparison holds, or if it doesn't. Not-a-number never
    /// compares as equal, less or greater.
    pub fn real_jump(&mut self, op: BinOp, a: u8, b: u8, when: bool, to: Label) {
        if self.riscv() {
            return self.r_real_jump(op, a, b, when, to);
        }
        if !self.x64() {
            self.a64_regs(0x1E602000, 0, a as u32, b as u32); // fcmp
            let condition = match op {
                BinOp::Eq => 0,
                BinOp::Ne => 1,
                BinOp::Lt => 4,
                BinOp::Le => 9,
                BinOp::Gt => 12,
                _ => 10,
            };
            return self.a64_jump_if(condition ^ !when as u32, to);
        }
        // Compare the other way round, because 'above' is false for not-a-number.
        let (a, b) = if matches!(op, BinOp::Lt | BinOp::Le) { (b, a) } else { (a, b) };
        self.sse(0x66, 0x2E, a, b);
        const ODD: u8 = 0xA;
        const BE: u8 = 0x6;
        match op {
            BinOp::Lt | BinOp::Gt => self.jump_if(if when { A } else { BE }, to),
            BinOp::Le | BinOp::Ge => self.jump_if(if when { AE } else { B }, to),
            _ if (op == BinOp::Eq) == when => {
                let no = self.label();
                self.jump_if(ODD, no);
                self.jump_if(E, to);
                self.here(no);
            }
            _ => {
                self.jump_if(NE, to);
                self.jump_if(ODD, to);
            }
        }
    }

    /// VALUE = the rest after dividing. ARM has no instruction for this.
    pub fn real_mod(&mut self) {
        assert!(self.x64());
        self.push(SECOND);
        self.push(VALUE);
        // fld b; fld a; repeat fprem until done; keep the rest
        self.put(&[0xDD, 0x44, 0x24, 8, 0xDD, 0x04, 0x24, 0xD9, 0xF8, 0xDF, 0xE0, 0xF6, 0xC4, 4, 0x75, 0xF7]);
        self.put(&[0xDD, 0xD9, 0xDD, 0x1C, 0x24]);
        self.pop(VALUE);
        self.discard(1);
    }

    /// Condition E when the real in SECOND is zero, with either sign.
    pub fn test_real_zero(&mut self) {
        if self.riscv() {
            return self.r_test_real_zero();
        }
        if self.x64() {
            self.put(&[0x48, 0x89, 0xCA, 0x48, 0xD1, 0xE2]);
        } else {
            self.a64(0xD37FF800 | 1 << 5 | T1); // lsl x16, x1, 1
            self.a64_compare_number(T1, 0);
        }
    }

    /// VALUE = whether the comparison holds. Not-a-number never compares as
    /// equal, less or greater.
    pub fn real_compare(&mut self, op: BinOp) {
        if self.riscv() {
            return self.r_real_compare(op);
        }
        if !self.x64() {
            self.a64_regs(0x1E602000, 0, 0, 1); // fcmp d0, d1
            return self.a64_flag(match op {
                BinOp::Eq => 0,
                BinOp::Ne => 1,
                BinOp::Lt => 4,
                BinOp::Le => 9,
                BinOp::Gt => 12,
                _ => 10,
            });
        }
        match op {
            // Compare the other way round, because 'above' is false for not-a-number.
            BinOp::Lt | BinOp::Le => self.put(&[0x66, 0x0F, 0x2E, 0xC8]),
            _ => self.put(&[0x66, 0x0F, 0x2E, 0xC1]),
        }
        match op {
            BinOp::Lt | BinOp::Gt => self.flag(A),
            BinOp::Le | BinOp::Ge => self.flag(AE),
            // sete al; setnp cl; and al, cl
            _ => {
                self.put(&[0x0F, 0x94, 0xC0, 0x0F, 0x9B, 0xC1, 0x20, 0xC8, 0x0F, 0xB6, 0xC0]);
                if op == BinOp::Ne {
                    self.flip_truth();
                }
            }
        }
    }

    pub fn flip_sign(&mut self) {
        if self.riscv() {
            return self.r_flip_sign();
        }
        if self.x64() {
            self.put(&[0x48, 0x0F, 0xBA, 0xF8, 63]);
        } else {
            self.a64(0xD2410000); // eor x0, x0, 1 << 63
        }
    }

    pub fn clear_sign(&mut self) {
        if self.riscv() {
            return self.r_clear_sign();
        }
        if self.x64() {
            self.put(&[0x48, 0x0F, 0xBA, 0xF0, 63]);
        } else {
            self.a64(0x9240F800); // and x0, x0, the other 63 bits
        }
    }

    /// A real register = the whole number in VALUE
    pub fn whole_to_real(&mut self, real: u8) {
        if self.riscv() {
            return self.r_whole_to_real(real);
        }
        if self.x64() {
            // Clear it first, or the processor waits for whatever last used it.
            self.real_zero(real);
            self.put(&[0xF2, 0x48 | (real >> 3) << 2, 0x0F, 0x2A, 0xC0 | (real & 7) << 3]);
        } else {
            self.a64(0x9E620000 | real as u32); // scvtf from x0
        }
    }

    /// Drops any decimals. The number must be small enough.
    pub fn real_to_whole(&mut self) {
        if self.riscv() {
            return self.r_real_to_whole();
        }
        if self.x64() {
            self.put(&[0x66, 0x48, 0x0F, 0x6E, 0xC0, 0xF2, 0x48, 0x0F, 0x2C, 0xC0]);
        } else {
            self.a64(0x9E670000);
            self.a64(0x9E780000); // fcvtzs x0, d0
        }
    }

    /// Take the square root of a real register. The next one is needed to help.
    pub fn square_root(&mut self, real: u8, negative: Label) {
        if self.x64() {
            // negative when 0 is above it
            self.real_zero(real + 1);
            self.sse(0x66, 0x2E, real + 1, real);
            self.jump_if(A, negative);
            self.sse(0xF2, 0x51, real, real);
        } else {
            let real = real as u32;
            self.a64(0x1E602008 | real << 5); // fcmp with 0
            self.a64_jump_if(4, negative); // less than, and not for not-a-number
            self.a64(0x1E61C000 | real << 5 | real); // fsqrt
        }
    }

    // ---- lists and use counts ----

    /// T1 = VALUE + SECOND * 8
    fn a64_item(&mut self) {
        self.a64_regs(0x8B000000 | 3 << 10, T1, 0, 1);
    }

    /// VALUE = the item of the list at VALUE, at position SECOND
    pub fn load_item(&mut self, fixed: i32) {
        if self.riscv() {
            return self.r_load_item(fixed);
        }
        if self.x64() {
            self.put(&[0x48, 0x8B, 0x44, 0xC8, fixed as u8]);
        } else {
            self.a64_item();
            self.a64_mem(true, 0, T1, fixed);
        }
    }

    pub fn item_address(&mut self, fixed: i32) {
        if self.riscv() {
            return self.r_item_address(fixed);
        }
        if self.x64() {
            self.put(&[0x48, 0x8D, 0x44, 0xC8, fixed as u8]);
        } else {
            self.a64_item();
            self.a64_add(0, T1, fixed);
        }
    }

    /// Store THIRD as that item.
    pub fn store_item(&mut self, fixed: i32) {
        if self.riscv() {
            return self.r_store_item(fixed);
        }
        if self.x64() {
            self.put(&[0x48, 0x89, 0x54, 0xC8, fixed as u8]);
        } else {
            self.a64_item();
            self.a64_mem(false, 2, T1, fixed);
        }
    }

    /// Add one to a number in memory.
    pub fn count_up(&mut self, base: u8, at: i32) {
        if self.riscv() {
            return self.r_count_up(base, at);
        }
        if self.x64() {
            self.mem(&[0xFF], 0, base, at);
        } else {
            self.a64_mem(true, T1, arm(base), at);
            self.a64_add(T1, T1, 1);
            self.a64_mem(false, T1, arm(base), at);
        }
    }

    /// One more use of the text, list, shape or body at VALUE.
    pub fn keep(&mut self) {
        if self.riscv() {
            return self.r_count_up(VALUE, 0);
        }
        if self.lent {
            // What the program lent to a worker has a count beyond 32 bits. Nobody touches that.
            if self.x64() {
                self.put(&[0x83, 0x78, 0x04, 0x00, 0x75, 0x03, 0x48, 0xFF, 0x00]);
            } else {
                self.a64_mem(true, T1, 0, 0);
                self.a64(0xD360FC00 | T1 << 5 | T2); // lsr x17, x16, 32
                self.a64(0xB5000000 | 3 << 5 | T2); // cbnz x17, past the next two
                self.a64(0x91000400 | T1 << 5 | T1);
                self.a64_mem(false, T1, 0, 0);
            }
            return;
        }
        if self.x64() {
            self.put(&[0x48, 0xFF, 0x00]);
        } else {
            self.count_up(VALUE, 0);
        }
    }

    /// One use fewer. Condition E means that was the last.
    pub fn unkeep(&mut self) {
        if self.riscv() {
            return self.r_unkeep();
        }
        if self.lent {
            if self.x64() {
                self.put(&[0x83, 0x78, 0x04, 0x00, 0x75, 0x03, 0x48, 0xFF, 0x08]);
            } else {
                self.a64_mem(true, T1, 0, 0);
                self.a64(0xD360FC00 | T1 << 5 | T2);
                self.a64(0xF100001F | T2 << 5); // cmp x17, 0
                self.a64(0x54000001 | 3 << 5); // b.ne, past the next two
                self.multiplied = false;
                self.a64(0xF1000400 | T1 << 5 | T1); // subs x16, x16, 1
                self.a64_mem(false, T1, 0, 0);
            }
            return;
        }
        if self.x64() {
            self.put(&[0x48, 0xFF, 0x08]);
        } else {
            self.a64_mem(true, T1, 0, 0);
            self.a64_math_number(Math::Subtract, T1, 1);
            self.a64_mem(false, T1, 0, 0);
        }
    }

    /// Condition E means the thing at VALUE has exactly one use.
    pub fn compare_uses(&mut self) {
        if self.riscv() {
            return self.r_compare_uses();
        }
        if self.x64() {
            self.put(&[0x48, 0x83, 0x38, 1]);
        } else {
            self.a64_mem(true, T1, 0, 0);
            self.a64_compare_number(T1, 1);
        }
    }

    // ---- for the runtime ----

    /// An x86-64 instruction with a register and a place in memory.
    fn mem_spot(&mut self, prefix: &[u8], wide: bool, op: &[u8], reg: u8, s: Spot) {
        self.put(prefix);
        let index = s.eights.unwrap_or(0);
        let rex = 0x40 | (wide as u8) << 3 | (reg >> 3) << 2 | (index >> 3) << 1 | s.base >> 3;
        if rex != 0x40 {
            self.put(&[rex]);
        }
        self.put(op);
        let short = i8::try_from(s.at).is_ok();
        let form = if short { 0x40 } else { 0x80 } | (reg & 7) << 3;
        if s.eights.is_some() {
            self.put(&[form | 4, 0xC0 | (index & 7) << 3 | s.base & 7]);
        } else {
            self.put(&[form | s.base & 7]);
            if s.base & 7 == 4 {
                self.put(&[0x24]);
            }
        }
        if short {
            self.put(&[s.at as u8]);
        } else {
            self.put(&s.at.to_le_bytes());
        }
    }

    /// Bring a place down to one ARM register and a distance that is a multiple of
    /// 'size' and below 4096 of them.
    fn a64_spot(&mut self, s: Spot, size: i32) -> (u32, u32) {
        let mut base = arm(s.base);
        if let Some(index) = s.eights {
            self.a64_regs(0x8B000000 | 3 << 10, T1, base, arm(index));
            base = T1;
        }
        if s.at >= 0 && s.at % size == 0 && s.at / size < 4096 {
            return (base, (s.at / size) as u32);
        }
        self.a64_add(T1, base, s.at);
        (T1, 0)
    }

    /// Load 8 bytes, 4 or 1, the last two without a sign.
    pub fn load_spot(&mut self, size: i32, reg: u8, s: Spot) {
        if self.riscv() {
            return self.r_load_spot(size, reg, s);
        }
        if self.x64() {
            return match size {
                8 => self.mem_spot(&[], true, &[0x8B], reg, s),
                4 => self.mem_spot(&[], false, &[0x8B], reg, s),
                _ => self.mem_spot(&[], false, &[0x0F, 0xB6], reg, s),
            };
        }
        let (base, n) = self.a64_spot(s, size);
        let code = match size {
            8 => 0xF9400000,
            4 => 0xB9400000,
            _ => 0x39400000,
        };
        self.a64(code | n << 10 | base << 5 | arm(reg));
    }

    pub fn store_spot(&mut self, size: i32, reg: u8, s: Spot) {
        if self.riscv() {
            return self.r_store_spot(size, reg, s);
        }
        if self.x64() {
            return match size {
                8 => self.mem_spot(&[], true, &[0x89], reg, s),
                4 => self.mem_spot(&[], false, &[0x89], reg, s),
                _ => self.mem_spot(&[], false, &[0x88], reg, s),
            };
        }
        let (base, n) = self.a64_spot(s, size);
        let code = match size {
            8 => 0xF9000000,
            4 => 0xB9000000,
            _ => 0x39000000,
        };
        self.a64(code | n << 10 | base << 5 | arm(reg));
    }

    pub fn real_spot(&mut self, load: bool, real: u8, s: Spot) {
        if self.riscv() {
            return self.r_real_spot(load, real, s);
        }
        if self.x64() {
            return self.mem_spot(&[0xF2], false, &[0x0F, if load { 0x10 } else { 0x11 }], real, s);
        }
        let (base, n) = self.a64_spot(s, 8);
        self.a64(0xFD000000 | (load as u32) << 22 | n << 10 | base << 5 | real as u32);
    }

    /// Run one of the loops in quick.c. The address of its values is in VALUE.
    pub fn quick(&mut self, l: Label) {
        if self.x64() {
            // It keeps to the rules of Windows on Linux too: those leave more registers alone.
            KEPT_X64.into_iter().for_each(|r| self.push(r));
            self.put(&[0x48, 0x89, 0xC1]); // mov rcx, rax
            self.put(&[0x48, 0x89, 0xE0]); // mov rax, rsp
            self.put(&[0x48, 0x83, 0xEC, 48]); // sub rsp, 48
            self.put(&[0x48, 0x83, 0xE4, 0xF0]); // and rsp, -16
            self.store(TOP, 32, VALUE);
            self.call(l);
            self.load(TOP, TOP, 32);
            for (n, reg) in KEPT_X64.into_iter().rev().enumerate() {
                self.load(reg, TOP, n as i32 * 8);
            }
            self.discard(4);
        } else {
            self.call(l);
        }
    }

    /// The machine code of those loops. What it reads has to be lined up in memory.
    pub fn quick_code(&mut self, l: Label, code: &[u8], headers: usize) {
        if self.x64() {
            // The wide instructions of forge.c want their constants at a multiple of 32, wherever the code before it ends.
            while !(self.code.len() + headers).is_multiple_of(64) {
                self.code.push(0xCC);
            }
        }
        self.here(l);
        self.code.extend(code);
        while !self.code.len().is_multiple_of(4) {
            self.code.push(0);
        }
    }

    /// Blend a color over dots, four at a time, exactly as cv_mix in canvas.peri does
    /// for one. How much, from 0 to 256, is in VALUE. On the stack are the first dot, how
    /// many, which is a multiple of 4 and not 0, and the color.
    pub fn blend(&mut self) {
        let again = self.label();
        if self.x64() {
            // xmm1 = much and xmm2 = 256 - much, eight times; xmm0 = 0; xmm3 = the color's
            // parts times much; xmm4 = the part of a dot that is always full
            self.put(&[
                0xB9, 0x00, 0x01, 0x00, 0x00, 0x29, 0xC1, 0x66, 0x0F, 0x6E, 0xD1, 0xF2, 0x0F, 0x70, 0xD2, 0x00,
                0x66, 0x0F, 0x6C, 0xD2, 0x66, 0x0F, 0x6E, 0xC8, 0xF2, 0x0F, 0x70, 0xC9, 0x00, 0x66, 0x0F, 0x6C,
                0xC9, 0x5A, 0x66, 0x0F, 0x6E, 0xDA, 0x66, 0x0F, 0xEF, 0xC0, 0x66, 0x0F, 0x60, 0xD8, 0x66, 0x0F,
                0x6C, 0xDB, 0x66, 0x0F, 0xD5, 0xD9, 0x66, 0x0F, 0x76, 0xE4, 0x66, 0x0F, 0x72, 0xF4, 0x18, 0x59,
                0x5A,
            ]);
            self.here(again);
            // Spread the parts of four dots to 16 bits, multiply by xmm2, add xmm3, and pack
            // the upper halves again.
            self.put(&[
                0xF3, 0x0F, 0x6F, 0x0A, 0x66, 0x0F, 0x6F, 0xE9, 0x66, 0x0F, 0x60, 0xC8, 0x66, 0x0F, 0x68, 0xE8,
                0x66, 0x0F, 0xD5, 0xCA, 0x66, 0x0F, 0xD5, 0xEA, 0x66, 0x0F, 0xFD, 0xCB, 0x66, 0x0F, 0xFD, 0xEB,
                0x66, 0x0F, 0x71, 0xD1, 0x08, 0x66, 0x0F, 0x71, 0xD5, 0x08, 0x66, 0x0F, 0x67, 0xCD, 0x66, 0x0F,
                0xEB, 0xCC, 0xF3, 0x0F, 0x7F, 0x0A, 0x48, 0x83, 0xC2, 0x10, 0x48, 0x83, 0xE9, 0x04,
            ]);
            return self.jump_if(G, again);
        }
        self.a64(0x4E020C01); // dup v1.8h, w0
        self.a64(0x52802010); // mov w16, 256
        self.a64(0x4B000210); // sub w16, w16, w0
        self.a64(0x4E020E02); // dup v2.8h, w16
        self.a64_pop(1); // the color
        self.a64(0x0E040C23); // dup v3.2s, w1
        self.a64(0x2F08A463); // uxtl v3.8h, v3.8b
        self.a64(0x4E619C63); // mul v3.8h, v3.8h, v1.8h
        self.a64(0x52BFE010); // mov w16, 0xFF000000
        self.a64(0x4E040E04); // dup v4.4s, w16
        self.a64_pop(1); // how many
        self.a64_pop(2); // the first dot
        self.here(again);
        self.a64(0x3DC00041); // ldr q1, [x2]
        self.a64(0x2F08A425); // uxtl v5.8h, v1.8b
        self.a64(0x6F08A426); // uxtl2 v6.8h, v1.16b
        self.a64(0x4E629CA5); // mul v5.8h, v5.8h, v2.8h
        self.a64(0x4E629CC6); // mul v6.8h, v6.8h, v2.8h
        self.a64(0x4E6384A5); // add v5.8h, v5.8h, v3.8h
        self.a64(0x4E6384C6); // add v6.8h, v6.8h, v3.8h
        self.a64(0x0F0884A1); // shrn v1.8b, v5.8h, 8
        self.a64(0x4F0884C1); // shrn2 v1.16b, v6.8h, 8
        self.a64(0x4EA41C21); // orr v1.16b, v1.16b, v4.16b
        self.a64(0x3C810441); // str q1, [x2], 16
        self.a64(0xF1001021); // subs x1, x1, 4
        self.a64_jump_if(12, again);
    }

    /// Shift VALUE by a known number of bits, with zeros coming in.
    pub fn shift_by(&mut self, left: bool, n: u32) {
        if self.riscv() {
            return self.r_shift_by(left, n);
        }
        assert!((1..64).contains(&n));
        if self.x64() {
            self.put(&[0x48, 0xC1, if left { 0xE0 } else { 0xE8 }, n as u8]);
        } else if left {
            self.a64(0xD3400000 | (64 - n) << 16 | (63 - n) << 10);
        } else {
            self.a64(0xD3400000 | n << 16 | 63 << 10);
        }
    }

    pub fn store_byte(&mut self) {
        if self.riscv() {
            return self.r_store_small(1);
        }
        if self.x64() {
            self.put(&[0x88, 0x08]);
        } else {
            self.a64(0x39000001);
        }
    }

    /// Store 4 bytes.
    pub fn store_four(&mut self) {
        if self.riscv() {
            return self.r_store_small(4);
        }
        if self.x64() {
            self.put(&[0x89, 0x08]);
        } else {
            self.a64(0xB9000001);
        }
    }

    pub fn call_reg(&mut self, reg: u8) {
        if self.riscv() {
            return self.r_call_reg(reg);
        }
        if self.x64() {
            self.put(&[0xFF, 0xD0 + reg]);
        } else {
            self.a64(0xD63F0000 | arm(reg) << 5);
        }
    }

    /// Copy VALUE bytes. The places to copy from and to are on the stack.
    pub fn copy(&mut self) {
        if self.riscv() {
            return self.r_copy();
        }
        let (long, eights, ones, end) = (self.label(), self.label(), self.label(), self.label());
        if !self.x64() {
            self.a64_pop(1); // from
            self.a64_pop(2); // to
            self.here(eights);
            self.a64_compare_number(0, 16);
            self.jump_if(L, ones);
            self.a64(0xA8C10000 | T2 << 10 | 1 << 5 | T1); // ldp x16, x17, [x1], 16
            self.a64(0xA8810000 | T2 << 10 | 2 << 5 | T1); // stp x16, x17, [x2], 16
            self.a64_add(0, 0, -16);
            self.jump(eights);
            self.here(ones);
            self.test(VALUE);
            self.jump_if(E, end);
            self.a64(0x38401400 | 1 << 5 | T1); // ldrb w16, [x1], 1
            self.a64(0x38001400 | 2 << 5 | T1); // strb w16, [x2], 1
            self.a64_add(0, 0, -1);
            self.jump(ones);
            self.here(end);
            self.here(long);
            return;
        }
        // mov rcx, rax; pop rsi; pop rdi
        self.put(&[0x48, 0x89, 0xC1, 0x5E, 0x5F]);
        // The processor's own copy instruction is slow to get going, so
        // short copies go 8 bytes and then 1 byte at a time.
        self.compare_small(SECOND, 96);
        self.jump_if(A, long);
        self.here(eights);
        self.compare_small(SECOND, 8);
        self.jump_if(B, ones);
        self.put(&[0x48, 0x8B, 0x06, 0x48, 0x89, 0x07]); // move 8 bytes
        self.put(&[0x48, 0x83, 0xC6, 8, 0x48, 0x83, 0xC7, 8, 0x48, 0x83, 0xE9, 8]);
        self.jump(eights);
        self.here(long);
        self.put(&[0xF3, 0xA4]); // rep movsb, which leaves rcx at 0
        self.here(ones);
        self.test(SECOND);
        self.jump_if(E, end);
        self.put(&[0x8A, 0x06, 0x88, 0x07, 0x48, 0xFF, 0xC6, 0x48, 0xFF, 0xC7, 0x48, 0xFF, 0xC9]);
        self.jump(ones);
        self.here(end);
    }

    /// Ask Linux for something. The number of the request and five values are on
    /// the stack, with the sixth in VALUE.
    pub fn system_call(&mut self) {
        if self.x64() {
            // The first of the extra registers belong to whoever called us.
            KEPT_X64.into_iter().for_each(|r| self.push(r));
            self.put(&[0x49, 0x89, 0xC1]); // mov r9, rax
            let [rsi, rdi, r8, r10] = [6, 7, 8, 10];
            for (n, reg) in [r8, r10, THIRD, rsi, rdi, VALUE].into_iter().enumerate() {
                self.load(reg, TOP, 32 + n as i32 * 8);
            }
            self.put(&[0x0F, 0x05]);
            for (n, reg) in KEPT_X64.into_iter().rev().enumerate() {
                self.load(reg, TOP, n as i32 * 8);
            }
            self.discard(10);
        } else {
            self.a64_move(5, 0);
            for reg in [4, 3, 2, 1, 0, 8] {
                self.a64_pop(reg);
            }
            self.a64(0xD4000001);
        }
    }

    /// Go to an address in another program, with a stack of its own, and never
    /// come back. The stack is in VALUE and the address in SECOND.
    pub fn jump_away(&mut self) {
        if self.x64() {
            // mov rsp, rax; xor edx, edx; jmp rcx
            self.put(&[0x48, 0x89, 0xC4, 0x31, 0xD2, 0xFF, 0xE1]);
        } else {
            self.a64(0x9100001F); // mov sp, x0
            self.a64(0xD2800000); // mov x0, 0
            self.a64(0xD61F0020); // br x1
        }
    }

    /// Call a Windows function with values that are on the stack, by its rules:
    /// four values in registers, the others on the stack above 32 spare bytes,
    /// and the stack lined up to 16.
    pub fn call_windows(&mut self, name: &str, count: usize) {
        assert!(self.x64());
        // The first of the extra registers belong to whoever called us.
        KEPT_X64.into_iter().for_each(|r| self.push(r));
        let above = |n: usize| 32 + (count - 1 - n) as i32 * 8;
        let saved = 32 + count.saturating_sub(4) as i32 * 8;
        self.put(&[0x48, 0x89, 0xE0]); // mov rax, rsp
        self.put(&[0x48, 0x81, 0xEC]); // sub rsp, room
        self.put(&(saved + 16).to_le_bytes());
        self.put(&[0x48, 0x83, 0xE4, 0xF0]); // and rsp, -16
        self.store(TOP, saved, VALUE);
        for n in 4..count {
            self.load(SECOND, VALUE, above(n));
            self.store(TOP, 32 + (n as i32 - 4) * 8, SECOND);
        }
        let n = self.import(name);
        const R8: u8 = 8;
        const R9: u8 = 9;
        for (n, reg) in [SECOND, THIRD, R8, R9].into_iter().enumerate().take(count) {
            self.load(reg, VALUE, above(n));
        }
        self.put(&[0xFF, 0x15]);
        self.later(Goal::Import(n));
        self.load(TOP, TOP, saved);
        for (n, reg) in KEPT_X64.into_iter().rev().enumerate() {
            self.load(reg, TOP, n as i32 * 8);
        }
        self.discard(4);
    }

    fn import(&mut self, name: &str) -> usize {
        self.imports.iter().position(|i| i == name).unwrap_or_else(|| {
            self.imports.push(name.into());
            self.imports.len() - 1
        })
    }

    /// Call an Android function with values that are on our stack. Its own
    /// stack is the ordinary one, which we leave alone.
    pub fn call_android(&mut self, name: &str, count: usize, real_result: bool) {
        assert!(!self.x64() && count <= 8);
        for reg in (0..count as u32).rev() {
            self.a64_pop(reg);
        }
        let n = self.import(name);
        self.fixes.push((self.code.len(), Goal::ImportAside(n)));
        self.a64(0x90000000 | T1);
        self.a64(0x91000000 | T1 << 5 | T1);
        self.a64(0xF9400000 | T1 << 5 | T1);
        self.a64(0xD63F0000 | T1 << 5); // blr x16
        if real_result {
            self.a64(0x9E380000); // fcvtzs x0, s0
        }
    }

    /// Call a function by its address, which is below its values on our stack.
    pub fn call_address(&mut self, count: usize) {
        if self.riscv() {
            return self.r_call_address(count);
        }
        assert!(!self.x64() && count <= 8);
        for reg in (0..count as u32).rev() {
            self.a64_pop(reg);
        }
        self.a64_pop(T1);
        self.a64(0xD63F0000 | T1 << 5); // blr x16
    }

    /// Let Android call one of our functions, which takes up to 8 values. This
    /// saves what Android's code expects to keep, and lends 256 KB of stack.
    pub fn android_entry(&mut self, count: usize, function: Label) {
        assert!(!self.x64() && count <= 8);
        const SP: u32 = 31;
        const PAIRS: [u32; 5] = [19, 21, 23, 25, 27];
        self.a64(0xA9800000 | (-12i32 as u32 & 0x7F) << 15 | 30 << 10 | SP << 5 | 29);
        for (i, reg) in PAIRS.into_iter().enumerate() {
            self.a64(0xA9000000 | (2 + 2 * i as u32) << 15 | (reg + 1) << 10 | SP << 5 | reg);
        }
        self.a64(0xD1400000 | 64 << 10 | SP << 5 | SP);
        self.a64(0x91400000 | 64 << 10 | SP << 5 | 28);
        self.a64(0x91400000 | 1 << 10 | SP << 5 | LIMIT);
        for reg in 0..count as u32 {
            self.a64_push(reg);
        }
        self.call(function);
        self.a64(0x91400000 | 64 << 10 | SP << 5 | SP);
        for (i, reg) in PAIRS.into_iter().enumerate() {
            self.a64(0xA9400000 | (2 + 2 * i as u32) << 15 | (reg + 1) << 10 | SP << 5 | reg);
        }
        self.a64(0xA8C00000 | 12 << 15 | 30 << 10 | SP << 5 | 29);
        self.a64(0xD65F03C0);
    }
}
