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
    /// What the cable complained about last, if it did.
    trouble: Option<String>,
}

/// How far writing has come, so that nothing has to be done twice.
#[derive(Default)]
struct Way {
    wrote: usize,
    checked: usize,
    /// How often something got lost and was sent again.
    lost: usize,
}

impl Uno {
    /// Restart the board and wait for its loader. Gives the board and which chip it has, or the line if
    /// nobody there knows what we say.
    ///
    /// The loader first flashes the light for almost half a second. What comes meanwhile waits in the
    /// chip, but only 3 bytes of it. If more comes it loses track, takes the wrong byte for a command,
    /// and starts the board's program instead. So say hello once, and wait for the answer.
    pub fn connect(mut line: Line, tries: usize) -> Result<(Uno, [u8; 3]), Line> {
        for n in 0..tries {
            // The board restarts when one of the wires goes down, whichever its cable has.
            line.hold(false, false);
            std::thread::sleep(Duration::from_millis(100));
            line.hold(true, true);
            // Most are ready after 450, and listen for a second or longer. A few are quicker.
            std::thread::sleep(Duration::from_millis([500, 600, 250, 800][n % 4]));
            line.forget();
            let mut uno = Uno { line, trouble: None };
            for _ in 0..3 {
                if uno.line.write(&HELLO).is_ok() && uno.answer(0, Duration::from_millis(300)).is_some() {
                    while uno.answer(0, Duration::from_millis(60)).is_some() {}
                    // Only when it also knows its chip do both sides understand each other.
                    if let Some(chip) = uno.chip() {
                        return Ok((uno, chip));
                    }
                    break;
                }
            }
            line = uno.line;
            if n == 2 && tries > 3 {
                steps::note("the board doesn't answer yet; press its red button once, I keep trying");
            }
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
                Err(e) => {
                    self.trouble = Some(e.to_string());
                    std::thread::sleep(Duration::from_millis(1));
                }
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
        // The slowest answer takes 30. After a second of silence the loader gives up and starts the program,
        // so there has to be time left to find each other again.
        self.answer(count, Duration::from_millis(350)).ok_or_else(|| "the board stopped answering".into())
    }

    /// Something got lost, and now the loader waits for the rest of it. Any letter will do, and it is only
    /// content if the last one is a space. So send one after the other until it answers. Then both are at the
    /// beginning again, and the last thing has to be done once more.
    fn find_again(&mut self) -> bool {
        for n in 0..PAGE + 8 {
            if self.line.write(&[0x20]).is_err() {
                return false;
            }
            // Mostly it was only one. If it was much more, be quicker.
            if self.answer(0, Duration::from_millis(if n < 6 { 40 } else { 15 })).is_some() {
                while self.answer(0, Duration::from_millis(60)).is_some() {}
                self.line.forget();
                return self.chip().is_some();
            }
        }
        false
    }

    /// Do something that can be done twice, and repeat it if something gets lost.
    fn surely<T>(&mut self, way: &mut Way, what: impl Fn(&mut Uno) -> Done<T>) -> Done<T> {
        for _ in 0..3 {
            match what(self) {
                Ok(done) => return Ok(done),
                Err(e) if self.line.gone() => return Err(e),
                Err(e) => {
                    way.lost += 1;
                    if !self.find_again() {
                        return Err(e);
                    }
                }
            }
        }
        Err("too much gets lost on the way".into())
    }

    /// Which chip it has, by the three numbers that its maker gave it.
    fn chip(&mut self) -> Option<[u8; 3]> {
        self.line.write(&[0x75, 0x20]).ok()?;
        self.answer(3, Duration::from_millis(400))?.try_into().ok()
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

    fn put(&mut self, at: usize, page: &[u8]) -> Done<()> {
        self.go_to(at)?;
        let mut what = vec![0x64, 0, PAGE as u8, b'F'];
        what.extend(page);
        what.push(0x20);
        self.ask(&what, 0).map(|_| ())
    }

    /// Write all pages, and check them. Goes on where 'way' says.
    fn fill(&mut self, pages: &[Vec<u8>], way: &mut Way) -> Done<()> {
        let all = pages.len();
        while way.wrote < all {
            let n = way.wrote;
            self.surely(way, |uno| uno.put(n * PAGE, &pages[n]))?;
            way.wrote += 1;
            tell(10 + way.wrote * 55 / all, &format!("wrote page {} of {all}", n + 1), "writing", way.wrote * 100 / all);
        }
        while way.checked < all {
            let n = way.checked;
            let mut tries = 0;
            while self.surely(way, |uno| uno.read(n * PAGE))? != pages[n] {
                tries += 1;
                if tries > 4 {
                    return Err(BAD.into());
                }
                way.lost += 1;
                steps::note(&format!("page {} isn't right, so I write it again", n + 1));
                self.surely(way, |uno| uno.put(n * PAGE, &pages[n]))?;
            }
            way.checked += 1;
            tell(65 + way.checked * 30 / all, &format!("checked page {} of {all}", n + 1), "checking", way.checked * 100 / all);
        }
        Ok(())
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

const BAD: &str = "the board didn't keep the program correctly";

const NOBODY: &str = "the Uno doesn't answer\n\n\
    Try: press its red button while this looks for it. Take off what is connected to pins 0 and 1,\n\
    because those are the cable. If nothing helps, try another cable";

/// Write a program to it and start it.
pub fn write(line: Line, program: &str) -> Done<Line> {
    let program = unhex(program).ok_or("this file isn't a program for an Uno")?;
    if program.len() > ROOM {
        return Err("this program is too big for an Uno".into());
    }
    let pages: Vec<Vec<u8>> = program.chunks(PAGE).map(|p| {
        let mut p = p.to_vec();
        p.resize(PAGE, 0xFF);
        p
    }).collect();
    let mut line = line;
    let mut way = Way::default();
    // How often it had to restart without getting any further.
    let mut stuck = 0;
    loop {
        let (mut uno, chip) = Uno::connect(line, 10).map_err(|_| NOBODY)?;
        let name = name(chip).ok_or_else(|| format!("this board has another chip than an Uno ({:02x} {:02x} {:02x})", chip[0], chip[1], chip[2]))?;
        if way.wrote == 0 {
            steps::say(4, &format!("found an Uno with an {name}"));
        }
        let before = way.wrote + way.checked;
        match uno.fill(&pages, &mut way) {
            Ok(()) => {
                if !steps::wanted() {
                    println!();
                }
                if way.lost > 0 {
                    let times = if way.lost == 1 { "once".into() } else { format!("{} times", way.lost) };
                    steps::note(&format!("something got lost on the way {times} and was sent again; the program is complete"));
                }
                steps::say(97, "starting it");
                uno.leave();
                steps::say(100, "on the board and running");
                return Ok(uno.line);
            }
            Err(e) => {
                let why = uno.trouble.take().map(|t| format!(" ({t})")).unwrap_or_default();
                if uno.line.gone() {
                    return Err(format!("the board is gone from the cable{why}\n\nTry: push both ends of the cable in, and run it again. If it happens while you move something, it is the cable"));
                }
                stuck = if way.wrote + way.checked > before { 0 } else { stuck + 1 };
                if stuck == 5 {
                    return Err(format!("{e}{why}\n\nTry: another cable, without a hub or an adapter if you can. Take off what is at pins 0 and 1"));
                }
                let next = if way.wrote < pages.len() { way.wrote } else { way.checked } + 1;
                steps::note(&format!("{e}{why}, so I restart it and go on at page {next}"));
            }
        }
        line = uno.line;
    }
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
pub fn show(mut uno: Uno, chip: [u8; 3], maker: Option<(u16, u16)>) -> Done<()> {
    steps::say(40, "asking it about itself");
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
