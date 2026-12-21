//! Writes x86-64 machine code and program files for Linux and Windows, byte by byte.

pub type Label = usize;

pub const RAX: u8 = 0;
pub const RCX: u8 = 1;
pub const RDX: u8 = 2;
pub const RBX: u8 = 3;
pub const RSP: u8 = 4;
pub const RBP: u8 = 5;
pub const R8: u8 = 8;
pub const R9: u8 = 9;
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
    imports: Vec<String>,
    import_refs: Vec<(usize, usize)>,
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

    /// Call a Windows function through the table that Windows fills in.
    pub fn call_import(&mut self, name: &str) {
        let n = self.imports.iter().position(|i| i == name).unwrap_or_else(|| {
            self.imports.push(name.into());
            self.imports.len() - 1
        });
        self.put(&[0xFF, 0x15]);
        self.import_refs.push((self.code.len(), n));
        self.put(&[0; 4]);
    }

    /// Fill in every address, now that it's known where the parts will be.
    fn connect(&mut self, code_at: usize, data_at: usize, imports_at: usize) {
        for (at, l) in std::mem::take(&mut self.jumps) {
            let to = self.labels[l].expect("every label is placed") as i64;
            self.patch(at, to - (at as i64 + 4));
        }
        let globals = data_at + self.data.len();
        let mut refs: Vec<(usize, usize)> = vec![];
        refs.extend(self.data_refs.iter().map(|(at, offset)| (*at, data_at + offset)));
        refs.extend(self.global_refs.iter().map(|(at, offset)| (*at, globals + offset)));
        refs.extend(self.import_refs.iter().map(|(at, n)| (*at, imports_at + n * 8)));
        for (at, to) in refs {
            self.patch(at, to as i64 - (code_at + at + 4) as i64);
        }
    }

    fn patch(&mut self, at: usize, n: i64) {
        let n = i32::try_from(n).expect("program is under 2 GB");
        self.code[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }

    /// Put everything together as a complete Linux program (an ELF file).
    pub fn linux_program(mut self, start: Label, global_bytes: usize) -> Vec<u8> {
        self.data.resize(self.data.len().next_multiple_of(16), 0);
        let file_code = HEADERS + self.code.len();
        let data_file = file_code.next_multiple_of(PAGE as usize);
        let data_at = CODE_AT + data_file as u64;
        self.connect(HEADERS, data_file, 0);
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

    /// Put everything together as a complete Windows program (a PE file).
    pub fn windows_program(mut self, start: Label, global_bytes: usize, stack_bytes: u64) -> Vec<u8> {
        self.data.resize(self.data.len().next_multiple_of(16), 0);
        let page = PAGE as usize;
        let code_at = page;
        let data_at = (code_at + self.code.len()).next_multiple_of(page);
        let data_size = self.data.len() + global_bytes;
        let imports_at = (data_at + data_size).next_multiple_of(page);

        // The imports: which DLL, then two copies of a table of names. Windows
        // replaces the second copy with the functions' addresses.
        let table = (self.imports.len() + 1) * 8;
        let names_at = imports_at + 40 + table * 2;
        let mut names: Vec<u8> = vec![];
        let mut entries: Vec<u8> = vec![];
        for name in &self.imports {
            entries.extend(((names_at + names.len()) as u64).to_le_bytes());
            names.extend([0, 0]);
            names.extend(name.as_bytes());
            names.resize((names.len() + 1).next_multiple_of(2), 0);
        }
        entries.extend([0; 8]);
        let dll = names_at + names.len();
        names.extend(b"KERNEL32.dll\0");
        let mut imports: Vec<u8> = vec![];
        for n in [imports_at + 40, 0, 0, dll, imports_at + 40 + table, 0, 0, 0, 0, 0] {
            imports.extend((n as u32).to_le_bytes());
        }
        imports.extend(&entries);
        imports.extend(&entries);
        imports.extend(&names);
        self.connect(code_at, data_at, imports_at + 40 + table);

        const BLOCK: usize = 512;
        let in_blocks = |n: usize| n.next_multiple_of(BLOCK);
        let mut f: Vec<u8> = b"MZ".to_vec();
        f.resize(60, 0);
        f.extend(64u32.to_le_bytes());
        f.extend(b"PE\0\0");
        f.extend(0x8664u16.to_le_bytes()); // for x86-64
        f.extend(3u16.to_le_bytes()); // sections
        f.extend([0; 12]);
        f.extend(240u16.to_le_bytes());
        f.extend(0x23u16.to_le_bytes()); // a program, at a fixed address, that knows about large ones
        f.extend(0x20Bu16.to_le_bytes());
        f.extend([1, 0]);
        let entry = code_at + self.labels[start].unwrap();
        for n in [in_blocks(self.code.len()), in_blocks(self.data.len()), 0, entry, code_at] {
            f.extend((n as u32).to_le_bytes());
        }
        f.extend(0x140000000u64.to_le_bytes());
        f.extend((page as u32).to_le_bytes());
        f.extend((BLOCK as u32).to_le_bytes());
        for n in [6u16, 0, 0, 0, 6, 0] {
            f.extend(n.to_le_bytes()); // needs Windows Vista or later
        }
        let end = (imports_at + imports.len()).next_multiple_of(page);
        for n in [0, end, BLOCK, 0] {
            f.extend((n as u32).to_le_bytes());
        }
        f.extend(3u16.to_le_bytes()); // a console program
        f.extend(0x8100u16.to_le_bytes()); // data is never code
        for n in [stack_bytes, 0x10000, 0x100000, 0x1000] {
            f.extend(n.to_le_bytes());
        }
        f.extend(0u32.to_le_bytes());
        f.extend(16u32.to_le_bytes());
        for n in 0..16 {
            // The second entry says where the imports are, the thirteenth their addresses.
            let (at, size) = match n {
                1 => (imports_at, 40),
                12 => (imports_at + 40 + table, table),
                _ => (0, 0),
            };
            f.extend((at as u32).to_le_bytes());
            f.extend((size as u32).to_le_bytes());
        }
        let mut at_file = BLOCK;
        for (name, at, room, size, flags) in [
            (b".text\0\0\0", code_at, self.code.len(), self.code.len(), 0x60000020u32),
            (b".data\0\0\0", data_at, data_size, self.data.len(), 0xC0000040),
            (b".idata\0\0", imports_at, imports.len(), imports.len(), 0xC0000040),
        ] {
            f.extend(name);
            for n in [room, at, in_blocks(size), at_file, 0, 0, 0] {
                f.extend((n as u32).to_le_bytes());
            }
            f.extend(flags.to_le_bytes());
            at_file += in_blocks(size);
        }
        assert!(f.len() <= BLOCK);
        for part in [&self.code, &self.data, &imports] {
            f.resize(in_blocks(f.len()), 0);
            f.extend(part);
        }
        f.resize(in_blocks(f.len()), 0);
        f
    }
}
