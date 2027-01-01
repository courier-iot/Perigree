// The second half of avr.rs: from the parts of a program to instructions.

/// A number at hand, without anything to work out.
#[derive(Clone, Copy)]
enum Quick {
    Number(i64),
    /// Where it is, how many bytes it has, and whether it can be below 0.
    At(Spot, usize, bool),
}

/// Whether values of a type count their uses. Bodies stay for good here.
fn uses(t: &Type) -> bool {
    counted(t) && !matches!(t, Type::Body(_))
}

impl Gen<'_> {
    // ---- the start, and routines ----

    fn start(&mut self) {
        let (begin, stray) = (self.label(), self.label());
        let used = |g: &Self, name: &str| g.names.get(name).is_some_and(|n| g.runs.contains(&Who::Own(*n)));
        let (sounds, servos) = (used(self, "pn_tone"), used(self, "pn_servo"));
        // Sensors and the display need some more of our own things.
        let more = self.runs.iter().any(|w| matches!(w, Who::Own(n) if self.own.fns[*n].name.starts_with("sn_") || self.own.fns[*n].name.starts_with("dp_")));
        let heap = GLOBALS + if more { 78 } else { 56 };
        for n in 0..17 {
            let to = match n {
                0 => begin,
                7 if sounds => self.piece_label("swing"),
                11 if servos => self.piece_label("pulses"),
                16 => self.piece_label("tick"),
                _ => stray,
            };
            self.out.push(Item::Far(to));
        }
        self.here(stray);
        self.op("reti", 0, 0);
        self.here(begin);
        self.op("cli", 0, 0);
        self.op("clr", 2, 0);
        for (place, value) in [(62, 0x08), (61, 0xFF)] {
            self.op("ldi", 26, value);
            self.op("out", 26, place);
        }
        // Our own things in memory begin as 0.
        self.op("ldi", 26, GLOBALS & 255);
        self.op("ldi", 27, GLOBALS >> 8);
        let again = self.label();
        self.here(again);
        self.op("st X+", 2, 0);
        self.op("cpi", 26, heap & 255);
        self.branch("brne", again);
        // The end of what is in use, the clock's timer, and the cable: 115200 signs a second.
        for (place, value) in [(GLOBALS + 4, heap & 255), (GLOBALS + 5, heap >> 8), (0x44, 3), (0x45, 3), (0x6E, 1), (0xC0, 2), (0xC5, 0), (0xC4, 16), (0xC1, 0x18)] {
            self.op("ldi", 18, value);
            self.op("sts", 18, place);
        }
        self.op("sei", 0, 0);
        let mission = self.who_label(Who::Mission);
        self.out.push(Item::Call(mission));
        let run = self.own("rt_run");
        let run = self.who_label(Who::Own(run));
        self.out.push(Item::Call(run));
        self.go("rest");
    }

    fn routine(&mut self, who: Who) {
        assert!(self.runs.contains(&who), "{} was left out when looking for sizes", self.of(who).name);
        self.enter(who);
        let r = self.of(who).clone();
        let own = self.in_own();
        // Variables are just above Y, and what the routine was given above those.
        let mut at = 1;
        self.places = vec![0; r.slots.len()];
        for n in r.params.len()..r.slots.len() {
            self.places[n] = at;
            at += self.slot_size(who, n, &r.slots[n].1) as i32;
        }
        let first_hidden = at;
        at += self.hidden_size(&r.code);
        self.size = at - 1;
        if self.size > 250 {
            return self.cannot("a function has more variables than an Uno has room for\n\nTry: make several functions of it");
        }
        let mut given = 0;
        let bare = r.slots.is_empty() && self.size == 0 && (own || !calls_any(&r.code));
        for n in (0..r.params.len()).rev() {
            self.places[n] = self.size + 5 + given;
            given += self.slot_size(who, n, &r.slots[n].1) as i32;
        }
        self.hidden = vec![(first_hidden, Type::Nothing)];
        self.exit = self.label();
        self.open.clear();
        self.stubs.clear();
        let l = self.who_label(who);
        self.here(l);
        if !bare {
            self.op("ldi", 26, self.size);
            self.call("enter");
        }
        self.code(&r.code);
        let exit = self.exit;
        self.here(exit);
        if !own {
            for (n, (_, t)) in r.slots.iter().enumerate() {
                if uses(t) {
                    self.load(Spot { own: false, at: self.places[n] }, 26, 2);
                    self.drop(t);
                }
            }
            for (at, t) in std::mem::take(&mut self.hidden) {
                if uses(&t) {
                    self.load(Spot { own: false, at }, 26, 2);
                    self.drop(&t);
                }
            }
        }
        if bare {
            self.op("ret", 0, 0);
        } else {
            self.op("ldi", 26, self.size);
            // Those who call functions of uno.peri take away what they gave.
            self.op("ldi", 27, if own { 0 } else { given });
            self.go("leave");
        }
        for (l, stub) in std::mem::take(&mut self.stubs) {
            self.here(l);
            let (message, pos) = match &stub {
                Stub::Problem(what, pos) => {
                    self.call("stop");
                    let what = self.text(what);
                    (Some(what), *pos)
                }
                Stub::Failed(pos) => {
                    self.call("stop");
                    (None, *pos)
                }
                Stub::Item(w, pos) => {
                    self.extend(*w, 8, false);
                    self.call("stopitem");
                    self.where_(*pos);
                    continue;
                }
            };
            match message {
                Some(what) => self.out.push(Item::Data(what)),
                None => self.out.push(Item::Word(0)),
            }
            self.where_(pos);
        }
    }

    fn where_(&mut self, pos: Pos) {
        self.out.push(Item::Word(pos.line as u16));
        self.out.push(Item::Word(pos.col as u16));
    }

    /// What loops need besides the variables that have names.
    fn hidden_size(&self, code: &Code) -> i32 {
        code.iter().map(|s| match s {
            St::ForRange(slot, _, last, code) => {
                let end = if matches!(last, Ex::Whole(_)) { 0 } else { self.slot_size(self.who, *slot, &Type::Whole) as i32 };
                end + self.hidden_size(code)
            }
            St::ForEach(_, _, code) => 4 + self.hidden_size(code),
            St::If(arms, last) => arms.iter().map(|a| self.hidden_size(&a.1)).sum::<i32>() + self.hidden_size(last),
            St::While(_, code) | St::Rescue(_, _, _, code) | St::Orbit(_, _, code) => self.hidden_size(code),
            _ => 0,
        }).sum()
    }

    /// Room for a variable without a name. The first in the list says where the next one goes.
    fn hide(&mut self, size: i32, t: Type) -> Spot {
        let at = self.hidden[0].0;
        self.hidden[0].0 += size;
        if uses(&t) {
            self.hidden.push((at, t));
        }
        Spot { own: false, at }
    }

    fn stub(&mut self, stub: Stub) -> Label {
        if let Some((l, _)) = self.stubs.iter().find(|s| s.1 == stub) {
            return *l;
        }
        let l = self.label();
        self.stubs.push((l, stub));
        l
    }

    /// Where to go if something is wrong: the words, then a line that begins with Try if there is more.
    fn problem(&mut self, what: &str, pos: Pos) -> Label {
        self.stub(Stub::Problem(what.into(), pos))
    }

    fn too_big(&mut self, pos: Pos) -> Label {
        self.problem("this whole number got too large to hold\nTry: use a real if you need bigger numbers", pos)
    }

    // ---- moving values ----

    /// From a place near Y or in the body to registers.
    fn load(&mut self, spot: Spot, reg: u8, n: usize) {
        self.reach(spot, reg, n, "ldd", "ld X+", "load8");
    }

    fn store(&mut self, spot: Spot, reg: u8, n: usize) {
        self.reach(spot, reg, n, "std", "st X+", "store8");
    }

    fn reach(&mut self, spot: Spot, reg: u8, n: usize, near: &str, far: &str, all: &str) {
        let last = spot.at + n as i32 - 1;
        if n < 8 && last <= 63 {
            if spot.own {
                self.op("movw", 30, SELF as i32);
            }
            for i in 0..n {
                self.op(near, reg + i as u8, spot.at + i as i32 + if spot.own { 0 } else { 64 });
            }
            return;
        }
        self.address(spot);
        self.through(reg, n, far, all);
    }

    /// X = the address of a place.
    fn address(&mut self, spot: Spot) {
        self.op("movw", 26, if spot.own { SELF } else { Y } as i32);
        self.move_x(spot.at);
    }

    fn move_x(&mut self, by: i32) {
        match by {
            0 => {}
            1..=63 => self.op("adiw", 26, by),
            _ => {
                self.op("subi", 26, -by & 255);
                self.op("sbci", 27, -by >> 8 & 255);
            }
        }
    }

    fn through(&mut self, reg: u8, n: usize, far: &str, all: &str) {
        if n == 8 && reg == 18 {
            return self.call(all);
        }
        for i in 0..n {
            self.op(far, reg + i as u8, 0);
        }
    }

    fn load_x(&mut self, n: usize) {
        self.through(18, n, "ld X+", "load8");
    }

    fn store_x(&mut self, n: usize) {
        self.through(18, n, "st X+", "store8");
    }

    fn push(&mut self, n: usize) {
        if n == 8 {
            return self.call("push8");
        }
        for i in (0..n).rev() {
            self.op("push", 18 + i as u8, 0);
        }
    }

    fn pop(&mut self, n: usize) {
        if n == 8 {
            return self.call("pop8");
        }
        for i in 0..n {
            self.op("pop", 18 + i as u8, 0);
        }
    }

    fn pop_x(&mut self) {
        self.op("pop", 26, 0);
        self.op("pop", 27, 0);
    }

    fn push_x(&mut self) {
        self.op("push", 27, 0);
        self.op("push", 26, 0);
    }

    /// Take values off the stack, leaving the one in the registers alone.
    fn discard(&mut self, n: usize) {
        if n <= 3 {
            for _ in 0..n {
                self.op("pop", 0, 0);
            }
        } else {
            self.op("ldi", 26, n as i32);
            self.call("unstack");
        }
    }

    /// The first value becomes the second one.
    fn to_second(&mut self, n: usize) {
        if n == 1 {
            return self.op("mov", 10, 18);
        }
        for i in (0..n as u8).step_by(2) {
            self.op("movw", 10 + i, 18 + i as i32);
        }
    }

    fn set(&mut self, n: i64, w: usize) {
        let all = n.to_le_bytes();
        let mut i = 0;
        while i < w {
            // Two that are there already are quicker to copy.
            if i % 2 == 0 && i + 1 < w {
                if let Some(j) = (0..i).step_by(2).find(|j| all[*j..*j + 2] == all[i..i + 2]) {
                    self.op("movw", 18 + i as u8, 18 + j as i32);
                    i += 2;
                    continue;
                }
            }
            self.op("ldi", 18 + i as u8, all[i] as i32);
            i += 1;
        }
    }

    /// Give a whole number more bytes.
    fn extend(&mut self, from: usize, to: usize, positive: bool) {
        if to <= from {
            return;
        }
        let first = 18 + from as u8;
        if positive {
            self.op("mov", first, 2);
        } else {
            self.op("mov", first, first as i32 - 1);
            self.op("add", first, first as i32);
            self.op("sbc", first, first as i32);
        }
        let mut i = from + 1;
        while i < to {
            if i % 2 == 0 && i + 1 < to && i - 2 >= from {
                self.op("movw", 18 + i as u8, 18 + i as i32 - 2);
                i += 2;
            } else {
                self.op("mov", 18 + i as u8, first as i32);
                i += 1;
            }
        }
    }

    fn data_address(&mut self, at: usize) {
        self.half(18, Half::DataLow(at));
        self.half(19, Half::DataHigh(at));
    }

    /// One less use of what X points at.
    fn drop(&mut self, t: &Type) {
        if !uses(t) {
            return;
        }
        let l = match self.drops.get(t) {
            Some(l) => *l,
            None => {
                let l = self.label();
                self.drops.insert(t.clone(), l);
                self.todo.push(Todo::Drop(t.clone(), l));
                l
            }
        };
        self.out.push(Item::Call(l));
    }

    // ---- whole numbers ----

    fn natural(&self, e: &Ex) -> usize {
        bytes(self.range(e))
    }

    fn quick(&self, e: &Ex) -> Option<Quick> {
        let below = |r: Range| r.is_some_and(|r| r.0 < 0);
        match e {
            Ex::Whole(n) => Some(Quick::Number(*n)),
            Ex::Local(n) if self.slots[*n] == Type::Whole => {
                let r = self.known.slots.get(&(self.who, *n)).copied().flatten();
                Some(Quick::At(Spot { own: false, at: self.places[*n] }, bytes(r), below(r)))
            }
            Ex::Field(n) if self.root_type(&Root::Field(*n)) == Type::Whole => {
                let b = self.body();
                let r = self.known.fields.get(&(b, *n)).copied().flatten();
                Some(Quick::At(Spot { own: true, at: self.field_at(b, *n) }, bytes(r), below(r)))
            }
            _ => None,
        }
    }

    /// Whether single bytes of it can be used directly.
    fn handy(&self, q: Quick, w: usize) -> bool {
        match q {
            Quick::Number(_) => true,
            Quick::At(spot, size, below) => spot.at + size as i32 <= 64 && (size >= w || !below),
        }
    }

    fn ready(&mut self, q: Quick) {
        if let Quick::At(Spot { own: true, .. }, ..) = q {
            self.op("movw", 30, SELF as i32);
        }
    }

    /// Get one byte of it into some register.
    fn byte_of(&mut self, q: Quick, i: usize) -> i32 {
        match q {
            Quick::Number(n) => match n.to_le_bytes()[i] {
                0 => 2,
                b => {
                    self.op("ldi", 26, b as i32);
                    26
                }
            },
            Quick::At(_, size, _) if i >= size => 2,
            Quick::At(spot, ..) => {
                self.op("ldd", 0, spot.at + i as i32 + if spot.own { 0 } else { 64 });
                0
            }
        }
    }

    /// Two whole numbers, in both places.
    fn pair(&mut self, a: &Ex, b: &Ex, w: usize) {
        if self.quick(a).is_some() {
            self.val(b, w);
            self.to_second(w);
            self.val(a, w);
        } else {
            self.val(a, w);
            self.push(w);
            self.val(b, w);
            self.to_second(w);
            self.pop(w);
        }
    }

    fn negate(&mut self, w: usize) {
        if w == 8 {
            return self.call("neg8");
        }
        for i in (1..w as u8).rev() {
            self.op("com", 18 + i, 0);
        }
        self.op("neg", 18, 0);
        for i in 1..w as u8 {
            self.op("sbci", 18 + i, 255);
        }
    }

    /// A whole number, with this many bytes.
    fn val(&mut self, e: &Ex, w: usize) {
        let r = self.range(e);
        let positive = r.is_none_or(|r| r.0 >= 0);
        let n = bytes(r);
        let least = w.min(n);
        match e {
            Ex::Whole(n) => return self.set(*n, w),
            Ex::Local(_) | Ex::Field(_) => {
                let Some(Quick::At(spot, size, _)) = self.quick(e) else { unreachable!("a whole number") };
                self.load(spot, 18, size.min(w));
                return self.extend(size.min(w), w, positive);
            }
            Ex::NegWhole(x, pos) => {
                if self.range(x).is_some_and(|r| r.0 == i64::MIN) && !self.in_own() {
                    self.val(x, 8);
                    self.negate(8);
                    let big = self.too_big(*pos);
                    self.branch("brvs", big);
                    return;
                }
                self.val(x, least);
                self.negate(least);
            }
            Ex::WholeOp(op, a, b, pos) => {
                let (ra, rb) = (self.range(a).unwrap_or((0, 0)), self.range(b).unwrap_or((0, 0)));
                let (exact, fits) = Self::exact(*op, ra, rb);
                let check = !fits && !self.in_own();
                match op {
                    BinOp::Add | BinOp::Sub => {
                        let w = if check { 8 } else { least };
                        self.add(*op == BinOp::Sub, a, b, w);
                        if check {
                            let big = self.too_big(*pos);
                            self.branch("brvs", big);
                        }
                    }
                    BinOp::Mul => {
                        let w = if check { 8 } else { least };
                        self.pair(a, b, w);
                        match w {
                            1 => {
                                self.op("mul", 18, 10);
                                self.op("mov", 18, 0);
                            }
                            2 => self.call("mul2"),
                            4 => self.call("mul4"),
                            _ if check => {
                                self.call("mulc8");
                                let big = self.too_big(*pos);
                                self.branch("brcs", big);
                            }
                            _ => self.call("mul8"),
                        }
                    }
                    _ => {
                        let by = bytes(Some(ra)).max(bytes(Some(rb))).max(bytes(exact)).max(2);
                        self.pair(a, b, by);
                        if rb.0 <= 0 && rb.1 >= 0 && !self.in_own() {
                            let zero = self.problem("you can't divide by zero", *pos);
                            if by == 8 {
                                self.call("anyb");
                            } else {
                                self.op("mov", 0, 10);
                                for i in 1..by {
                                    self.op("or", 0, 10 + i as i32);
                                }
                            }
                            self.branch("breq", zero);
                        }
                        self.call(match by {
                            2 => "div2",
                            4 => "div4",
                            _ => "div8",
                        });
                        if *op == BinOp::Mod {
                            match by {
                                8 => self.call("answer"),
                                _ => {
                                    self.op("movw", 18, 26);
                                    if by == 4 {
                                        self.op("movw", 20, 30);
                                    }
                                }
                            }
                        } else if by == 8 && check {
                            let big = self.too_big(*pos);
                            self.branch("brcs", big);
                        }
                        return self.extend(by, w, positive);
                    }
                }
            }
            Ex::Builtin(Builtin::AbsWhole, args, pos) => {
                let from = self.range(&args[0]);
                let by = bytes(from).max(n);
                self.val(&args[0], by);
                if from.is_some_and(|r| r.0 < 0) {
                    let done = self.label();
                    self.op("tst", 17 + by as u8, 0);
                    self.branch("brpl", done);
                    self.negate(by);
                    if from.is_some_and(|r| r.0 == i64::MIN) && !self.in_own() {
                        let big = self.too_big(*pos);
                        self.branch("brvs", big);
                    }
                    self.here(done);
                }
                return self.extend(by, w, true);
            }
            Ex::Builtin(b @ (Builtin::MinWhole | Builtin::MaxWhole), args, _) => {
                let by = self.natural(&args[0]).max(self.natural(&args[1]));
                self.pair(&args[0], &args[1], by);
                let keep = self.label();
                for i in 0..by {
                    self.op(if i == 0 { "cp" } else { "cpc" }, 18 + i as u8, 10 + i as i32);
                }
                self.branch(if *b == Builtin::MinWhole { "brlt" } else { "brge" }, keep);
                for i in (0..by).step_by(2) {
                    if by == 1 { self.op("mov", 18, 10) } else { self.op("movw", 18 + i as u8, 10 + i as i32) }
                }
                self.here(keep);
                return self.extend(by, w, positive);
            }
            Ex::Builtin(Builtin::Raw("raw_and"), args, _) => {
                self.val(&args[0], least);
                match self.quick(&args[1]) {
                    Some(Quick::Number(k)) => (0..least).for_each(|i| self.op("andi", 18 + i as u8, k.to_le_bytes()[i] as i32)),
                    _ => {
                        self.pair(&args[0], &args[1], least);
                        (0..least).for_each(|i| self.op("and", 18 + i as u8, 10 + i as i32));
                    }
                }
            }
            Ex::Builtin(Builtin::Raw("raw_shr"), args, _) => {
                let by = self.natural(&args[0]).max(if self.range(&args[0]).is_some_and(|r| r.0 < 0) { 8 } else { 1 });
                self.shift(&args[0], &args[1], by, false);
                return self.extend(by, w, positive);
            }
            Ex::Builtin(Builtin::Raw("raw_shl"), args, _) => self.shift(&args[0], &args[1], least, true),
            Ex::Else(x, other) => {
                let (failed, end) = (self.label(), self.label());
                let tell = std::mem::replace(&mut self.tell, false);
                self.attempt(x, failed);
                self.tell = tell;
                let r = self.range(x);
                self.extend(bytes(r), w, r.is_none_or(|r| r.0 >= 0));
                self.jump(end);
                self.here(failed);
                self.val(other, w);
                self.here(end);
                return;
            }
            e => {
                let made = self.ex_whole(e);
                return self.extend(made, w, positive);
            }
        }
        self.extend(least, w, positive);
    }

    fn add(&mut self, minus: bool, a: &Ex, b: &Ex, w: usize) {
        // With a number that is known, or one at hand, nothing has to wait.
        if !minus && matches!(a, Ex::Whole(_)) && !matches!(b, Ex::Whole(_)) {
            return self.add(false, b, a, w);
        }
        match self.quick(b).filter(|q| self.handy(*q, w)) {
            Some(Quick::Number(k)) => {
                self.val(a, w);
                let by = if minus { k } else { k.wrapping_neg() }.to_le_bytes();
                // Subtracting the opposite would tell wrongly whether it fits, for the smallest number
                // only, which can't be written in a program.
                for i in 0..w {
                    self.op(if i == 0 { "subi" } else { "sbci" }, 18 + i as u8, by[i] as i32);
                }
            }
            Some(q) => {
                self.val(a, w);
                self.ready(q);
                for i in 0..w {
                    let from = self.byte_of(q, i);
                    self.op(["add", "adc", "sub", "sbc"][minus as usize * 2 + (i > 0) as usize], 18 + i as u8, from);
                }
            }
            None => {
                self.pair(a, b, w);
                for i in 0..w {
                    self.op(["add", "adc", "sub", "sbc"][minus as usize * 2 + (i > 0) as usize], 18 + i as u8, 10 + i as i32);
                }
            }
        }
    }

    fn shift(&mut self, a: &Ex, by: &Ex, w: usize, up: bool) {
        let Ex::Whole(n) = by else {
            self.val(by, 1);
            self.op("push", 18, 0);
            self.val(a, w);
            self.extend(w, 8, true);
            self.op("pop", 10, 0);
            return self.call(if up { "up8" } else { "down8" });
        };
        self.val(a, w);
        let (whole, rest) = ((*n / 8) as usize, *n % 8);
        if whole > 0 {
            for i in 0..w {
                let to = if up { w - 1 - i } else { i };
                let from = if up { to.checked_sub(whole) } else { Some(to + whole).filter(|f| *f < w) };
                self.op("mov", 18 + to as u8, from.map_or(2, |f| 18 + f as i32));
            }
        }
        if w == 8 && rest > 0 {
            self.op("ldi", 26, rest as i32);
            self.op("mov", 10, 26);
            return self.call(if up { "up8" } else { "down8" });
        }
        for _ in 0..rest {
            for i in 0..w as u8 {
                if up {
                    self.op(if i == 0 { "add" } else { "adc" }, 18 + i, 18 + i as i32);
                } else {
                    self.op(if i == 0 { "lsr" } else { "ror" }, 17 + w as u8 - i, 0);
                }
            }
        }
    }

    /// Jump if a comparison of whole numbers turns out as wanted.
    fn jump_compare(&mut self, op: BinOp, a: &Ex, b: &Ex, to: Label, when: bool) {
        let mut op = if when { op } else { opposite(op) };
        let (mut a, mut b) = (a, b);
        if matches!(a, Ex::Whole(_)) && !matches!(b, Ex::Whole(_)) {
            (a, b) = (b, a);
            op = mirrored(op);
        }
        let w = self.natural(a).max(self.natural(b));
        let quick = self.quick(b).filter(|q| self.handy(*q, w));
        if let Some(q) = quick {
            self.val(a, w);
            return self.jump_quick(op, q, w, to);
        }
        self.pair(a, b, w);
        let turned = matches!(op, BinOp::Gt | BinOp::Le);
        for i in 0..w as u8 {
            let (x, y) = if turned { (10 + i, 18 + i) } else { (18 + i, 10 + i) };
            self.op(if i == 0 { "cp" } else { "cpc" }, x, y as i32);
        }
        self.branch(flag_for(op), to);
    }

    /// The same if the first number is there already, and the second one at hand.
    fn jump_quick(&mut self, mut op: BinOp, mut q: Quick, w: usize, to: Label) {
        if let Quick::Number(n) = q {
            // More than 5 is the same as at least 6, which needs less work.
            if matches!(op, BinOp::Gt | BinOp::Le) {
                if bytes(Some((n.saturating_add(1), n.saturating_add(1)))) <= w && n < i64::MAX {
                    q = Quick::Number(n + 1);
                    op = if op == BinOp::Gt { BinOp::Ge } else { BinOp::Lt };
                } else {
                    if op == BinOp::Le {
                        self.jump(to);
                    }
                    return;
                }
            }
        }
        self.ready(q);
        let turned = matches!(op, BinOp::Gt | BinOp::Le);
        for i in 0..w {
            if let (Quick::Number(n), 0) = (q, i) {
                if n as u8 != 0 {
                    self.op("cpi", 18, n as u8 as i32);
                    continue;
                }
            }
            let from = self.byte_of(q, i);
            let name = if i == 0 { "cp" } else { "cpc" };
            if turned {
                self.op(name, from as u8, 18 + i as i32);
            } else {
                self.op(name, 18 + i as u8, from);
            }
        }
        self.branch(flag_for(op), to);
    }

    // ---- conditions ----

    /// Jump if a condition is as wanted.
    fn cond(&mut self, e: &Ex, to: Label, when: bool) {
        match e {
            Ex::Truth(yes) => {
                if *yes == when {
                    self.jump(to);
                }
            }
            Ex::Not(x) => self.cond(x, to, !when),
            Ex::And(a, b) | Ex::Or(a, b) => {
                // Whether one of them alone decides it as wanted.
                if matches!(e, Ex::Or(..)) == when {
                    self.cond(a, to, when);
                    self.cond(b, to, when);
                } else {
                    let past = self.label();
                    self.cond(a, past, !when);
                    self.cond(b, to, when);
                    self.here(past);
                }
            }
            Ex::WholeCmp(op, a, b) => self.jump_compare(*op, a, b, to, when),
            Ex::RealCmp(op, a, b) => {
                self.real_pair(a, b);
                self.call("rcmp");
                // Now 0 is less, 1 the same, 2 more, and 3 can't be compared.
                self.op("subi", 26, 255);
                match op {
                    BinOp::Lt | BinOp::Eq | BinOp::Gt | BinOp::Ne => {
                        self.op("cpi", 26, match op { BinOp::Lt => 0, BinOp::Gt => 2, _ => 1 });
                        self.branch(if (*op != BinOp::Ne) == when { "breq" } else { "brne" }, to);
                    }
                    _ => {
                        if *op == BinOp::Ge {
                            self.op("dec", 26, 0);
                        }
                        self.op("cpi", 26, 2);
                        self.branch(if when { "brlo" } else { "brsh" }, to);
                    }
                }
            }
            e => {
                self.ex(e);
                self.op("tst", 18, 0);
                self.branch(if when { "brne" } else { "breq" }, to);
            }
        }
    }

    // ---- real numbers ----

    fn real_pair(&mut self, a: &Ex, b: &Ex) {
        if steady(a).is_some() || matches!(a, Ex::Local(_) | Ex::Field(_)) {
            self.ex(b);
            self.to_second(8);
            self.ex(a);
        } else {
            self.ex(a);
            self.push(8);
            self.ex(b);
            self.to_second(8);
            self.pop(8);
        }
    }

    // ---- values ----

    /// How many bytes a value has in the registers.
    fn made(&self, e: &Ex) -> usize {
        self.size_of(&self.type_of(e), self.range(e))
    }

    /// Whether something else keeps this, so that it needn't be dropped.
    fn borrowed(&self, e: &Ex) -> bool {
        match e {
            Ex::Text(_) | Ex::Local(_) | Ex::Field(_) => true,
            Ex::Member(x, _) => self.borrowed(x),
            Ex::Index(x, ..) => self.borrowed(x),
            _ => false,
        }
    }

    /// Something counted that needn't be ours: if it is borrowed, it isn't.
    fn look(&mut self, e: &Ex) {
        match e {
            Ex::Text(s) => {
                let at = self.text(s);
                self.data_address(at);
            }
            Ex::Local(_) | Ex::Field(_) => self.load_place(e, 2),
            Ex::Member(..) | Ex::Index(..) if self.borrowed(e) => self.part_of(e, false),
            _ => self.ex(e),
        }
    }

    fn load_place(&mut self, e: &Ex, size: usize) {
        let spot = match e {
            Ex::Local(n) => Spot { own: false, at: self.places[*n] },
            Ex::Field(n) => Spot { own: true, at: self.field_at(self.body(), *n) },
            _ => unreachable!("a variable"),
        };
        self.load(spot, 18, size);
    }

    /// Part of a list or shape.
    fn part_of(&mut self, e: &Ex, keep: bool) {
        let t = self.type_of(e);
        let (Ex::Member(x, _) | Ex::Index(x, ..)) = e else { unreachable!("has parts") };
        let whole = self.type_of(x);
        let mine = !self.borrowed(x);
        self.look(x);
        let size = match e {
            Ex::Member(_, n) => {
                let Type::Shape(id) = whole else { unreachable!("checked: a shape") };
                self.op("movw", 26, 18);
                if mine {
                    self.push_x();
                }
                self.move_x(self.part_at(id, *n));
                self.part_size(id, *n)
            }
            Ex::Index(_, i, pos) => {
                let size = self.item_size(&t);
                if mine {
                    self.push(2);
                }
                let w = self.position(i);
                let bad = self.stub(Stub::Item(w, *pos));
                self.item(size, w);
                self.branch("brcs", bad);
                size
            }
            _ => unreachable!(),
        };
        self.load_x(size);
        if uses(&t) && (mine || keep) {
            self.call("keep");
        }
        if mine {
            self.pop_x();
            self.drop(&whole);
        }
    }

    /// A list is in the first two registers. Put it in X and an item's number in the registers. Gives how
    /// many bytes that has.
    fn position(&mut self, i: &Ex) -> usize {
        let w = self.natural(i).max(2);
        match self.quick(i) {
            Some(q) if self.handy(q, w) && w < 8 => self.op("movw", 26, 18),
            _ => {
                self.push(2);
                self.val(i, w);
                self.pop_x();
                return w;
            }
        }
        self.val(i, w);
        w
    }

    /// X = the place of that item. With carry if there is none.
    fn item(&mut self, size: usize, w: usize) {
        if w == 4 {
            self.extend(4, 8, false);
        }
        self.op("ldi", 30, size as i32);
        self.call(if w == 2 { "item" } else { "item8" });
    }

    /// Any whole number that val() leaves to this. Gives how many bytes it has.
    fn ex_whole(&mut self, e: &Ex) -> usize {
        self.ex(e);
        match e {
            Ex::Index(..) => self.item_size(&Type::Whole),
            Ex::Member(x, n) => match self.type_of(x) {
                Type::Shape(id) => self.part_size(id, *n),
                _ => unreachable!("checked: a shape"),
            },
            _ => match self.lower(e) {
                Some((name, _)) => self.gives_size(Who::Own(self.own(name)), &Type::Whole),
                None => match e {
                    Ex::Call(f, ..) => self.gives_size(if self.in_own() { Who::Own(*f) } else { Who::Fn(*f) }, &Type::Whole),
                    Ex::Builtin(Builtin::Raw(name), ..) => match *name {
                        "raw_byte" | "raw_tenfold" | "raw_beam" | "raw_hear" | "raw_slot" | "raw_air" => 1,
                        "raw_two" | "raw_until" | "raw_letters" | "raw_addr" | "raw_here" | "raw_global" => 2,
                        "raw_four" => 4,
                        _ => 8,
                    },
                    Ex::Builtin(Builtin::Length, ..) => 2,
                    _ => 8,
                },
            },
        }
    }

    /// Any value: ours if it is counted.
    fn ex(&mut self, e: &Ex) {
        if let Some(n) = steady(e) {
            return self.set(n.to_bits() as i64, 8);
        }
        let t = self.type_of(e);
        match e {
            Ex::Whole(_) | Ex::NegWhole(..) | Ex::WholeOp(..) => {
                let w = self.natural(e);
                self.val(e, w);
            }
            Ex::Builtin(Builtin::AbsWhole | Builtin::MinWhole | Builtin::MaxWhole | Builtin::Raw("raw_and" | "raw_shl" | "raw_shr"), ..) => {
                let w = self.natural(e);
                self.val(e, w);
            }
            Ex::Truth(yes) => self.set(*yes as i64, 1),
            Ex::Text(_) => self.look(e),
            Ex::Local(_) | Ex::Field(_) => {
                self.load_place(e, self.made(e));
                if uses(&t) {
                    self.call("keep");
                }
            }
            Ex::Member(..) | Ex::Index(..) => self.part_of(e, true),
            Ex::SelfBody => self.op("movw", 18, SELF as i32),
            Ex::Not(_) | Ex::And(..) | Ex::Or(..) | Ex::WholeCmp(..) | Ex::RealCmp(..) => {
                let (no, end) = (self.label(), self.label());
                self.cond(e, no, false);
                self.op("ldi", 18, 1);
                self.jump(end);
                self.here(no);
                self.op("mov", 18, 2);
                self.here(end);
            }
            Ex::RealOp(o, a, b, pos) => {
                self.real_pair(a, b);
                if matches!(o, BinOp::Div | BinOp::Mod) && steady(b).is_none_or(|n| n == 0.0) {
                    let zero = self.problem("you can't divide by zero", *pos);
                    self.call("zerob");
                    self.branch("breq", zero);
                }
                self.call(op(*o));
            }
            Ex::NegReal(x) => {
                self.ex(x);
                self.op("subi", 25, 128);
            }
            Ex::Join(parts) => {
                self.keep_build();
                self.own_call("rt_fresh", &[]);
                for p in parts {
                    self.show(p);
                }
                self.own_call("rt_done", &[]);
                self.back_build();
            }
            Ex::List(item, all) => self.list(item, all),
            Ex::Shape(id, parts) => {
                let size: usize = (0..parts.len()).map(|n| self.part_size(*id, n)).sum::<usize>() + 1;
                self.own_call("rt_alloc", &[Ex::Whole(size as i64)]);
                self.push(2);
                self.op("movw", 26, 18);
                self.op("ldi", 18, 1);
                self.op("st X", 18, 0);
                for (n, e) in parts {
                    let size = self.part_size(*id, *n);
                    self.fill(e, size, self.part_at(*id, *n));
                }
                self.pop(2);
            }
            Ex::Launch(id, given) => {
                let body = self.p.bodies[*id].clone();
                let size = self.field_at(*id, body.fields.len());
                self.own_call("rt_body", &[Ex::Whole(size as i64)]);
                self.push(2);
                for (n, e) in given {
                    let size = self.field_size(*id, *n);
                    self.fill(e, size, self.field_at(*id, *n));
                }
                for (n, f) in body.fields.iter().enumerate() {
                    if !given.iter().any(|g| g.0 == n) {
                        let size = self.field_size(*id, n);
                        self.fill(&f.start, size, self.field_at(*id, n));
                    }
                }
                self.pop(2);
            }
            Ex::Else(x, other) => {
                if t == Type::Whole {
                    let w = self.natural(e);
                    return self.val(e, w);
                }
                let (failed, end) = (self.label(), self.label());
                let tell = std::mem::replace(&mut self.tell, false);
                self.attempt(x, failed);
                self.tell = tell;
                self.jump(end);
                self.here(failed);
                self.ex(other);
                self.here(end);
            }
            Ex::Same(yes, a, b) => self.same(*yes, a, b),
            Ex::Call(f, args, pos, risky) => {
                self.user_call(*f, args);
                if *risky {
                    let failed = self.stub(Stub::Failed(*pos));
                    self.jump_failed(failed);
                }
            }
            Ex::Dock(Dock::ScreenShow, args, _) => self.print(&args[0], true),
            Ex::Dock(Dock::ScreenWrite, args, _) => self.print(&args[0], false),
            Ex::Builtin(b, args, pos) => self.builtin(*b, args, *pos, e),
            Ex::Dock(d, args, pos) => match self.lower(e) {
                Some((name, args)) => {
                    self.own_call(name, &args);
                    if *d == Dock::DiceRoll || matches!(d, Dock::Phone(f, _) if GIVES_REASON.contains(f)) {
                        let failed = self.stub(Stub::Failed(*pos));
                        self.jump_failed(failed);
                    }
                }
                None => {
                    let what = if args.is_empty() { "" } else { " with files or a keyboard" };
                    self.cannot(&format!("an Uno can't do anything{what}\n\nTry: buttons and knobs on its pins"));
                }
            },
            Ex::Table(..) | Ex::Real(_) => {}
            Ex::Choose(..) | Ex::With(..) | Ex::Did(..) => unreachable!("not made for an Uno"),
        }
    }

    /// Work out part of something new whose place is on the stack, and put it there.
    fn fill(&mut self, e: &Ex, size: usize, at: i32) {
        self.give(e, size);
        self.pop_x();
        self.push_x();
        self.move_x(at);
        self.store_x(size);
    }

    /// A value of any type, with this many bytes if it is a whole number.
    fn give(&mut self, e: &Ex, size: usize) {
        if self.type_of(e) == Type::Whole { self.val(e, size) } else { self.ex(e) }
    }

    fn list(&mut self, item: &Type, all: &[Ex]) {
        let size = self.item_size(item);
        // Numbers that are known can stay in the flash until they are needed.
        let known: Option<Vec<i64>> = all.iter().map(|e| match e {
            Ex::Whole(n) => Some(*n),
            Ex::NegWhole(x, _) => match **x {
                Ex::Whole(n) => Some(-n),
                _ => None,
            },
            Ex::Truth(yes) => Some(*yes as i64),
            e => steady(e).map(|n| n.to_bits() as i64),
        }).collect();
        if let (Some(known), true) = (known, all.len() > 1) {
            let at = self.data.len();
            for n in known {
                self.data.extend(&n.to_le_bytes()[..size]);
            }
            self.data_address(at);
            self.push(2);
            self.set(all.len() as i64, 2);
            self.push(2);
            self.set((all.len() * size) as i64, 2);
            self.push(2);
            self.own_label("rt_list_of");
            return self.discard(6);
        }
        self.own_call("rt_list", &[Ex::Whole(all.len() as i64), Ex::Whole(size as i64)]);
        if all.is_empty() {
            return;
        }
        self.push(2);
        for (n, e) in all.iter().enumerate() {
            self.fill(e, size, ITEMS + (n * size) as i32);
        }
        self.pop(2);
    }

    fn own_label(&mut self, name: &str) {
        let n = self.own(name);
        let l = self.who_label(Who::Own(n));
        self.out.push(Item::Call(l));
    }

    /// Call a function of uno.peri. It only looks at what it gets, so what is ours has to be dropped after.
    fn own_call(&mut self, name: &str, args: &[Ex]) {
        let Some(n) = self.names.get(name).copied() else { return self.cannot(&no_action(name)) };
        let who = Who::Own(n);
        let ours: Vec<bool> = args.iter().map(|a| uses(&self.type_of(a)) && !self.borrowed(a)).collect();
        for (a, ours) in args.iter().zip(&ours) {
            if *ours {
                self.ex(a);
                self.push(2);
            }
        }
        let mut deep = 0;
        let mut waiting = ours.iter().filter(|o| **o).count();
        for (i, a) in args.iter().enumerate() {
            let t = self.of(who).params[i].clone();
            let size = self.slot_size(who, i, &t);
            if ours[i] {
                waiting -= 1;
                self.op("in", 30, 61);
                self.op("in", 31, 62);
                for b in 0..2 {
                    self.op("ldd", 18 + b, (deep + waiting * 2 + 1) as i32 + b as i32);
                }
            } else if counted(&self.type_of(a)) {
                self.look(a);
            } else {
                self.give(a, size);
            }
            self.push(size);
            deep += size;
        }
        self.own_label(name);
        self.discard(deep);
        for (a, ours) in args.iter().zip(&ours).rev() {
            if *ours {
                self.pop_x();
                let t = self.type_of(a);
                self.drop(&t);
            }
        }
    }

    fn user_call(&mut self, f: usize, args: &[Ex]) {
        let who = if self.in_own() { Who::Own(f) } else { Who::Fn(f) };
        if self.in_own() {
            let name = self.own.fns[f].name.clone();
            return self.own_call(&name, args);
        }
        for (i, a) in args.iter().enumerate() {
            let t = self.of(who).params[i].clone();
            let size = self.slot_size(who, i, &t);
            self.give(a, size);
            self.push(size);
        }
        let l = self.who_label(who);
        self.out.push(Item::Call(l));
    }

    /// Jump if the function that just ended has failed.
    fn jump_failed(&mut self, to: Label) {
        // Texts are never in the first 256 bytes, so one byte tells.
        self.op("lds", 26, FAILED + 1);
        self.op("tst", 26, 0);
        self.branch("brne", to);
    }

    fn same(&mut self, yes: bool, a: &Ex, b: &Ex) {
        let t = self.type_of(a);
        match t {
            Type::Text => self.own_call("rt_text_same", &[a.clone(), b.clone()]),
            Type::List(_) | Type::Shape(_) => {
                self.ex(a);
                self.push(2);
                self.ex(b);
                self.push(2);
                let kind = self.kind(&t, 2);
                self.data_address(kind);
                self.push(2);
                self.own_label("rt_same");
                self.discard(2);
                for _ in 0..2 {
                    self.pop_x();
                    self.drop(&t);
                }
            }
            _ => {
                let size = sent_size(&t);
                self.ex(a);
                self.push(size);
                self.ex(b);
                self.to_second(size);
                self.pop(size);
                let done = self.label();
                for i in 0..size {
                    self.op(if i == 0 { "cp" } else { "cpc" }, 18 + i as u8, 10 + i as i32);
                }
                self.op("ldi", 18, 1);
                self.branch("breq", done);
                self.op("ldi", 18, 0);
                self.here(done);
            }
        }
        if !yes {
            self.op("ldi", 26, 1);
            self.op("eor", 18, 26);
        }
    }

    fn builtin(&mut self, b: Builtin, args: &[Ex], pos: Pos, e: &Ex) {
        match b {
            Builtin::Raw(name) => self.raw(name, args),
            Builtin::Length if self.type_of(&args[0]) != Type::Text => {
                let t = self.type_of(&args[0]);
                let mine = !self.borrowed(&args[0]);
                self.look(&args[0]);
                self.op("movw", 26, 18);
                if mine {
                    self.push_x();
                }
                self.op("adiw", 26, 1);
                self.load_x(2);
                if mine {
                    self.pop_x();
                    self.drop(&t);
                }
            }
            Builtin::WholeToReal => {
                self.val(&args[0], 8);
                self.call("fromwhole");
            }
            Builtin::AbsReal => {
                self.ex(&args[0]);
                self.op("andi", 25, 127);
            }
            Builtin::RealToWhole | Builtin::Round => {
                self.ex(&args[0]);
                let big = self.too_big(pos);
                self.call("fits");
                self.branch("brcs", big);
                if b == Builtin::RealToWhole {
                    return self.call("towhole");
                }
                self.push(8);
                self.own_label("rt_round");
                self.discard(8);
            }
            Builtin::Sqrt => {
                self.ex(&args[0]);
                let negative = self.problem("a negative number has no square root", pos);
                let fine = self.label();
                self.op("tst", 25, 0);
                self.branch("brpl", fine);
                self.to_second(8);
                self.call("zerob");
                self.branch("brne", negative);
                self.here(fine);
                self.push(8);
                self.own_label("rt_square_root");
                self.discard(8);
            }
            Builtin::Split => {
                self.own_call("rt_split", args);
                if !matches!(&args[1], Ex::Text(t) if !t.is_empty()) {
                    let empty = self.problem("split needs something to split on\nTry: to get single letters, use letters(...)", pos);
                    self.op("tst", 19, 0);
                    self.branch("breq", empty);
                }
            }
            Builtin::Has => {
                let list = self.type_of(&args[0]);
                let Type::List(item) = &list else { return };
                let size = self.item_size(item);
                self.ex(&args[1]);
                if **item == Type::Whole {
                    // It may be larger than any in the list.
                    let r = self.range(&args[1]);
                    if bytes(r) > size {
                        self.val(&args[1], 8);
                        self.push(8);
                        self.call("here");
                        self.push(2);
                        self.ex(&args[0]);
                        self.push(2);
                        let kind = self.kind(item, size);
                        self.data_address(kind);
                        self.push(2);
                        self.own_label("rt_has_wide");
                        self.discard(2);
                        self.pop_x();
                        self.drop(&list);
                        return self.discard(10);
                    }
                    self.val(&args[1], size);
                }
                self.push(size);
                self.call("here");
                self.push(2);
                self.ex(&args[0]);
                self.push(2);
                let kind = self.kind(item, size);
                self.data_address(kind);
                self.push(2);
                self.own_label("rt_has");
                self.discard(2);
                self.pop_x();
                self.drop(&list);
                self.discard(2);
                if uses(item) {
                    self.pop_x();
                    let item = (**item).clone();
                    self.drop(&item);
                } else {
                    self.discard(size);
                }
            }
            Builtin::TextToWhole | Builtin::TextToReal => {
                let bad = self.stub(Stub::Failed(pos));
                let tell = std::mem::replace(&mut self.tell, true);
                self.attempt(e, bad);
                self.tell = tell;
            }
            _ => {
                let (name, args) = self.lower(e).expect("a function of uno.peri");
                self.own_call(name, &args);
            }
        }
    }

    /// What only uno.peri can do.
    fn raw(&mut self, name: &str, args: &[Ex]) {
        let place = |g: &Self, e: &Ex| g.range(e).filter(|r| r.0 == r.1).map(|r| r.0 as i32);
        let to_x = |g: &mut Self, e: &Ex| {
            g.val(e, 2);
            g.op("movw", 26, 18);
        };
        match name {
            "raw_global" => {
                let r = self.range(&Ex::Builtin(Builtin::Raw("raw_global"), args.to_vec(), Pos::default())).unwrap();
                self.set(r.0, 2);
            }
            "raw_addr" => self.look(&args[0]),
            "raw_byte" | "raw_two" => match place(self, &args[0]) {
                Some(at) => (0..if name == "raw_byte" { 1 } else { 2 }).for_each(|i| self.op("lds", 18 + i as u8, at + i)),
                None => {
                    to_x(self, &args[0]);
                    self.call(if name == "raw_byte" { "byte" } else { "two" });
                }
            },
            "raw_four" | "raw_load" => {
                to_x(self, &args[0]);
                self.load_x(if name == "raw_four" { 4 } else { 8 });
            }
            "raw_set_byte" | "raw_set_two" | "raw_store" => {
                let w = match name {
                    "raw_set_byte" => 1,
                    "raw_set_two" => 2,
                    _ => 8,
                };
                if let (Some(at), true) = (place(self, &args[0]), w < 8) {
                    self.val(&args[1], w);
                    return (0..w).rev().for_each(|i| self.op("sts", 18 + i as u8, at + i as i32));
                }
                match self.quick(&args[0]) {
                    Some(Quick::At(spot, size, _)) if spot.at < 60 && size >= 2 => {
                        self.val(&args[1], w);
                        self.load(spot, 26, 2);
                    }
                    _ => {
                        self.val(&args[0], 2);
                        self.push(2);
                        self.val(&args[1], w);
                        self.pop_x();
                    }
                }
                self.store_x(w);
            }
            "raw_xor" => {
                self.pair(&args[0], &args[1], 8);
                (0..8).for_each(|i| self.op("eor", 18 + i, 10 + i as i32));
            }
            "raw_bits" => self.ex(&args[0]),
            "raw_real" => self.val(&args[0], 8),
            "raw_trunc" => {
                self.ex(&args[0]);
                self.call("towhole");
            }
            "raw_here" => self.call("here"),
            "raw_steps" => self.call("steps"),
            "raw_quiet" => self.op(if matches!(args[0], Ex::Truth(true)) { "cli" } else { "sei" }, 0, 0),
            "raw_digits" => {
                self.val(&args[0], 8);
                self.call("digits");
            }
            "raw_drop" | "raw_tenfold" => {
                self.val(&args[0], 2);
                self.push(2);
                self.val(&args[1], 2);
                if name == "raw_drop" {
                    self.op("movw", 30, 18);
                }
                self.pop_x();
                self.call(if name == "raw_drop" { "drop" } else { "tenfold" });
            }
            "raw_copy" | "raw_run" => {
                for a in args {
                    self.val(a, 2);
                    self.push(2);
                }
                self.call(if name == "raw_run" { "run" } else { "copy" });
            }
            "raw_rest" => self.go("rest"),
            "raw_beam" | "raw_hear" | "raw_slot" => {
                self.val(&args[0], 1);
                self.call(&name[4..]);
            }
            "raw_air" => {
                to_x(self, &args[0]);
                self.call("air");
            }
            "raw_until" => {
                self.val(&args[0], 2);
                self.push(2);
                self.val(&args[1], 1);
                self.pop_x();
                self.call("until");
            }
            "raw_paint" | "raw_wipe" => {
                self.val(&args[0], 2);
                self.push(2);
                self.val(&args[1], 1);
                self.pop_x();
                self.call(&name[4..]);
            }
            "raw_letters" => {
                let at = self.letters(matches!(args[0], Ex::Whole(1)));
                self.data_address(at);
            }
            _ => unreachable!("uno.peri uses {name}"),
        }
    }

    // ---- showing ----

    /// What is being put together waits on the stack while something else is.
    fn keep_build(&mut self) {
        self.op("lds", 26, BUILD);
        self.op("lds", 27, BUILD + 1);
        self.push_x();
    }

    fn back_build(&mut self) {
        self.pop_x();
        self.op("sts", 27, BUILD + 1);
        self.op("sts", 26, BUILD);
    }

    fn show(&mut self, e: &Ex) {
        if let Ex::Join(parts) = e {
            return parts.iter().for_each(|p| self.show(p));
        }
        let t = self.type_of(e);
        match t {
            Type::Whole => self.own_call("rt_put_whole", &[e.clone()]),
            Type::Real => self.own_call("rt_put_real", &[e.clone()]),
            Type::Truth => self.own_call("rt_put_truth", &[e.clone()]),
            Type::Text => self.own_call("rt_put", &[e.clone()]),
            _ => {
                self.ex(e);
                self.push(2);
                self.inside(&t);
                self.pop_x();
                self.drop(&t);
            }
        }
    }

    /// Show a list, shape or body that is in the registers.
    fn inside(&mut self, t: &Type) {
        self.push(2);
        let kind = self.kind(t, 2);
        self.data_address(kind);
        self.push(2);
        self.own_label("rt_put_inside");
        self.discard(4);
    }

    /// Show something on the screen, which is at the other end of the cable. Nothing has to be put
    /// together for that, unless working it out could show something else first.
    fn print(&mut self, e: &Ex, line: bool) {
        self.keep_build();
        let stream = |g: &mut Self| {
            g.op("ldi", 26, 255);
            g.op("sts", 26, BUILD);
            g.op("sts", 26, BUILD + 1);
        };
        if self.calm(e) {
            stream(self);
            self.show(e);
        } else {
            let t = self.type_of(e);
            self.ex(e);
            if t == Type::Whole {
                let w = self.ex_bytes(e);
                let who = Who::Own(self.own("rt_put_whole"));
                let size = self.slot_size(who, 0, &Type::Whole);
                self.extend(w, size, self.range(e).is_none_or(|r| r.0 >= 0));
                self.push(size);
                stream(self);
                self.own_label("rt_put_whole");
                self.discard(size);
            } else {
                let size = sent_size(&t);
                self.push(size);
                stream(self);
                match t {
                    Type::Real => self.own_label("rt_put_real"),
                    Type::Truth => self.own_label("rt_put_truth"),
                    Type::Text => self.own_label("rt_put"),
                    _ => self.inside(&t),
                }
                if uses(&t) {
                    self.pop_x();
                    self.drop(&t);
                } else {
                    self.discard(size);
                }
            }
        }
        if line {
            self.own_call("rt_put_byte", &[Ex::Whole(10)]);
        }
        self.back_build();
    }

    /// How many bytes ex() makes of a whole number.
    fn ex_bytes(&self, e: &Ex) -> usize {
        match e {
            Ex::Index(..) => self.item_size(&Type::Whole),
            Ex::Member(x, n) => match self.type_of(x) {
                Type::Shape(id) => self.part_size(id, *n),
                _ => 8,
            },
            _ => self.made(e),
        }
    }

    // ---- things that can fail ----

    /// Work out something that can fail. If it does, jump away, with the reason kept if someone wants it.
    fn attempt(&mut self, e: &Ex, failed: Label) {
        let (bad, end) = (self.label(), self.label());
        match e {
            Ex::Index(x, i, _) => {
                let list = self.type_of(x);
                let Type::List(item) = &list else { return };
                let size = self.item_size(item);
                let mine = x.can_fail() || !self.borrowed(x);
                if x.can_fail() {
                    self.attempt(x, failed);
                } else {
                    self.look(x);
                }
                if mine {
                    self.push(2);
                }
                let w = self.position(i);
                self.item(size, w);
                self.branch("brcs", bad);
                self.load_x(size);
                if uses(item) {
                    self.call("keep");
                }
                if mine {
                    self.pop_x();
                    self.drop(&list);
                }
                self.jump(end);
                self.here(bad);
                if self.tell {
                    self.push_x();
                    self.extend(w, 8, false);
                    self.pop_x();
                    self.push(8);
                    self.push_x();
                    self.own_label("rt_say_item");
                    self.discard(10);
                }
                if mine {
                    self.pop_x();
                    self.drop(&list);
                }
            }
            Ex::Member(x, n) => {
                let whole = self.type_of(x);
                let Type::Shape(id) = whole else { return };
                self.attempt(x, failed);
                self.op("movw", 26, 18);
                self.push_x();
                self.move_x(self.part_at(id, *n));
                self.load_x(self.part_size(id, *n));
                if uses(&self.type_of(e)) {
                    self.call("keep");
                }
                self.pop_x();
                return self.drop(&whole);
            }
            Ex::Call(f, args, ..) => {
                self.user_call(*f, args);
                self.jump_failed(bad);
                self.jump(end);
                self.here(bad);
                if !self.tell {
                    self.take_failed(26);
                    self.drop(&Type::Text);
                }
            }
            Ex::Builtin(b @ (Builtin::TextToWhole | Builtin::TextToReal), args, _) => {
                let read = if *b == Builtin::TextToWhole { "rt_read_whole" } else { "rt_read_real" };
                self.ex(&args[0]);
                self.push(2);
                self.own_label(read);
                self.op("tst", 18, 0);
                self.branch("breq", bad);
                self.pop_x();
                self.drop(&Type::Text);
                self.op("ldi", 26, READ & 255);
                self.op("ldi", 27, READ >> 8);
                self.load_x(8);
                self.jump(end);
                self.here(bad);
                if self.tell {
                    // The text is still on the stack, as the first of two.
                    self.set((*b == Builtin::TextToWhole) as i64, 2);
                    self.push(2);
                    self.own_label("rt_say_read");
                    self.discard(2);
                }
                self.pop_x();
                self.drop(&Type::Text);
            }
            Ex::Dock(Dock::Phone(..), ..) => {
                let (name, args) = self.lower(e).expect("an action");
                self.own_call(name, &args);
                self.jump_failed(bad);
                self.jump(end);
                self.here(bad);
                if !self.tell {
                    self.take_failed(26);
                    self.drop(&Type::Text);
                }
            }
            _ => return self.cannot("an Uno has no files and no keyboard\n\nTry: buttons and knobs on its pins"),
        }
        self.jump(failed);
        self.here(end);
    }

    /// Why something failed goes to these registers, and is forgotten.
    fn take_failed(&mut self, reg: u8) {
        self.op("lds", reg, FAILED);
        self.op("lds", reg + 1, FAILED + 1);
        self.op("sts", 2, FAILED);
        self.op("sts", 2, FAILED + 1);
    }

    // ---- steps ----

    fn code(&mut self, code: &Code) {
        for s in code {
            self.st(s);
        }
    }

    /// The value in the registers goes to a variable, and what was there is dropped.
    fn replace(&mut self, spot: Spot, t: &Type, size: usize) {
        if !uses(t) {
            return self.store(spot, 18, size);
        }
        if spot.at + 1 <= 63 {
            self.load(spot, 26, 2);
            self.store(spot, 18, 2);
        } else {
            self.address(spot);
            self.swap_x();
        }
        self.drop(t);
    }

    /// Put the first two registers at X, and what was there in X.
    fn swap_x(&mut self) {
        self.op("ld X", 30, 0);
        self.op("st X+", 18, 0);
        self.op("ld X", 31, 0);
        self.op("st X", 19, 0);
        self.op("movw", 26, 30);
    }

    fn slot(&self, n: usize) -> (Spot, Type, usize) {
        let t = self.slots[n].clone();
        let size = self.slot_size(self.who, n, &t);
        (Spot { own: false, at: self.places[n] }, t, size)
    }

    fn root(&self, r: &Root) -> (Spot, Type, usize) {
        match r {
            Root::Local(n) => self.slot(*n),
            Root::Field(n) => {
                let b = self.body();
                (Spot { own: true, at: self.field_at(b, *n) }, self.root_type(r), self.field_size(b, *n))
            }
        }
    }

    /// X = the address of a place, after so many of its steps. Whatever is on the way gets its own
    /// copy if something else uses it too. Gives the type that is there, and its size.
    fn find(&mut self, p: &Place, steps: usize) -> (Type, usize) {
        let (spot, mut t, mut size) = self.root(&p.root);
        self.address(spot);
        for s in &p.path[..steps] {
            self.push_x();
            let kind = self.kind(&t, 2);
            self.data_address(kind);
            self.push(2);
            self.own_label("rt_ours");
            self.discard(4);
            match (s, &t) {
                (Step::Member(i), Type::Shape(id)) => {
                    let id = *id;
                    self.op("movw", 26, 18);
                    self.move_x(self.part_at(id, *i));
                    size = self.part_size(id, *i);
                    t = self.p.shapes[id].fields[*i].1.clone();
                }
                (Step::Index(i, pos), Type::List(item)) => {
                    let item = (**item).clone();
                    size = self.item_size(&item);
                    let w = self.position(i);
                    let bad = self.stub(Stub::Item(w, *pos));
                    self.item(size, w);
                    self.branch("brcs", bad);
                    t = item;
                }
                _ => return (t, size),
            }
        }
        (t, size)
    }

    fn st(&mut self, s: &St) {
        match s {
            St::Trial(_) | St::Line(_) => unreachable!("not made for an Uno"),
            St::Create(n, e) => {
                let (spot, t, size) = self.slot(*n);
                self.give(e, size);
                self.replace(spot, &t, size);
            }
            St::Set(p, e) if p.path.is_empty() => {
                let (spot, t, size) = self.root(&p.root);
                self.give(e, size);
                self.replace(spot, &t, size);
            }
            St::Set(p, e) => {
                let size = match self.into_place(p) {
                    Into_::Part(id, n) => self.part_size(id, n),
                    _ => self.item_size(&self.type_of(e)),
                };
                self.give(e, size);
                self.push(size);
                let (t, _) = self.find(p, p.path.len());
                self.pop(size);
                if uses(&t) {
                    self.swap_x();
                    self.drop(&t);
                } else {
                    self.store_x(size);
                }
            }
            St::Add(p, e) => {
                let size = self.item_size(&self.type_of(e));
                self.give(e, size);
                self.push(size);
                let (t, _) = self.find(p, p.path.len());
                self.push_x();
                let kind = self.kind(&t, 2);
                self.data_address(kind);
                self.push(2);
                self.own_label("rt_add");
                self.discard(4);
                self.op("movw", 26, 18);
                self.pop(size);
                self.store_x(size);
            }
            St::Remove(p) => {
                let Some(Step::Index(i, pos)) = p.path.last() else { return };
                let (t, _) = self.find(p, p.path.len() - 1);
                self.push_x();
                let w = self.natural(i).max(2);
                self.val(i, w);
                if w > 2 {
                    self.extend(w, 8, false);
                    self.call("clip");
                }
                self.push(2);
                let kind = self.kind(&t, 2);
                self.data_address(kind);
                self.push(2);
                self.own_label("rt_cut");
                self.discard(6);
                let fine = self.label();
                self.op("tst", 18, 0);
                self.branch("brne", fine);
                // There is none, so say which one and how many there are.
                self.find(p, p.path.len() - 1);
                self.load_x(2);
                let w = self.position(i);
                let bad = self.stub(Stub::Item(w, *pos));
                self.jump(bad);
                self.here(fine);
            }
            St::Rescue(slot, e, problem, code) => {
                let (failed, end) = (self.label(), self.label());
                let tell = std::mem::replace(&mut self.tell, problem.is_some());
                self.attempt(e, failed);
                self.tell = tell;
                let t = self.type_of(e);
                match slot {
                    Some(n) => {
                        let (spot, t, size) = self.slot(*n);
                        if t == Type::Whole {
                            let from = self.attempted(e);
                            self.extend(from, size, self.range(e).is_none_or(|r| r.0 >= 0));
                        }
                        self.replace(spot, &t, size);
                    }
                    None if uses(&t) => {
                        self.op("movw", 26, 18);
                        self.drop(&t);
                    }
                    None => {}
                }
                self.jump(end);
                self.here(failed);
                if let Some(n) = problem {
                    self.take_failed(18);
                    let (spot, t, size) = self.slot(*n);
                    self.replace(spot, &t, size);
                }
                self.code(code);
                self.here(end);
            }
            St::If(arms, last) => {
                let end = self.label();
                for (n, (c, code)) in arms.iter().enumerate() {
                    let next = self.label();
                    self.cond(c, next, false);
                    self.code(code);
                    if n + 1 < arms.len() || !last.is_empty() {
                        self.jump(end);
                    }
                    self.here(next);
                }
                self.code(last);
                self.here(end);
            }
            St::While(c, code) => {
                let (again, top, out) = (self.label(), self.label(), self.label());
                if !matches!(c, Ex::Truth(true)) {
                    self.jump(again);
                }
                self.here(top);
                self.open.push((again, out));
                self.code(code);
                self.open.pop();
                self.here(again);
                self.cond(c, top, true);
                self.here(out);
            }
            St::ForRange(slot, first, last, code) => {
                let (spot, _, size) = self.slot(*slot);
                self.val(first, size);
                self.store(spot, 18, size);
                let end = match last {
                    Ex::Whole(n) => Quick::Number(*n),
                    last => {
                        let hidden = self.hide(size as i32, Type::Whole);
                        self.val(last, size);
                        self.store(hidden, 18, size);
                        Quick::At(hidden, size, true)
                    }
                };
                let (top, again, out) = (self.label(), self.label(), self.label());
                let compare = |g: &mut Self, op: BinOp| {
                    g.load(spot, 18, size);
                    if g.handy(end, size) {
                        return g.jump_quick(op, end, size, out);
                    }
                    // Too far away to use directly.
                    let Quick::At(far, ..) = end else { unreachable!() };
                    g.push(size);
                    g.load(far, 18, size);
                    g.to_second(size);
                    g.pop(size);
                    for i in 0..size as u8 {
                        let (x, y) = if op == BinOp::Gt { (10 + i, 18 + i) } else { (18 + i, 10 + i) };
                        g.op(if i == 0 { "cp" } else { "cpc" }, x, y as i32);
                    }
                    g.branch(flag_for(op), out);
                };
                let sure = matches!((self.range(first), self.range(last)), (Some(a), Some(b)) if a.1 <= b.0);
                if !sure {
                    compare(self, BinOp::Gt);
                }
                self.here(top);
                self.open.push((again, out));
                self.code(code);
                self.open.pop();
                self.here(again);
                // Looking before adding, so that it always fits.
                compare(self, BinOp::Ge);
                for i in 0..size as u8 {
                    self.op(if i == 0 { "subi" } else { "sbci" }, 18 + i, 255);
                }
                self.store(spot, 18, size);
                self.jump(top);
                self.here(out);
            }
            St::ForEach(slot, e, code) => {
                let list = self.type_of(e);
                let Type::List(item) = &list else { return };
                let size = self.item_size(item);
                self.ex(e);
                let keep = self.hide(2, list.clone());
                let count = self.hide(2, Type::Whole);
                self.replace(keep, &list, 2);
                self.op("ldi", 18, 0);
                self.op("ldi", 19, 0);
                self.store(count, 18, 2);
                let (again, out) = (self.label(), self.label());
                self.here(again);
                self.load(count, 18, 2);
                self.load(keep, 26, 2);
                self.item(size, 2);
                self.branch("brcs", out);
                self.op("subi", 18, 255);
                self.op("sbci", 19, 255);
                self.push_x();
                self.store(count, 18, 2);
                self.pop_x();
                self.load_x(size);
                if uses(item) {
                    self.call("keep");
                }
                let (spot, t, wide) = self.slot(*slot);
                if t == Type::Whole {
                    self.extend(size, wide, self.known.items.is_none_or(|r| r.0 >= 0));
                }
                self.replace(spot, &t, wide);
                self.open.push((again, out));
                self.code(code);
                self.open.pop();
                self.jump(again);
                self.here(out);
                // The list isn't needed any more.
                self.op("ldi", 18, 0);
                self.op("ldi", 19, 0);
                self.replace(keep, &list, 2);
            }
            St::Orbit(..) | St::Crew(_) => {}
            St::Return(e) => {
                if let Some(e) = e {
                    let t = self.type_of(e);
                    let size = self.gives_size(self.who, &t);
                    self.give(e, size);
                }
                let exit = self.exit;
                self.jump(exit);
            }
            St::Fail(e, pos, in_function) => {
                self.ex(e);
                self.op("sts", 18, FAILED);
                self.op("sts", 19, FAILED + 1);
                let to = if *in_function { self.exit } else { self.stub(Stub::Failed(*pos)) };
                self.jump(to);
            }
            St::Stop => {
                let to = self.open.last().unwrap().1;
                self.jump(to);
            }
            St::Skip => {
                let to = self.open.last().unwrap().0;
                self.jump(to);
            }
            St::Link(from, signal, to, _) => {
                self.ex(from);
                self.op("subi", 18, -(2 + *signal as i32 * 2) & 255);
                self.op("sbci", 19, 255);
                self.push(2);
                match to {
                    Target::Handler(e, h) => {
                        let Type::Body(b) = self.type_of(e) else { return };
                        self.code_address(b, *h);
                        self.push(2);
                        self.ex(e);
                    }
                    Target::Screen(d) => {
                        self.set(if *d == Dock::ScreenShow { 1 } else { 2 }, 2);
                        self.push(2);
                    }
                }
                self.push(2);
                self.own_label("rt_link");
                self.discard(6);
            }
            St::LinkDock(signal, to, h, _) => {
                let Some(at) = link_place(*signal) else { return };
                self.set(at as i64, 2);
                self.push(2);
                let Type::Body(b) = self.type_of(to) else { return };
                self.code_address(b, *h);
                self.push(2);
                self.ex(to);
                self.push(2);
                self.own_label("rt_link");
                self.discard(6);
            }
            St::Send(to, h, args, _) => {
                let Type::Body(b) = self.type_of(to) else { return };
                let size = self.push_message(args);
                self.call("here");
                self.push(2);
                self.code_address(b, *h);
                self.push(2);
                self.ex(to);
                self.push(2);
                self.set(size as i64, 2);
                self.push(2);
                self.own_label("rt_send");
                self.discard(8 + size);
            }
            St::Emit(signal, args) => {
                let types: Vec<Type> = args.iter().map(|a| self.type_of(a)).collect();
                let size = self.push_message(args);
                self.call("here");
                self.push(2);
                self.load(Spot { own: true, at: 2 + *signal as i32 * 2 }, 18, 2);
                self.push(2);
                self.set(size as i64, 2);
                self.push(2);
                let kind = self.message_kind(&types);
                self.data_address(kind);
                self.push(2);
                self.own_label("rt_emit");
                self.discard(8 + size);
            }
            St::Do(e) if self.idle(e) => {}
            St::Do(e) => {
                let t = self.type_of(e);
                self.ex(e);
                if uses(&t) {
                    self.op("movw", 26, 18);
                    self.drop(&t);
                }
            }
        }
    }

    /// How many bytes a whole number has after attempt().
    fn attempted(&self, e: &Ex) -> usize {
        match e {
            Ex::Builtin(..) => 8,
            Ex::Call(f, ..) => self.gives_size(Who::Fn(*f), &Type::Whole),
            e => self.ex_bytes(e),
        }
    }

    fn push_message(&mut self, args: &[Ex]) -> usize {
        args.iter().map(|a| {
            let size = sent_size(&self.type_of(a));
            self.give(a, size);
            self.push(size);
            size
        }).sum()
    }

    fn code_address(&mut self, b: usize, h: usize) {
        let l = self.who_label(Who::On(b, h));
        self.half(18, Half::CodeLow(l));
        self.half(19, Half::CodeHigh(l));
    }
}

/// Whether some code calls a function of the program, which may be itself.
fn calls_any(code: &Code) -> bool {
    format!("{code:?}").contains("Call(")
}

fn opposite(op: BinOp) -> BinOp {
    match op {
        BinOp::Eq => BinOp::Ne,
        BinOp::Ne => BinOp::Eq,
        BinOp::Lt => BinOp::Ge,
        BinOp::Ge => BinOp::Lt,
        BinOp::Gt => BinOp::Le,
        _ => BinOp::Gt,
    }
}

/// The same comparison with both sides swapped.
fn mirrored(op: BinOp) -> BinOp {
    match op {
        BinOp::Lt => BinOp::Gt,
        BinOp::Gt => BinOp::Lt,
        BinOp::Le => BinOp::Ge,
        BinOp::Ge => BinOp::Le,
        op => op,
    }
}

/// The flag that tells, where more and at most were compared the other way around.
fn flag_for(op: BinOp) -> &'static str {
    match op {
        BinOp::Eq => "breq",
        BinOp::Ne => "brne",
        BinOp::Lt | BinOp::Gt => "brlt",
        _ => "brge",
    }
}
