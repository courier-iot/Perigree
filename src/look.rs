//! Says what is at the cable: which chip, what it has, and what is on it. Nothing gets written to
//! its flash, not even for the closer look, whose program only goes to the chip's memory.

use std::time::{Duration, Instant};

use super::{words, Chip, Done, Kind};
use crate::program::ESP32_START;
use crate::steps;

const MEMORY_BEGIN: u8 = 0x05;
const MEMORY_END: u8 = 0x06;
const MEMORY_DATA: u8 = 0x07;

/// What we find out, as lines with a name each.
#[derive(Default)]
struct Found {
    title: String,
    /// Whether its flash is inside the chip, at other pins than usual.
    inside: bool,
    lines: Vec<(&'static str, String)>,
}

impl Found {
    fn add(&mut self, name: &'static str, what: impl Into<String>) {
        self.lines.push((name, what.into()));
    }
}

/// Look, and show it. The program is for the closer look, if that is wanted.
pub fn look(port: &str, closer: Option<&dyn Fn() -> Done<Vec<u8>>>) -> Done<()> {
    steps::say(0, "looking for the chip");
    let chip = Chip::open(port)?;
    let maker = chip.line.maker(port.trim_start_matches("/dev/"));
    let mut chip = match chip.or_uno(port) {
        Ok(chip) => chip,
        Err((uno, chip)) => return super::uno::show(uno, chip, maker),
    };
    chip.connect()?;
    steps::say(20, "asking it about itself");
    let cable = cable(chip.line.maker(port.trim_start_matches("/dev/")), chip.own);
    let kind = match chip.kind_or_name()? {
        Ok(kind) => kind,
        Err(name) => {
            println!("{name}\n");
            println!("  USB        {cable}");
            println!("\nPerigree can't make programs for this chip yet, only for the ESP32, the ESP32-C3 and the Arduino Uno.");
            chip.restart();
            return Ok(());
        }
    };
    let mut found = if kind == Kind::Esp32 { esp32(&mut chip)? } else { esp32_c3(&mut chip)? };
    found.add("USB", cable);
    steps::say(40, "asking its flash");
    if chip.own {
        chip.stay()?;
    }
    chip.ask(super::ATTACH_FLASH, &[0; 8], 0, 3)?;
    let id = chip.flash_id(kind)?;
    found.lines.insert(2, ("flash", flash(id)));
    let on_it = chip.on_it(kind)?;
    found.add("on it now", on_it);
    found.inside = kind == Kind::Esp32 && matches!(found.title.split(',').next(), Some("ESP32-D2WD" | "ESP32-U4WDH" | "ESP32-PICO-V3" | "ESP32-PICO-D4" | "ESP32-PICO-V3-02"));
    let mut board = if kind == Kind::Esp32C3 {
        if chip.own { "Most likely a small C3 board, like the SuperMini." } else { "A board with an ESP32-C3 and a USB chip beside it." }
    } else {
        "An ESP32 board: a dev board like the 32, 32U or 32D, or an ESP32-CAM on its USB foot.\nThe chip can't tell these apart by itself. A closer look can."
    }
    .to_string();
    let mut camera = false;
    // Whether someone joined it to an ordinary board.
    let mut wired = false;
    let mut more = false;
    match closer {
        Some(program) if kind == Kind::Esp32 => {
            steps::say(50, "making the program for the closer look");
            let program = program()?;
            let said = chip.try_out(&program[ESP32_START..])?;
            let mut card = "none, or it doesn't answer".to_string();
            for line in said.lines() {
                match line.split_once(' ') {
                    Some(("memory", size)) => {
                        more = true;
                        let part = if size == "8" { ", of which 4 MB are easy to use" } else { "" };
                        found.lines.insert(2, ("beside it", format!("{size} MB more memory{part}")));
                    }
                    Some(("camera", name)) => {
                        camera = true;
                        wired = name == "OV7670";
                        found.add("camera", name);
                    }
                    Some(("card", size)) => {
                        let size: u32 = size.parse().unwrap_or(0);
                        card = if size > 1900 { format!("{:.0} GB", size as f64 * 1.048576 / 1000.0) } else { format!("{size} MB") };
                    }
                    _ => {}
                }
            }
            if camera && !(wired && card.starts_with("none")) {
                found.add("card", card);
            }
            board = match (camera, more) {
                (true, _) if wired => "An ESP32 board with an OV7670 camera, whose wires for asking it things are right.",
                (true, _) => "An ESP32-CAM, or a board built like it.",
                (_, true) => "An ESP32 board with more memory, but no camera answers. Maybe a WROVER, or an ESP32-CAM\nwhose camera isn't plugged in well.",
                _ => "A plain ESP32 board, like the 32, 32U or 32D: no camera and no extra memory.",
            }
            .into();
        }
        Some(_) => steps::note("a closer look finds nothing more on an ESP32-C3"),
        None => {}
    }
    steps::say(97, "starting what was on it again");
    chip.restart();
    steps::say(100, "that's all");
    println!("{}\n{board}\n", found.title);
    for (name, what) in &found.lines {
        println!("  {name:<10} {what}");
    }
    println!();
    for line in pins(kind, camera, wired, more || found.inside).lines() {
        println!("  {line}");
    }
    println!("\nPrograms for it: --for {}", if kind == Kind::Esp32 { "esp32" } else { "esp32-c3" });
    if closer.is_none() && kind == Kind::Esp32 {
        println!("For a camera, a card and more memory, look closer: perigree board --closer");
    }
    Ok(())
}

fn esp32(chip: &mut Chip) -> Done<Found> {
    let mut fuse = |n: u32| chip.read(0x3FF5A000 + n * 4);
    let (low, high, about, more) = (fuse(1)?, fuse(2)?, fuse(3)?, fuse(5)?);
    let late = chip.read(0x3FF6607C)? >> 31;
    let major = esp32_major(about >> 15 & 1, more >> 20 & 1, late);
    let one = about & 1 == 1;
    let case = about >> 9 & 7 | (about >> 2 & 1) << 3;
    let name = match (case, one, major == 3) {
        (0, true, _) => "ESP32-S0WDQ6",
        (0, _, true) => "ESP32-D0WDQ6-V3",
        (0, ..) => "ESP32-D0WDQ6",
        (1, true, _) => "ESP32-S0WD",
        (1, _, true) => "ESP32-D0WD-V3",
        (1, ..) => "ESP32-D0WD",
        (2, ..) => "ESP32-D2WD",
        (4, ..) => "ESP32-U4WDH",
        (5, _, true) => "ESP32-PICO-V3",
        (5, ..) => "ESP32-PICO-D4",
        (6, ..) => "ESP32-PICO-V3-02",
        (7, ..) => "ESP32-D0WDR2-V3",
        _ => "ESP32",
    };
    let mut found = Found { title: format!("{name}, revision {major}.{}", more >> 24 & 3), ..Found::default() };
    if case == 6 {
        found.add("beside it", "2 MB more memory");
    }
    let slow = about >> 12 & 3 == 3;
    found.add("processor", format!("{}, up to {} MHz", if one { "1 core" } else { "2 cores" }, if slow { 160 } else { 240 }));
    found.add("memory", "520 KB");
    found.add("radio", if about >> 1 & 1 == 0 { "Wi-Fi 4 (2.4 GHz) and Bluetooth" } else { "Wi-Fi 4 (2.4 GHz)" });
    found.add("address", address(low, high));
    Ok(found)
}

/// Three bits in three places, each added when a new one was made.
fn esp32_major(first: u32, second: u32, third: u32) -> u32 {
    match (first, second, third) {
        (1, 1, 1) => 3,
        (1, 1, 0) => 2,
        (1, ..) => 1,
        _ => 0,
    }
}

fn esp32_c3(chip: &mut Chip) -> Done<Found> {
    let mut fuse = |n: u32| chip.read(0x60008844 + n * 4);
    let (low, high, about, more) = (fuse(0)?, fuse(1)?, fuse(3)?, fuse(5)?);
    let name = match about >> 21 & 7 {
        1 => "ESP8685, a small ESP32-C3",
        3 => "ESP8686, a small ESP32-C3",
        _ => "ESP32-C3",
    };
    let minor = (more >> 23 & 1) << 3 | about >> 18 & 7;
    let mut found = Found { title: format!("{name}, revision {}.{minor}", more >> 24 & 3), ..Found::default() };
    found.add("processor", "1 core (RISC-V), up to 160 MHz");
    found.add("memory", "400 KB");
    found.add("radio", "Wi-Fi 4 (2.4 GHz) and Bluetooth LE 5");
    found.add("address", address(low, high));
    Ok(found)
}

fn address(low: u32, high: u32) -> String {
    let all = (high as u64 & 0xFFFF) << 32 | low as u64;
    let parts: Vec<String> = (0..6).rev().map(|n| format!("{:02x}", all >> (n * 8) & 0xFF)).collect();
    parts.join(":")
}

/// A flash says who made it, and its size as a power of two.
fn flash(id: u32) -> String {
    let size = id >> 16 & 0xFF;
    let maker = match id & 0xFF {
        0xEF => "Winbond",
        0xC8 => "GigaDevice",
        0x20 => "XMC",
        0x68 => "Boya",
        0x5E => "Zbit",
        0x85 => "Puya",
        0xA1 => "Fudan",
        0xC2 => "Macronix",
        0x9D => "ISSI",
        0x0B => "XTX",
        0xCD => "TH",
        0xD8 => "a maker I don't know, id d8",
        0 | 0xFF => return "doesn't answer".into(),
        n => return format!("{}, from a maker I don't know (id {n:02x})", flash_size(size)),
    };
    format!("{}, from {maker}", flash_size(size))
}

fn flash_size(power: u32) -> String {
    match power {
        20..=28 => format!("{} MB", 1 << (power - 20)),
        16..=19 => format!("{} KB", 1 << (power - 10)),
        _ => "an unknown size".into(),
    }
}

/// What turns USB into the wires of the chip, by its two numbers.
pub fn cable(maker: Option<(u16, u16)>, own: bool) -> String {
    match maker {
        Some((0x303A, _)) => "straight to the chip, which has its own".into(),
        Some((0x2341 | 0x2A03, _)) => "through a chip that Arduino programmed, an ATmega16U2".into(),
        Some((0x10C4, _)) => "through a CP2102".into(),
        Some((0x1A86, 0x7522 | 0x7523)) => "through a CH340".into(),
        Some((0x1A86, 0x5523)) => "through a CH341".into(),
        Some((0x1A86, 0x55D3)) => "through a CH343".into(),
        Some((0x1A86, 0x55D4)) => "through a CH9102".into(),
        Some((0x0403, _)) => "through an FTDI chip".into(),
        Some((a, b)) => format!("through a chip I don't know ({a:04x}:{b:04x})"),
        None if own => "straight to the chip, which has its own".into(),
        None => "through a chip that I can't see from here".into(),
    }
}

/// With more memory, or a flash of its own, pins 16 and 17 are taken.
fn pins(kind: Kind, camera: bool, wired: bool, more: bool) -> String {
    let free = match (kind, camera, more) {
        (Kind::Esp32C3, ..) => {
            return "Pins to use: 0, 1, 3 to 7, 10, 20 and 21\n\
                With care:   2, 8 and 9, because they decide how it starts\n\
                Often there: a light at 8 (on when low), and the BOOT button at 9\n\
                Not:         18 and 19, which are the USB cable"
                .into()
        }
        (_, true, _) if wired => "4, 13, 14, 16 and 17",
        (_, true, _) => {
            return "Pins to use: 13 to 16 at most; 13, 14, 15 and 2 are the memory card's\n\
                Often there: a very bright light at 4, and a small red one at 33 (on when low)\n\
                The camera has nearly all others while it is on"
                .into()
        }
        (_, _, true) => "4, 13, 14, 18, 19, 21 to 23, 25 to 27, 32 and 33",
        _ => "4, 13, 14, 16 to 19, 21 to 23, 25 to 27, 32 and 33",
    };
    if wired {
        return format!(
            "Pins to use: {free}\n\
            The camera has: 18, 19, 21, 34, 35, 36, 39 and 5 for its picture, 22, 23, 25 to 27, and 0 or 33\n\
            With care:   2, 12 and 15, because they decide how it starts\n\
            Not:         6 to 11, its flash, and 1 and 3, the USB cable"
        );
    }
    format!(
        "Pins to use: {free}\n\
        Only listen: 34, 35, 36 and 39\n\
        With care:   0, 2, 5, 12 and 15, because they decide how it starts\n\
        Often there: a light at 2, and the BOOT button at 0\n\
        Not:         6 to 11, its flash, and 1 and 3, the USB cable"
    )
}

impl Chip {
    fn read(&mut self, place: u32) -> Done<u32> {
        Ok(self.ask(super::READ_PLACE, &place.to_le_bytes(), 0, 3)?.0)
    }

    /// Ask the flash for its three numbers, by using the chip's own part for it.
    fn flash_id(&mut self, kind: Kind) -> Done<u32> {
        const RUN: u32 = 1 << 18;
        let (base, user, order, size, room) =
            if kind == Kind::Esp32 { (0x3FF42000, 0x1C, 0x24, 0x2C, 0x80) } else { (0x60002000, 0x18, 0x20, 0x28, 0x58) };
        let (user_before, order_before) = (self.read(base + user)?, self.read(base + order)?);
        self.put(base + size, 23)?;
        // An order goes out and an answer comes in, nothing else.
        self.put(base + user, 1 << 31 | 1 << 28)?;
        self.put(base + order, 7 << 28 | 0x9F)?;
        self.put(base + room, 0)?;
        self.put(base, RUN)?;
        let mut tries = 0;
        while self.read(base)? & RUN != 0 {
            tries += 1;
            if tries > 10 {
                return Ok(0);
            }
        }
        let id = self.read(base + room)?;
        self.put(base + user, user_before)?;
        self.put(base + order, order_before)?;
        Ok(id & 0xFFFFFF)
    }

    /// 64 bytes of its flash.
    fn peek(&mut self, at: u32) -> Done<Vec<u8>> {
        let (_, mut data) = self.ask(super::READ_FLASH, &words(&[at, 64]), 0, 3)?;
        data.truncate(64);
        Ok(data)
    }

    /// What is in its flash, as far as that can be told.
    fn on_it(&mut self, kind: Kind) -> Done<String> {
        let start = self.peek(if kind == Kind::Esp32 { ESP32_START as u32 } else { 0 })?;
        if start.iter().all(|b| *b == 0xFF) {
            return Ok("nothing".into());
        }
        if self.peek(crate::program::AFTER_RADIO as u32)?.starts_with(b"PERI") {
            return Ok("a Perigree program that uses Wi-Fi".into());
        }
        // Others describe themselves here: a version, a name, and when they were made.
        let about = [self.peek(0x10020)?, self.peek(0x10060)?].concat();
        if about.starts_with(&0xABCD5432u32.to_le_bytes()) {
            let text = |at: usize, most: usize| {
                let part = &about[at..at + most];
                let end = part.iter().position(|b| *b == 0).unwrap_or(most);
                part[..end].iter().map(|b| if (32..127).contains(b) { *b as char } else { '?' }).collect::<String>()
            };
            let (name, day) = (text(48, 32), text(96, 16));
            // Arduino calls all of them the same.
            return Ok(match (name.as_str(), day.is_empty()) {
                ("arduino-lib-builder" | "", _) => "an Arduino program".into(),
                (name, true) => format!("a program named {name}"),
                (name, _) => format!("a program named {name}, from {day}"),
            });
        }
        // Ours have two parts. The first goes here, and on an ESP32-C3 it also begins there.
        let first = u32::from_le_bytes(start[24..28].try_into().unwrap());
        let entry = u32::from_le_bytes(start[4..8].try_into().unwrap());
        let ours = if kind == Kind::Esp32 { first == crate::xtensa::DATA as u32 } else { first == 0x40380000 && entry == first };
        if start[1] == 2 && ours {
            return Ok("a Perigree program".into());
        }
        Ok("a program that doesn't say who made it".into())
    }

    /// Run a program from the chip's memory, without touching its flash, and hear what it says until
    /// it is done.
    fn try_out(&mut self, program: &[u8]) -> Done<String> {
        const MOST: usize = 0x1800;
        let word = |at: usize| u32::from_le_bytes(program[at..at + 4].try_into().unwrap());
        let mut at = 24;
        let parts = program[1] as usize;
        let whole = program.len();
        for _ in 0..parts {
            let (to, size) = (word(at), word(at + 4) as usize);
            let part = &program[at + 8..at + 8 + size];
            self.ask(MEMORY_BEGIN, &words(&[size as u32, size.div_ceil(MOST) as u32, MOST as u32, to]), 0, 3)?;
            for (n, piece) in part.chunks(MOST).enumerate() {
                let mut data = words(&[piece.len() as u32, n as u32, 0, 0]);
                data.extend(piece);
                let sum = piece.iter().fold(0xEF, |sum, b| sum ^ b);
                self.ask(MEMORY_DATA, &data, sum as u32, 5)?;
                steps::say(55 + (at + n * MOST) * 25 / whole, "lending it a program for its memory");
            }
            at += 8 + size;
        }
        steps::say(82, "looking around on the board");
        // It may begin before the answer is through.
        let _ = self.ask(MEMORY_END, &words(&[0, word(4)]), 0, 1);
        let start = Instant::now();
        let mut heard = std::mem::take(&mut self.waiting);
        let mut room = [0; 4096];
        while start.elapsed() < Duration::from_secs(12) {
            match self.line.read(&mut room) {
                Ok(n) if n > 0 => heard.extend(&room[..n]),
                _ => std::thread::sleep(Duration::from_millis(2)),
            }
            let text = String::from_utf8_lossy(&heard);
            if let Some((_, rest)) = text.split_once("beside begins") {
                if let Some((said, _)) = rest.split_once("beside ends") {
                    return Ok(said.replace('\r', ""));
                }
            }
        }
        Err("the program for the closer look didn't answer\n\nTry: once more, with nothing else connected to the board's pins".into())
    }
}

/// The program for the closer look.
pub const CLOSER: &str = "dock pins, screen\n\nmission {\n  screen.show(\"beside begins\")\n  screen.show(pins.beside())\n  screen.show(\"beside ends\")\n}\n";

#[test]
fn says_what_a_chip_is() {
    assert_eq!([(0, 0, 0), (1, 0, 0), (1, 1, 0), (1, 1, 1)].map(|(a, b, c)| esp32_major(a, b, c)), [0, 1, 2, 3]);
    assert_eq!(address(0x44556677, 0xAB002233), "22:33:44:55:66:77");
    assert_eq!(flash(0x1640EF), "4 MB, from Winbond");
    assert_eq!(flash(0x184068), "16 MB, from Boya");
    assert_eq!(flash(0xFFFFFF), "doesn't answer");
    assert_eq!(cable(Some((0x1A86, 0x7523)), false), "through a CH340");
}
