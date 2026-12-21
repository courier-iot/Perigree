//! Packs a program's source into its finished form, and gets it back.
//!
//! An open build ends with: the packed source, a checksum of it (8 bytes), its
//! length (8 bytes) and a mark (8 bytes). A sealed build ends with only a mark.
//!
//! The packed source is a table of every word, name and text used, followed by
//! the program as a list of short references to it. Comments are included.

use crate::error::Pos;
use crate::format::format;
use crate::lexer::{lex, Part, Tok, Token, SYMS, WORDS};
use crate::parser::parse_tokens;
use std::collections::HashMap;

const OPEN: &[u8; 8] = b"PERIGREo";
const SEALED: &[u8; 8] = b"PERIGREs";
/// The same from before v0.13.0, when the name was spelled with one r less.
const OLD_OPEN: &[u8; 8] = b"PERIGEEo";
const OLD_SEALED: &[u8; 8] = b"PERIGEEs";
const START: Pos = Pos { line: 1, col: 1, file: 0 };

pub enum Found {
    Source(String),
    Sealed,
    /// A Perigree program whose packed source can't be trusted.
    Damaged,
    Nothing,
}

/// Mark a finished program, adding its source if it is an open build.
pub fn finish(program: &mut Vec<u8>, open_source: Option<&str>) {
    match open_source {
        Some(tidy) => {
            let packed = pack(tidy);
            program.extend(&packed);
            program.extend(checksum(&packed).to_le_bytes());
            program.extend((packed.len() as u64).to_le_bytes());
            program.extend(OPEN);
        }
        None => program.extend(SEALED),
    }
}

pub fn find(program: &[u8]) -> Found {
    if program.ends_with(SEALED) || program.ends_with(OLD_SEALED) {
        return Found::Sealed;
    }
    if !program.ends_with(OPEN) && !program.ends_with(OLD_OPEN) {
        return Found::Nothing;
    }
    source_of(program).map_or(Found::Damaged, Found::Source)
}

fn source_of(program: &[u8]) -> Option<String> {
    let number = |from_end: usize| -> Option<u64> {
        let at = program.len().checked_sub(from_end)?;
        Some(u64::from_le_bytes(program[at..at + 8].try_into().ok()?))
    };
    let end = program.len().checked_sub(24)?;
    let start = end.checked_sub(usize::try_from(number(16)?).ok()?)?;
    let packed = &program[start..end];
    if checksum(packed) != number(24)? {
        return None;
    }
    let source = format(&parse_tokens(unpack(packed)?).ok()?);
    // Packing the result again must give the same bytes, so nothing odd got through.
    lex(&source, START).ok()?;
    (pack(&source) == packed).then_some(source)
}

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF29CE484222325, |sum, b| (sum ^ *b as u64).wrapping_mul(0x100000001B3))
}

// ---- packing ----

#[derive(Default)]
struct Packer {
    table: Vec<u8>,
    known: HashMap<String, u64>,
    out: Vec<u8>,
}

/// Small numbers take one byte; bigger ones take more.
fn put_number(out: &mut Vec<u8>, mut n: u64) {
    while n >= 128 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

impl Packer {
    fn word(&mut self, s: &str) {
        let next = self.known.len() as u64;
        let id = *self.known.entry(s.into()).or_insert_with(|| {
            put_number(&mut self.table, s.len() as u64);
            self.table.extend(s.as_bytes());
            next
        });
        put_number(&mut self.out, id);
    }
}

fn pack(tidy: &str) -> Vec<u8> {
    let mut p = Packer::default();
    for t in lex(tidy, START).expect("tidy source is valid") {
        match &t.tok {
            Tok::End => p.out.push(0),
            Tok::Newline => p.out.push(1),
            Tok::Word(s) => {
                p.out.push(2);
                p.word(s);
            }
            Tok::Sym(s) => {
                p.out.push(3);
                p.word(s);
            }
            Tok::Name(s) => {
                p.out.push(4);
                p.word(s);
            }
            Tok::Comment(s) => {
                p.out.push(5);
                p.word(s);
            }
            Tok::Whole(n) => {
                p.out.push(6);
                put_number(&mut p.out, *n as u64);
            }
            Tok::Real(n) => {
                p.out.push(7);
                p.out.extend(n.to_bits().to_le_bytes());
            }
            Tok::Text(parts) => {
                p.out.push(8);
                put_number(&mut p.out, parts.len() as u64);
                for part in parts {
                    let (kind, s) = match part {
                        Part::Lit(s) => (0, s),
                        Part::Code(s, _) => (1, s),
                    };
                    p.out.push(kind);
                    p.word(s);
                }
            }
        }
    }
    let mut all = vec![];
    put_number(&mut all, p.known.len() as u64);
    all.extend(p.table);
    all.extend(p.out);
    all
}

// ---- unpacking: never trusts what it reads ----

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        if count > self.0.len() {
            return None;
        }
        let (a, b) = self.0.split_at(count);
        self.0 = b;
        Some(a)
    }
    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn number(&mut self) -> Option<u64> {
        let mut n = 0;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            n |= ((b & 127) as u64) << shift;
            if b < 128 {
                return Some(n);
            }
        }
        None
    }
    fn word<'t>(&mut self, table: &[&'t str]) -> Option<&'t str> {
        table.get(usize::try_from(self.number()?).ok()?).copied()
    }
}

fn unpack(packed: &[u8]) -> Option<Vec<Token>> {
    let mut r = Reader(packed);
    let mut table = vec![];
    for _ in 0..r.number()? {
        let size = usize::try_from(r.number()?).ok()?;
        table.push(std::str::from_utf8(r.take(size)?).ok()?);
    }
    let known = |all: &'static [&'static str], s: &str| all.iter().find(|w| **w == s).copied();
    let mut pos = START;
    let mut out = vec![];
    loop {
        let tok = match r.byte()? {
            0 => Tok::End,
            1 => Tok::Newline,
            2 => Tok::Word(known(WORDS, r.word(&table)?)?),
            3 => Tok::Sym(known(SYMS, r.word(&table)?)?),
            4 => Tok::Name(r.word(&table)?.into()),
            5 => Tok::Comment(r.word(&table)?.into()),
            6 => Tok::Whole(i64::try_from(r.number()?).ok()?),
            7 => Tok::Real(f64::from_bits(u64::from_le_bytes(r.take(8)?.try_into().ok()?))),
            8 => {
                let mut parts = vec![];
                for _ in 0..r.number()? {
                    let code = r.byte()? == 1;
                    let s = r.word(&table)?.to_string();
                    parts.push(if code { Part::Code(s, pos) } else { Part::Lit(s) });
                }
                Tok::Text(parts)
            }
            _ => return None,
        };
        let end = tok == Tok::End;
        let line = tok == Tok::Newline;
        out.push(Token { tok, pos });
        if end {
            return Some(out);
        }
        if line {
            pos.line += 1;
        }
    }
}
