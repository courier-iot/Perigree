//! What near.peri needs that would take the program itself too long.
use chacha20poly1305::{AeadInPlace, ChaCha20Poly1305, Key, KeyInit, Nonce, Tag};
use sha2::digest::generic_array::GenericArray;
use sha2::compress256;

const START: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// One step of SHA-256, by the chip's own part for it.
fn step_chip(h: &mut [u32; 8], block: &[u32; 16]) {
    const SHA: u32 = 0x6003_B000;
    let word = |at: u32| (SHA + at) as *mut u32;
    // SAFETY: these are the places of the SHA part, which nothing else uses.
    unsafe {
        word(0).write_volatile(2);
        for (i, n) in h.iter().enumerate() {
            word(0x40 + i as u32 * 4).write_volatile(n.swap_bytes());
        }
        for (i, n) in block.iter().enumerate() {
            word(0x80 + i as u32 * 4).write_volatile(n.swap_bytes());
        }
        word(0x14).write_volatile(1);
        while word(0x18).read_volatile() != 0 {}
        for (i, n) in h.iter_mut().enumerate() {
            *n = word(0x40 + i as u32 * 4).read_volatile().swap_bytes();
        }
    }
}

fn step_slow(h: &mut [u32; 8], block: &[u32; 16]) {
    let mut bytes = [0u8; 64];
    for (i, n) in block.iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&n.to_be_bytes());
    }
    compress256(h, &[GenericArray::clone_from_slice(&bytes)]);
}

type Step = fn(&mut [u32; 8], &[u32; 16]);

/// SHA-256 of what comes after a first block that is done already.
fn finish(step: Step, mut h: [u32; 8], parts: &[&[u8]]) -> [u32; 8] {
    let total: usize = parts.iter().map(|p| p.len()).sum();
    let mut bytes = parts.iter().flat_map(|p| p.iter().copied()).chain([0x80]);
    let blocks = (total + 9).div_ceil(64);
    for n in 0..blocks {
        let mut block = [0u32; 16];
        for w in &mut block {
            *w = u32::from_be_bytes(core::array::from_fn(|_| bytes.next().unwrap_or(0)));
        }
        if n == blocks - 1 {
            block[15] = (total as u32 + 64) * 8;
        }
        step(&mut h, &block);
    }
    h
}

fn enable() {
    let word = |at: u32| at as *mut u32;
    // SAFETY: only switches the SHA part on.
    unsafe {
        word(0x600C_0014).write_volatile(word(0x600C_0014).read_volatile() | 1 << 2);
        word(0x600C_001C).write_volatile(word(0x600C_001C).read_volatile() & !(1 << 2 | 1 << 4 | 1 << 5));
    }
}

/// PBKDF2 with SHA-256, for 32 bytes.
pub extern "C" fn stretch(password: *const u8, size: u32, salt: *const u8, salt_size: u32, rounds: u32, out: *mut u8) {
    // SAFETY: the program gives real places and sizes.
    let (password, salt) = unsafe { (core::slice::from_raw_parts(password, size as usize), core::slice::from_raw_parts(salt, salt_size as usize)) };
    enable();
    // Only trust the chip's part if it says the same as we do.
    let block = core::array::from_fn(|i| 0x0102_0304 * i as u32);
    let (mut a, mut b) = (START, START);
    a[3] ^= 77;
    b[3] ^= 77;
    step_chip(&mut a, &block);
    step_slow(&mut b, &block);
    let step: Step = if a == b { step_chip } else { step_slow };

    let mut key = [0u8; 64];
    if password.len() > 64 {
        let mut h = START;
        let mut first = [0u32; 16];
        for (i, w) in first.iter_mut().enumerate() {
            *w = u32::from_be_bytes(password[i * 4..i * 4 + 4].try_into().unwrap());
        }
        step(&mut h, &first);
        for (i, w) in finish(step, h, &[&password[64..]]).iter().enumerate() {
            key[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
    } else {
        key[..password.len()].copy_from_slice(password);
    }
    let side = |sign: u8| {
        let mut h = START;
        let block = core::array::from_fn(|i| u32::from_be_bytes(core::array::from_fn(|n| key[i * 4 + n] ^ sign)));
        step(&mut h, &block);
        h
    };
    let (inner, outer) = (side(0x36), side(0x5C));
    let seal = |h: [u32; 8]| {
        let mut block = [0u32; 16];
        block[..8].copy_from_slice(&h);
        block[8] = 1 << 31;
        block[15] = 96 * 8;
        block
    };
    let mut u = finish(step, inner, &[salt, &[0, 0, 0, 1]]);
    let mut o = outer;
    step(&mut o, &seal(u));
    let mut sum = o;
    for _ in 1..rounds {
        u = inner;
        step(&mut u, &seal(o));
        o = outer;
        step(&mut o, &seal(u));
        for (s, n) in sum.iter_mut().zip(o) {
            *s ^= n;
        }
    }
    for (i, w) in sum.iter().enumerate() {
        // SAFETY: there is room for 32 bytes.
        unsafe { out.add(i * 4).cast::<[u8; 4]>().write(w.to_be_bytes()) };
    }
}

fn parts<'a>(key: *const u8, once: *const u8, about: *const u8, about_size: u32, p: *mut u8, size: u32) -> (ChaCha20Poly1305, Nonce, &'a [u8], &'a mut [u8]) {
    // SAFETY: the program gives real places and sizes, and there are 16 bytes after the text.
    unsafe {
        let key = Key::clone_from_slice(core::slice::from_raw_parts(key, 32));
        let once = Nonce::clone_from_slice(core::slice::from_raw_parts(once, 12));
        (ChaCha20Poly1305::new(&key), once, core::slice::from_raw_parts(about, about_size as usize), core::slice::from_raw_parts_mut(p, size as usize))
    }
}

/// Lock a text in its place, and put 16 bytes after it that prove it.
pub extern "C" fn seal(key: *const u8, once: *const u8, about: *const u8, about_size: u32, p: *mut u8, size: u32) {
    let (lock, once, about, text) = parts(key, once, about, about_size, p, size);
    if let Ok(proof) = lock.encrypt_in_place_detached(&once, about, text) {
        // SAFETY: as above.
        unsafe { p.add(size as usize).cast::<[u8; 16]>().write(proof.into()) };
    }
}

pub extern "C" fn reveal(key: *const u8, once: *const u8, about: *const u8, about_size: u32, p: *mut u8, size: u32) -> i32 {
    let (lock, once, about, text) = parts(key, once, about, about_size, p, size);
    // SAFETY: as above.
    let proof = unsafe { p.add(size as usize).cast::<[u8; 16]>().read() };
    lock.decrypt_in_place_detached(&once, about, text, Tag::from_slice(&proof)).is_ok() as i32
}
