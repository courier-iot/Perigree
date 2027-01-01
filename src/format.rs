//! The formatter: one way to write each thing.

use crate::ast::*;

const WIDTH: usize = 90;

pub fn format(items: &[Item]) -> String {
    let mut f = Fmt { out: String::new(), depth: 0 };
    let mut last: Option<&Item> = None;
    for item in items {
        // Blocks always get a blank line around them; notes and docks keep yours.
        let big = |k: &ItemKind| !matches!(k, ItemKind::Comment(_) | ItemKind::Dock(_) | ItemKind::Use(_) | ItemKind::Name(..));
        if let Some(prev) = last {
            let after_note = matches!(prev.kind, ItemKind::Comment(_));
            if item.blank_before || big(&prev.kind) || (big(&item.kind) && !after_note) {
                f.out.push('\n');
            }
        }
        f.item(item);
        last = Some(item);
    }
    f.out
}

fn comment(text: &str) -> String {
    if text.is_empty() || text.starts_with('/') { format!("//{text}") } else { format!("// {text}") }
}

pub fn type_text(t: &TypeName) -> String {
    match &t.kind {
        TypeKind::Named(n) => n.clone(),
        TypeKind::List(inner) => format!("list of {}", type_text(inner)),
        TypeKind::Numbers(n) => format!("field of {n}"),
        TypeKind::Table(key, value) => format!("table of {} to {}", type_text(key), type_text(value)),
    }
}

fn params(ps: &[Param]) -> String {
    let all: Vec<String> = ps.iter().map(|p| format!("{}: {}", p.name, type_text(&p.ty))).collect();
    format!("({})", all.join(", "))
}

pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\n' => out += "\\n",
            '\t' => out += "\\t",
            '\r' => out += "\\r",
            '"' | '\\' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

/// Real numbers always show a decimal point and never use exponents.
pub fn real_text(n: f64) -> String {
    let s = format!("{n}");
    if n.is_finite() && !s.contains('.') { s + ".0" } else { s }
}

fn level(e: &Expr) -> u8 {
    match &e.kind {
        ExprKind::Else(..) | ExprKind::Crew(..) => 0,
        ExprKind::Read(..) | ExprKind::Numbers(..) => 8,
        ExprKind::Binary(op, ..) => op.level(),
        ExprKind::Not(_) => 3,
        ExprKind::Neg(_) => 7,
        ExprKind::Launch(..) => 8,
        _ => 9,
    }
}

struct Fmt {
    out: String,
    depth: usize,
}

impl Fmt {
    fn line(&mut self, text: &str, trailing: &Option<String>) {
        self.out += &"  ".repeat(self.depth);
        self.out += text;
        if let Some(c) = trailing {
            self.out += "  ";
            self.out += &comment(c);
        }
        self.out.push('\n');
    }

    fn item(&mut self, item: &Item) {
        let t = &item.trailing;
        match &item.kind {
            ItemKind::Comment(c) => self.line(&comment(c), t),
            ItemKind::Dock(names) => {
                let all: Vec<&str> = names.iter().map(|n| n.0.as_str()).collect();
                self.line(&format!("dock {}", all.join(", ")), t);
            }
            ItemKind::Use(name) => self.line(&format!("use \"{}\"", escape(name)), t),
            ItemKind::Name(name, e) => {
                let value = expr(e, None);
                self.line(&format!("{name} = {value}"), t);
            }
            ItemKind::Shape(name, ms) => self.members(&format!("shape {name}"), ms, t),
            ItemKind::Body(name, ms) => self.members(&format!("body {name}"), ms, t),
            ItemKind::Fn(name, ps, ret, block) => {
                let ret = ret.as_ref().map(|r| format!(" -> {}", type_text(r))).unwrap_or_default();
                self.block(&format!("fn {name}{}{ret}", params(ps)), block, t);
            }
            ItemKind::Mission(block) => self.block("mission", block, t),
            ItemKind::Test(x) => {
                let mut head = format!("test \"{}\"", escape(&x.name));
                if let Some(from) = &x.from {
                    return self.line(&format!("{head} from \"{}\"", escape(from)), t);
                }
                if !x.any.is_empty() {
                    let all: Vec<String> = x.any.iter().map(|p| format!("{}: {}", p.name, type_text(&p.ty))).collect();
                    head += &format!(" for any {}", all.join(", "));
                }
                if x.orders {
                    head += " in any order";
                }
                self.block(&head, &x.block, t)
            }
        }
    }

    fn members(&mut self, head: &str, ms: &[Member], trailing: &Option<String>) {
        if ms.is_empty() {
            return self.line(&format!("{head} {{ }}"), trailing);
        }
        self.line(&format!("{head} {{"), &None);
        self.depth += 1;
        for (i, m) in ms.iter().enumerate() {
            let is_on = |m: &Member| matches!(m.kind, MemberKind::On(..) | MemberKind::Tool(_));
            let after_note = i > 0 && matches!(ms[i - 1].kind, MemberKind::Comment(_));
            if i > 0 && (m.blank_before || is_on(&ms[i - 1]) || (is_on(m) && !after_note)) {
                self.out.push('\n');
            }
            let t = &m.trailing;
            match &m.kind {
                MemberKind::Comment(c) => self.line(&comment(c), t),
                MemberKind::Typed(p) => self.line(&format!("{}: {}", p.name, type_text(&p.ty)), t),
                MemberKind::Field(n, e) => {
                    let v = self.value(e);
                    self.line(&format!("{n} = {v}"), t);
                }
                MemberKind::Pledge(e) => {
                    let v = self.value(e);
                    self.line(&format!("pledge {v}"), t);
                }
                MemberKind::Emits(n, ps) => self.line(&format!("emits {n}{}", params(ps)), t),
                MemberKind::Tool(x) => {
                    let anyway = if x.anyway { " anyway" } else { "" };
                    let every = match x.every {
                        0.0 => String::new(),
                        n => format!(" every {n}"),
                    };
                    self.block(&format!("tool {}{anyway} on {}{} \"{}\"{every}", x.level, x.name, params(&x.params), escape(&x.what)), &x.block, t)
                }
                MemberKind::On(n, ps, b) => self.block(&format!("on {n}{}", params(ps)), b, t),
            }
        }
        self.depth -= 1;
        self.line("}", trailing);
    }

    fn block(&mut self, head: &str, block: &Block, trailing: &Option<String>) {
        if block.is_empty() {
            return self.line(&format!("{head} {{ }}"), trailing);
        }
        self.line(&format!("{head} {{"), &None);
        self.stmts(block);
        self.line("}", trailing);
    }

    fn stmts(&mut self, block: &Block) {
        self.depth += 1;
        for s in block {
            if s.blank_before {
                self.out.push('\n');
            }
            self.stmt(s);
        }
        self.depth -= 1;
    }

    fn stmt(&mut self, s: &Stmt) {
        let t = &s.trailing;
        let text = match &s.kind {
            StmtKind::Rescue(step, name, block) => {
                let head = match &**step {
                    StmtKind::Create(n, e) => format!("{n} = {}", self.value(e)),
                    StmtKind::Set(p, e) => format!("set {} = {}", self.value(p), self.value(e)),
                    StmtKind::Expr(e) => self.value(e),
                    _ => unreachable!("only these can have an else"),
                };
                let name = name.as_ref().map(|n| format!(" {n}")).unwrap_or_default();
                return self.block(&format!("{head} else{name}"), block, t);
            }
            StmtKind::Remove(p) => format!("remove {}", self.value(p)),
            StmtKind::Fail(e) => format!("fail {}", self.value(e)),
            StmtKind::Comment(c) => comment(c),
            StmtKind::Create(n, e) => format!("{n} = {}", self.value(e)),
            StmtKind::Set(p, e) => format!("set {} = {}", self.value(p), self.value(e)),
            StmtKind::Add(e, p) => format!("add {} to {}", self.value(e), self.value(p)),
            StmtKind::If(arms, last) => {
                for (i, (cond, block)) in arms.iter().enumerate() {
                    let c = self.head(cond);
                    self.line(&format!("{}if {c} {{", if i > 0 { "} else " } else { "" }), &None);
                    self.stmts(block);
                }
                if let Some(block) = last {
                    self.line("} else {", &None);
                    self.stmts(block);
                }
                "}".into()
            }
            StmtKind::While(c, b) => {
                let head = format!("while {}", self.head(c));
                return self.block(&head, b, t);
            }
            StmtKind::Orbit(b) => return self.block("orbit", b, t),
            StmtKind::ForRange(n, a, z, b) => {
                let head = format!("for {n} in {} to {}", self.head(a), self.head(z));
                return self.block(&head, b, t);
            }
            StmtKind::ForEach(n, e, b) => {
                let head = format!("for {n} in {}", self.head(e));
                return self.block(&head, b, t);
            }
            StmtKind::Return(None) => "return".into(),
            StmtKind::Return(Some(e)) => format!("return {}", self.value(e)),
            StmtKind::Stop => "stop".into(),
            StmtKind::Skip => "skip".into(),
            StmtKind::Link(a, b) => format!("link {} -> {}", self.value(a), self.value(b)),
            StmtKind::Send(e) => format!("send {}", self.value(e)),
            StmtKind::Emit(n, args) => format!("emit {n}({})", list(args, None)),
            StmtKind::Expr(e) => self.value(e),
            StmtKind::Pledge(e) => format!("pledge {}", self.value(e)),
            StmtKind::Expect(e) => format!("expect {}", self.value(e)),
            StmtKind::Cut(b) => return self.block("cut", b, t),
            StmtKind::Gives(d, n, all) => format!("pretend {}.{n} gives {}", self.value(d), list(all, None)),
            StmtKind::Fails(d, n, e) => format!("pretend {}.{n} fails {}", self.value(d), self.value(e)),
            StmtKind::Comes(d, n, all) => format!("pretend {}.{n}({})", self.value(d), list(all, None)),
        };
        self.line(&text, t);
    }

    /// A value with a '{' after it, where an 'else' needs brackets.
    fn head(&self, e: &Expr) -> String {
        let s = self.value(e);
        if level(e) == 0 { format!("({s})") } else { s }
    }

    fn value(&self, e: &Expr) -> String {
        let flat = expr(e, None);
        if flat.chars().count() + self.depth * 2 <= WIDTH {
            flat
        } else {
            expr(e, Some(self.depth))
        }
    }
}

fn list(es: &[Expr], wrap: Option<usize>) -> String {
    es.iter().map(|e| expr(e, wrap)).collect::<Vec<_>>().join(", ")
}

/// Put parts on one line, or one per line when there is too much to fit.
fn group(open: &str, close: &str, parts: Vec<String>, wrap: Option<usize>, space: &str) -> String {
    if parts.is_empty() {
        return format!("{open}{space}{close}");
    }
    let flat = parts.join(", ");
    match wrap {
        Some(d) if parts.len() > 1 && (flat.contains('\n') || flat.chars().count() + d * 2 + 20 > WIDTH) => {
            let inner = "  ".repeat(d + 1);
            let body = parts.join(&format!(",\n{inner}"));
            format!("{open}\n{inner}{body},\n{}{close}", "  ".repeat(d))
        }
        _ => format!("{open}{space}{flat}{space}{close}"),
    }
}

fn inits(name: &str, fs: &[FieldInit], wrap: Option<usize>) -> String {
    let parts = fs.iter().map(|f| format!("{} = {}", f.name, expr(&f.value, wrap.map(|d| d + 1)))).collect();
    group(&format!("{name} {{"), "}", parts, wrap, " ")
}

fn wrapped(e: &Expr, min: u8, wrap: Option<usize>) -> String {
    let s = expr(e, wrap);
    if level(e) < min { format!("({s})") } else { s }
}

pub fn expr(e: &Expr, wrap: Option<usize>) -> String {
    match &e.kind {
        ExprKind::Whole(n) => n.to_string(),
        ExprKind::Real(n) => real_text(*n),
        ExprKind::Truth(b) => b.to_string(),
        ExprKind::Text(parts) => {
            let mut s = String::from("\"");
            for p in parts {
                match p {
                    TextPart::Lit(l) => s += &escape(l),
                    TextPart::Code(e) => s += &format!("{{{}}}", expr(e, None)),
                }
            }
            s + "\""
        }
        ExprKind::Name(n) => n.clone(),
        ExprKind::SelfBody => "self".into(),
        ExprKind::List(es) => {
            let parts = es.iter().map(|e| expr(e, wrap.map(|d| d + 1))).collect();
            group("[", "]", parts, wrap, "")
        }
        ExprKind::Table(all) => {
            let deeper = wrap.map(|d| d + 1);
            let parts = all.iter().map(|(k, v)| format!("{} to {}", wrapped(k, 1, deeper), expr(v, deeper))).collect();
            group("[", "]", parts, wrap, "")
        }
        ExprKind::EmptyTable(k, v) => format!("table of {} to {}", type_text(k), type_text(v)),
        ExprKind::Crew(call, name, a, z) => {
            format!("crew of {} for {name} in {} to {}", expr(call, wrap), wrapped(a, 1, wrap), wrapped(z, 1, wrap))
        }
        ExprKind::Numbers(kind, new, x) => {
            format!("field of {kind} {} {}", if *new { "with" } else { "from" }, wrapped(x, 9, wrap))
        }
        ExprKind::Read(t, x) => format!("read {} from {}", type_text(t), wrapped(x, 9, wrap)),
        ExprKind::Else(a, b) => format!("{} else {}", wrapped(a, 1, wrap), expr(b, wrap)),
        ExprKind::EmptyList(t) => format!("[] of {}", type_text(t)),
        ExprKind::Shape(n, fs) => inits(n, fs, wrap),
        ExprKind::Launch(n, fs) if fs.is_empty() => format!("launch {n}"),
        ExprKind::Launch(n, fs) => inits(&format!("launch {n}"), fs, wrap),
        ExprKind::Neg(x) => format!("-{}", wrapped(x, 7, wrap)),
        ExprKind::Not(x) => format!("not {}", wrapped(x, 3, wrap)),
        ExprKind::Binary(op, a, b) => {
            let own = op.level();
            // Comparisons can't be chained, so either side needs brackets.
            let left = if own == 4 { 5 } else { own };
            let a = wrapped(a, left, wrap);
            format!("{a} {} {}", op.word(), wrapped(b, own + 1, wrap))
        }
        ExprKind::Call(n, args) => format!("{n}({})", list(args, wrap)),
        ExprKind::Method(x, n, args) => format!("{}.{n}({})", wrapped(x, 9, wrap), list(args, wrap)),
        ExprKind::Did(x, n, None) => format!("did {}.{n}", expr(x, wrap)),
        ExprKind::Did(x, n, Some(args)) => format!("did {}.{n}({})", expr(x, wrap), list(args, wrap)),
        ExprKind::Member(x, n) => format!("{}.{n}", wrapped(x, 9, wrap)),
        ExprKind::Index(x, i) => format!("{}[{}]", wrapped(x, 9, wrap), expr(i, wrap)),
    }
}
