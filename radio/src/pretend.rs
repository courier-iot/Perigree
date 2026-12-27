//! For tests: the network card of Espressif's emulator in place of the radio. Everything else is
//! the same. Its Wi-Fi is called "pretend", with the password "password".
use crate::net::{self, STATE};
use core::sync::atomic::Ordering::Relaxed;
use esp_radio_rtos_driver as rtos;
use smoltcp::phy::{self, DeviceCapabilities, Medium};
use smoltcp::time::Instant;

const CARD: u32 = 0x600C_D000;
const RX: usize = 6;
static mut ROOM: [[u8; 1600]; RX + 1] = [[0; 1600]; RX + 1];

fn word(at: u32) -> *mut u32 {
    (CARD + at) as *mut u32
}

/// The emulator can forget an interrupt that came at a bad moment. Switching them off and on
/// makes it look again.
pub fn poke() {
    let on = 0x600C_2104 as *mut u32;
    // SAFETY: they are the same again right away.
    unsafe {
        let now = on.read_volatile();
        on.write_volatile(0);
        on.write_volatile(now);
    }
}

pub extern "C" fn idle() -> ! {
    loop {
        poke();
    }
}

pub struct Device {
    next: usize,
}

impl Device {
    pub fn new() -> Device {
        // SAFETY: these are the places of the card, and the room is only used by it and us.
        unsafe {
            word(0).write_volatile(1 << 11);
            word(0).write_volatile(0);
            word(0x20).write_volatile(1);
            word(0x40).write_volatile(0x0000_1234);
            word(0x44).write_volatile(0x0200);
            for i in 0..RX {
                word(0x404 + (i as u32 + 1) * 8).write_volatile((&raw const ROOM[i + 1]) as u32);
                word(0x400 + (i as u32 + 1) * 8).write_volatile(1 << 15 | if i == RX - 1 { 1 << 13 } else { 0 });
            }
            word(0).write_volatile(0xA000 | 1 << 5 | 3);
        }
        Device { next: 0 }
    }

    pub fn own(&self) -> [u8; 6] {
        // Several can be in the same network.
        let r = esp_hal::rng::Rng::new().random().to_le_bytes();
        [2, 0, r[0], r[1], r[2], r[3]]
    }
}

pub struct Rx(usize);
pub struct Tx;

impl phy::Device for Device {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx;
    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx)> {
        // SAFETY: as above.
        let about = unsafe { word(0x400 + (self.next as u32 + 1) * 8).read_volatile() };
        if about & 1 << 15 != 0 {
            return None;
        }
        let one = self.next;
        self.next = (self.next + 1) % RX;
        Some((Rx(one), Tx))
    }
    fn transmit(&mut self, _: Instant) -> Option<Tx> {
        Some(Tx)
    }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ethernet;
        c.max_transmission_unit = 1514;
        c
    }
}

impl phy::RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        let place = 0x400 + (self.0 as u32 + 1) * 8;
        // SAFETY: as above.
        unsafe {
            let size = (word(place).read_volatile() >> 16) as usize;
            let bytes = core::slice::from_raw_parts((&raw const ROOM[self.0 + 1]).cast::<u8>(), size.min(1600));
            let result = f(bytes);
            word(place).write_volatile(1 << 15 | if self.0 == RX - 1 { 1 << 13 } else { 0 });
            result
        }
    }
}

impl phy::TxToken for Tx {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        // SAFETY: as above.
        unsafe {
            while word(0x400).read_volatile() & 1 << 15 != 0 {}
            let result = f(core::slice::from_raw_parts_mut((&raw mut ROOM[0]).cast::<u8>(), len));
            word(0x404).write_volatile((&raw const ROOM[0]) as u32);
            word(0x400).write_volatile((len as u32) << 16 | 1 << 15 | 1 << 13 | 1 << 12 | 1 << 11);
            result
        }
    }
}

pub fn strength() -> i32 {
    -50
}

pub fn begin() {
    // SAFETY: only so that it is kept.
    unsafe { (&raw mut FILLER).cast::<u8>().write_volatile(1) };
    net::task("air", keep_going, 2, 4096);
}

extern "C" fn keep_going(_: *mut core::ffi::c_void) {
    let mut last = 0;
    loop {
        rtos::usleep(100_000);
        let (on, number, there, right) = net::with(|n| (n.wish.on, n.wish.number, n.wish.name == "pretend", n.wish.password == "password"));
        if number != last {
            last = number;
            net::with(|n| n.link(false));
            net::one_try(true);
            rtos::usleep(200_000);
            match (on, there, right) {
                (true, true, true) => net::with(|n| n.link(true)),
                (true, false, _) => {
                    net::with(|n| n.seen = alloc::vec![("pretend".into(), -50), ("Café \"5\"".into(), -81)]);
                    net::failed(201);
                    STATE.store(-1, Relaxed)
                }
                (true, _, false) => {
                    net::failed(15);
                    STATE.store(-2, Relaxed)
                }
                _ => {}
            }
        }
    }
}

/// As much memory as the real radio part takes, so that the rest lies in the same places.
pub static mut FILLER: [u8; 40 << 10] = [0; 40 << 10];
