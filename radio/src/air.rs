//! The radio, which Espressif's library runs.
use crate::net::{self, STATE};
use alloc::{string::String, vec, vec::Vec};
use core::future::Future;
use core::pin::pin;
use core::sync::atomic::{AtomicI32, Ordering::Relaxed};
use core::task::{Context, Poll, Waker};
use esp_hal::peripherals::WIFI;
use esp_radio::wifi::{self, AuthenticationMethod, Config, ControllerConfig, DisconnectReason, WifiError, scan::ScanConfig, sta::StationConfig};
use esp_radio_rtos_driver as rtos;
use smoltcp::phy::{self, DeviceCapabilities, Medium};
use smoltcp::time::Instant;

static mut RADIO: Option<wifi::Interface<'static>> = None;
static STRENGTH: AtomicI32 = AtomicI32::new(0);

pub struct Device;

impl Device {
    pub fn new() -> Device {
        Device
    }

    /// The chip's own number, which nobody else has.
    pub fn own(&self) -> [u8; 6] {
        // SAFETY: two places that only hold what the factory wrote.
        let (low, high) = unsafe { ((0x6000_8844 as *const u32).read_volatile(), (0x6000_8848 as *const u32).read_volatile()) };
        let (l, h) = (low.to_be_bytes(), high.to_be_bytes());
        [h[2], h[3], l[0], l[1], l[2], l[3]]
    }
}

#[allow(static_mut_refs)]
fn radio() -> Option<&'static mut wifi::Interface<'static>> {
    // SAFETY: it is set once, before anything is linked, and then only used inside net::with.
    unsafe { RADIO.as_mut() }
}

pub struct Rx(wifi::WifiRxToken);
pub struct Tx(wifi::WifiTxToken);

impl phy::Device for Device {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx;
    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx)> {
        radio()?.receive().map(|(r, t)| (Rx(r), Tx(t)))
    }
    fn transmit(&mut self, _: Instant) -> Option<Tx> {
        radio()?.transmit().map(Tx)
    }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ethernet;
        c.max_transmission_unit = 1492;
        c.max_burst_size = Some(3);
        c
    }
}

impl phy::RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        self.0.consume_token(|b| f(b))
    }
}

impl phy::TxToken for Tx {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        self.0.consume_token(len, f)
    }
}

pub fn strength() -> i32 {
    STRENGTH.load(Relaxed)
}

pub fn begin(part: WIFI<'static>) {
    // SAFETY: the task takes it once.
    unsafe { PART = Some(part) };
    net::task("air", keep_going, 2, 8192);
}

static mut PART: Option<WIFI<'static>> = None;

/// Wait for something, but not for more than this many tenths of a second.
fn wait<T>(f: impl Future<Output = T>, tenths: u32) -> Option<T> {
    let mut f = pin!(f);
    let mut about = Context::from_waker(Waker::noop());
    for _ in 0..tenths * 10 {
        if let Poll::Ready(result) = f.as_mut().poll(&mut about) {
            return Some(result);
        }
        rtos::usleep(10_000);
    }
    None
}

unsafe extern "C" {
    fn esp_wifi_disconnect_internal() -> i32;
    fn esp_wifi_scan_stop() -> i32;
    fn esp_wifi_stop() -> i32;
    fn esp_wifi_start() -> i32;
    fn esp_wifi_get_config(which: u32, into: *mut u64) -> i32;
    fn esp_wifi_set_config(which: u32, from: *mut u64) -> i32;
}

/// What Espressif's part answers while it is still busy joining: ESP_ERR_WIFI_STATE.
const BUSY: i32 = 0x3006;

/// Whether the radio is still busy with an earlier try. The library ends the whole chip when it
/// gets this answer, so we ask first, with the same request and what is set already.
fn busy() -> bool {
    // More than enough room for either kind of setting, which has less than 200 bytes.
    let mut room = [0u64; 64];
    // SAFETY: both only use the room, and only while they run. The station is number 0.
    unsafe {
        esp_wifi_scan_stop() == BUSY
            || (esp_wifi_get_config(0, room.as_mut_ptr()) == 0 && esp_wifi_set_config(0, room.as_mut_ptr()) == BUSY)
    }
}

/// End a try that nobody answered. The library only ends connections that were made, and
/// otherwise does nothing, so we tell the radio ourselves. True once it is free again.
fn settle() -> bool {
    for step in 0..60 {
        if !busy() {
            return true;
        }
        // SAFETY: these take nothing, and may be asked for at any time after the radio began.
        unsafe {
            if step % 10 == 0 {
                esp_wifi_disconnect_internal();
            }
            if step == 30 {
                // It doesn't listen, so switch it off and on.
                esp_wifi_stop();
                rtos::usleep(200_000);
                esp_wifi_start();
            }
        }
        rtos::usleep(100_000);
    }
    false
}

extern "C" fn keep_going(_: *mut core::ffi::c_void) {
    // The radio only starts when the program asks for it, because it needs memory and power.
    while !net::with(|n| n.wish.on) {
        rtos::usleep(20_000);
    }
    // SAFETY: only this task takes it.
    #[allow(static_mut_refs)]
    let part = unsafe { PART.take() }.unwrap();
    // Less room for what is on the way than usual, because the program needs memory too.
    let setup = ControllerConfig::default()
        .with_country_info(*b"01")
        .with_static_rx_buf_num(6)
        .with_dynamic_rx_buf_num(16)
        .with_dynamic_tx_buf_num(16);
    let (mut control, faces) = match wifi::new(part, setup) {
        Ok(both) => both,
        Err(e) => {
            crate::say(&alloc::format!("Problem: the radio didn't start: {e:?}"));
            STATE.store(-3, Relaxed);
            loop {
                rtos::usleep(1_000_000);
            }
        }
    };
    // SAFETY: nothing is linked yet, so nobody looks at it.
    unsafe { RADIO = Some(faces.station) };
    let mut last = 0;
    let mut there = false;
    let mut arrived = false;
    let mut tries = 0u32;
    // Tenths of a second that we have been in the Wi-Fi without an address.
    let mut without = 0;
    loop {
        let (on, number) = net::with(|n| (n.wish.on, n.wish.number));
        if there && (!control.is_connected() || number != last) {
            net::with(|n| n.link(false));
            there = false;
            if on && number == last {
                // It was lost, so try again by ourselves.
                STATE.store(1, Relaxed);
            }
            wait(control.disconnect_async(), 20);
        }
        if there {
            without = if net::with(|n| n.has_address()) { 0 } else { without + 1 };
            if without > 200 {
                // In the Wi-Fi, but nothing gets through. Beginning anew often helps.
                net::failed(9998);
                net::with(|n| n.link(false));
                there = false;
                STATE.store(1, Relaxed);
                wait(control.disconnect_async(), 20);
            }
        }
        if on && !there && !settle() {
            // Better to be late than to restart the whole program.
            STATE.store(-3, Relaxed);
            rtos::usleep(3_000_000);
            continue;
        }
        if on && !there {
            tries = if number == last { tries + 1 } else { 0 };
            net::one_try(number != last || arrived);
            arrived = false;
            last = number;
            let (name, password) = net::with(|n| (n.wish.name.clone(), n.wish.password.clone()));
            let mut config = StationConfig::default().with_ssid(name.as_str()).with_password(password.clone());
            if password.is_empty() {
                config = config.with_auth_method(AuthenticationMethod::None);
            }
            let result = control.set_config(&Config::Station(config)).map(|_| {
                // The antenna of many small boards sends part of its power back, which then
                // disturbs them. So every other try is a quieter one: 8.5 dBm, not 20.
                let _ = control.set_max_tx_power(if tries % 2 == 1 { 34 } else { 80 });
                wait(control.connect_async(), 150)
            });
            match result {
                Ok(Some(Ok(_))) => {
                    there = true;
                    without = 0;
                    // If it is lost, begin with what worked.
                    tries = tries.wrapping_sub(1);
                    net::with(|n| n.link(true));
                }
                other => {
                    let why = reason(&other);
                    net::failed(match other {
                        Ok(None) => 9999,
                        Ok(Some(Err(WifiError::Disconnected(about)))) => number_of(about.reason),
                        _ => 1,
                    });
                    if matches!(other, Ok(None)) {
                        // Nobody answered in time. Give up properly, or the radio is still busy with it.
                        settle();
                    }
                    if why == -1 && STATE.load(Relaxed) != -1 {
                        look_around(&mut control);
                    }
                    // Only complain when a quiet try failed as well.
                    if tries > 0 || why == -1 {
                        STATE.store(why, Relaxed);
                    }
                    // Go on trying: the Wi-Fi may come back, or the program asks for another.
                    for _ in 0..if tries == 0 { 2 } else if tries < 10 { 10 } else { 30 } {
                        if net::with(|n| n.wish.number) != last {
                            break;
                        }
                        rtos::usleep(100_000);
                    }
                }
            }
        }
        if !on {
            last = number;
        }
        if there {
            STRENGTH.store(control.rssi().unwrap_or(0), Relaxed);
            // From here on, losing it begins a new row of tries.
            arrived |= without == 0 && net::with(|n| n.has_address());
        }
        rtos::usleep(100_000);
    }
}

/// Find out what else is there, so that the program can say it.
fn look_around(control: &mut wifi::WifiController<'static>) {
    let mut seen: Vec<(String, i8)> = vec![];
    if let Some(Ok(all)) = wait(control.scan_async(&ScanConfig::default().with_max(20)), 60) {
        for one in all {
            let name = one.ssid.as_str();
            match seen.iter_mut().find(|s| s.0 == name) {
                Some(known) => known.1 = known.1.max(one.signal_strength),
                None if !name.is_empty() => seen.push((name.into(), one.signal_strength)),
                None => {}
            }
        }
    }
    seen.sort_by_key(|s| -(s.1 as i32));
    seen.truncate(8);
    net::with(|n| n.seen = seen);
}

/// The number of a reason, as Espressif lists them. 1 is for those that say nothing about joining.
fn number_of(why: DisconnectReason) -> u32 {
    use DisconnectReason as R;
    match why {
        R::AuthenticationExpired => 2,
        R::AuthenticationLeave => 3,
        R::DisassociatedDueToInactivity => 4,
        R::AssociationTooMany => 5,
        R::Class2FrameFromNonAuthenticatedStation => 6,
        R::Class3FrameFromNonAssociatedStation => 7,
        R::AssociationLeave => 8,
        R::MicFailure => 14,
        R::FourWayHandshakeTimeout => 15,
        R::MissingAcks => 34,
        R::Timeout => 39,
        R::BeaconTimeout => 200,
        R::NoAccessPointFound => 201,
        R::AuthenticationFailed => 202,
        R::AssociationFailed => 203,
        R::HandshakeTimeout => 204,
        R::ConnectionFailed => 205,
        R::AssociationComebackTimeTooLong => 208,
        _ => 1,
    }
}

fn reason<T>(result: &Result<Option<Result<T, WifiError>>, WifiError>) -> i32 {
    use DisconnectReason as R;
    match result {
        Ok(Some(Err(WifiError::Disconnected(about)))) => match about.reason {
            R::NoAccessPointFound => -1,
            R::FourWayHandshakeTimeout | R::HandshakeTimeout | R::AuthenticationFailed | R::MicFailure => -2,
            _ => -3,
        },
        _ => -3,
    }
}
