//! Writes finished program files for Linux (ELF) and Windows (PE), and the
//! library inside an Android app (also ELF).

use crate::asm::{Asm, Chip, Label};
use crate::kept;
use crate::riscv;
use crate::xtensa;
use sha2::{Digest, Sha256};

pub const CODE_AT: u64 = 0x400000;
const PAGE: u64 = 0x1000;
/// ARM systems may use pages of up to 64 KB.
const ARM_PAGE: u64 = 0x10000;
/// The part of the flash that is the same for all programs with Wi-Fi, made by radio/build.sh.
const RADIO: &str = "radio.bin";
/// The same for the older ESP32, made by radio/esp32/build.sh.
const RADIO_ESP32: &str = "radio-esp32.bin";
/// And for camera boards, whose camera it also runs.
const RADIO_CAMERA: &str = "radio-esp32-camera.bin";
/// Where the program itself comes after it; see radio/program_at.txt.
pub const AFTER_RADIO: usize = 0xA0000;
/// Where the older ESP32 looks for a program in its flash.
pub const ESP32_START: usize = 0x1000;
/// The most that an ESP32-C3's built-in program can put in its memory.
const CHIP_ROOM: usize = 0x3FCD0000 - 0x3FC80000;
/// ELF header plus three program headers.
pub const HEADERS: usize = 64 + 3 * 56;

const SECTION_NAMES: &[u8] = b"\0.dynsym\0.dynstr\0.hash\0.rela.dyn\0.text\0.dynamic\0.shstrtab\0";

const KERNEL: &str = "KERNEL32.dll";

/// The DLL that a Windows function is in.
fn dll_of(function: &str) -> &'static str {
    match function {
        "GetDeviceCaps" | "GetStockObject" | "SetDIBitsToDevice" => "GDI32.dll",
        "AdjustWindowRectEx" | "CreateWindowExW" | "DispatchMessageW" | "GetClientRect" | "GetDC" | "IsIconic"
        | "IsWindow" | "LoadCursorW" | "LoadIconW" | "MsgWaitForMultipleObjects" | "PeekMessageW" | "RegisterClassExW"
        | "ReleaseCapture" | "ReleaseDC" | "SetCapture" | "SetProcessDPIAware" | "SetWindowPos"
        | "TranslateMessage" | "OpenClipboard" | "CloseClipboard" | "EmptyClipboard" | "SetClipboardData" | "GetClipboardData" => "USER32.dll",
        "ShellExecuteW" | "SHFileOperationW" | "SHGetFolderPathW" | "Shell_NotifyIconW" => "SHELL32.dll",
        "SystemFunction036" => "ADVAPI32.dll",
        "WSAStartup" | "WSAGetLastError" | "socket" | "bind" | "listen" | "accept" | "connect" | "send" | "recv" | "sendto"
        | "recvfrom" | "setsockopt" | "ioctlsocket" | "closesocket" | "getsockname" | "getpeername" => "WS2_32.dll",
        "GetOpenFileNameW" | "GetSaveFileNameW" => "COMDLG32.dll",
        f if f.starts_with("waveOut") || f.starts_with("time") => "WINMM.dll",
        _ => KERNEL,
    }
}

impl Asm {
    /// Put everything together as a complete Linux program (an ELF file), or
    /// nothing if it needs far jumps.
    pub fn linux_program(mut self, start: Label, global_bytes: usize) -> Option<Vec<u8>> {
        self.data.resize(self.data.len().next_multiple_of(16), 0);
        let file_code = HEADERS + self.code.len();
        let arm = self.chip == Chip::Arm64;
        // Code and data need pages of their own. On ARM, skipping a page's worth of
        // addresses does that without padding the file.
        let page = if arm { ARM_PAGE } else { PAGE };
        let data_file = file_code.next_multiple_of(if arm { 16 } else { PAGE as usize });
        let data_from_start = data_file + if arm { page as usize } else { 0 };
        let data_at = CODE_AT + data_from_start as u64;
        if !self.connect(HEADERS, data_from_start, 0) {
            return None;
        }
        let mut f: Vec<u8> = vec![0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let entry = CODE_AT + (HEADERS + self.place_of(start)) as u64;
        f.extend(2u16.to_le_bytes()); // a program
        f.extend(if arm { 183u16 } else { 62 }.to_le_bytes()); // the kind of chip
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
        part(1, 5, 0, CODE_AT, file_code as u64, file_code as u64, page); // code: read, run
        part(1, 6, data_file as u64, data_at, size, size + global_bytes as u64, page); // data: read, write
        part(0x6474E551, 6, 0, 0, 0, 0, 16); // the stack is never code
        f.extend(&self.code);
        f.resize(data_file, 0);
        f.extend(&self.data);
        Some(f)
    }

    /// Put everything together as what an ESP32-C3 starts with: a list of parts to copy
    /// to its memory, which its built-in program reads from the start of the flash.
    /// Gives nothing in the file if the program is too big.
    pub fn chip_program(mut self, start: Label, global_bytes: usize, air: bool) -> Option<Vec<u8>> {
        self.r_finish();
        while !self.code.len().is_multiple_of(16) {
            self.code.push(0);
        }
        self.data.resize(self.data.len().next_multiple_of(16) + riscv::BEFORE, 0);
        let size = self.code.len() + self.data.len();
        if air {
            return self.chip_program_after(start, global_bytes);
        }
        // Its built-in program needs the end of the memory while it works. Leave at least
        // some for the program itself too.
        if size > CHIP_ROOM || size + global_bytes + (16 << 10) > (riscv::STACK_END - riscv::MEMORY) as usize {
            return Some(vec![]);
        }
        let code_at = riscv::MEMORY_CODE as usize;
        let data_at = riscv::MEMORY as usize + self.code.len();
        if !self.connect(code_at, data_at, 0) {
            return None;
        }
        const DIO: u8 = 2;
        const FOUR_MB: u8 = 2 << 4;
        let entry = (code_at + self.place_of(start)) as u32;
        let mut f = vec![0xE9, 2, DIO, FOUR_MB];
        f.extend(entry.to_le_bytes());
        // No extra pins; for chip number 5; any revision of it; with a hash at the end.
        f.extend([0xEE, 0, 0, 0, 5, 0, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0, 0, 1]);
        for (at, part) in [(code_at, &self.code), (data_at, &self.data)] {
            f.extend((at as u32).to_le_bytes());
            f.extend((part.len() as u32).to_le_bytes());
            f.extend(part);
        }
        let check = self.code.iter().chain(&self.data).fold(0xEF, |sum, b| sum ^ b);
        f.resize((f.len() + 1).next_multiple_of(16) - 1, 0);
        f.push(check);
        let hash = Sha256::digest(&f);
        f.extend(hash);
        Some(f)
    }

    /// The same for the older ESP32, whose built-in program looks 4 KB further. Everything goes to
    /// memory: the code to its own part, the rest to another.
    pub fn esp32_program(mut self, start: Label, fault: Label, global_bytes: usize, air: bool, eye: bool) -> Vec<u8> {
        self.r_finish();
        self.data.resize(self.data.len().next_multiple_of(16) + xtensa::BEFORE, 0);
        let room = if air { xtensa::AIR_END as usize - xtensa::AIR } else { xtensa::STACK_END as usize - xtensa::DATA };
        if self.data.len() + global_bytes + (16 << 10) > room {
            return vec![];
        }
        let Some(entry) = self.translate(start, fault, air) else { return vec![] };
        if air {
            let data_from = self.code.len() + 16;
            if data_from + self.data.len() > xtensa::AIR_PAGES << 16 {
                return vec![];
            }
            return self.after_radio(if eye { RADIO_CAMERA } else { RADIO_ESP32 }, entry, data_from);
        }
        self.code.resize(self.code.len().next_multiple_of(16), 0);
        const DIO: u8 = 2;
        const FOUR_MB: u8 = 2 << 4;
        let mut f = vec![0xE9, 2, DIO, FOUR_MB];
        f.extend((entry as u32).to_le_bytes());
        f.extend([0xEE, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0, 0, 1]);
        for (at, part) in [(xtensa::DATA, &self.data), (xtensa::CODE, &self.code)] {
            f.extend((at as u32).to_le_bytes());
            f.extend((part.len() as u32).to_le_bytes());
            f.extend(part);
        }
        let check = self.code.iter().chain(&self.data).fold(0xEF, |sum, b| sum ^ b);
        f.resize((f.len() + 1).next_multiple_of(16) - 1, 0);
        f.push(check);
        let hash = Sha256::digest(&f);
        f.extend(hash);
        let mut all = vec![0xFF; ESP32_START];
        all.extend(f);
        all
    }

    /// The same for a program with Wi-Fi. The flash begins with the part for that, which is always
    /// the same; it copies ours to the memory.
    fn chip_program_after(mut self, start: Label, global_bytes: usize) -> Option<Vec<u8>> {
        // The code stays in the flash, where the chip can run it, so more memory is left.
        let data_from = self.code.len() + 16;
        if data_from + self.data.len() > riscv::AIR_PAGES << 16 {
            return Some(vec![]);
        }
        let size = self.data.len();
        if size + global_bytes + (24 << 10) > (riscv::AIR_END - riscv::AIR_STACK - riscv::AIR) as usize {
            return Some(vec![]);
        }
        let code_at = riscv::AIR_CODE as usize + 16;
        let data_at = riscv::AIR as usize;
        if !self.connect(code_at, data_at, 0) {
            return None;
        }
        let entry = code_at + self.place_of(start);
        Some(self.after_radio(RADIO, entry, data_from))
    }

    /// The part for Wi-Fi and then ours, for one of the two halves of the flash.
    fn after_radio(self, radio: &str, entry: usize, data_from: usize) -> Vec<u8> {
        let mut f = kept::bytes(radio).to_vec();
        f.resize(AFTER_RADIO, 0xFF);
        f.extend(b"PERI");
        for n in [self.data.len() as u32, entry as u32, data_from as u32] {
            f.extend(n.to_le_bytes());
        }
        f.extend(&self.code);
        f.extend(&self.data);
        f.resize(f.len().next_multiple_of(16), 0);
        // So that the board can tell whether all of it is as it was; see renew.peri. The first 64 KB start the chip and are apart.
        let sum = !f[0x10000..].iter().fold(u32::MAX, |sum, b| {
            (0..8).fold(sum ^ *b as u32, |s, _| s >> 1 ^ if s & 1 == 1 { 0xEDB8_8320 } else { 0 })
        });
        f.extend(b"SUM1");
        f.extend(sum.to_le_bytes());
        f
    }

    /// Put everything together as a complete Windows program (a PE file).
    pub fn windows_program(mut self, start: Label, global_bytes: usize, stack_bytes: u64, window: bool) -> Vec<u8> {
        self.data.resize(self.data.len().next_multiple_of(16), 0);
        let page = PAGE as usize;
        let code_at = page;
        let data_at = (code_at + self.code.len()).next_multiple_of(page);
        let data_size = self.data.len() + global_bytes;
        let imports_at = (data_at + data_size).next_multiple_of(page);

        // The imports: a list of DLLs, then two copies of a table of names, with
        // a gap after each DLL's. Windows replaces the second copy with the
        // functions' addresses.
        let dlls: Vec<&str> = [KERNEL, "USER32.dll", "GDI32.dll", "WINMM.dll", "SHELL32.dll", "COMDLG32.dll", "ADVAPI32.dll", "WS2_32.dll"]
            .into_iter()
            .filter(|d| self.imports.iter().any(|i| dll_of(i) == *d))
            .collect();
        let table = (self.imports.len() + dlls.len()) * 8;
        let first_at = imports_at + (dlls.len() + 1) * 20;
        let names_at = first_at + table * 2;
        let mut names: Vec<u8> = vec![];
        let mut entries: Vec<u8> = vec![];
        let mut imports: Vec<u8> = vec![];
        let mut places = vec![0; self.imports.len()];
        for dll in &dlls {
            let start = entries.len();
            for (n, name) in self.imports.iter().enumerate().filter(|i| dll_of(i.1) == *dll) {
                places[n] = entries.len() / 8;
                entries.extend(((names_at + names.len()) as u64).to_le_bytes());
                names.extend([0, 0]);
                names.extend(name.as_bytes());
                names.resize((names.len() + 1).next_multiple_of(2), 0);
            }
            entries.extend([0; 8]);
            for n in [first_at + start, 0, 0, names_at + names.len(), first_at + table + start] {
                imports.extend((n as u32).to_le_bytes());
            }
            names.extend(dll.as_bytes());
            names.resize((names.len() + 1).next_multiple_of(2), 0);
        }
        let list = imports.len() + 20;
        imports.resize(list, 0);
        imports.extend(&entries);
        imports.extend(&entries);
        imports.extend(&names);
        self.move_imports(&places);
        assert!(self.connect(code_at, data_at, first_at + table), "these always reach");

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
        let entry = code_at + self.place_of(start);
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
        // A program with a window doesn't get a console as well.
        f.extend(if window { 2u16 } else { 3 }.to_le_bytes());
        f.extend(0x8100u16.to_le_bytes()); // data is never code
        for n in [stack_bytes, 0x10000, 0x100000, 0x1000] {
            f.extend(n.to_le_bytes());
        }
        f.extend(0u32.to_le_bytes());
        f.extend(16u32.to_le_bytes());
        for n in 0..16 {
            // The second entry says where the imports are, the thirteenth their addresses.
            let (at, size) = match n {
                1 => (imports_at, list),
                12 => (first_at + table, table),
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

    /// Put everything together as a library that Android loads into an app, or
    /// nothing if it needs far jumps. Unlike a program it can go at any
    /// address, and Android fills in the addresses of the functions it uses.
    pub fn android_library(mut self, created: Label, wake: Option<Label>, global_bytes: usize) -> Option<Vec<u8>> {
        const PARTS: usize = 4;
        const STEP: usize = ARM_PAGE as usize;
        self.data.resize(self.data.len().next_multiple_of(16), 0);

        // Names, starting with an empty one.
        let mut names = vec![0u8];
        let mut name = |s: &str| {
            let at = names.len() as u32;
            names.extend(s.as_bytes());
            names.push(0);
            at
        };
        // Only apps that show previews need the last one.
        let more = self.imports.iter().any(|i| i.starts_with("dl"));
        let libraries = [name("libandroid.so"), name("libc.so"), if more { name("libdl.so") } else { 0 }];
        let own_name = name("libmain.so");
        let imports: Vec<u32> = self.imports.iter().map(|i| name(i)).collect();
        // What Android looks for: by itself, and for the class Face in dex.rs.
        let mut exports = vec![(name("ANativeActivity_onCreate"), created)];
        exports.extend(wake.map(|l| (name("Java_app_perigree_Face_wake"), l)));
        let count = imports.len();
        let symbols = count + 1 + exports.len();

        // The part that never changes: headers, symbols, names, a table for
        // finding names, places to fill in, then the code.
        let symbols_at = 64 + PARTS * 56;
        let names_at = symbols_at + symbols * 24;
        let finder_at = (names_at + names.len()).next_multiple_of(8);
        let finder_size = (2 + 1 + symbols) * 4;
        let fill_at = (finder_at + finder_size).next_multiple_of(8);
        let code_at = (fill_at + count * 24).next_multiple_of(16);
        let code_end = code_at + self.code.len();
        // The part that changes: what the loader reads, addresses, data, globals.
        let loader_file = code_end.next_multiple_of(16);
        let loader_at = loader_file + STEP;
        let loader_size = (13 + more as usize) * 16;
        let addresses_at = loader_at + loader_size;
        let data_at = (addresses_at + count * 8).next_multiple_of(16);
        if !self.connect(code_at, data_at, addresses_at) {
            return None;
        }
        let data_end = data_at + self.data.len();

        let mut f: Vec<u8> = vec![0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let half = |f: &mut Vec<u8>, n: usize| f.extend((n as u16).to_le_bytes());
        let four = |f: &mut Vec<u8>, n: usize| f.extend((n as u32).to_le_bytes());
        let eight = |f: &mut Vec<u8>, n: usize| f.extend((n as u64).to_le_bytes());
        let sections_at = (data_end - STEP + SECTION_NAMES.len()).next_multiple_of(8);
        half(&mut f, 3); // a library
        half(&mut f, 183); // for 64-bit ARM
        four(&mut f, 1);
        eight(&mut f, 0);
        eight(&mut f, 64);
        eight(&mut f, sections_at);
        four(&mut f, 0);
        for n in [64, 56, PARTS, 64, 8, 7] {
            half(&mut f, n);
        }
        let mut part = |kind: usize, flags: usize, file: usize, at: usize, size: usize, room: usize, align: usize| {
            four(&mut f, kind);
            four(&mut f, flags);
            for n in [file, at, at, size, room, align] {
                eight(&mut f, n);
            }
        };
        let changing = data_end - loader_at;
        part(1, 5, 0, 0, code_end, code_end, STEP);
        part(1, 6, loader_file, loader_at, changing, changing + global_bytes, STEP);
        part(2, 6, loader_file, loader_at, loader_size, loader_size, 8);
        part(0x6474E551, 6, 0, 0, 0, 0, 16);

        // Symbols: an empty one, those we use, and those Android looks for.
        f.extend([0; 24]);
        for i in &imports {
            four(&mut f, *i as usize);
            f.extend([0x12, 0, 0, 0]);
            f.extend([0; 16]);
        }
        for (export, label) in exports {
            four(&mut f, export as usize);
            f.extend([0x12, 0, 5, 0]);
            eight(&mut f, code_at + self.place_of(label));
            eight(&mut f, 4);
        }
        f.extend(&names);
        f.resize(finder_at, 0);
        // One chain through all the symbols: last to first.
        four(&mut f, 1);
        four(&mut f, symbols);
        four(&mut f, symbols - 1);
        for n in 0..symbols {
            four(&mut f, n.saturating_sub(1));
        }
        f.resize(fill_at, 0);
        for n in 0..count {
            eight(&mut f, addresses_at + n * 8);
            eight(&mut f, (n + 1) << 32 | 1025);
            eight(&mut f, 0);
        }
        f.resize(code_at, 0);
        f.extend(&self.code);
        f.resize(loader_file, 0);
        let mut notes = 0;
        let last = more.then_some((1, libraries[2] as usize));
        for (what, n) in last.into_iter().chain([
            (1, libraries[0] as usize),
            (1, libraries[1] as usize),
            (14, own_name as usize),
            (4, finder_at),
            (5, names_at),
            (6, symbols_at),
            (10, names.len()),
            (11, 24),
            (7, fill_at),
            (8, count * 24),
            (9, 24),
            (24, 0), // fill everything in at the start
            (0, 0),
        ]) {
            eight(&mut f, what);
            eight(&mut f, n);
            notes += 16;
        }
        assert_eq!(notes, loader_size);
        f.resize(data_at - STEP, 0);
        f.extend(&self.data);
        let section_names_at = f.len();
        f.extend(SECTION_NAMES);
        f.resize(sections_at, 0);
        // Android checks that sections describe the same things as the parts.
        for (name, kind, flags, at, file, size, link, info, align, each) in [
            (0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
            (1, 11, 2, symbols_at, symbols_at, symbols * 24, 2, 1, 8, 24),
            (9, 3, 2, names_at, names_at, names.len(), 0, 0, 1, 0),
            (17, 5, 2, finder_at, finder_at, finder_size, 1, 0, 4, 4),
            (23, 4, 2, fill_at, fill_at, count * 24, 1, 0, 8, 24),
            (33, 1, 6, code_at, code_at, self.code.len(), 0, 0, 16, 0),
            (39, 6, 3, loader_at, loader_file, loader_size, 2, 0, 8, 16),
            (48, 3, 0, 0, section_names_at, SECTION_NAMES.len(), 0, 0, 1, 0),
        ] {
            four(&mut f, name);
            four(&mut f, kind);
            for n in [flags, at, file, size] {
                eight(&mut f, n);
            }
            four(&mut f, link);
            four(&mut f, info);
            eight(&mut f, align);
            eight(&mut f, each);
        }
        Some(f)
    }
}
