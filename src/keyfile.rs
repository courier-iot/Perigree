//! Reads signing keys that were made for other tools: the .jks, .keystore and
//! .p12 files of Java's keytool, Android Studio and Android itself.
//!
//! There are two kinds. The newer one, PKCS #12, is made of items inside items,
//! some of them encrypted with a password. The older one, JKS, is a plain list.
//! The ciphers come from well-tested libraries; only the layout is read here.

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, InnerIvInit, KeyIvInit};
use hmac::{Hmac, Mac};
use sha1::{Digest, Sha1};

/// A key as it was in a file.
pub struct Found {
    pub alias: String,
    pub secret: Secret,
    /// The certificate that belongs to it, as it was in the file. Phones compare it.
    pub certificate: Vec<u8>,
    /// The public half, just as in the certificate.
    pub public: Vec<u8>,
}

pub enum Secret {
    Rsa(Box<rsa::RsaPrivateKey>),
    /// The same kind that Perigree makes.
    Curve(p256::ecdsa::SigningKey),
}

const DAMAGED: &str = "is damaged, or isn't a file with signing keys";
const LOCKED: &str = "can't be opened with this password";

type Is<T> = Result<T, &'static str>;

/// Whether this could be one of those files. Those in base64, as in a secret on
/// GitHub, are fine too.
pub fn plain(data: &[u8]) -> Option<Vec<u8>> {
    let known = |d: &[u8]| d.starts_with(&JKS) || d.first() == Some(&0x30) && d.get(1).is_some_and(|n| *n >= 0x80);
    if known(data) {
        return Some(data.to_vec());
    }
    let mut out = vec![];
    let (mut bits, mut have) = (0u32, 0);
    // Windows likes to write texts with two bytes per letter.
    for b in data.iter().filter(|b| !b.is_ascii_whitespace() && ![0, 0xFF, 0xFE, b'='].contains(*b)) {
        let n = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | n as u32;
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    known(&out).then_some(out)
}

/// Find the key in a file. Without an alias, there must be only one.
pub fn read(data: &[u8], alias: Option<&str>, store: &str, password: &str) -> Result<Found, String> {
    let all = if data.starts_with(&JKS) { jks(data, password) } else { pkcs12(data, store, password) }?;
    let names = || all.iter().map(|k| k.alias.clone()).collect::<Vec<_>>().join(", ");
    match (alias, all.len()) {
        (_, 0) => Err("has no signing key in it".into()),
        (None, 1) => Ok(all.into_iter().next().unwrap()),
        (None, _) => Err(format!("has several keys; choose one with --alias: {}", names())),
        (Some(a), _) => {
            let names = names();
            // Java doesn't tell large and small letters apart here.
            all.into_iter()
                .find(|k| k.alias.eq_ignore_ascii_case(a))
                .ok_or(format!("has no key called '{a}', only: {names}"))
        }
    }
}

// ---- items inside items ----

struct Item {
    kind: u8,
    body: Vec<u8>,
}

/// Take one item off the front.
fn item(from: &mut &[u8], depth: usize) -> Option<Item> {
    let kind = *from.first()?;
    let first = *from.get(1)? as usize;
    let mut at = 2;
    let mut size = first;
    if first == 0x80 {
        // Without a length: it goes on until an empty item.
        if depth > 30 {
            return None;
        }
        let whole = &from[2..];
        let mut rest = whole;
        loop {
            let before = rest.len();
            let one = item(&mut rest, depth + 1)?;
            if one.kind == 0 && one.body.is_empty() {
                let body = whole[..whole.len() - before].to_vec();
                *from = rest;
                return Some(Item { kind, body });
            }
        }
    }
    if first > 0x80 {
        let n = first & 127;
        if n > 4 {
            return None;
        }
        size = from.get(2..2 + n)?.iter().fold(0, |s, b| s << 8 | *b as usize);
        at += n;
    }
    let body = from.get(at..at.checked_add(size)?)?.to_vec();
    *from = &from[at + size..];
    Some(Item { kind, body })
}

fn items(mut from: &[u8]) -> Is<Vec<Item>> {
    let mut out = vec![];
    while !from.is_empty() {
        out.push(item(&mut from, 0).ok_or(DAMAGED)?);
    }
    Ok(out)
}

impl Item {
    fn inside(&self) -> Is<Vec<Item>> {
        items(&self.body)
    }

    /// Bytes, which may come in several pieces.
    fn bytes(&self) -> Is<Vec<u8>> {
        if self.kind & 0x20 == 0 {
            return Ok(self.body.clone());
        }
        let mut out = vec![];
        for piece in self.inside()? {
            out.extend(piece.bytes()?);
        }
        Ok(out)
    }

    fn number(&self) -> usize {
        self.body.iter().fold(0usize, |n, b| n.wrapping_shl(8) | *b as usize)
    }
}

fn get(list: &[Item], n: usize) -> Is<&Item> {
    list.get(n).ok_or(DAMAGED)
}

// ---- PKCS #12 ----

/// All names of things in these files begin with this: 1.2.840.113549.1.
const FIRST: [u8; 7] = [0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 1];

fn is(item: &Item, end: &[u8]) -> bool {
    item.kind == 6 && item.body.strip_prefix(&FIRST[..]) == Some(end)
}

fn pkcs12(data: &[u8], store: &str, password: &str) -> Is<Vec<Found>> {
    let mut rest = data;
    let whole = item(&mut rest, 0).ok_or(DAMAGED)?.inside()?;
    let safe = get(&whole, 1)?.inside()?;
    if !is(get(&safe, 0)?, &[7, 1]) {
        return Err(DAMAGED);
    }
    let mut keys = vec![];
    let mut certificates = vec![];
    let safe = get(&get(&safe, 1)?.inside()?, 0)?.bytes()?;
    for part in get(&items(&safe)?, 0)?.inside()? {
        let part = part.inside()?;
        let held = get(&part, 1)?.inside()?;
        let inner = get(&held, 0)?;
        let bags = if is(get(&part, 0)?, &[7, 1]) {
            inner.bytes()?
        } else {
            let about = get(&inner.inside()?, 1)?.inside()?;
            unlock(get(&about, 1)?, &get(&about, 2)?.bytes()?, store)?
        };
        // What was opened with a wrong password makes no sense.
        let list = items(&bags).and_then(|l| get(&l, 0)?.inside()).map_err(|_| LOCKED)?;
        for bag in list {
            let bag = bag.inside()?;
            let value = get(&bag, 1)?.inside()?;
            let kind = get(&bag, 0)?;
            if is(kind, &[12, 10, 1, 1]) || is(kind, &[12, 10, 1, 2]) {
                let mut key = get(&value, 0)?.inside()?;
                if is(kind, &[12, 10, 1, 2]) {
                    let secret = get(&key, 1)?.bytes()?;
                    let open = unlock(get(&key, 0)?, &secret, password).or_else(|e| {
                        if store == password { Err(e) } else { unlock(get(&key, 0)?, &secret, store) }
                    })?;
                    key = items(&open).and_then(|l| get(&l, 0)?.inside()).map_err(|_| LOCKED)?;
                }
                keys.push((name(bag.get(2))?, key));
            } else if is(kind, &[12, 10, 1, 3]) {
                let about = get(&value, 0)?.inside()?;
                certificates.push(get(&get(&about, 1)?.inside()?, 0)?.bytes()?);
            }
        }
    }
    pair(keys, &certificates)
}

/// What a key is called.
fn name(about: Option<&Item>) -> Is<String> {
    for one in about.map_or(Ok(vec![]), Item::inside)? {
        let one = one.inside()?;
        if is(get(&one, 0)?, &[9, 20]) {
            let letters = get(&get(&one, 1)?.inside()?, 0)?.body.clone();
            let units: Vec<u16> = letters.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            return Ok(String::from_utf16_lossy(&units));
        }
    }
    Ok("key".into())
}

/// Decrypt something. 'how' says which cipher it was.
fn unlock(how: &Item, secret: &[u8], password: &str) -> Is<Vec<u8>> {
    const STRANGE: &str = "is encrypted in a way that I don't know";
    let how = how.inside()?;
    let kind = get(&how, 0)?;
    let about = get(&how, 1)?.inside()?;
    if is(kind, &[5, 13]) {
        // The newer way says apart how to make the key and which cipher uses it.
        let making = get(&about, 0)?.inside()?;
        let using = get(&about, 1)?.inside()?;
        if !is(get(&making, 0)?, &[5, 12]) {
            return Err(STRANGE);
        }
        let making = get(&making, 1)?.inside()?;
        let salt = get(&making, 0)?.bytes()?;
        let times = rounds(get(&making, 1)?)?;
        // 1.2.840.113549.2.7 to 11; without one, it is the first.
        let print = making.iter().skip(2).find(|i| i.kind == 0x30).map(|i| get(&i.inside()?, 0).map(|i| i.body.clone()));
        let print = print.transpose()?.map_or(7, |oid| oid.last().copied().unwrap_or(0));
        let iv = get(&using, 1)?.bytes()?;
        // AES is 2.16.840.1.101.3.4.1 with 2, 22 or 42 behind it.
        let cipher = &get(&using, 0)?.body;
        let size = match cipher.strip_prefix(&[0x60, 0x86, 0x48, 1, 0x65, 3, 4, 1][..]) {
            Some([2]) => 16,
            Some([22]) => 24,
            Some([42]) => 32,
            _ if cipher[..] == [0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 3, 7] => 24,
            _ => return Err(STRANGE),
        };
        let mut key = vec![0; size];
        let p = password.as_bytes();
        match print {
            7 => stretch::<Hmac<Sha1>>(p, &salt, times, &mut key),
            9 => stretch::<Hmac<sha2::Sha256>>(p, &salt, times, &mut key),
            10 => stretch::<Hmac<sha2::Sha384>>(p, &salt, times, &mut key),
            11 => stretch::<Hmac<sha2::Sha512>>(p, &salt, times, &mut key),
            _ => return Err(STRANGE),
        }
        return match (size, cipher.len()) {
            (_, 8) => open::<cbc::Decryptor<des::TdesEde3>>(&key, &iv, secret),
            (16, _) => open::<cbc::Decryptor<aes::Aes128>>(&key, &iv, secret),
            (24, _) => open::<cbc::Decryptor<aes::Aes192>>(&key, &iv, secret),
            _ => open::<cbc::Decryptor<aes::Aes256>>(&key, &iv, secret),
        };
    }
    let salt = get(&about, 0)?.bytes()?;
    let times = rounds(get(&about, 1)?)?;
    let iv = old_stretch(password, &salt, times, 2, 8);
    if is(kind, &[12, 1, 3]) {
        open::<cbc::Decryptor<des::TdesEde3>>(&old_stretch(password, &salt, times, 1, 24), &iv, secret)
    } else if is(kind, &[12, 1, 6]) {
        // Very weak, but it only hides certificates, which aren't secret.
        let cipher = rc2::Rc2::new_with_eff_key_len(&old_stretch(password, &salt, times, 1, 5), 40);
        let iv: [u8; 8] = iv.try_into().unwrap();
        cbc::Decryptor::<rc2::Rc2>::inner_iv_init(cipher, &iv.into())
            .decrypt_padded_vec_mut::<Pkcs7>(secret)
            .map_err(|_| LOCKED)
    } else {
        Err(STRANGE)
    }
}

fn rounds(n: &Item) -> Is<usize> {
    let times = n.number();
    if (1..=20_000_000).contains(&times) && n.body.len() <= 4 { Ok(times) } else { Err(DAMAGED) }
}

fn open<C: KeyIvInit + BlockDecryptMut>(key: &[u8], iv: &[u8], secret: &[u8]) -> Is<Vec<u8>> {
    C::new_from_slices(key, iv).map_err(|_| DAMAGED)?.decrypt_padded_vec_mut::<Pkcs7>(secret).map_err(|_| LOCKED)
}

/// PBKDF2: makes a key out of a password, slowly on purpose.
fn stretch<M: Mac + hmac::digest::KeyInit + Clone>(password: &[u8], salt: &[u8], times: usize, out: &mut [u8]) {
    let base = <M as Mac>::new_from_slice(password).unwrap();
    for (n, part) in out.chunks_mut(M::output_size()).enumerate() {
        let mut mac = base.clone();
        mac.update(salt);
        mac.update(&(n as u32 + 1).to_be_bytes());
        let mut last = mac.finalize().into_bytes();
        let mut sum = last.clone();
        for _ in 1..times {
            let mut mac = base.clone();
            mac.update(&last);
            last = mac.finalize().into_bytes();
            sum.iter_mut().zip(&last).for_each(|(a, b)| *a ^= b);
        }
        let n = part.len();
        part.copy_from_slice(&sum[..n]);
    }
}

/// The older way of PKCS #12 itself. 'what' is 1 for a key and 2 for a start value.
fn old_stretch(password: &str, salt: &[u8], times: usize, what: u8, size: usize) -> Vec<u8> {
    let letters: Vec<u8> = password.encode_utf16().chain([0]).flat_map(u16::to_be_bytes).collect();
    let fill = |s: &[u8]| -> Vec<u8> { s.iter().copied().cycle().take(s.len().div_ceil(64) * 64).collect() };
    let mut both = [fill(salt), fill(&letters)].concat();
    let mut out = vec![];
    while out.len() < size {
        let mut a = Sha1::new().chain_update([what; 64]).chain_update(&both).finalize();
        for _ in 1..times {
            a = Sha1::digest(a);
        }
        out.extend(a);
        // Every block becomes itself plus the result plus 1, as one large number.
        for block in both.chunks_mut(64) {
            let mut carry = 1u32;
            for i in (0..64).rev() {
                carry += block[i] as u32 + a[i % 20] as u32;
                block[i] = carry as u8;
                carry >>= 8;
            }
        }
    }
    out.truncate(size);
    out
}

// ---- JKS ----

const JKS: [u8; 4] = [0xFE, 0xED, 0xFE, 0xED];

fn jks(data: &[u8], password: &str) -> Is<Vec<Found>> {
    let mut at = 4;
    let mut take = |n: usize| {
        at += n;
        data.get(at - n..at).ok_or(DAMAGED)
    };
    let four = |b: &[u8]| b.iter().fold(0usize, |n, b| n << 8 | *b as usize);
    if four(take(4)?) != 2 {
        return Err(DAMAGED);
    }
    let mut keys = vec![];
    let mut certificates = vec![];
    for _ in 0..four(take(4)?) {
        let kind = four(take(4)?);
        let size = four(take(2)?);
        let alias = String::from_utf8_lossy(take(size)?).into_owned();
        take(8)?;
        let mut chain = 1;
        if kind == 1 {
            let size = four(take(4)?);
            let secret = get(&get(&items(take(size)?)?, 0)?.inside()?, 1)?.bytes()?;
            let open = jks_open(&secret, password)?;
            keys.push((alias, get(&items(&open)?, 0)?.inside()?));
            chain = four(take(4)?);
        }
        for _ in 0..chain {
            let size = four(take(2)?);
            take(size)?;
            let size = four(take(4)?);
            certificates.push(take(size)?.to_vec());
        }
    }
    pair(keys, &certificates)
}

fn jks_open(secret: &[u8], password: &str) -> Is<Vec<u8>> {
    if secret.len() < 40 {
        return Err(DAMAGED);
    }
    let letters: Vec<u8> = password.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let print = |more: &[u8]| Sha1::new().chain_update(&letters).chain_update(more).finalize();
    let (salt, rest) = secret.split_at(20);
    let (hidden, check) = rest.split_at(rest.len() - 20);
    let mut mask = print(salt);
    let mut out = vec![];
    for part in hidden.chunks(20) {
        out.extend(part.iter().zip(&mask).map(|(a, b)| a ^ b));
        mask = print(&mask);
    }
    if print(&out)[..] == *check { Ok(out) } else { Err(LOCKED) }
}

// ---- both ----

/// Give every key the certificate with its public half.
fn pair(keys: Vec<(String, Vec<Item>)>, certificates: &[Vec<u8>]) -> Is<Vec<Found>> {
    let mut out = vec![];
    for (alias, key) in keys {
        let Some(secret) = secret(&key)? else { continue };
        let ours = match &secret {
            Secret::Rsa(k) => {
                use rsa::traits::PublicKeyParts;
                k.n().to_bytes_be()
            }
            Secret::Curve(k) => k.verifying_key().to_encoded_point(false).as_bytes().to_vec(),
        };
        for certificate in certificates {
            let facts = get(&get(&items(certificate)?, 0)?.inside()?, 0)?.inside()?;
            // The version may be left out.
            let first = (get(&facts, 0)?.kind == 0xA0) as usize;
            let public = get(&facts, first + 5)?;
            let bits = get(&public.inside()?, 1)?.body.clone();
            let same = match &secret {
                Secret::Curve(_) => bits.get(1..) == Some(&ours[..]),
                Secret::Rsa(_) => bits.get(1..).is_some_and(|b| {
                    items(b).and_then(|l| Ok(get(&get(&l, 0)?.inside()?, 0)?.body.clone()))
                        .is_ok_and(|n| n[n.iter().take_while(|b| **b == 0).count()..] == ours[..])
                }),
            };
            if same {
                let public = crate::apk::der(0x30, &[&public.body]);
                out.push(Found { alias, secret, certificate: certificate.clone(), public });
                break;
            }
        }
    }
    Ok(out)
}

/// A private key, unless it is of a kind that apps are rarely signed with.
fn secret(key: &[Item]) -> Is<Option<Secret>> {
    let kind = get(key, 1)?.inside()?;
    let inside = get(key, 2)?.bytes()?;
    let parts = get(&items(&inside)?, 0)?.inside()?;
    if is(get(&kind, 0)?, &[1, 1]) {
        let n = |i: usize| get(&parts, i).map(|p| rsa::BigUint::from_bytes_be(&p.body));
        let key = rsa::RsaPrivateKey::from_components(n(1)?, n(2)?, n(3)?, vec![n(4)?, n(5)?]);
        return Ok(Some(Secret::Rsa(Box::new(key.map_err(|_| DAMAGED)?))));
    }
    // The curve called P-256.
    if get(&kind, 1).is_ok_and(|c| c.body[..] == [0x2A, 0x86, 0x48, 0xCE, 0x3D, 3, 1, 7]) {
        let number = &get(&parts, 1)?.body;
        return Ok(p256::ecdsa::SigningKey::from_slice(number).ok().map(Secret::Curve));
    }
    Ok(None)
}
