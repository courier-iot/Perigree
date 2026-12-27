//! The network: addresses, lines that keep bytes in order, and loose packets. smoltcp knows how
//! these work. A task of its own keeps it going while the program does something else.
#[cfg(feature = "air")]
use crate::air::Device;
#[cfg(feature = "pretend")]
use crate::pretend::Device;
use alloc::{boxed::Box, string::String, vec, vec::Vec};
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use esp_radio_rtos_driver::{self as rtos, semaphore::{SemaphoreHandle, SemaphoreKind}};
use smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use smoltcp::socket::{dhcpv4, dns, tcp, udp};
use smoltcp::time::{Duration, Instant};
use smoltcp::wire::{DnsQueryType, EthernetAddress, HardwareAddress, IpAddress, IpCidr, IpEndpoint, Ipv4Address};

/// Not asked for, on the way, and there. Less than 0 is why it failed: -1 no such Wi-Fi, -2 the
/// password, -3 something else.
pub static STATE: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);

/// How many tries it took to get into the Wi-Fi, or how many there were so far, and why the last four
/// failed, the newest first: the number that the radio gives, 9998 when there was no address, 9999
/// when nobody answered, and 0 for none.
static TRIES: AtomicU32 = AtomicU32::new(0);
static TROUBLE: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

/// Another try begins, the first of a row or one more.
pub fn one_try(first: bool) {
    if first {
        TRIES.store(0, Relaxed);
        TROUBLE.iter().for_each(|t| t.store(0, Relaxed));
    }
    // Only the task for the radio changes it.
    TRIES.store(TRIES.load(Relaxed) + 1, Relaxed);
}

pub fn failed(why: u32) {
    for i in (1..TROUBLE.len()).rev() {
        TROUBLE[i].store(TROUBLE[i - 1].load(Relaxed), Relaxed);
    }
    TROUBLE[0].store(why, Relaxed);
}

pub extern "C" fn tries() -> u32 {
    TRIES.load(Relaxed)
}

pub extern "C" fn trouble(which: u32) -> u32 {
    TROUBLE.get(which as usize).map_or(0, |t| t.load(Relaxed))
}

/// What the program wants: name, password, and a number that changes each time.
pub struct Wish {
    pub on: bool,
    pub name: String,
    pub password: String,
    pub number: u32,
}

enum Slot {
    Line { handle: SocketHandle, opened: bool },
    Door { port: u16, waiting: [SocketHandle; 2] },
    Loose { handle: SocketHandle },
}

pub struct Net {
    iface: Interface,
    device: Device,
    sockets: SocketSet<'static>,
    dhcp: SocketHandle,
    dns: SocketHandle,
    question: Option<dns::QueryHandle>,
    answer: u32,
    slots: [Option<Slot>; 12],
    address: u32,
    pub wish: Wish,
    pub linked: bool,
    /// The names of the Wi-Fis around, and how strong they are. Only looked for if ours isn't there.
    pub seen: Vec<(String, i8)>,
    port: u16,
}

struct Kept(UnsafeCell<Option<(SemaphoreHandle, Net)>>);
// SAFETY: only used through 'with', which one task at a time gets into.
unsafe impl Sync for Kept {}
static KEPT: Kept = Kept(UnsafeCell::new(None));

pub fn with<T>(f: impl FnOnce(&mut Net) -> T) -> T {
    // SAFETY: it is set before any other task begins, and the semaphore lets in one at a time.
    unsafe {
        let gate = &(*KEPT.0.get()).as_ref().unwrap().0;
        gate.take(None);
        let result = f(&mut (*KEPT.0.get()).as_mut().unwrap().1);
        gate.give();
        result
    }
}

fn now() -> Instant {
    Instant::from_micros(rtos::now() as i64)
}

pub fn task(name: &'static str, f: extern "C" fn(*mut core::ffi::c_void), priority: u32, stack: usize) {
    // SAFETY: nothing is handed over.
    unsafe { rtos::task_create(name, f, core::ptr::null_mut(), priority, None, stack) };
}

pub fn begin() {
    let mut device = Device::new();
    let mut config = Config::new(HardwareAddress::Ethernet(EthernetAddress(device.own())));
    config.random_seed = esp_hal::rng::Rng::new().random() as u64;
    let iface = Interface::new(config, &mut device, now());
    let mut sockets = SocketSet::new(vec![]);
    // Whoever asks for an address and hears nothing usually lost one packet. So ask again soon, and not
    // after ten seconds.
    let mut asking = dhcpv4::Socket::new();
    let mut patience = dhcpv4::RetryConfig::default();
    (patience.discover_timeout, patience.initial_request_timeout) = (Duration::from_secs(1), Duration::from_secs(1));
    asking.set_retry_config(patience);
    let dhcp = sockets.add(asking);
    let dns = sockets.add(dns::Socket::new(&[], vec![]));
    let port = 49152 + (esp_hal::rng::Rng::new().random() % 16000) as u16;
    let wish = Wish { on: false, name: String::new(), password: String::new(), number: 0 };
    let net = Net { iface, device, sockets, dhcp, dns, question: None, answer: 0, slots: [const { None }; 12], address: 0, wish, linked: false, seen: vec![], port };
    // SAFETY: no other task is there yet.
    unsafe { *KEPT.0.get() = Some((SemaphoreHandle::new(SemaphoreKind::Mutex), net)) };
    task("net", keep_going, 3, 7168);
}

extern "C" fn keep_going(_: *mut core::ffi::c_void) {
    loop {
        crate::renew::look((rtos::now() / 1_000_000) as u32);
        let wait = with(Net::turn);
        rtos::usleep(wait);
    }
}

impl Net {
    /// Handle what came and what has to go. Gives how long there is nothing to do.
    fn turn(&mut self) -> u32 {
        if !self.linked {
            if self.address != 0 {
                self.forget();
            }
            return 50_000;
        }
        let time = now();
        self.iface.poll(time, &mut self.device, &mut self.sockets);
        match self.sockets.get_mut::<dhcpv4::Socket>(self.dhcp).poll() {
            Some(dhcpv4::Event::Configured(c)) => {
                self.iface.update_ip_addrs(|all| {
                    all.clear();
                    let _ = all.push(IpCidr::Ipv4(c.address));
                });
                self.iface.routes_mut().remove_default_ipv4_route();
                if let Some(router) = c.router {
                    let _ = self.iface.routes_mut().add_default_ipv4_route(router);
                }
                self.address = u32::from(c.address.address());
                let servers: Vec<IpAddress> = c.dns_servers.iter().map(|s| IpAddress::Ipv4(*s)).collect();
                self.sockets.get_mut::<dns::Socket>(self.dns).update_servers(&servers);
                STATE.store(2, core::sync::atomic::Ordering::Relaxed);
            }
            Some(dhcpv4::Event::Deconfigured) if self.address != 0 => self.forget(),
            _ => {}
        }
        if let Some(q) = self.question {
            match self.sockets.get_mut::<dns::Socket>(self.dns).get_query_result(q) {
                Err(dns::GetQueryResultError::Pending) => {}
                result => {
                    self.question = None;
                    self.answer = result.ok().and_then(|all| all.iter().map(|IpAddress::Ipv4(a)| u32::from(*a)).next()).unwrap_or(1);
                }
            }
        }
        let wait = self.iface.poll_delay(time, &self.sockets).unwrap_or(Duration::from_millis(10));
        (wait.total_micros() as u32).clamp(1000, 5000)
    }

    fn forget(&mut self) {
        self.address = 0;
        self.iface.update_ip_addrs(|all| all.clear());
        self.iface.routes_mut().remove_default_ipv4_route();
        self.sockets.get_mut::<dhcpv4::Socket>(self.dhcp).reset();
        // Lines can't go on under another address.
        for slot in self.slots.iter().flatten() {
            if let Slot::Line { handle, .. } = slot {
                self.sockets.get_mut::<tcp::Socket>(*handle).abort();
            }
        }
    }

    #[cfg(feature = "air")]
    pub fn has_address(&self) -> bool {
        self.address != 0
    }

    pub fn link(&mut self, up: bool) {
        if up != self.linked {
            self.linked = up;
            self.forget();
        }
    }

    fn put(&mut self, slot: Slot) -> i32 {
        match self.slots.iter().position(Option::is_none) {
            Some(n) => {
                self.slots[n] = Some(slot);
                n as i32
            }
            None => {
                self.drop_slot(slot);
                -1
            }
        }
    }

    fn drop_slot(&mut self, slot: Slot) {
        match slot {
            Slot::Line { handle, .. } => {
                let line = self.sockets.get_mut::<tcp::Socket>(handle);
                // Say goodbye if there is time for it.
                line.abort();
                self.iface.poll(now(), &mut self.device, &mut self.sockets);
                self.sockets.remove(handle);
            }
            Slot::Door { waiting, .. } => {
                for handle in waiting {
                    self.sockets.remove(handle);
                }
            }
            Slot::Loose { handle } => {
                self.sockets.remove(handle);
            }
        }
    }

    fn line(&mut self) -> SocketHandle {
        let mut line = tcp::Socket::new(tcp::SocketBuffer::new(vec![0; 2920]), tcp::SocketBuffer::new(vec![0; 2920]));
        line.set_nagle_enabled(false);
        line.set_keep_alive(Some(Duration::from_secs(10)));
        line.set_timeout(Some(Duration::from_secs(30)));
        self.sockets.add(line)
    }

    fn fresh_port(&mut self) -> u16 {
        self.port = if self.port == u16::MAX { 49152 } else { self.port + 1 };
        self.port
    }
}

fn text(p: *const u8, size: u32) -> String {
    // SAFETY: the program gives a real place and size.
    String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(p, size as usize) }).into_owned()
}

pub extern "C" fn join(name: *const u8, size: u32, password: *const u8, password_size: u32) {
    let (name, password) = (text(name, size), text(password, password_size));
    STATE.store(1, core::sync::atomic::Ordering::Relaxed);
    with(|n| n.wish = Wish { on: true, name, password, number: n.wish.number + 1 });
}

pub extern "C" fn leave() {
    with(|n| (n.wish.on, n.wish.number) = (false, n.wish.number + 1));
    STATE.store(0, core::sync::atomic::Ordering::Relaxed);
}

pub extern "C" fn state() -> i32 {
    #[cfg(feature = "pretend")]
    crate::pretend::poke();
    STATE.load(core::sync::atomic::Ordering::Relaxed)
}

pub extern "C" fn address() -> u32 {
    if state() == 2 { with(|n| n.address) } else { 0 }
}

pub extern "C" fn strength() -> i32 {
    crate::strength()
}

/// The name of a Wi-Fi that is around, the strongest first. Gives its length, or -1 after the last.
pub extern "C" fn seen(which: u32, p: *mut u8, room: u32, strength: *mut i32) -> i32 {
    with(|n| {
        let Some((name, strong)) = n.seen.get(which as usize) else { return -1 };
        let size = name.len().min(room as usize);
        // SAFETY: the program gives real places, and this many bytes fit.
        unsafe {
            core::ptr::copy_nonoverlapping(name.as_ptr(), p, size);
            strength.write(*strong as i32);
        }
        size as i32
    })
}

/// 1 for a line, 2 for loose packets.
pub extern "C" fn socket(kind: u32) -> i32 {
    with(|n| {
        if kind == 1 {
            let handle = n.line();
            return n.put(Slot::Line { handle, opened: false });
        }
        let room = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 6], vec![0; 2048]);
        let handle = n.sockets.add(udp::Socket::new(room(), room()));
        n.put(Slot::Loose { handle })
    })
}

pub extern "C" fn close(at: i32) {
    with(|n| {
        if let Some(slot) = n.slots.get_mut(at as usize).and_then(Option::take) {
            n.drop_slot(slot);
        }
    })
}

/// 1 once there is a connection, 0 while it takes, or -1 if it failed.
pub extern "C" fn connect(at: i32, address: u32, port: u32) -> i32 {
    with(|n| {
        let own = n.fresh_port();
        let Some(Some(Slot::Line { handle, opened })) = n.slots.get_mut(at as usize) else { return -1 };
        let line = n.sockets.get_mut::<tcp::Socket>(*handle);
        if !*opened {
            *opened = true;
            let there = IpEndpoint::new(IpAddress::Ipv4(Ipv4Address::from(address)), port as u16);
            return if n.address != 0 && line.connect(n.iface.context(), there, own).is_ok() { 0 } else { -1 };
        }
        match line.state() {
            tcp::State::SynSent | tcp::State::SynReceived => 0,
            tcp::State::Closed => -1,
            _ => 1,
        }
    })
}

/// Wait at a port: for others who connect, or for loose packets. Gives the port, or -1.
pub extern "C" fn listen(at: i32, port: u32) -> i32 {
    with(|n| {
        let port = if port == 0 { n.fresh_port() } else { port as u16 };
        match n.slots.get_mut(at as usize).and_then(Option::take) {
            Some(Slot::Loose { handle }) => {
                let well = n.sockets.get_mut::<udp::Socket>(handle).bind(port).is_ok();
                n.slots[at as usize] = Some(Slot::Loose { handle });
                if well { port as i32 } else { -1 }
            }
            Some(Slot::Line { handle, .. }) => {
                let waiting = [handle, n.line()];
                for handle in waiting {
                    let _ = n.sockets.get_mut::<tcp::Socket>(handle).listen(port);
                }
                n.slots[at as usize] = Some(Slot::Door { port, waiting });
                port as i32
            }
            other => {
                if let Some(slot) = n.slots.get_mut(at as usize) {
                    *slot = other;
                }
                -1
            }
        }
    })
}

/// Someone who has connected, or -1.
pub extern "C" fn accept(at: i32) -> i32 {
    with(|n| {
        let Some(Some(Slot::Door { port, waiting })) = n.slots.get(at as usize) else { return -1 };
        let (port, waiting) = (*port, *waiting);
        for (i, handle) in waiting.into_iter().enumerate() {
            let line = n.sockets.get_mut::<tcp::Socket>(handle);
            let here = matches!(line.state(), tcp::State::Established | tcp::State::CloseWait);
            if here || line.state() == tcp::State::Closed {
                // The radio itself needs memory too. Rather send one more guest away.
                let here = here && esp_alloc::HEAP.free() > 24 * 1024;
                let next = n.line();
                let _ = n.sockets.get_mut::<tcp::Socket>(next).listen(port);
                if let Some(Some(Slot::Door { waiting, .. })) = n.slots.get_mut(at as usize) {
                    waiting[i] = next;
                }
                if here {
                    return n.put(Slot::Line { handle, opened: true });
                }
                n.drop_slot(Slot::Line { handle, opened: true });
            }
        }
        -1
    })
}

/// How many bytes went, 0 if none can go right now, or -1 if the line is broken.
pub extern "C" fn send(at: i32, p: *const u8, size: u32) -> i32 {
    // SAFETY: the program gives a real place and size.
    let bytes = unsafe { core::slice::from_raw_parts(p, size as usize) };
    with(|n| {
        let Some(Some(Slot::Line { handle, .. })) = n.slots.get(at as usize) else { return -1 };
        n.sockets.get_mut::<tcp::Socket>(*handle).send_slice(bytes).map_or(-1, |n| n as i32)
    })
}

pub extern "C" fn take(at: i32, p: *mut u8, room: u32) -> i32 {
    // SAFETY: as above.
    let room = unsafe { core::slice::from_raw_parts_mut(p, room as usize) };
    with(|n| {
        let Some(Some(Slot::Line { handle, .. })) = n.slots.get(at as usize) else { return -1 };
        n.sockets.get_mut::<tcp::Socket>(*handle).recv_slice(room).map_or(-1, |n| n as i32)
    })
}

pub extern "C" fn throw(at: i32, p: *const u8, size: u32, address: u32, port: u32) -> i32 {
    // SAFETY: as above.
    let bytes = unsafe { core::slice::from_raw_parts(p, size as usize) };
    with(|n| {
        let own = n.fresh_port();
        let Some(Some(Slot::Loose { handle })) = n.slots.get(at as usize) else { return -1 };
        let loose = n.sockets.get_mut::<udp::Socket>(*handle);
        if !loose.is_open() {
            let _ = loose.bind(own);
        }
        let there = IpEndpoint::new(IpAddress::Ipv4(Ipv4Address::from(address)), port as u16);
        loose.send_slice(bytes, there).map_or(-1, |_| size as i32)
    })
}

/// A loose packet: its size, or 0 if there is none. Its address and port go to 'from'.
pub extern "C" fn catch(at: i32, p: *mut u8, room: u32, from: *mut u32) -> i32 {
    // SAFETY: as above.
    let room = unsafe { core::slice::from_raw_parts_mut(p, room as usize) };
    with(|n| {
        let Some(Some(Slot::Loose { handle })) = n.slots.get(at as usize) else { return -1 };
        let loose = n.sockets.get_mut::<udp::Socket>(*handle);
        while loose.can_recv() {
            if let Ok((size, about)) = loose.recv_slice(room) {
                let IpAddress::Ipv4(address) = about.endpoint.addr;
                // SAFETY: there is room for two numbers.
                unsafe {
                    from.write(u32::from(address));
                    from.add(1).write(about.endpoint.port as u32);
                }
                return size as i32;
            }
        }
        0
    })
}

/// Begin to look for the address of a name.
pub extern "C" fn find(name: *const u8, size: u32) -> i32 {
    let name = text(name, size);
    with(|n| {
        n.answer = 0;
        let dns = n.sockets.get_mut::<dns::Socket>(n.dns);
        if let Some(old) = n.question.take() {
            dns.cancel_query(old);
        }
        n.question = dns.start_query(n.iface.context(), &name, DnsQueryType::A).ok();
        if n.question.is_some() { 1 } else { -1 }
    })
}

/// 0 while it takes, 1 if nobody knows it, or the address.
pub extern "C" fn found() -> u32 {
    with(|n| n.answer)
}

#[allow(dead_code)]
pub fn leak<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}
