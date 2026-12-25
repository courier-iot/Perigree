//! Putting a program on an Arduino Uno. Its chip has a small loader in the last part of its flash, which
//! listens for a moment each time the board restarts. It takes pages of 128 bytes, each with a command
//! before it, and answers with 0x14, what was asked for, and 0x10.

use super::{line::Line, look, Done};
use crate::avr::{unhex, ROOM};
use crate::steps;
use std::io::Write;
use std::time::{Duration, Instant};

const PAGE: usize = 128;
const HELLO: [u8; 2] = [0x30, 0x20];
const FINE: u8 = 0x14;
const END: u8 = 0x10;

pub struct Uno {
    pub line: Line,
}

impl Uno {
    /// Restart the board and wait for its loader. Gives the board, or the line if nobody there knows
    /// what we say.
    pub fn connect(mut line: Line, tries: usize) -> Result<Uno, Line> {
        for n in 0..tries {
            // The board restarts when one of the wires goes down, whichever its cable has.
            line.hold(false, false);
            std::thread::sleep(Duration::from_millis(60));
            line.hold(true, true);
            // The loader needs a moment to begin, and some boards take longer than others.
            std::thread::sleep(Duration::from_millis([80, 250, 40, 400][n % 4]));
            line.forget();
            let mut uno = Uno { line };
            for _ in 0..5 {
                // Answers to an earlier hello may still come in.
                if uno.line.write(&HELLO).is_ok() && uno.answer(0, Duration::from_millis(120)).is_some() {
                    while uno.answer(0, Duration::from_millis(60)).is_some() {}
                    return Ok(uno);
                }
            }
            line = uno.line;
            if line.gone() {
                break;
            }
        }
        Err(line)
    }

    fn answer(&mut self, count: usize, patience: Duration) -> Option<Vec<u8>> {
        let start = Instant::now();
        let mut all: Vec<u8> = vec![];
        while start.elapsed() < patience {
            let mut room = [0; 512];
            match self.line.read(&mut room) {
                Ok(n) if n > 0 => all.extend(&room[..n]),
                _ => std::thread::sleep(Duration::from_millis(1)),
            }
            // What came before the answer is from the program that ran, or from a hello.
            if let Some(at) = all.windows(count + 2).position(|w| w[0] == FINE && w[count + 1] == END) {
                return Some(all[at + 1..at + 1 + count].to_vec());
            }
        }
        None
    }

    fn ask(&mut self, what: &[u8], count: usize) -> Done<Vec<u8>> {
        self.line.write(what).map_err(|e| format!("the board can't be reached: {e}"))?;
        self.answer(count, Duration::from_millis(1500)).ok_or_else(|| "the board stopped answering\n\nTry: once more, maybe with another cable".into())
    }

    /// Which chip it has, by the three numbers that its maker gave it.
    pub fn chip(&mut self) -> Done<[u8; 3]> {
        Ok(self.ask(&[0x75, 0x20], 3)?.try_into().unwrap())
    }

    /// The version of its loader.
    pub fn version(&mut self) -> Done<(u8, u8)> {
        Ok((self.ask(&[0x41, 0x81, 0x20], 1)?[0], self.ask(&[0x41, 0x82, 0x20], 1)?[0]))
    }

    fn go_to(&mut self, at: usize) -> Done<()> {
        let word = (at / 2) as u16;
        self.ask(&[0x55, word as u8, (word >> 8) as u8, 0x20], 0).map(|_| ())
    }

    pub fn read(&mut self, at: usize) -> Done<Vec<u8>> {
        self.go_to(at)?;
        self.ask(&[0x74, 0, PAGE as u8, b'F', 0x20], PAGE)
    }

    /// Start the program that is on it.
    pub fn leave(&mut self) {
        let _ = self.ask(&[0x51, 0x20], 0);
    }
}

pub fn name(chip: [u8; 3]) -> Option<&'static str> {
    match chip {
        [0x1E, 0x95, 0x0F] => Some("ATmega328P"),
        [0x1E, 0x95, 0x14] => Some("ATmega328"),
        [0x1E, 0x95, 0x16] => Some("ATmega328PB"),
        _ => None,
    }
}

const NOBODY: &str = "the Uno doesn't answer\n\n\
    Try: press its red button right after starting this. Take off what is connected to pins 0 and 1,\n\
    because those are the cable. If nothing helps, try another cable";

/// Write a program to it and start it.
pub fn write(line: Line, program: &str) -> Done<Line> {
    let program = unhex(program).ok_or("this file isn't a program for an Uno")?;
    if program.len() > ROOM {
        return Err("this program is too big for an Uno".into());
    }
    let mut uno = Uno::connect(line, 10).map_err(|_| NOBODY)?;
    let chip = uno.chip()?;
    let name = name(chip).ok_or_else(|| format!("this board has another chip than an Uno ({:02x} {:02x} {:02x})", chip[0], chip[1], chip[2]))?;
    steps::say(4, &format!("found an Uno with an {name}"));
    let pages: Vec<Vec<u8>> = program.chunks(PAGE).map(|p| {
        let mut p = p.to_vec();
        p.resize(PAGE, 0xFF);
        p
    }).collect();
    let all = pages.len();
    for (n, page) in pages.iter().enumerate() {
        uno.go_to(n * PAGE)?;
        let mut what = vec![0x64, 0, PAGE as u8, b'F'];
        what.extend(page);
        what.push(0x20);
        uno.ask(&what, 0)?;
        tell(10 + (n + 1) * 55 / all, &format!("wrote page {} of {all}", n + 1), "writing", (n + 1) * 100 / all);
    }
    for (n, page) in pages.iter().enumerate() {
        if uno.read(n * PAGE)? != *page {
            return Err("the board didn't keep the program correctly\n\nTry: once more, maybe with another cable".into());
        }
        tell(65 + (n + 1) * 30 / all, &format!("checked page {} of {all}", n + 1), "checking", (n + 1) * 100 / all);
    }
    if !steps::wanted() {
        println!();
    }
    steps::say(97, "starting it");
    uno.leave();
    steps::say(100, "on the board and running");
    Ok(uno.line)
}

fn tell(percent: usize, what: &str, short: &str, share: usize) {
    if steps::wanted() {
        steps::say(percent, what);
    } else {
        print!("\r{short} {share}%   ");
        let _ = std::io::stdout().flush();
    }
}

/// Say what is known about the board.
pub fn show(mut uno: Uno, maker: Option<(u16, u16)>) -> Done<()> {
    steps::say(40, "asking it about itself");
    let chip = uno.chip()?;
    let (major, minor) = uno.version()?;
    let first = uno.read(0)?;
    let on_it = match () {
        _ if first.iter().all(|b| *b == 0xFF) => "nothing",
        // Our programs begin with 17 jumps and then these.
        _ if first[68..].starts_with(&[0x18, 0x95, 0xF8, 0x94, 0x22, 0x24]) => "a Perigree program",
        _ => "a program that isn't from Perigree",
    };
    steps::say(97, "starting what was on it again");
    uno.leave();
    steps::say(100, "that's all");
    let name = name(chip);
    println!("{}", name.map_or("Another chip than an Uno has".into(), |n| format!("Arduino Uno, with an {n}")));
    println!("An Uno, or a board built like it. It works with 5 volts.\n");
    for (name, what) in [
        ("processor", "8 bits, 16 MHz".into()),
        ("memory", "2 KB".into()),
        ("flash", "32 KB, of which programs can have 31".to_string()),
        ("radio", "none".into()),
        ("loader", format!("version {major}.{minor}")),
        ("on it now", on_it.into()),
        ("USB", look::cable(maker, false)),
    ] {
        println!("  {name:<10} {what}");
    }
    println!(
        "\n  Pins to use: 2 to 13, and 14 to 19, which are A0 to A5\n  \
        Can glow:    3, 5, 6, 9, 10 and 11, the ones with a wave beside them\n  \
        For volts:   14 to 19, up to 5 volts\n  \
        Often there: a light at 13 (on when high), marked L\n  \
        Not:         0 and 1, which are the USB cable"
    );
    println!("\nPrograms for it: --for uno");
    Ok(())
}
