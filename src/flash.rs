//! Puts a program on a chip that is connected with a USB cable, and shows what it says.
//!
//! Every ESP32-C3 has a small program built in that can write its flash memory. It is
//! spoken to in packets: a command, its values, and a sum to check them by.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::steps;

type Done<T> = Result<T, String>;

const BLOCK: usize = 1024;
/// How much is compared and erased at once.
const PIECE: usize = 64 << 10;

const FLASH_BEGIN: u8 = 0x02;
const FLASH_DATA: u8 = 0x03;
const SYNC: u8 = 0x08;
const WRITE_PLACE: u8 = 0x09;
const READ_PLACE: u8 = 0x0A;
const SET_FLASH: u8 = 0x0B;
const ATTACH_FLASH: u8 = 0x0D;
const CHECK_FLASH: u8 = 0x13;
const ABOUT: u8 = 0x14;

/// Find the chip's port, or say what to do.
pub fn find(asked: Option<&str>) -> Done<String> {
    if let Some(port) = asked {
        // On a phone the app opens the chip, and gives us the open file.
        if port.starts_with("usb:") {
            return Ok(port.into());
        }
        return if Path::new(port).exists() { Ok(port.into()) } else { Err(format!("there is no {port}")) };
    }
    if !cfg!(target_os = "linux") {
        return Err("perigree can only write to a chip from Linux for now\n\n\
            Try: build it with --for esp32-c3 and write the .bin file at address 0 with esptool"
            .into());
    }
    let mut ports = vec![];
    for entry in std::fs::read_dir("/dev").into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("ttyACM") || name.starts_with("ttyUSB") {
            ports.push((!is_own_usb(&name), name));
        }
    }
    ports.sort();
    let best = ports.iter().filter(|p| p.0 == ports[0].0).count();
    match ports.first() {
        None => Err("no chip found\n\n\
            Try: use a cable that also carries data, not only power. If it still isn't found, hold\n\
            the BOOT button on the board while you plug it in, then let go"
            .into()),
        Some(p) if best == 1 => Ok(format!("/dev/{}", p.1)),
        _ => {
            let all: Vec<String> = ports.iter().take(best).map(|p| format!("--port /dev/{}", p.1)).collect();
            Err(format!("there is more than one\n\nChoose with: {}", all.join(" or ")))
        }
    }
}

/// Whether this port is the USB part inside a chip of Espressif, not a converter.
fn is_own_usb(name: &str) -> bool {
    let vendor = std::fs::read_to_string(format!("/sys/class/tty/{name}/device/../idVendor"));
    vendor.is_ok_and(|v| v.trim() == "303a")
}

/// Write a program to the chip and start it. Gives the line, so that nothing it says is lost.
pub fn write(port: &str, program: &[u8]) -> Done<line::Line> {
    steps::say(0, "looking for the chip");
    let mut chip = Chip { line: line::Line::open(port)?, own: port.starts_with("usb:") || is_own_usb(port.trim_start_matches("/dev/")), waiting: vec![] };
    let mut tries = 1;
    while let Err(problem) = chip.fill(program) {
        // An answer can get lost on the way. What is on the chip already stays there, so
        // beginning again only does the rest.
        if tries == 4 || !problem.lasting.is_empty() || chip.line.gone() {
            return Err(problem.lasting + &problem.passing);
        }
        tries += 1;
        steps::note(&format!("{}, so I go on from there", problem.passing.lines().next().unwrap_or_default()));
    }
    steps::say(97, "starting it");
    chip.restart();
    steps::say(100, "on the chip and running");
    Ok(chip.line)
}

/// What went wrong: either something that trying again can't help, or something that it may.
struct Trouble {
    lasting: String,
    passing: String,
}

impl From<String> for Trouble {
    fn from(passing: String) -> Trouble {
        Trouble { lasting: String::new(), passing }
    }
}

impl Chip {
    /// Connect, and write what the chip doesn't have yet.
    fn fill(&mut self, program: &[u8]) -> Result<(), Trouble> {
        let chip = self;
        let lasting = |lasting| Trouble { lasting, passing: String::new() };
        chip.connect().map_err(lasting)?;
        chip.about().map_err(lasting)?;
        steps::say(4, "found an ESP32-C3");
        if chip.own {
            // These would restart it in the middle of writing.
            for (place, value) in [(0x600080A8, 0x50D83AA1), (0x60008090, 0), (0x600080A8, 0), (0x600080B0, 0x8F1D312A)] {
                chip.put(place, value)?;
            }
            let calm = chip.ask(READ_PLACE, &0x600080ACu32.to_le_bytes(), 0, 3)?.0 | 1 << 31;
            chip.put(0x600080AC, calm)?;
            chip.put(0x600080B0, 0)?;
        }
        chip.ask(ATTACH_FLASH, &[0; 8], 0, 3)?;
        chip.ask(SET_FLASH, &words(&[0, 4 << 20, 64 << 10, 4 << 10, 256, 0xFFFF]), 0, 3)?;
        for (n, (at, size)) in parts(program).into_iter().enumerate() {
            steps::say(6, &format!("part {n} goes to {at:#010x}, {size:#06x} bytes"));
        }
        // Much of it is often there already, above all the part for Wi-Fi, which is always the same.
        steps::say(7, "comparing it with what the chip has now");
        let mut new = vec![];
        for (n, piece) in program.chunks(PIECE).enumerate() {
            if !chip.has(n * PIECE, piece)? {
                new.push((n * PIECE, piece));
            }
        }
        let all: usize = new.iter().map(|(_, piece)| piece.len().div_ceil(BLOCK)).sum();
        let same = program.len().div_ceil(PIECE) - new.len();
        if same > 0 {
            steps::say(8, &format!("{same} of {} pieces are there already", same + new.len()));
        }
        let radio = program.get(crate::program::AFTER_RADIO as usize..).is_some_and(|p| p.starts_with(b"PERI"));
        if radio && all > 200 {
            steps::note("this time the part for Wi-Fi goes along, so it takes longer");
        }
        let mut done = 0;
        for (at, piece) in &new {
            let room = piece.len().next_multiple_of(4096);
            steps::say(10 + done * 80 / all, &format!("erasing {} KB at {at:#07x}", room >> 10));
            chip.ask(FLASH_BEGIN, &words(&[room as u32, piece.len().div_ceil(BLOCK) as u32, BLOCK as u32, *at as u32, 0]), 0, 30)?;
            for (n, part) in piece.chunks(BLOCK).enumerate() {
                let mut data = words(&[BLOCK as u32, n as u32, 0, 0]);
                data.extend(part);
                data.resize(16 + BLOCK, 0xFF);
                let sum = data[16..].iter().fold(0xEF, |sum, b| sum ^ b);
                chip.ask(FLASH_DATA, &data, sum as u32, 10)?;
                done += 1;
                if steps::wanted() {
                    steps::say(10 + done * 80 / all, &format!("wrote block {done} of {all}"));
                } else {
                    print!("\rwriting {}%", done * 100 / all);
                    let _ = std::io::stdout().flush();
                }
            }
        }
        if !steps::wanted() && all > 0 {
            println!();
        }
        steps::say(92, "checking what was written");
        for (at, piece) in new {
            if !chip.has(at, piece)? {
                return Err("the chip didn't keep it correctly\n\nTry: once more, maybe with another cable".to_string().into());
            }
        }
        Ok(())
    }
}

/// Where a program's parts go in the chip's memory, and how large they are.
fn parts(program: &[u8]) -> Vec<(u32, u32)> {
    let word = |at: usize| program.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let mut at = 24;
    let mut all = vec![];
    for _ in 0..program.get(1).copied().unwrap_or(0).min(16) {
        let (Some(to), Some(size)) = (word(at), word(at + 4)) else { break };
        all.push((to, size));
        at += 8 + size as usize;
    }
    all
}

fn words(all: &[u32]) -> Vec<u8> {
    all.iter().flat_map(|n| n.to_le_bytes()).collect()
}

struct Chip {
    line: line::Line,
    /// Whether the USB cable goes straight to the chip.
    own: bool,
    waiting: Vec<u8>,
}

impl Chip {
    /// Restart the chip so that it listens, and wait for it.
    fn connect(&mut self) -> Done<()> {
        let mut hello = vec![7, 7, 0x12, 0x20];
        hello.extend([0x55; 32]);
        for round in 0..6 {
            // The program on a chip doesn't listen to us, and what we send to it gets stuck. So
            // restart that first. A converter's chip may be listening already, because someone
            // held its button, and one with its own USB may not know our way of restarting it.
            if round != if self.own { 3 } else { 0 } {
                let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
                if self.own {
                    // (what is held: the button, the reset)
                    for (button, reset) in [(false, false), (true, false), (true, true), (false, true), (false, false)] {
                        self.line.hold(button, reset);
                        pause(100);
                    }
                } else {
                    self.line.hold(false, true);
                    pause(100);
                    self.line.hold(true, false);
                    pause(if round % 2 == 0 { 550 } else { 50 });
                    self.line.hold(false, false);
                }
            }
            self.line.forget();
            self.waiting.clear();
            for _ in 0..4 {
                if let Err(e) = self.send(SYNC, &hello, 0) {
                    if self.line.gone() {
                        return Err(e);
                    }
                    break; // it doesn't listen yet
                }
                if self.answer(SYNC, Duration::from_millis(150)).is_some() {
                    // It answers several times.
                    while self.answer(SYNC, Duration::from_millis(100)).is_some() {}
                    return Ok(());
                }
            }
        }
        Err("the chip doesn't answer\n\n\
            Try: hold the BOOT button on the board, press and let go of RESET, then let go of BOOT, and try again"
            .into())
    }

    /// Make sure that it is the right kind.
    fn about(&mut self) -> Done<()> {
        let kind = self.ask(ABOUT, &[], 0, 3).ok().and_then(|a| Some(u32::from_le_bytes(a.1.get(12..16)?.try_into().ok()?)));
        let name = match kind {
            Some(5) => return Ok(()),
            Some(2) => "an ESP32-S2",
            Some(9) => "an ESP32-S3",
            Some(12) => "an ESP32-C2",
            Some(13) => "an ESP32-C6",
            Some(16) => "an ESP32-H2",
            _ => "another kind of chip",
        };
        Err(format!("this is {name}, but the program is for an ESP32-C3"))
    }

    /// Whether its flash already has this at that place.
    fn has(&mut self, at: usize, piece: &[u8]) -> Done<bool> {
        let (_, found) = self.ask(CHECK_FLASH, &words(&[at as u32, piece.len() as u32, 0, 0]), 0, 5)?;
        Ok(found.starts_with(md5(piece).as_bytes()))
    }

    fn put(&mut self, place: u32, value: u32) -> Done<()> {
        self.ask(WRITE_PLACE, &words(&[place, value, u32::MAX, 0]), 0, 3).map(|_| ())
    }

    fn send(&mut self, what: u8, data: &[u8], sum: u32) -> Done<()> {
        let mut plain = vec![0, what];
        plain.extend((data.len() as u16).to_le_bytes());
        plain.extend(sum.to_le_bytes());
        plain.extend(data);
        let mut packet = vec![0xC0];
        for b in plain {
            match b {
                0xC0 => packet.extend([0xDB, 0xDC]),
                0xDB => packet.extend([0xDB, 0xDD]),
                _ => packet.push(b),
            }
        }
        packet.push(0xC0);
        self.line.write(&packet).map_err(|e| format!("the chip can't be reached: {e}"))
    }

    /// Give a command and wait for what comes back: a number and maybe more.
    fn ask(&mut self, what: u8, data: &[u8], sum: u32, seconds: u64) -> Done<(u32, Vec<u8>)> {
        self.send(what, data, sum)?;
        let Some((value, rest)) = self.answer(what, Duration::from_secs(seconds)) else {
            return Err("the chip stopped answering\n\nTry: once more".into());
        };
        // After what was asked for, if that is anything, comes 0 if all is well.
        let extra = match what {
            CHECK_FLASH => 32,
            ABOUT => 20,
            _ => 0,
        };
        match rest.get(if rest.len() > extra { extra } else { 0 }) {
            Some(0) => Ok((value, rest)),
            _ => Err(format!("the chip refused step {what} (it said {:?})", rest.get(..2.min(rest.len())).unwrap_or(&[]))),
        }
    }

    fn answer(&mut self, what: u8, patience: Duration) -> Option<(u32, Vec<u8>)> {
        let start = Instant::now();
        loop {
            while let Some(packet) = self.packet() {
                if packet.len() >= 10 && packet[0] == 1 && packet[1] == what {
                    let value = u32::from_le_bytes(packet[4..8].try_into().unwrap());
                    return Some((value, packet[8..].to_vec()));
                }
            }
            if start.elapsed() > patience {
                return None;
            }
            let mut room = [0; 4096];
            match self.line.read(&mut room) {
                Ok(n) if n > 0 => self.waiting.extend(&room[..n]),
                _ => std::thread::sleep(Duration::from_millis(1)),
            }
        }
    }

    /// Take a complete packet out of what came in.
    fn packet(&mut self) -> Option<Vec<u8>> {
        loop {
            let start = self.waiting.iter().position(|b| *b == 0xC0)?;
            let length = self.waiting[start + 1..].iter().position(|b| *b == 0xC0)?;
            let inside = self.waiting[start + 1..start + 1 + length].to_vec();
            // An end can also be the start of the next, if nothing was in between.
            self.waiting.drain(..start + 1 + if length == 0 { 0 } else { length + 1 });
            if length == 0 {
                continue;
            }
            let mut out = vec![];
            let mut escaped = false;
            for b in inside {
                match b {
                    0xDB => {}
                    0xDC if escaped => out.push(0xC0),
                    0xDD if escaped => out.push(0xDB),
                    b => out.push(b),
                }
                escaped = b == 0xDB;
            }
            return Some(out);
        }
    }

    fn restart(&mut self) {
        self.line.hold(false, true);
        std::thread::sleep(Duration::from_millis(200));
        // Its first words come right after this, and it can't keep them for long. So
        // don't wait here, but listen.
        self.line.hold(false, false);
    }
}

/// Programs send lines to each other that begin with a byte 2; see talk.peri. Show those that
/// say something with a sign in front, and leave out the greetings.
#[derive(Default)]
struct Words {
    line: Vec<u8>,
    between: bool,
    inside: bool,
}

impl Words {
    fn shown(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![];
        for b in bytes {
            if *b == 2 {
                // This always begins something. What came before was cut off.
                if self.inside && !self.between {
                    out.push(b'\n');
                }
                (self.between, self.inside) = (true, false);
                self.line.clear();
            } else if self.between {
                self.line.push(*b);
                if *b == b'\n' {
                    self.between = false;
                    let line = std::mem::take(&mut self.line);
                    if line[0] == b'm' {
                        out.extend("» ".bytes());
                        let mut rest = line[1..].iter();
                        while let Some(b) = rest.next() {
                            out.push(if *b == 16 { rest.next().map_or(16, |b| b.wrapping_sub(64)) } else { *b });
                        }
                    }
                }
            } else {
                self.inside = *b != b'\n';
                out.push(*b);
            }
        }
        out
    }
}

/// Show what the program on the chip says, and send it what is typed.
pub fn listen(port: &str, line: Option<line::Line>) -> Done<()> {
    let mut line = line.map_or_else(|| line::Line::open(port), Ok)?;
    line.hold(false, false);
    let mut port = port.to_string();
    let typed = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let more = typed.clone();
    std::thread::spawn(move || {
        let mut text = String::new();
        while std::io::stdin().read_line(&mut text).is_ok_and(|n| n > 0) {
            more.lock().unwrap().extend(std::mem::take(&mut text).into_bytes());
        }
    });
    let mut lost = false;
    let mut words = Words::default();
    loop {
        let mut room = [0; 4096];
        match line.read(&mut room) {
            // Nothing for a tenth of a second. A port that is gone gives that at once.
            Ok(0) if port.starts_with("usb:") || Path::new(&port).exists() => {
                // Usually this took a while, but a line that ended gives nothing at once.
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(n) if n > 0 => {
                let mut out = std::io::stdout();
                if out.write_all(&words.shown(&room[..n])).and_then(|_| out.flush()).is_err() {
                    return Ok(()); // nobody reads this any more
                }
            }
            Err(e) if [std::io::ErrorKind::Interrupted, std::io::ErrorKind::WouldBlock].contains(&e.kind()) => {}
            // The app has to open it again, because only the phone knows its new name.
            _ if port.starts_with("usb:") => return Err("the chip isn't at the cable any more".into()),
            _ => {
                if !lost {
                    eprintln!("(the chip is gone; waiting for it to come back)");
                    lost = true;
                }
                std::thread::sleep(Duration::from_millis(200));
                // It can come back under another name.
                if !Path::new(&port).exists() {
                    port = find(None).unwrap_or(port);
                }
                if let Ok(again) = line::Line::open(&port) {
                    line = again;
                    line.hold(false, false);
                    lost = false;
                }
            }
        }
        let all = std::mem::take(&mut *typed.lock().unwrap());
        // A few at a time, because the chip has little room for them.
        for part in all.chunks(32) {
            let _ = line.write(part);
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

#[cfg(target_os = "linux")]
pub mod line {
    //! A port to a chip, as Linux has it.
    use std::fs::File;
    use std::io::{Error, ErrorKind, Read, Result as Io, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    #[repr(C)]
    #[derive(Default)]
    struct Termios {
        modes: [u32; 4],
        line: u8,
        signs: [u8; 32],
        speeds: [u32; 2],
    }

    extern "C" {
        fn tcgetattr(fd: i32, t: *mut Termios) -> i32;
        fn tcsetattr(fd: i32, how: i32, t: *const Termios) -> i32;
        fn tcflush(fd: i32, what: i32) -> i32;
        fn cfmakeraw(t: *mut Termios);
        fn cfsetspeed(t: *mut Termios, speed: u32) -> i32;
        fn ioctl(fd: i32, what: std::ffi::c_ulong, ...) -> i32;
    }

    /// What Linux wants to know for sending something to a USB device or getting it.
    #[repr(C)]
    struct Order {
        kind: u8,
        what: u8,
        value: u16,
        index: u16,
        size: u16,
        time: u32,
        data: *mut u8,
    }

    #[repr(C)]
    struct Bulk {
        end: u32,
        size: u32,
        time: u32,
        data: *mut u8,
    }

    #[repr(C)]
    struct Inner {
        part: i32,
        what: i32,
        data: *mut u8,
    }

    const ORDER: std::ffi::c_ulong = 0xC0185500;
    const BULK: std::ffi::c_ulong = 0xC0185502;
    const CLAIM: std::ffi::c_ulong = 0x8004550F;
    const INNER: std::ffi::c_ulong = 0xC0105512;
    const LET_GO: i32 = 0x5516;
    /// The chip's USB part has its serial line at these ends, and sends 64 bytes at a time.
    const INTO: u32 = 0x01;
    const FROM: u32 = 0x81;
    const MOST: usize = 64;

    pub enum Line {
        Port(File),
        /// An open file for the whole USB device, from the app that started us.
        Usb(i32),
    }

    impl Line {
        pub fn read(&mut self, room: &mut [u8]) -> Io<usize> {
            let fd = match self {
                Line::Port(file) => return file.read(room),
                Line::Usb(fd) => *fd,
            };
            let mut one = [0u8; MOST];
            let mut order = Bulk { end: FROM, size: MOST as u32, time: 100, data: one.as_mut_ptr() };
            let n = unsafe { ioctl(fd, BULK, &mut order) };
            if n < 0 {
                let e = Error::last_os_error();
                // Nothing came in time.
                return if e.kind() == ErrorKind::TimedOut { Ok(0) } else { Err(e) };
            }
            let n = (n as usize).min(room.len());
            room[..n].copy_from_slice(&one[..n]);
            Ok(n)
        }

        /// Whether there is nothing at the cable any more.
        pub fn gone(&mut self) -> bool {
            const NO_DEVICE: i32 = 19;
            matches!(self, Line::Usb(_)) && self.read(&mut [0; MOST]).is_err_and(|e| e.raw_os_error() == Some(NO_DEVICE))
        }

        pub fn write(&mut self, data: &[u8]) -> Io<()> {
            let fd = match self {
                Line::Port(file) => return file.write_all(data),
                Line::Usb(fd) => *fd,
            };
            for part in data.chunks(MOST * 16) {
                let mut sent = 0;
                while sent < part.len() {
                    let left = &part[sent..];
                    let mut order = Bulk { end: INTO, size: left.len() as u32, time: 1000, data: left.as_ptr() as *mut u8 };
                    let n = unsafe { ioctl(fd, BULK, &mut order) };
                    if n <= 0 {
                        return Err(Error::last_os_error());
                    }
                    sent += n as usize;
                }
            }
            Ok(())
        }

        fn usb(number: &str) -> Result<Line, String> {
            let fd: i32 = number.parse().map_err(|_| "usb: needs the number of an open file after it".to_string())?;
            for part in [0u32, 1] {
                unsafe {
                    // The phone's own driver may have it. If not, this does nothing.
                    let mut inner = Inner { part: part as i32, what: LET_GO, data: std::ptr::null_mut() };
                    ioctl(fd, INNER, &mut inner);
                    if ioctl(fd, CLAIM, &part) < 0 {
                        return Err(format!("the phone doesn't let me use the chip: {}", Error::last_os_error()));
                    }
                }
            }
            Ok(Line::Usb(fd))
        }

        pub fn open(port: &str) -> Result<Line, String> {
            if let Some(number) = port.strip_prefix("usb:") {
                return Self::usb(number);
            }
            const NO_TERMINAL: i32 = 0x100;
            let file = std::fs::OpenOptions::new().read(true).write(true).custom_flags(NO_TERMINAL).open(port);
            let file = file.map_err(|e| match e.kind() {
                std::io::ErrorKind::PermissionDenied => format!(
                    "you may not use {port} yet\n\n\
                    Try: sudo usermod -aG dialout $USER\n\
                    then log out and in again, which is only needed once"
                ),
                _ => format!("I can't open {port}: {e}"),
            })?;
            let mut t = Termios::default();
            const FAST: u32 = 0o10002; // 115200
            const LOCAL: u32 = 0o4000;
            const HANG_UP: u32 = 0o2000;
            unsafe {
                if tcgetattr(file.as_raw_fd(), &mut t) != 0 {
                    return Err(format!("{port} isn't a port to a chip"));
                }
                cfmakeraw(&mut t);
                cfsetspeed(&mut t, FAST);
                t.modes[2] = (t.modes[2] | LOCAL) & !HANG_UP;
                // Reading waits for a tenth of a second at most.
                t.signs[5] = 1;
                t.signs[6] = 0;
                tcsetattr(file.as_raw_fd(), 0, &t);
            }
            Ok(Line::Port(file))
        }

        /// Hold the board's button and its reset, or let go. Both have a wire of their own.
        pub fn hold(&mut self, button: bool, reset: bool) {
            const SET_WIRES: std::ffi::c_ulong = 0x5418;
            match self {
                Line::Port(file) => {
                    let wires = button as i32 * 2 | reset as i32 * 4;
                    unsafe { ioctl(file.as_raw_fd(), SET_WIRES, &wires) };
                }
                Line::Usb(fd) => {
                    let value = button as u16 | (reset as u16) << 1;
                    let mut order = Order { kind: 0x21, what: 0x22, value, index: 0, size: 0, time: 1000, data: std::ptr::null_mut() };
                    unsafe { ioctl(*fd, ORDER, &mut order) };
                }
            }
        }

        /// Throw away what came in.
        pub fn forget(&mut self) {
            match self {
                Line::Port(file) => unsafe {
                    tcflush(file.as_raw_fd(), 0);
                },
                Line::Usb(_) => {
                    // A program that keeps talking would never let this end.
                    let start = std::time::Instant::now();
                    let mut room = [0; MOST];
                    while start.elapsed().as_millis() < 200 {
                        if !self.read(&mut room).is_ok_and(|n| n > 0) {
                            return;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub mod line {
    pub struct Line;

    impl Line {
        pub fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Ok(0)
        }
        pub fn write(&mut self, _: &[u8]) -> std::io::Result<()> {
            Ok(())
        }
        pub fn open(port: &str) -> Result<Line, String> {
            Err(format!("I can't use {port}, because perigree can only write to a chip from Linux for now"))
        }
        pub fn gone(&mut self) -> bool {
            false
        }
        pub fn hold(&mut self, _: bool, _: bool) {}
        pub fn forget(&mut self) {}
    }
}

/// The chip can only give this kind of sum of what is in its flash.
fn md5(data: &[u8]) -> String {
    const TURNS: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]];
    let mut sums = [0x67452301u32, 0xEFCDAB89, 0x98BADCFE, 0x10325476];
    let mut all = data.to_vec();
    all.push(0x80);
    all.resize((all.len() + 8).next_multiple_of(64) - 8, 0);
    all.extend((data.len() as u64 * 8).to_le_bytes());
    for block in all.chunks(64) {
        let part = |n: usize| u32::from_le_bytes(block[n * 4..n * 4 + 4].try_into().unwrap());
        let [mut a, mut b, mut c, mut d] = sums;
        for i in 0..64 {
            let (mix, from) = match i / 16 {
                0 => (b & c | !b & d, i),
                1 => (d & b | !d & c, (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), 7 * i % 16),
            };
            let steady = ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32;
            let sum = a.wrapping_add(mix).wrapping_add(steady).wrapping_add(part(from));
            (a, d, c) = (d, c, b);
            b = b.wrapping_add(sum.rotate_left(TURNS[i / 16][i % 4]));
        }
        for (sum, n) in sums.iter_mut().zip([a, b, c, d]) {
            *sum = sum.wrapping_add(n);
        }
    }
    sums.iter().flat_map(|n| n.to_le_bytes()).map(|b| format!("{b:02x}")).collect()
}

#[test]
fn sums_for_the_chip() {
    assert_eq!(md5(b""), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(md5(b"message digest"), "f96b697d7cb7938d525a2f31aaf161d0");
    assert_eq!(md5(&[b'a'; 119]), md5(&[b'a'; 119]));
}
