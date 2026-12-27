//! The part of a Perigree program on an ESP32-C3 that uses Wi-Fi.
//!
//! It starts the chip, shows the Perigree program in the flash to the processor, and starts it
//! with a list of what it can ask for: see `Doors`. The radio itself is run by Espressif's
//! library. All else here is open, and the Perigree side only knows the list, so any part can be
//! replaced by our own later.
#![no_std]
#![no_main]
extern crate alloc;

mod crypt;
mod net;
mod renew;
#[cfg(feature = "pretend")]
mod pretend;
#[cfg(feature = "air")]
mod air;

use core::ffi::c_void;
use embedded_storage::{ReadStorage, nor_flash::NorFlash};
use esp_storage::FlashStorage;
use esp_hal::{clock::CpuClock, interrupt::software::SoftwareInterruptControl, timer::systimer::SystemTimer};

esp_bootloader_esp_idf::esp_app_desc!();

/// The memory for it, up to where the chip's own functions keep things.
pub const ROOM: u32 = include!("../room.txt");
pub const ROOM_END: u32 = 0x3FCD_E700;

/// What the program can ask for. Only add at the end.
#[repr(C)]
struct Doors {
    version: u32,
    join: extern "C" fn(*const u8, u32, *const u8, u32),
    leave: extern "C" fn(),
    state: extern "C" fn() -> i32,
    address: extern "C" fn() -> u32,
    strength: extern "C" fn() -> i32,
    socket: extern "C" fn(u32) -> i32,
    close: extern "C" fn(i32),
    connect: extern "C" fn(i32, u32, u32) -> i32,
    listen: extern "C" fn(i32, u32) -> i32,
    accept: extern "C" fn(i32) -> i32,
    send: extern "C" fn(i32, *const u8, u32) -> i32,
    take: extern "C" fn(i32, *mut u8, u32) -> i32,
    throw: extern "C" fn(i32, *const u8, u32, u32, u32) -> i32,
    catch: extern "C" fn(i32, *mut u8, u32, *mut u32) -> i32,
    find: extern "C" fn(*const u8, u32) -> i32,
    found: extern "C" fn() -> u32,
    stretch: extern "C" fn(*const u8, u32, *const u8, u32, u32, *mut u8),
    seal: extern "C" fn(*const u8, *const u8, *const u8, u32, *mut u8, u32),
    reveal: extern "C" fn(*const u8, *const u8, *const u8, u32, *mut u8, u32) -> i32,
    quiet: extern "C" fn(u32),
    rest: extern "C" fn(u32),
    free: extern "C" fn() -> u32,
    seen: extern "C" fn(u32, *mut u8, u32, *mut i32) -> i32,
    load: extern "C" fn(u32, *mut u8, u32) -> i32,
    store: extern "C" fn(u32, *const u8, u32) -> i32,
    /// The older chip has a camera here.
    none: [u32; 6],
    renew_open: extern "C" fn(u32) -> i32,
    renew_put: extern "C" fn(*const u8, u32) -> i32,
    renew_done: extern "C" fn() -> i32,
    renew_restart: extern "C" fn(),
    renew_well: extern "C" fn(),
    renew_number: extern "C" fn() -> u32,
    /// The older chip can have a Wi-Fi of its own, with these.
    none_either: [u32; 3],
    tries: extern "C" fn() -> u32,
    trouble: extern "C" fn(u32) -> u32,
}

static DOORS: Doors = Doors {
    version: 1,
    join: net::join,
    leave: net::leave,
    state: net::state,
    address: net::address,
    strength: net::strength,
    socket: net::socket,
    close: net::close,
    connect: net::connect,
    listen: net::listen,
    accept: net::accept,
    send: net::send,
    take: net::take,
    throw: net::throw,
    catch: net::catch,
    find: net::find,
    found: net::found,
    stretch: crypt::stretch,
    seal: crypt::seal,
    reveal: crypt::reveal,
    quiet,
    rest,
    free,
    seen: net::seen,
    load,
    store,
    none: [0; 6],
    renew_open: renew::open,
    renew_put: renew::put,
    renew_done: renew::done,
    renew_restart: renew::restart,
    renew_well: renew::well,
    renew_number: renew::number,
    none_either: [0; 3],
    tries: net::tries,
    trouble: net::trouble,
};

/// Some parts at the pins can't wait. Nothing else happens until this is over.
extern "C" fn quiet(yes: u32) {
    // SAFETY: only decides whether interrupts come.
    unsafe {
        if yes != 0 {
            core::arch::asm!("csrci mstatus, 8");
        } else {
            core::arch::asm!("csrsi mstatus, 8");
        }
    }
}

extern "C" fn rest(milliseconds: u32) {
    esp_radio_rtos_driver::usleep(milliseconds * 1000);
}

extern "C" fn free() -> u32 {
    esp_alloc::HEAP.free() as u32
}

/// 4 KB of the flash, for what the program wants to keep. Nothing in the flash can run while it
/// changes, which esp-storage sees to.
extern "C" fn load(at: u32, p: *mut u8, size: u32) -> i32 {
    // SAFETY: the program gives a real place and size, and only its one task comes here.
    let (mut flash, room) = unsafe { (FlashStorage::new(esp_hal::peripherals::FLASH::steal()), core::slice::from_raw_parts_mut(p, size as usize)) };
    ReadStorage::read(&mut flash, at, room).is_ok() as i32
}

extern "C" fn store(at: u32, p: *const u8, size: u32) -> i32 {
    // SAFETY: as above.
    let (mut flash, bytes) = unsafe { (FlashStorage::new(esp_hal::peripherals::FLASH::steal()), core::slice::from_raw_parts(p, size as usize)) };
    (at >= 0x3F_0000 && NorFlash::erase(&mut flash, at, at + 4096).is_ok() && NorFlash::write(&mut flash, at, bytes).is_ok()) as i32
}

/// Show a line where screen.show does.
pub fn say(words: &str) {
    let word = |at: u32| at as *mut u32;
    // SAFETY: these are the places of the USB part and of the first serial port.
    unsafe {
        let usb = word(0x6004_3008).read_volatile() & 2 != 0;
        for b in words.bytes().chain([b'\n']) {
            if usb {
                let mut left = 100_000;
                while word(0x6004_3004).read_volatile() & 2 == 0 && left > 0 {
                    left -= 1;
                }
                word(0x6004_3000).write_volatile(b as u32);
            } else {
                while word(0x6000_001C).read_volatile() >> 16 & 1023 > 120 {}
                word(0x6000_0000).write_volatile(b as u32);
            }
        }
        if usb {
            word(0x6004_3004).write_volatile(1);
        }
    }
}

/// A few places that keep what is in them while the chip starts again, as long as it has power. The first
/// is one that chip.peri also uses: 0x4755 in its upper half and how often the guard had to help in the
/// lower one, or 0x4756 after a crash. The others say what the crash was, and what c3.peri reads of it.
const NOTE: *mut u32 = 0x6000_8050 as *mut u32;
const LAST: *mut u32 = 0x5000_1E00 as *mut u32;
const LAST_ROOM: usize = 200;

struct Last(usize);

impl core::fmt::Write for Last {
    fn write_str(&mut self, words: &str) -> core::fmt::Result {
        for b in words.bytes() {
            if self.0 < LAST_ROOM {
                // SAFETY: inside the room that nobody else uses.
                unsafe { LAST.cast::<u8>().add(4 + self.0).write_volatile(if b < 32 { b' ' } else { b }) };
                self.0 += 1;
            }
        }
        Ok(())
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    quiet(1);
    // Write it down first, without asking for memory: that may be what went wrong.
    let mut last = Last(0);
    let _ = core::fmt::write(&mut last, format_args!("{info}"));
    // SAFETY: as above.
    unsafe {
        LAST.write_volatile(last.0 as u32);
        let note = NOTE.read_volatile();
        NOTE.write_volatile(0x4756_0000 | if note >> 16 == 0x4755 { note & 0xFFFF } else { 0 });
    }
    say("Problem: something went wrong inside the part for Wi-Fi:");
    // SAFETY: what was just written, and it is only cut in the middle of a letter at worst.
    say(unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(LAST.cast::<u8>().add(4), last.0)) });
    say("The chip starts again in 10 seconds");
    // SAFETY: a place that only counts the time, 16 million times a second.
    let time = || unsafe {
        (0x6002_3004 as *mut u32).write_volatile(1 << 30);
        (0x6002_3044 as *const u32).read_volatile()
    };
    let start = time();
    while time().wrapping_sub(start) < 160_000_000 {}
    esp_hal::system::software_reset()
}

#[esp_hal::main]
fn main() -> ! {
    let chip = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(size: 128 * 1024);
    // The emulator has a switch more than the chip.
    #[cfg(feature = "pretend")]
    // SAFETY: lets interrupts come.
    unsafe {
        core::arch::asm!("csrw mie, {0}", in(reg) u32::MAX)
    };
    let clock = SystemTimer::new(chip.SYSTIMER);
    let software = SoftwareInterruptControl::new(chip.SW_INTERRUPT);
    #[cfg(feature = "air")]
    esp_rtos::start(clock.alarm0, software.software_interrupt0);
    #[cfg(feature = "pretend")]
    esp_rtos::start_with_idle_hook(clock.alarm0, software.software_interrupt0, pretend::idle);
    // The program begins with "PERI", the size of its data, where to start, and how far on the data is.
    // Its code comes right after that.
    let program = renew::begin() + renew::PROGRAM;
    net::begin();
    #[cfg(feature = "air")]
    {
        power_off_radio();
        air::begin(chip.WIFI);
    }
    #[cfg(feature = "pretend")]
    pretend::begin();
    run(program)
}

/// Only losing its power makes the radio forget everything. When the guard or a crash started the chip
/// again it kept that, and then joining a Wi-Fi took minutes at times. The library switches the power on
/// again when it begins. These are the steps of Espressif's esp_wifi_bt_power_domain_off.
#[cfg(feature = "air")]
fn power_off_radio() {
    let (iso, power) = (0x6000_808C as *mut u32, 0x6000_8088 as *mut u32);
    // SAFETY: the radio hasn't begun yet, and nothing else has its power from there.
    unsafe {
        iso.write_volatile(iso.read_volatile() & !(1 << 29) | 1 << 28);
        power.write_volatile(power.read_volatile() & !(1 << 18) | 1 << 17);
    }
    esp_hal::delay::Delay::new().delay_millis(20);
}

/// Copy the program's data to where it belongs, and go to its code, which stays in the flash.
fn run(program_at: u32) -> ! {
    const PAGE: u32 = 64 << 10;
    const PLACE: u32 = 0x3C00_0000;
    // Seen from 0x3C700000 as data, and from 0x42700000 as code.
    const FIRST: u32 = 112;
    const PAGES: u32 = 16;
    // SAFETY: the last places of the table that says where the flash is seen are free, and the
    // room was kept free for this by the linker's list of memory.
    unsafe {
        for i in 0..PAGES {
            ((0x600C_5000 + (FIRST + i) * 4) as *mut u32).write_volatile(program_at / PAGE + i);
        }
        let seen = (PLACE + FIRST * PAGE) as *const u32;
        let word = |n: u32| seen.add(n as usize).read_volatile();
        let (sign, size, entry, from) = (word(0), word(1), word(2), word(3));
        if sign != u32::from_le_bytes(*b"PERI") || size > ROOM_END - ROOM || from + size > PAGES * PAGE {
            say("Problem: there is no program after the part for Wi-Fi");
            loop {}
        }
        let room = ROOM as *mut u32;
        for i in 0..(ROOM_END - ROOM) / 4 {
            room.add(i as usize).write_volatile(if i < size.div_ceil(4) { word(from / 4 + i) } else { 0 });
        }
        core::arch::asm!("fence.i");
        let entry: extern "C" fn(*const c_void) -> ! = core::mem::transmute(entry);
        entry((&raw const DOORS).cast())
    }
}

pub fn strength() -> i32 {
    #[cfg(feature = "air")]
    return air::strength();
    #[cfg(feature = "pretend")]
    pretend::strength()
}
