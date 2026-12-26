//! Making data smaller and back again, the way zips do it (called "deflate"): what came before is only
//! pointed at, and what comes often gets the shortest signs. build.rs uses this too.

const NEAR: usize = 32768;
const LONGEST: usize = 258;
/// How long a repetition is, and how far back: where each code begins, and how many more bits it has.
const LONG: [(u16, u8); 29] = codes(3, 4, [0; 29]);
const FAR: [(u16, u8); 30] = codes(1, 2, [0; 30]);
/// The order in which a block has the lengths of the codes for lengths.
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

const fn codes<const N: usize>(first: u16, each: usize, _: [u8; N]) -> [(u16, u8); N] {
    let mut all = [(0, 0); N];
    let (mut at, mut n) = (first as u32, 0);
    while n < N {
        let more = if n < each * 2 { 0 } else { n / each - 1 };
        all[n] = (at as u16, more as u8);
        at += 1 << more;
        n += 1;
    }
    if N == 29 {
        // The longest has a code of its own.
        all[28] = (LONGEST as u16, 0);
    }
    all
}

/// Which of those a number belongs to.
fn code_of(all: &[(u16, u8)], n: usize) -> usize {
    all.partition_point(|c| c.0 as usize <= n) - 1
}

#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    held: u64,
    count: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u8) {
        self.held |= (value as u64) << self.count;
        self.count += count as u32;
        while self.count >= 8 {
            self.out.push(self.held as u8);
            self.held >>= 8;
            self.count -= 8;
        }
    }
}

/// How many bits each sign gets, if it comes so often. None gets more than 'most'.
fn lengths(often: &[u32], most: u8) -> Vec<u8> {
    let mut often = often.to_vec();
    // Some readers want at least two.
    for n in 0..2 {
        if often.iter().filter(|n| **n > 0).count() < 2 {
            often[n] = often[n].max(1);
        }
    }
    loop {
        // Join the two rarest until there is only one tree.
        let mut heap: std::collections::BinaryHeap<_> = often.iter().enumerate().filter(|o| *o.1 > 0).map(|(n, o)| std::cmp::Reverse((*o, n))).collect();
        let mut above = vec![0; often.len() * 2];
        let mut next = often.len();
        while let (Some(a), Some(b)) = (heap.pop(), heap.pop()) {
            (above[a.0 .1], above[b.0 .1]) = (next, next);
            heap.push(std::cmp::Reverse((a.0 .0 + b.0 .0, next)));
            next += 1;
            if heap.len() == 1 {
                break;
            }
        }
        let mut deep = vec![0u8; next];
        for n in (0..next - 1).rev() {
            if above[n] > 0 {
                deep[n] = deep[above[n]] + 1;
            }
        }
        deep.truncate(often.len());
        if deep.iter().all(|d| *d <= most) {
            return deep;
        }
        often.iter_mut().filter(|o| **o > 0).for_each(|o| *o = *o / 2 + 1);
    }
}

/// The signs that belong to those lengths, with their bits the other way around.
fn signs(lengths: &[u8]) -> Vec<u32> {
    let mut next = 0u32;
    let mut all = vec![0; lengths.len()];
    for bits in 1..16 {
        for (n, l) in lengths.iter().enumerate() {
            if *l == bits {
                all[n] = next.reverse_bits() >> (32 - bits);
                next += 1;
            }
        }
        next <<= 1;
    }
    all
}

/// Either a byte (and 0), or how long and how far back.
type Step = (u16, u16);

fn steps(data: &[u8]) -> Vec<Step> {
    let mut out = vec![];
    const SLOTS: usize = 1 << 15;
    let mut last = vec![usize::MAX; SLOTS];
    let mut before = vec![usize::MAX; data.len()];
    let slot = |at: usize| (u32::from_le_bytes([data[at], data[at + 1], data[at + 2], 0]).wrapping_mul(0x9E3779B1) >> 17) as usize;
    let mut known = 0;
    let mut find = |at: usize, better: usize| -> (usize, usize) {
        while known <= at && known + 3 <= data.len() {
            let s = slot(known);
            before[known] = last[s];
            last[s] = known;
            known += 1;
        }
        let most = (data.len() - at).min(LONGEST);
        let mut best = (better, 0);
        if most <= better.max(2) {
            return (0, 0);
        }
        let mut from = before[at];
        for _ in 0..200 {
            if from == usize::MAX || at - from > NEAR {
                break;
            }
            if data[from + best.0] == data[at + best.0] {
                let same = (0..most).take_while(|n| data[from + n] == data[at + n]).count();
                if same > best.0 {
                    best = (same, at - from);
                    if same == most {
                        break;
                    }
                }
            }
            from = before[from];
        }
        // Three far away take more than the three themselves.
        if best.1 == 0 || best.0 == 3 && best.1 > 4096 { (0, 0) } else { best }
    };
    let mut at = 0;
    let mut now = if data.is_empty() { (0, 0) } else { find(0, 2) };
    while at < data.len() {
        // Maybe it is better to begin one later.
        let next = if now.0 < 64 && at + 1 < data.len() { find(at + 1, now.0.max(2)) } else { (0, 0) };
        if now.0 == 0 || next.0 > now.0 {
            out.push((data[at] as u16, 0));
            at += 1;
            now = next;
        } else {
            out.push((now.0 as u16, now.1 as u16));
            at += now.0;
            now = if at < data.len() { find(at, 2) } else { (0, 0) };
        }
    }
    out
}

pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut to = Bits::default();
    let all = steps(data);
    let blocks: Vec<&[Step]> = if all.is_empty() { vec![&[]] } else { all.chunks(30000).collect() };
    for (n, block) in blocks.iter().enumerate() {
        let (mut often, mut far) = ([0u32; 286], [0u32; 30]);
        for (what, back) in *block {
            if *back == 0 {
                often[*what as usize] += 1;
            } else {
                often[257 + code_of(&LONG, *what as usize)] += 1;
                far[code_of(&FAR, *back as usize)] += 1;
            }
        }
        often[256] = 1;
        let (long, back) = (lengths(&often, 15), lengths(&far, 15));
        // The lengths themselves, where many of the same are only counted.
        let both = [&long[..], &back[..]].concat();
        let mut list: Vec<(u8, u8, u8)> = vec![];
        let mut at = 0;
        while at < both.len() {
            let same = both[at..].iter().take_while(|l| **l == both[at]).count();
            if both[at] == 0 && same >= 3 {
                let count = same.min(138);
                list.push(if count < 11 { (17, count as u8 - 3, 3) } else { (18, count as u8 - 11, 7) });
                at += count;
            } else {
                list.push((both[at], 0, 0));
                at += 1;
                let mut left = same - 1;
                while left >= 3 {
                    let count = left.min(6);
                    list.push((16, count as u8 - 3, 2));
                    (at, left) = (at + count, left - count);
                }
            }
        }
        let mut often = [0u32; 19];
        list.iter().for_each(|l| often[l.0 as usize] += 1);
        let short = lengths(&often, 7);
        let count = ORDER.iter().rposition(|o| short[*o] > 0).unwrap_or(0).max(3) + 1;
        to.put((n + 1 == blocks.len()) as u32 | 2 << 1, 3);
        to.put(286 - 257, 5);
        to.put(30 - 1, 5);
        to.put(count as u32 - 4, 4);
        ORDER[..count].iter().for_each(|o| to.put(short[*o] as u32, 3));
        let sign = signs(&short);
        for (l, more, bits) in list {
            to.put(sign[l as usize], short[l as usize]);
            to.put(more as u32, bits);
        }
        let (sign, back_sign) = (signs(&long), signs(&back));
        for (what, far) in block.iter().map(|s| (s.0 as usize, s.1 as usize)) {
            if far == 0 {
                to.put(sign[what], long[what]);
                continue;
            }
            let c = code_of(&LONG, what);
            to.put(sign[257 + c], long[257 + c]);
            to.put((what - LONG[c].0 as usize) as u32, LONG[c].1);
            let c = code_of(&FAR, far);
            to.put(back_sign[c], back[c]);
            to.put((far - FAR[c].0 as usize) as u32, FAR[c].1);
        }
        to.put(sign[256], long[256]);
    }
    to.put(0, 7);
    to.out
}

/// The same with a beginning and a sum at the end, as "zlib" has it.
pub fn zlib(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0xDA];
    out.extend(deflate(data));
    let (mut a, mut b) = (1u32, 0u32);
    for d in data {
        a = (a + *d as u32) % 65521;
        b = (b + a) % 65521;
    }
    out.extend((b << 16 | a).to_be_bytes());
    out
}

struct From<'a> {
    data: &'a [u8],
    at: usize,
    held: u64,
    count: u32,
}

impl From<'_> {
    fn fill(&mut self) {
        while self.count <= 48 {
            // After the end come zeros. Whoever uses those has read too far, which take() notices.
            self.held |= (self.data.get(self.at).copied().unwrap_or(0) as u64) << self.count;
            self.at += 1;
            self.count += 8;
        }
    }

    fn take(&mut self, count: u32) -> Option<usize> {
        self.fill();
        let value = self.held & ((1 << count) - 1);
        self.held >>= count;
        self.count -= count;
        (self.at - self.count as usize / 8 <= self.data.len()).then_some(value as usize)
    }

    fn sign(&mut self, table: &Table) -> Option<usize> {
        self.fill();
        let (sign, bits) = table.all[self.held as usize & (table.all.len() - 1)];
        if bits == 0 {
            return None;
        }
        self.take(bits as u32)?;
        Some(sign as usize)
    }
}

/// What each possible row of bits begins with.
struct Table {
    all: Vec<(u16, u8)>,
}

impl Table {
    fn new(lengths: &[u8]) -> Option<Table> {
        let most = lengths.iter().copied().max().filter(|m| *m > 0)?;
        // More signs than there is room for can't be right.
        if lengths.iter().filter(|l| **l > 0).map(|l| 1usize << (most - l)).sum::<usize>() > 1 << most {
            return None;
        }
        let mut all = vec![(0, 0); 1 << most];
        for (n, sign) in signs(lengths).into_iter().enumerate() {
            if lengths[n] > 0 {
                (sign as usize..1 << most).step_by(1 << lengths[n]).for_each(|at| all[at] = (n as u16, lengths[n]));
            }
        }
        Some(Table { all })
    }
}

/// Back to what it was, which has to be 'size' bytes. Nothing if it isn't right.
pub fn inflate(data: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut from = From { data, at: 0, held: 0, count: 0 };
    let mut out = Vec::with_capacity(size.min(1 << 26));
    loop {
        let last = from.take(1)? == 1;
        let (long, back) = match from.take(2)? {
            0 => {
                let start = from.at - from.count as usize / 8;
                let two = |at: usize| Some(u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]));
                let count = two(start)?;
                if two(start + 2)? != !count || out.len() + count as usize > size {
                    return None;
                }
                out.extend(data.get(start + 4..start + 4 + count as usize)?);
                (from.at, from.held, from.count) = (start + 4 + count as usize, 0, 0);
                if last {
                    break;
                }
                continue;
            }
            1 => {
                let mut long = [8u8; 288];
                long[144..256].fill(9);
                long[256..280].fill(7);
                (Table::new(&long)?, Table::new(&[5; 32])?)
            }
            2 => {
                let (a, b, count) = (from.take(5)? + 257, from.take(5)? + 1, from.take(4)? + 4);
                let mut short = [0u8; 19];
                for o in &ORDER[..count] {
                    short[*o] = from.take(3)? as u8;
                }
                let table = Table::new(&short)?;
                let mut all: Vec<u8> = vec![];
                while all.len() < a + b {
                    let (l, times) = match from.sign(&table)? {
                        16 => (*all.last()?, from.take(2)? + 3),
                        17 => (0, from.take(3)? + 3),
                        18 => (0, from.take(7)? + 11),
                        l => (l as u8, 1),
                    };
                    all.extend(std::iter::repeat_n(l, times));
                }
                if all.len() > a + b {
                    return None;
                }
                // A block without repetitions may have no signs for them.
                (Table::new(&all[..a])?, Table::new(&all[a..]).unwrap_or(Table { all: vec![(0, 0)] }))
            }
            _ => return None,
        };
        loop {
            match from.sign(&long)? {
                256 => break,
                b if b < 256 => out.push(b as u8),
                c => {
                    let (first, more) = *LONG.get(c - 257)?;
                    let count = first as usize + from.take(more as u32)?;
                    let (first, more) = *FAR.get(from.sign(&back)?)?;
                    let far = first as usize + from.take(more as u32)?;
                    if far > out.len() || out.len() + count > size {
                        return None;
                    }
                    let start = out.len() - far;
                    (start..start + count).for_each(|at| out.push(out[at]));
                }
            }
            if out.len() > size {
                return None;
            }
        }
        if last {
            break;
        }
    }
    (out.len() == size).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> Vec<Vec<u8>> {
        let mut seed = 7u32;
        let mut dice = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed >> 16
        };
        let noise: Vec<u8> = (0..70000).map(|_| dice() as u8).collect();
        let few: Vec<u8> = (0..90000).map(|_| b"abc "[dice() as usize & 3]).collect();
        // Each sign twice as often as the one before, which wants very long codes.
        let steep: Vec<u8> = (0..22u8).flat_map(|n| vec![n; 1 << (n / 2)]).collect();
        let far = [&noise[..32768], &noise[..300]].concat();
        vec![vec![], vec![1], vec![1, 1], vec![5; 100000], noise, few, steep, far, include_bytes!("near.peri").to_vec()]
    }

    #[test]
    fn it_comes_back_as_it_was() {
        for data in samples() {
            let small = deflate(&data);
            assert!(inflate(&small, data.len()) == Some(data.clone()), "{} bytes", data.len());
            assert_eq!(inflate(&small, data.len() + 1), None);
            assert_eq!(inflate(&small[..small.len() - 1], data.len()).filter(|d| *d != data), None);
        }
        assert!(deflate(include_bytes!("near.peri")).len() * 3 < include_bytes!("near.peri").len());
    }

    #[test]
    fn nonsense_is_refused_calmly() {
        let good = deflate(include_bytes!("near.peri"));
        for n in 0..2000 {
            let mut bad = good.clone();
            bad[n * 7 % good.len()] ^= 1 << (n % 8);
            bad.truncate(good.len() - n % 50);
            let _ = inflate(&bad, include_bytes!("near.peri").len());
        }
        for bad in [&[][..], &[6], &[7], &[1, 5, 0, 0, 0], &[0xFF; 40]] {
            assert_eq!(inflate(bad, 100), None);
        }
    }
}
