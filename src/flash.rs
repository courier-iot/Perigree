//! Puts a program on a chip that is connected with a USB cable, and shows what it says.
//!
//! Every ESP32 and ESP32-C3 has a small program built in that can write its flash memory. It is
//! spoken to in packets: a command, its values, and a sum to check them by.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::program::ESP32_START;
use crate::steps;

type Done<T> = Result<T, String>;

#[path = "look.rs"]
pub mod look;

#[path = "flash_uno.rs"]
mod uno;

/// The chips that programs can be for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Esp32C3,
    Esp32,
    Uno,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Esp32C3 => "an ESP32-C3",
            Kind::Esp32 => "an ESP32",
            Kind::Uno => "an Arduino Uno",
        }
    }

    /// Which chip a program is for, if it is for one.
    pub fn of(program: &[u8]) -> Option<Kind> {
        let start = |at: usize| program.get(at) == Some(&0xE9);
        match () {
            _ if program.first() == Some(&b':') && uno_program(program).is_some() => Some(Kind::Uno),
            _ if start(0) => Some(Kind::Esp32C3),
            _ if start(ESP32_START) && program[..ESP32_START].iter().all(|b| *b == 0xFF) => Some(Kind::Esp32),
            _ => None,
        }
    }
}

/// Programs for an Uno are lines of numbers.
fn uno_program(program: &[u8]) -> Option<&str> {
    std::str::from_utf8(program).ok().filter(|text| crate::avr::unhex(text).is_some())
}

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
const READ_FLASH: u8 = 0x0E;
const SMALL_BEGIN: u8 = 0x10;
const SMALL_DATA: u8 = 0x11;
const CHECK_FLASH: u8 = 0x13;
const ABOUT: u8 = 0x14;

/// The names of all ports that can have a board.
pub fn ports() -> Vec<String> {
    let all = std::fs::read_dir("/dev").into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
    all.filter(|name| name.starts_with("ttyACM") || name.starts_with("ttyUSB")).collect()
}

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
            Try: build it with --for esp32-c3 or --for esp32, and write the .bin file at address 0 with esptool.\n\
            For an Uno, build it with --for uno, and write the .hex file with avrdude"
            .into());
    }
    let mut ports: Vec<(bool, String)> = ports().into_iter().map(|name| (!is_own_usb(&name), name)).collect();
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
    let kind = Kind::of(program).ok_or("this isn't a program for a chip")?;
    if let (Kind::Uno, Some(text)) = (kind, uno_program(program)) {
        return uno::write(line::Line::open(port)?, text);
    }
    let mut chip = Chip::open(port)?;
    let mut tries = 1;
    while let Err(problem) = chip.fill(program, kind) {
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

/// A memory card that was in use answers on that pin until its power goes away.
const HELD: &str = "something holds pin 2 high, so the chip can't listen; most likely the memory card";

/// The older chip's first words have "boot:0x13" in them.
fn how_it_started(words: &[u8]) -> Option<u32> {
    let words = String::from_utf8_lossy(words);
    let how = words.rsplit_once("boot:0x")?.1;
    u32::from_str_radix(how.split(|c: char| !c.is_ascii_hexdigit()).next()?, 16).ok()
}

#[test]
fn it_knows_how_the_chip_started() {
    assert_eq!(how_it_started(b"rst:0x1 (POWERON_RESET),boot:0xb (HSPI_FLASH_BOOT)\r\n"), Some(11));
    assert_eq!(how_it_started(b"boot:0x3 (x)\nboot:0x13 (SPI_FAST_FLASH_BOOT)\r\n"), Some(19));
    assert_eq!(how_it_started(b"Blink 1 from orbit"), None);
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

/// Which kind of chip is at a port.
pub fn kind(port: &str) -> Done<Kind> {
    let Ok(mut chip) = Chip::open(port)?.or_uno(port) else { return Ok(Kind::Uno) };
    chip.connect()?;
    chip.about()
}

impl Chip {
    fn open(port: &str) -> Done<Chip> {
        let line = line::Line::open(port)?;
        let own = line.own().unwrap_or_else(|| is_own_usb(port.trim_start_matches("/dev/")));
        Ok(Chip { line, own, small: true, waiting: vec![] })
    }

    /// See whether it is an Arduino Uno, which has another way of talking. Both kinds of boards can have
    /// the same part for USB, but what an Uno is asked does nothing to the others.
    fn or_uno(mut self, port: &str) -> Result<Chip, (uno::Uno, [u8; 3])> {
        let tries = match self.line.maker(port.trim_start_matches("/dev/")) {
            // Only boards of Arduino and those built like them.
            Some((0x2341 | 0x2A03, _)) => 10,
            Some((0x303A | 0x10C4, _)) => return Ok(self),
            _ if self.own => return Ok(self),
            _ => 2,
        };
        self.line = match uno::Uno::connect(self.line, tries) {
            Ok(found) => return Err(found),
            Err(line) => line,
        };
        Ok(self)
    }

    /// Connect, and write what the chip doesn't have yet.
    fn fill(&mut self, program: &[u8], kind: Kind) -> Result<(), Trouble> {
        let chip = self;
        let lasting = |lasting| Trouble { lasting, passing: String::new() };
        chip.connect().map_err(lasting)?;
        let found = chip.about().map_err(lasting)?;
        if found != kind {
            return Err(lasting(format!("this is {}, but the program is for {}", found.name(), kind.name())));
        }
        steps::say(4, &format!("found {}", kind.name()));
        if chip.own {
            chip.stay()?;
        }
        chip.ask(ATTACH_FLASH, &[0; 8], 0, 3)?;
        chip.ask(SET_FLASH, &words(&[0, 4 << 20, 64 << 10, 4 << 10, 256, 0xFFFF]), 0, 3)?;
        for (n, (at, size)) in parts(&program[if kind == Kind::Esp32 { ESP32_START } else { 0 }..]).into_iter().enumerate() {
            steps::say(6, &format!("part {n} goes to {at:#010x}, {size:#06x} bytes"));
        }
        // Much of it is often there already, above all the part for Wi-Fi, which is always the same.
        steps::say(7, "comparing it with what the chip has now");
        let mut new: Vec<(usize, &[u8])> = vec![];
        for (n, piece) in program.chunks(PIECE).enumerate() {
            if !chip.has(n * PIECE, piece)? {
                new.push((n * PIECE, piece));
            }
        }
        // What it unpacks goes into whole sectors of 4 KB. Before that the chip erases more than we ask,
        // up to 32 KB of what comes after. So a piece only goes packed if the next one follows it.
        let places: Vec<usize> = new.iter().map(|p| p.0).collect();
        let parcels: Vec<Option<Vec<u8>>> = new.iter().enumerate().map(|(n, (_, piece))| {
            if !followed(&places, n) {
                return None;
            }
            let mut full = piece.to_vec();
            full.resize(piece.len().next_multiple_of(4096), 0xFF);
            chip.small.then(|| crate::deflate::zlib(&full)).filter(|z| z.len() < piece.len() * 9 / 10)
        }).collect();
        let inside = |n: usize| parcels[n].as_deref().unwrap_or(new[n].1);
        let all: usize = (0..new.len()).map(|n| inside(n).len().div_ceil(BLOCK)).sum();
        let same = program.len().div_ceil(PIECE) - new.len();
        if same > 0 {
            steps::say(8, &format!("{same} of {} pieces are there already", same + new.len()));
        }
        let radio = program.get(crate::program::AFTER_RADIO as usize..).is_some_and(|p| p.starts_with(b"PERI"));
        if radio && all > 200 {
            steps::note("this time the part for Wi-Fi goes along, so it takes longer");
        }
        let mut done = 0;
        for (n, (at, piece)) in new.iter().enumerate() {
            let small = parcels[n].is_some();
            let inside = inside(n);
            let room = piece.len().next_multiple_of(4096);
            steps::say(10 + done * 80 / all, &format!("erasing {} KB at {at:#07x}", room >> 10));
            let begin = [room as u32, inside.len().div_ceil(BLOCK) as u32, BLOCK as u32, *at as u32, 0];
            // The older chip doesn't know the last one.
            let (first, next) = if small { (SMALL_BEGIN, SMALL_DATA) } else { (FLASH_BEGIN, FLASH_DATA) };
            // If it goes wrong now, the next try is without.
            chip.small = !small;
            chip.ask(first, &words(&begin[..if kind == Kind::Esp32 { 4 } else { 5 }]), 0, 30)?;
            for (n, part) in inside.chunks(BLOCK).enumerate() {
                let mut data = words(&[if small { part.len() } else { BLOCK } as u32, n as u32, 0, 0]);
                data.extend(part);
                if !small {
                    data.resize(16 + BLOCK, 0xFF);
                }
                let sum = data[16..].iter().fold(0xEF, |sum, b| sum ^ b);
                chip.ask(next, &data, sum as u32, 10)?;
                done += 1;
                if steps::wanted() {
                    steps::say(10 + done * 80 / all, &format!("wrote block {done} of {all}"));
                } else {
                    print!("\rwriting {}%", done * 100 / all);
                    let _ = std::io::stdout().flush();
                }
            }
            chip.small |= small;
        }
        if !steps::wanted() && all > 0 {
            println!();
        }
        steps::say(92, "checking what was written");
        // All of it, also what was there before: writing can harm what is next to it.
        for (n, piece) in program.chunks(PIECE).enumerate() {
            if !chip.has(n * PIECE, piece)? {
                chip.small = false;
                return Err("the chip didn't keep it correctly\n\nTry: once more, maybe with another cable".to_string().into());
            }
        }
        Ok(())
    }
}

/// Whether the piece after this one gets written too, right after it.
fn followed(places: &[usize], n: usize) -> bool {
    places.get(n + 1) == Some(&(places[n] + PIECE))
}

#[test]
fn a_piece_goes_packed_only_before_another() {
    let places = [0, PIECE, 3 * PIECE, 4 * PIECE, 5 * PIECE];
    let packed: Vec<bool> = (0..5).map(|n| followed(&places, n)).collect();
    assert_eq!(packed, [true, false, true, true, false]);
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
    /// Whether it gets things in their small form, which it unpacks by itself. If that ever fails, it
    /// gets them as they are.
    small: bool,
    waiting: Vec<u8>,
}

impl Chip {
    /// Restart the chip so that it listens, and wait for it.
    fn connect(&mut self) -> Done<()> {
        let mut hello = vec![7, 7, 0x12, 0x20];
        hello.extend([0x55; 32]);
        let mut rounds = 6;
        let mut round = 0;
        while round < rounds {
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
                    if round % 2 == 0 {
                        pause(50);
                    } else if self.held(Duration::from_millis(550)) && rounds == 6 {
                        // Someone can do something about that, so give them time for it.
                        rounds = 40;
                        steps::note(HELD);
                        steps::note("take the card out now; I keep trying for a minute");
                    }
                    self.line.hold(false, false);
                }
            }
            round += 1;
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
        if rounds > 6 {
            return Err(format!("{HELD}\n\nTry: take the memory card out, or pull the cable for a moment, and run it again"));
        }
        Err("the chip doesn't answer\n\n\
            Try: hold the BOOT button on the board (some call it IO0), press and let go of RESET (or EN,\n\
            or RST), then let go of BOOT, and try again"
            .into())
    }

    /// Whether the older chip just started another way because of its pin 2. It says how it
    /// started; there 16 is pin 0, which has to be low for it to listen, and 8 is pin 2, which
    /// has to be low too.
    fn held(&mut self, time: Duration) -> bool {
        let start = Instant::now();
        let mut heard = vec![];
        let mut room = [0; 4096];
        while start.elapsed() < time {
            match self.line.read(&mut room) {
                Ok(n) if n > 0 => heard.extend(&room[..n]),
                _ => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        how_it_started(&heard).is_some_and(|how| how & 0x18 == 8)
    }

    /// An ESP32-C3 would restart by itself after a while, in the middle of something.
    fn stay(&mut self) -> Done<()> {
        for (place, value) in [(0x600080A8, 0x50D83AA1), (0x60008090, 0), (0x600080A8, 0), (0x600080B0, 0x8F1D312A)] {
            self.put(place, value)?;
        }
        let calm = self.ask(READ_PLACE, &0x600080ACu32.to_le_bytes(), 0, 3)?.0 | 1 << 31;
        self.put(0x600080AC, calm)?;
        self.put(0x600080B0, 0)
    }

    fn about(&mut self) -> Done<Kind> {
        self.kind_or_name()?.map_err(|name| format!("this is {name}, and perigree only knows the ESP32 and the ESP32-C3"))
    }

    /// Which kind it is, or its name if programs can't be for it.
    fn kind_or_name(&mut self) -> Done<Result<Kind, &'static str>> {
        // Every kind has another number at this place. The older chip knows no other way.
        if self.ask(READ_PLACE, &0x40001000u32.to_le_bytes(), 0, 3).is_ok_and(|a| a.0 == 0x00F01D83) {
            return Ok(Ok(Kind::Esp32));
        }
        let kind = self.ask(ABOUT, &[], 0, 3).ok().and_then(|a| Some(u32::from_le_bytes(a.1.get(12..16)?.try_into().ok()?)));
        let name = match kind {
            Some(5) => return Ok(Ok(Kind::Esp32C3)),
            Some(2) => "an ESP32-S2",
            Some(9) => "an ESP32-S3",
            Some(12) => "an ESP32-C2",
            Some(13) => "an ESP32-C6",
            Some(16) => "an ESP32-H2",
            Some(18) => "an ESP32-P4",
            Some(20) => "an ESP32-C61",
            Some(23) => "an ESP32-C5",
            _ => "another kind of chip",
        };
        Ok(Err(name))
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
            READ_FLASH => 64,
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
    let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let end = over.clone();
    std::thread::spawn(move || {
        let mut text = String::new();
        while std::io::stdin().read_line(&mut text).is_ok_and(|n| n > 0) {
            more.lock().unwrap().extend(std::mem::take(&mut text).into_bytes());
        }
        end.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    let mut lost = false;
    let mut words = Words::default();
    loop {
        // An app that started this ends it like that, in between two looks at the cable.
        if port.starts_with("usb:") && over.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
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
        fn pread(fd: i32, to: *mut u8, size: usize, at: i64) -> isize;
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
    const RELEASE: std::ffi::c_ulong = 0x80045510;
    const INNER: std::ffi::c_ulong = 0xC0105512;
    const LET_GO: i32 = 0x5516;
    /// The most that comes at once.
    const MOST: usize = 512;

    pub enum Line {
        Port(File),
        /// An open file for the whole USB device, from the app that started us.
        Usb(Usb),
    }

    /// What turns USB into the two wires of a chip, each in a way of its own.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Way {
        /// As the makers of USB describe it. So does the part inside an ESP32-C3.
        Plain,
        Cp210x,
        Ch340,
    }

    #[derive(Clone, Copy, Debug)]
    pub struct Usb {
        fd: i32,
        way: Way,
        /// Whether that part is inside the chip itself.
        own: bool,
        maker: Option<(u16, u16)>,
        /// Where things go in and come out, and how much comes at once.
        into: u32,
        from: u32,
        most: usize,
    }

    /// Read what a USB device says about itself: first who it is, then its parts.
    fn who(fd: i32, about: &[u8]) -> Usb {
        // An ESP32-C3, if it doesn't say.
        let mut usb = Usb { fd, way: Way::Plain, own: true, maker: None, into: 0x01, from: 0x81, most: 64 };
        if about.len() < 18 || about[1] != 1 {
            return usb;
        }
        let two = |at: usize| u16::from_le_bytes([about[at], about[at + 1]]);
        usb.own = two(8) == 0x303A;
        usb.maker = Some((two(8), two(10)));
        usb.way = match (two(8), two(10)) {
            (0x10C4, _) => Way::Cp210x,
            (0x1A86, 0x7522 | 0x7523 | 0x5523) => Way::Ch340,
            _ => Way::Plain,
        };
        let (mut into, mut from) = (None, None);
        let mut at = 18;
        while at + 2 <= about.len() && about[at] >= 2 && at + about[at] as usize <= about.len() {
            match about[at + 1] {
                4 if into.is_none() || from.is_none() => (into, from) = (None, None),
                5 if about[at] >= 7 && about[at + 3] & 3 == 2 => {
                    let end = about[at + 2] as u32;
                    if end & 0x80 != 0 {
                        from = from.or(Some((end, two(at + 4) as usize)));
                    } else {
                        into = into.or(Some(end));
                    }
                }
                _ => {}
            }
            at += about[at] as usize;
        }
        if let (Some(into), Some((from, most))) = (into, from) {
            (usb.into, usb.from, usb.most) = (into, from, most.clamp(8, MOST));
        }
        usb
    }

    impl Usb {
        fn order(&self, kind: u8, what: u8, value: u16, index: u16, data: &mut [u8]) -> bool {
            let mut order = Order { kind, what, value, index, size: data.len() as u16, time: 1000, data: data.as_mut_ptr() };
            unsafe { ioctl(self.fd, ORDER, &mut order) >= 0 }
        }

        /// 115200 signs a second, of 8 bits each.
        fn begin(&self) {
            match self.way {
                Way::Plain if self.own => {}
                Way::Plain => {
                    self.order(0x21, 0x20, 0, 0, &mut [0x00, 0xC2, 0x01, 0x00, 0, 0, 8]);
                }
                Way::Cp210x => {
                    self.order(0x41, 0x00, 1, 0, &mut []);
                    self.order(0x41, 0x1E, 0, 0, &mut 115200u32.to_le_bytes());
                    self.order(0x41, 0x03, 0x0800, 0, &mut []);
                }
                Way::Ch340 => {
                    self.order(0xC0, 0x5F, 0, 0, &mut [0; 2]);
                    self.order(0x40, 0xA1, 0, 0, &mut []);
                    self.order(0x40, 0x9A, 0x1312, 0xCC83, &mut []);
                    self.order(0x40, 0x9A, 0x0F2C, 0x0008, &mut []);
                    self.order(0x40, 0x9A, 0x2518, 0x00C3, &mut []);
                }
            }
        }

        fn hold(&self, button: bool, reset: bool) {
            let both = button as u16 | (reset as u16) << 1;
            match self.way {
                Way::Plain => self.order(0x21, 0x22, both, 0, &mut []),
                Way::Cp210x => self.order(0x41, 0x07, 0x0300 | both, 0, &mut []),
                Way::Ch340 => self.order(0x40, 0xA4, !(both << 5), 0, &mut []),
            };
        }
    }

    #[test]
    fn knows_what_is_at_the_cable() {
        // What such devices say, shortened to what matters.
        let device = |vendor: u16, product: u16| {
            let mut d = vec![18, 1, 0, 2, 0, 0, 0, 64];
            d.extend(vendor.to_le_bytes());
            d.extend(product.to_le_bytes());
            d.extend([0, 1, 0, 0, 0, 1]);
            d.extend([9, 2, 0, 0, 1, 1, 0, 0x80, 50]);
            d
        };
        let part = |ends: &[[u8; 7]]| [&[9, 4, 0, 0, 0, 0xFF, 0, 0, 0][..], &ends.concat()].concat();
        let cp = [device(0x10C4, 0xEA60), part(&[[7, 5, 0x81, 2, 64, 0, 0], [7, 5, 1, 2, 64, 0, 0]])].concat();
        let cp = who(3, &cp);
        assert_eq!((cp.way, cp.own, cp.into, cp.from, cp.most), (Way::Cp210x, false, 1, 0x81, 64));
        let ch = [device(0x1A86, 0x7523), part(&[[7, 5, 0x82, 2, 32, 0, 0], [7, 5, 2, 2, 32, 0, 0], [7, 5, 0x81, 3, 8, 0, 1]])].concat();
        let ch = who(3, &ch);
        assert_eq!((ch.way, ch.own, ch.into, ch.from, ch.most), (Way::Ch340, false, 2, 0x82, 32));
        // One whose first part only gives notice.
        let c3 = [device(0x303A, 0x1001), part(&[[7, 5, 0x82, 3, 64, 0, 1]]), part(&[[7, 5, 1, 2, 64, 0, 1], [7, 5, 0x81, 2, 64, 0, 1]])].concat();
        let c3 = who(3, &c3);
        assert_eq!((c3.way, c3.own, c3.into, c3.from, c3.most), (Way::Plain, true, 1, 0x81, 64));
        // An Arduino Uno: its first part only gives notice too.
        let uno = [device(0x2341, 0x0043), part(&[[7, 5, 0x82, 3, 8, 0, 255]]), part(&[[7, 5, 4, 2, 64, 0, 1], [7, 5, 0x83, 2, 64, 0, 1]])].concat();
        let uno = who(3, &uno);
        assert_eq!((uno.way, uno.own, uno.into, uno.from, uno.most), (Way::Plain, false, 4, 0x83, 64));
        assert!(who(3, b"").own);
    }

    impl Drop for Line {
        /// Let other apps have the chip.
        fn drop(&mut self) {
            if let Line::Usb(usb) = self {
                for part in 0..2u32 {
                    unsafe { ioctl(usb.fd, RELEASE, &part) };
                }
            }
        }
    }

    impl Line {
        pub fn read(&mut self, room: &mut [u8]) -> Io<usize> {
            let usb = match self {
                Line::Port(file) => return file.read(room),
                Line::Usb(usb) => *usb,
            };
            let fd = usb.fd;
            let mut one = [0u8; MOST];
            let mut order = Bulk { end: usb.from, size: usb.most as u32, time: 100, data: one.as_mut_ptr() };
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

        /// Whether the cable goes straight to the chip. Only known for USB devices.
        pub fn own(&self) -> Option<bool> {
            match self {
                Line::Port(_) => None,
                Line::Usb(usb) => Some(usb.own),
            }
        }

        /// Who made what is at the cable, and which one it is.
        pub fn maker(&self, name: &str) -> Option<(u16, u16)> {
            let number = |what: &str| {
                // One folder up for some, two for others.
                ["..", "../.."].into_iter().find_map(|up| {
                    let text = std::fs::read_to_string(format!("/sys/class/tty/{name}/device/{up}/{what}")).ok()?;
                    u16::from_str_radix(text.trim(), 16).ok()
                })
            };
            match self {
                Line::Port(_) => Some((number("idVendor")?, number("idProduct")?)),
                Line::Usb(usb) => usb.maker,
            }
        }

        /// Whether there is nothing at the cable any more.
        pub fn gone(&mut self) -> bool {
            const NO_DEVICE: i32 = 19;
            matches!(self, Line::Usb(_)) && self.read(&mut [0; MOST]).is_err_and(|e| e.raw_os_error() == Some(NO_DEVICE))
        }

        pub fn write(&mut self, data: &[u8]) -> Io<()> {
            let usb = match self {
                Line::Port(file) => return file.write_all(data),
                Line::Usb(usb) => *usb,
            };
            for part in data.chunks(1024) {
                let mut sent = 0;
                while sent < part.len() {
                    let left = &part[sent..];
                    let mut order = Bulk { end: usb.into, size: left.len() as u32, time: 1000, data: left.as_ptr() as *mut u8 };
                    let n = unsafe { ioctl(usb.fd, BULK, &mut order) };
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
            let mut about = [0u8; 1024];
            let size = unsafe { pread(fd, about.as_mut_ptr(), about.len(), 0) };
            let usb = who(fd, &about[..size.clamp(0, about.len() as isize) as usize]);
            // Some have one part, others two.
            let parts = if size >= 23 { about[22].clamp(1, 2) as u32 } else { 2 };
            for part in 0..parts {
                unsafe {
                    // The phone's own driver may have it. If not, this does nothing.
                    let mut inner = Inner { part: part as i32, what: LET_GO, data: std::ptr::null_mut() };
                    ioctl(fd, INNER, &mut inner);
                    if ioctl(fd, CLAIM, &part) < 0 {
                        return Err(format!("the phone doesn't let me use the chip: {}", Error::last_os_error()));
                    }
                }
            }
            usb.begin();
            Ok(Line::Usb(usb))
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
                Line::Usb(usb) => usb.hold(button, reset),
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
        pub fn own(&self) -> Option<bool> {
            None
        }
        pub fn maker(&self, _: &str) -> Option<(u16, u16)> {
            None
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
