//! Writes x86-64 machine code and Linux program files, byte by byte.

pub type Label = usize;

pub const RAX: u8 = 0;
pub const RCX: u8 = 1;
pub const RDX: u8 = 2;
pub const RBX: u8 = 3;
pub const RSP: u8 = 4;
pub const RBP: u8 = 5;
pub const R12: u8 = 12;
pub const R13: u8 = 13;
pub const R14: u8 = 14;

/// Condition codes, as the processor numbers them.
pub const O: u8 = 0x0;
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

const CODE_AT: u64 = 0x400000;
const PAGE: u64 = 0x1000;
/// ELF header plus three program headers.
const HEADERS: usize = 64 + 3 * 56;

#[derive(Default)]
pub struct Asm {
    pub code: Vec<u8>,
    pub data: Vec<u8>,
    labels: Vec<Option<usize>>,
    jumps: Vec<(usize, Label)>,
    data_refs: Vec<(usize, usize)>,
    global_refs: Vec<(usize, usize)>,
}

impl Asm {
    pub fn put(&mut self, bytes: &[u8]) {
        self.code.extend(bytes);
    }
    pub fn label(&mut self) -> Label {
        self.labels.push(None);
        self.labels.len() - 1
    }
    pub fn here(&mut self, l: Label) {
        assert!(self.labels[l].is_none());
        self.labels[l] = Some(self.code.len());
    }
    fn target(&mut self, l: Label) {
        self.jumps.push((self.code.len(), l));
        self.put(&[0; 4]);
    }
    pub fn jump(&mut self, l: Label) {
        self.put(&[0xE9]);
        self.target(l);
    }
    pub fn jump_if(&mut self, cc: u8, l: Label) {
        self.put(&[0x0F, 0x80 + cc]);
        self.target(l);
    }
    pub fn call(&mut self, l: Label) {
        self.put(&[0xE8]);
        self.target(l);
    }
    /// rax = address of code
    pub fn code_address(&mut self, l: Label) {
        self.put(&[0x48, 0x8D, 0x05]);
        self.target(l);
    }
    /// rax = address of data
    pub fn data_address(&mut self, offset: usize) {
        self.put(&[0x48, 0x8D, 0x05]);
        self.data_refs.push((self.code.len(), offset));
        self.put(&[0; 4]);
    }
    /// rax = address of a global; globals follow the data and start out as zero
    pub fn global_address(&mut self, offset: usize) {
        self.put(&[0x48, 0x8D, 0x05]);
        self.global_refs.push((self.code.len(), offset));
        self.put(&[0; 4]);
    }
    /// A 64-bit instruction between two registers.
    pub fn regs(&mut self, op: &[u8], reg: u8, other: u8) {
        self.put(&[0x48 | (reg >> 3) << 2 | other >> 3]);
        self.put(op);
        self.put(&[0xC0 | (reg & 7) << 3 | other & 7]);
    }
    /// A 64-bit instruction whose operand is memory at [base + disp].
    pub fn mem(&mut self, op: &[u8], reg: u8, base: u8, disp: i32) {
        self.put(&[0x48 | (reg >> 3) << 2]);
        self.put(op);
        let short = i8::try_from(disp).is_ok();
        self.put(&[if short { 0x40 } else { 0x80 } | (reg & 7) << 3 | base]);
        if base == RSP {
            self.put(&[0x24]);
        }
        if short {
            self.put(&[disp as u8]);
        } else {
            self.put(&disp.to_le_bytes());
        }
    }
    pub fn load(&mut self, reg: u8, base: u8, disp: i32) {
        self.mem(&[0x8B], reg, base, disp);
    }
    pub fn store(&mut self, base: u8, disp: i32, reg: u8) {
        self.mem(&[0x89], reg, base, disp);
    }
    pub fn set(&mut self, reg: u8, n: i64) {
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
    pub fn push(&mut self, reg: u8) {
        if reg >= 8 {
            self.put(&[0x41]);
        }
        self.put(&[0x50 + (reg & 7)]);
    }
    pub fn pop(&mut self, reg: u8) {
        self.put(&[0x58 + reg]);
    }
    /// Take values off the stack without reading them.
    pub fn discard(&mut self, count: usize) {
        if count > 0 {
            self.put(&[0x48, 0x81, 0xC4]);
            self.put(&(count as u32 * 8).to_le_bytes());
        }
    }

    /// Put everything together as a complete Linux program.
    pub fn program(mut self, start: Label, global_bytes: usize) -> Vec<u8> {
        self.data.resize(self.data.len().next_multiple_of(16), 0);
        let file_code = HEADERS + self.code.len();
        let data_file = file_code.next_multiple_of(PAGE as usize);
        let data_at = CODE_AT + data_file as u64;
        for (at, l) in std::mem::take(&mut self.jumps) {
            let to = self.labels[l].expect("every label is placed") as i64;
            self.patch(at, to - (at as i64 + 4));
        }
        let globals = self.data.len();
        let mut refs = std::mem::take(&mut self.data_refs);
        refs.extend(self.global_refs.iter().map(|(at, offset)| (*at, globals + offset)));
        for (at, offset) in refs {
            let to = data_file as i64 + offset as i64;
            self.patch(at, to - (HEADERS as i64 + at as i64 + 4));
        }
        let mut f: Vec<u8> = vec![0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let entry = CODE_AT + (HEADERS + self.labels[start].unwrap()) as u64;
        f.extend(2u16.to_le_bytes()); // a program
        f.extend(62u16.to_le_bytes()); // for x86-64
        f.extend(1u32.to_le_bytes());
        for n in [entry, 64, 0] {
            f.extend(n.to_le_bytes());
        }
        f.extend(0u32.to_le_bytes());
        for n in [64u16, 56, 3, 64, 0, 0] {
            f.extend(n.to_le_bytes());
        }
        let mut part = |kind: u32, flags: u32, at: u64, vaddr: u64, size: u64, room: u64, align: u64| {
            f.extend(kind.to_le_bytes());
            f.extend(flags.to_le_bytes());
            for n in [at, vaddr, vaddr, size, room, align] {
                f.extend(n.to_le_bytes());
            }
        };
        let size = self.data.len() as u64;
        part(1, 5, 0, CODE_AT, file_code as u64, file_code as u64, PAGE); // code: read, run
        part(1, 6, data_file as u64, data_at, size, size + global_bytes as u64, PAGE); // data: read, write
        part(0x6474E551, 6, 0, 0, 0, 0, 16); // the stack is never code
        f.extend(&self.code);
        f.resize(data_file, 0);
        f.extend(&self.data);
        f
    }

    fn patch(&mut self, at: usize, n: i64) {
        let n = i32::try_from(n).expect("program is under 2 GB");
        self.code[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
}
