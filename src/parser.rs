//! Turns tokens into the program tree.

use crate::ast::*;
use crate::error::{err, err_hint, Pos, Res};
use crate::lexer::{lex, Part, Tok, Token};

const MAX_NESTING: u32 = 200;

pub fn parse(source: &str) -> Res<Vec<Item>> {
    parse_file(source, 0)
}

/// Parse one of the files a program uses, by its number.
pub fn parse_file(source: &str, file: u32) -> Res<Vec<Item>> {
    parse_tokens(lex(source, Pos { line: 1, col: 1, file })?)
}

/// The tokens must finish with Tok::End.
pub fn parse_tokens(toks: Vec<Token>) -> Res<Vec<Item>> {
    let mut p = Parser { toks, i: 0, depth: 0, test: false };
    let mut items = vec![];
    loop {
        let blank = p.skip_lines();
        if p.peek() == &Tok::End {
            return Ok(items);
        }
        let pos = p.pos();
        let kind = p.item()?;
        let trailing = p.finish_line()?;
        items.push(Item { pos, blank_before: blank && !items.is_empty(), kind, trailing });
    }
}

fn starts_upper(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}

fn describe(tok: &Tok) -> String {
    match tok {
        Tok::Name(n) => format!("'{n}'"),
        Tok::Word(w) => format!("the reserved word '{w}'"),
        Tok::Whole(n) => format!("'{n}'"),
        Tok::Real(n) => format!("'{n:?}'"),
        Tok::Text(_) => "a text value".into(),
        Tok::Sym(s) => format!("'{s}'"),
        Tok::Comment(_) => "a comment".into(),
        Tok::Newline => "the end of the line".into(),
        Tok::End => "the end of the file".into(),
    }
}

struct Parser {
    toks: Vec<Token>,
    i: usize,
    depth: u32,
    /// Whether this is inside a test, where some more words mean something.
    test: bool,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.i].tok
    }
    fn peek_next(&self) -> &Tok {
        &self.toks[(self.i + 1).min(self.toks.len() - 1)].tok
    }
    fn pos(&self) -> Pos {
        self.toks[self.i].pos
    }
    fn next(&mut self) -> Tok {
        let t = self.toks[self.i].tok.clone();
        if self.i + 1 < self.toks.len() {
            self.i += 1;
        }
        t
    }
    fn at_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }
    fn at_word(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Word(x) if *x == s)
    }
    fn eat_sym(&mut self, s: &str) -> bool {
        let yes = self.at_sym(s);
        if yes {
            self.next();
        }
        yes
    }
    fn eat_word(&mut self, s: &str) -> bool {
        let yes = self.at_word(s);
        if yes {
            self.next();
        }
        yes
    }
    fn unexpected<T>(&self, wanted: &str) -> Res<T> {
        let found = describe(self.peek());
        let msg = format!("I expected {wanted} but found {found}");
        if matches!(self.peek(), Tok::Comment(_)) {
            return err_hint(self.pos(), msg, "put the comment on its own line or at the end of a line");
        }
        err(self.pos(), msg)
    }
    fn need_sym(&mut self, s: &str) -> Res<()> {
        if self.eat_sym(s) {
            Ok(())
        } else {
            self.unexpected(&format!("'{s}'"))
        }
    }
    fn need_word(&mut self, s: &str) -> Res<()> {
        if self.eat_word(s) {
            Ok(())
        } else {
            self.unexpected(&format!("'{s}'"))
        }
    }

    fn name(&mut self, what: &str) -> Res<String> {
        match self.peek().clone() {
            Tok::Name(n) => {
                self.next();
                Ok(n)
            }
            Tok::Word(w) => err_hint(
                self.pos(),
                format!("'{w}' is a reserved word, so it can't be {what}"),
                "pick a different name",
            ),
            _ => self.unexpected(what),
        }
    }
    fn lower_name(&mut self, what: &str) -> Res<String> {
        let pos = self.pos();
        let n = self.name(what)?;
        if starts_upper(&n) {
            return err_hint(
                pos,
                format!("'{n}' starts with a capital letter, but {what} must not"),
                "capitals are only for shapes and bodies",
            );
        }
        Ok(n)
    }
    fn upper_name(&mut self, what: &str) -> Res<String> {
        let pos = self.pos();
        let n = self.name(what)?;
        if !starts_upper(&n) {
            return err(pos, format!("{what} must start with a capital letter"));
        }
        Ok(n)
    }

    /// Skip line breaks. True when there was at least one empty line.
    fn skip_lines(&mut self) -> bool {
        let mut n = 0;
        while self.peek() == &Tok::Newline {
            self.next();
            n += 1;
        }
        n > 1
    }

    /// Everything on a line ends with a line break, a '}' or the end of the file.
    fn finish_line(&mut self) -> Res<Option<String>> {
        // After a comment that stood alone, the line is already over.
        let trailing = match self.peek().clone() {
            Tok::Comment(c) => {
                self.next();
                Some(c)
            }
            _ => None,
        };
        match self.peek() {
            Tok::End | Tok::Newline => Ok(trailing),
            Tok::Sym("}") => Ok(trailing),
            _ => self.unexpected("the end of the line"),
        }
    }

    // ---- top level ----

    fn item(&mut self) -> Res<ItemKind> {
        match self.peek().clone() {
            Tok::Comment(c) => {
                self.next();
                Ok(ItemKind::Comment(c))
            }
            Tok::Word("dock") => {
                self.next();
                let mut names = vec![];
                loop {
                    let pos = self.pos();
                    names.push((self.lower_name("a dock name")?, pos));
                    if !self.eat_sym(",") {
                        return Ok(ItemKind::Dock(names));
                    }
                }
            }
            Tok::Name(n) if n == "use" && matches!(self.peek_next(), Tok::Text(_)) => {
                self.next();
                let pos = self.pos();
                match self.next() {
                    Tok::Text(parts) => match &parts[..] {
                        [Part::Lit(name)] if !name.is_empty() => Ok(ItemKind::Use(name.clone())),
                        _ => err_hint(pos, "this isn't the name of a file", "write it like this: use \"stars.peri\""),
                    },
                    _ => unreachable!("seen above"),
                }
            }
            Tok::Name(n) if self.peek_next() == &Tok::Sym("=") => {
                let name = self.lower_name("a name")?;
                self.next();
                let value = self.expr()?;
                if !fixed(&value) {
                    return err_hint(
                        value.pos,
                        format!("'{n}' is for the whole program, so it has to be a number, a text, true or false"),
                        "what has to be worked out goes inside 'mission { }' or a function",
                    );
                }
                Ok(ItemKind::Name(name, value))
            }
            Tok::Word("shape") => {
                self.next();
                let name = self.upper_name("a shape name")?;
                let members = self.members(|p| Ok(MemberKind::Typed(p.param()?)))?;
                Ok(ItemKind::Shape(name, members))
            }
            Tok::Word("body") => {
                self.next();
                let name = self.upper_name("a body name")?;
                let members = self.members(Parser::body_member)?;
                Ok(ItemKind::Body(name, members))
            }
            Tok::Word("fn") => {
                self.next();
                let name = self.lower_name("a function name")?;
                let params = self.params()?;
                let ret = if self.eat_sym("->") { Some(self.type_name()?) } else { None };
                Ok(ItemKind::Fn(name, params, ret, self.block()?))
            }
            Tok::Word("mission") => {
                self.next();
                Ok(ItemKind::Mission(self.block()?))
            }
            Tok::Name(n) if n == "test" && matches!(self.peek_next(), Tok::Text(_)) => {
                self.next();
                Ok(ItemKind::Test(self.a_test()?))
            }
            Tok::Sym("}") => err(self.pos(), "this '}' doesn't close anything"),
            _ => err_hint(
                self.pos(),
                format!("{} can't stand on its own here", describe(self.peek())),
                "only dock, use, names like light = 8, shape, fn, body, test and mission go at the top level; steps go inside 'mission { }'",
            ),
        }
    }

    fn at_name(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Name(x) if x == s)
    }

    /// A text without values in it.
    fn plain_text(&mut self, example: &str) -> Res<String> {
        let pos = self.pos();
        match self.next() {
            Tok::Text(parts) => match &parts[..] {
                [Part::Lit(t)] if !t.is_empty() => Ok(t.clone()),
                _ => err_hint(pos, "this has to be a text without values in it", example),
            },
            _ => err_hint(pos, "a text belongs here", example),
        }
    }

    fn a_test(&mut self) -> Res<Test> {
        let name = self.plain_text("write it like this: test \"it adds up\" {")?;
        let mut test = Test { name, any: vec![], orders: false, from: None, block: vec![] };
        if self.at_name("from") {
            self.next();
            test.from = Some(self.plain_text("write it like this: test \"monday's crash\" from \"monday.flight\"")?);
            return Ok(test);
        }
        if self.eat_word("for") {
            if !self.at_name("any") {
                return self.unexpected("'any'");
            }
            self.next();
            loop {
                test.any.push(self.param()?);
                if !self.eat_sym(",") {
                    break;
                }
            }
        }
        if self.eat_word("in") {
            for w in ["any", "order"] {
                if !self.at_name(w) {
                    return self.unexpected("'in any order'");
                }
                self.next();
            }
            test.orders = true;
        }
        self.test = true;
        let block = self.block();
        self.test = false;
        test.block = block?;
        Ok(test)
    }

    /// Whether this is 'pledge' and something that is true, and not a name of the program's own.
    fn at_pledge(&self) -> bool {
        self.at_name("pledge")
            && matches!(self.peek_next(), Tok::Name(_) | Tok::Word("not" | "true" | "false") | Tok::Whole(_) | Tok::Real(_) | Tok::Text(_) | Tok::Sym("-" | "("))
    }

    /// The steps that only tests have.
    fn test_stmt(&mut self) -> Res<Option<StmtKind>> {
        let Tok::Name(n) = self.peek().clone() else { return Ok(None) };
        if self.peek_next() == &Tok::Sym("=") {
            return Ok(None);
        }
        Ok(Some(match n.as_str() {
            "expect" => {
                self.next();
                StmtKind::Expect(self.expr()?)
            }
            "cut" if self.peek_next() == &Tok::Sym("{") => {
                self.next();
                StmtKind::Cut(self.block()?)
            }
            "pretend" if matches!(self.peek_next(), Tok::Name(_)) => {
                self.next();
                let pos = self.pos();
                let dock = Expr { pos, kind: ExprKind::Name(self.lower_name("a dock name")?) };
                self.need_sym(".")?;
                let what = self.name("an action or signal of this dock")?;
                if self.eat_sym("(") {
                    return Ok(Some(StmtKind::Comes(dock, what, self.args()?)));
                }
                if self.at_name("gives") {
                    self.next();
                    let mut all = vec![self.expr()?];
                    while self.eat_sym(",") {
                        all.push(self.expr()?);
                    }
                    return Ok(Some(StmtKind::Gives(dock, what, all)));
                }
                if self.at_name("fails") {
                    self.next();
                    return Ok(Some(StmtKind::Fails(dock, what, self.expr()?)));
                }
                return err_hint(
                    self.pos(),
                    "'pretend' needs to know what happens",
                    "write: pretend files.read gives \"some words\", or: pretend files.read fails \"no disk\", or for a signal: pretend web.answered(\"news\", \"...\")",
                );
            }
            _ => return Ok(None),
        }))
    }

    fn members(&mut self, one: fn(&mut Parser) -> Res<MemberKind>) -> Res<Vec<Member>> {
        self.need_sym("{")?;
        let mut out: Vec<Member> = vec![];
        loop {
            let blank = self.skip_lines();
            if self.eat_sym("}") {
                return Ok(out);
            }
            let pos = self.pos();
            let kind = match self.peek().clone() {
                Tok::Comment(c) => {
                    self.next();
                    MemberKind::Comment(c)
                }
                Tok::End => return self.unexpected("'}'"),
                _ => one(self)?,
            };
            let trailing = self.finish_line()?;
            out.push(Member { pos, blank_before: blank && !out.is_empty(), kind, trailing });
        }
    }

    fn body_member(&mut self) -> Res<MemberKind> {
        if self.eat_word("emits") {
            let name = self.lower_name("a signal name")?;
            return Ok(MemberKind::Emits(name, self.params()?));
        }
        if self.eat_word("on") {
            let name = self.lower_name("a signal name")?;
            let params = self.params()?;
            return Ok(MemberKind::On(name, params, self.block()?));
        }
        if matches!(self.peek(), Tok::Name(n) if n == "tool") && matches!(self.peek_next(), Tok::Name(_)) {
            self.next();
            let pos = self.pos();
            let level = self.lower_name("what an AI may do with it")?;
            if !["look", "ask", "free"].contains(&level.as_str()) {
                return err_hint(pos, format!("a tool can't be '{level}'"), "it can be look (only reads), ask (someone has to say yes each time) or free");
            }
            let anyway = matches!(self.peek(), Tok::Name(n) if n == "anyway");
            if anyway {
                self.next();
            }
            self.need_word("on")?;
            let name = self.lower_name("a name for the tool")?;
            let params = self.params()?;
            let pos = self.pos();
            let Tok::Text(parts) = self.peek().clone() else {
                return err_hint(pos, "say what this tool does", "write it like this: tool ask on dim(level: whole) \"Dims the lamp, from 0 to 100\" {");
            };
            self.next();
            let what = match &self.text_parts(parts)?[..] {
                [TextPart::Lit(t)] => t.clone(),
                _ => return err(pos, "this text has to be the same all the time, so it can't have values in it"),
            };
            let mut every = 0.0;
            if matches!(self.peek(), Tok::Name(n) if n == "every") {
                self.next();
                let pos = self.pos();
                every = match self.expr()?.kind {
                    ExprKind::Real(n) => n,
                    ExprKind::Whole(n) => n as f64,
                    _ => return err_hint(pos, "'every' needs a number of seconds", "write it like this: every 60"),
                };
            }
            return Ok(MemberKind::Tool(Tool { level, anyway, name, params, what, every, block: self.block()? }));
        }
        if self.at_pledge() {
            self.next();
            return Ok(MemberKind::Pledge(self.expr()?));
        }
        if self.at_word("fn") {
            return err_hint(
                self.pos(),
                "functions can't live inside a body",
                "move the function to the top level, or use 'on' to react to a signal",
            );
        }
        let name = self.lower_name("a field name")?;
        self.need_sym("=")?;
        Ok(MemberKind::Field(name, self.expr()?))
    }

    fn param(&mut self) -> Res<Param> {
        let pos = self.pos();
        let name = self.lower_name("a name")?;
        if !self.at_sym(":") {
            return err_hint(
                self.pos(),
                format!("'{name}' needs a type"),
                format!("write it like this: {name}: whole"),
            );
        }
        self.next();
        Ok(Param { pos, name, ty: self.type_name()? })
    }

    fn params(&mut self) -> Res<Vec<Param>> {
        self.need_sym("(")?;
        let mut out = vec![];
        while !self.at_sym(")") {
            out.push(self.param()?);
            if !self.eat_sym(",") {
                break;
            }
        }
        self.need_sym(")")?;
        Ok(out)
    }

    fn type_name(&mut self) -> Res<TypeName> {
        let pos = self.pos();
        self.enter()?;
        let kind = if self.eat_word("list") {
            self.need_word("of")?;
            TypeKind::List(Box::new(self.type_name()?))
        } else if self.at_table() {
            let (key, value) = self.table_type()?;
            TypeKind::Table(Box::new(key), Box::new(value))
        } else if self.at_field() {
            self.next();
            self.next();
            TypeKind::Numbers(self.name("a kind of number, like f32")?)
        } else {
            TypeKind::Named(self.name("a type")?)
        };
        self.depth -= 1;
        Ok(TypeName { pos, kind })
    }

    /// 'table' is only special when 'of' follows.
    fn at_table(&self) -> bool {
        matches!(self.peek(), Tok::Name(n) if n == "table") && self.peek_next() == &Tok::Word("of")
    }

    /// So is 'field'.
    fn at_field(&self) -> bool {
        matches!(self.peek(), Tok::Name(n) if n == "field") && self.peek_next() == &Tok::Word("of")
    }

    fn table_type(&mut self) -> Res<(TypeName, TypeName)> {
        self.next();
        self.need_word("of")?;
        let key = self.type_name()?;
        self.need_word("to")?;
        Ok((key, self.type_name()?))
    }

    fn enter(&mut self) -> Res<()> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return err_hint(self.pos(), "this is nested too deeply", "split it into smaller pieces");
        }
        Ok(())
    }

    // ---- statements ----

    fn block(&mut self) -> Res<Block> {
        let open = self.pos();
        self.need_sym("{")?;
        self.enter()?;
        let mut out: Block = vec![];
        loop {
            let blank = self.skip_lines();
            if self.eat_sym("}") {
                self.depth -= 1;
                return Ok(out);
            }
            if self.peek() == &Tok::End {
                return err_hint(open, "this '{' is never closed", "add a matching '}'");
            }
            let pos = self.pos();
            let mut kind = self.stmt()?;
            if self.at_word("else") {
                self.next();
                if !matches!(kind, StmtKind::Create(..) | StmtKind::Set(..) | StmtKind::Expr(_)) {
                    return err(pos, "this step can't have an 'else' after it");
                }
                let name = if self.at_sym("{") { None } else { Some(self.lower_name("a name for the problem")?) };
                kind = StmtKind::Rescue(Box::new(kind), name, self.block()?);
            }
            let trailing = self.finish_line()?;
            out.push(Stmt { pos, blank_before: blank && !out.is_empty(), kind, trailing });
        }
    }

    fn stmt(&mut self) -> Res<StmtKind> {
        let pos = self.pos();
        if self.test {
            if let Some(s) = self.test_stmt()? {
                return Ok(s);
            }
        }
        if self.at_pledge() {
            self.next();
            return Ok(StmtKind::Pledge(self.expr()?));
        }
        let Tok::Word(w) = *self.peek() else {
            if let Tok::Comment(c) = self.peek().clone() {
                self.next();
                return Ok(StmtKind::Comment(c));
            }
            if matches!(self.peek(), Tok::Name(_)) && self.peek_next() == &Tok::Sym("=") {
                let name = self.lower_name("a variable name")?;
                self.next();
                return Ok(StmtKind::Create(name, self.expr()?));
            }
            if matches!(self.peek(), Tok::Name(n) if n == "remove") && matches!(self.peek_next(), Tok::Name(_)) {
                self.next();
                return Ok(StmtKind::Remove(self.postfix()?));
            }
            if matches!(self.peek(), Tok::Name(n) if n == "fail")
                && matches!(self.peek_next(), Tok::Name(_) | Tok::Text(_))
            {
                self.next();
                return Ok(StmtKind::Fail(self.expr()?));
            }
            let e = self.expr()?;
            if self.at_sym("=") {
                return err_hint(pos, "changing part of a value needs 'set'", "put 'set' at the start of the line");
            }
            if !matches!(e.kind, ExprKind::Call(..) | ExprKind::Method(..)) {
                return err_hint(pos, "this value isn't used for anything", "store it with a name, as in: total = 5");
            }
            return Ok(StmtKind::Expr(e));
        };
        match w {
            "set" => {
                self.next();
                let place = self.postfix()?;
                self.need_sym("=")?;
                Ok(StmtKind::Set(place, self.expr()?))
            }
            "add" => {
                self.next();
                let value = self.expr()?;
                self.need_word("to")?;
                Ok(StmtKind::Add(value, self.postfix()?))
            }
            "if" => self.if_stmt(),
            "while" => {
                self.next();
                let cond = self.expr()?;
                Ok(StmtKind::While(cond, self.block()?))
            }
            "for" => {
                self.next();
                let name = self.lower_name("a variable name")?;
                self.need_word("in")?;
                let first = self.expr()?;
                if self.eat_word("to") {
                    let last = self.expr()?;
                    Ok(StmtKind::ForRange(name, first, last, self.block()?))
                } else {
                    Ok(StmtKind::ForEach(name, first, self.block()?))
                }
            }
            "return" => {
                self.next();
                let done = matches!(self.peek(), Tok::Newline | Tok::End | Tok::Comment(_) | Tok::Sym("}"));
                Ok(StmtKind::Return(if done { None } else { Some(self.expr()?) }))
            }
            "stop" => {
                self.next();
                Ok(StmtKind::Stop)
            }
            "skip" => {
                self.next();
                Ok(StmtKind::Skip)
            }
            "link" => {
                self.next();
                let from = self.postfix()?;
                self.need_sym("->")?;
                Ok(StmtKind::Link(from, self.postfix()?))
            }
            "send" => {
                self.next();
                Ok(StmtKind::Send(self.postfix()?))
            }
            "emit" => {
                self.next();
                let name = self.lower_name("a signal name")?;
                self.need_sym("(")?;
                Ok(StmtKind::Emit(name, self.args()?))
            }
            "launch" => Ok(StmtKind::Expr(self.expr()?)),
            "orbit" => {
                self.next();
                Ok(StmtKind::Orbit(self.block()?))
            }
            "else" => err_hint(pos, "this 'else' has no 'if'", "keep '} else {' together on one line"),
            "fn" | "body" | "shape" | "dock" | "mission" => {
                err(pos, format!("'{w}' belongs at the top level, not inside a block"))
            }
            _ => self.unexpected("a statement"),
        }
    }

    fn if_stmt(&mut self) -> Res<StmtKind> {
        let mut arms = vec![];
        loop {
            self.need_word("if")?;
            let cond = self.expr()?;
            arms.push((cond, self.block()?));
            if !self.eat_word("else") {
                return Ok(StmtKind::If(arms, None));
            }
            if !self.at_word("if") {
                return Ok(StmtKind::If(arms, Some(self.block()?)));
            }
        }
    }

    // ---- values ----

    fn expr(&mut self) -> Res<Expr> {
        let e = self.binary(1)?;
        if !self.at_word("else") || self.rescue_follows() {
            return Ok(e);
        }
        let pos = self.pos();
        self.next();
        self.enter()?;
        let other = self.expr()?;
        self.depth -= 1;
        Ok(Expr { pos, kind: ExprKind::Else(Box::new(e), Box::new(other)) })
    }

    /// Whether this 'else' is followed by steps rather than a value.
    fn rescue_follows(&self) -> bool {
        let after = |n: usize| &self.toks[(self.i + n).min(self.toks.len() - 1)].tok;
        let named = matches!(after(1), Tok::Name(n) if !starts_upper(n)) && after(2) == &Tok::Sym("{");
        named || after(1) == &Tok::Sym("{")
    }

    fn binop(&self) -> Option<BinOp> {
        use BinOp::*;
        Some(match self.peek() {
            Tok::Word("or") => Or,
            Tok::Word("and") => And,
            Tok::Word("mod") => Mod,
            Tok::Sym(s) => match *s {
                "==" => Eq, "!=" => Ne, "<" => Lt, "<=" => Le, ">" => Gt, ">=" => Ge,
                "+" => Add, "-" => Sub, "*" => Mul, "/" => Div,
                _ => return None,
            },
            _ => return None,
        })
    }

    fn binary(&mut self, min: u8) -> Res<Expr> {
        self.enter()?;
        let mut left = if min <= 3 && self.at_word("not") {
            let pos = self.pos();
            self.next();
            Expr { pos, kind: ExprKind::Not(Box::new(self.binary(3)?)) }
        } else {
            self.unary()?
        };
        let mut chain = 0;
        while let Some(op) = self.binop() {
            if op.level() < min {
                break;
            }
            if op.level() == 4 {
                if let ExprKind::Binary(prev, ..) = &left.kind {
                    if prev.level() == 4 && chain > 0 {
                        return err_hint(self.pos(), "comparisons can't be chained", "join them, as in: a < b and b < c");
                    }
                }
            }
            chain += 1;
            if chain > 2000 {
                return err_hint(self.pos(), "this calculation is too long", "split it into smaller steps");
            }
            let pos = self.pos();
            self.next();
            // A line may break after an operator.
            self.skip_lines();
            let right = self.binary(op.level() + 1)?;
            left = Expr { pos, kind: ExprKind::Binary(op, Box::new(left), Box::new(right)) };
        }
        self.depth -= 1;
        Ok(left)
    }

    fn unary(&mut self) -> Res<Expr> {
        let pos = self.pos();
        if self.eat_sym("-") {
            self.enter()?;
            let inner = self.unary()?;
            self.depth -= 1;
            return Ok(Expr { pos, kind: ExprKind::Neg(Box::new(inner)) });
        }
        self.postfix()
    }

    fn args(&mut self) -> Res<Vec<Expr>> {
        let mut out = vec![];
        while !self.at_sym(")") {
            out.push(self.expr()?);
            if !self.eat_sym(",") {
                break;
            }
        }
        self.need_sym(")")?;
        Ok(out)
    }

    fn postfix(&mut self) -> Res<Expr> {
        let mut e = self.primary()?;
        let mut chain = 0;
        loop {
            chain += 1;
            if chain > 200 {
                return err(self.pos(), "this is nested too deeply");
            }
            let pos = self.pos();
            if self.eat_sym(".") {
                let name = if self.at_word("list") && self.peek_next() == &Tok::Sym("(") {
                    self.next();
                    "list".into()
                } else {
                    self.name("a name after '.'")?
                };
                e = if self.eat_sym("(") {
                    let args = self.args()?;
                    Expr { pos: e.pos, kind: ExprKind::Method(Box::new(e), name, args) }
                } else {
                    Expr { pos, kind: ExprKind::Member(Box::new(e), name) }
                };
            } else if self.eat_sym("[") {
                let index = self.expr()?;
                self.need_sym("]")?;
                e = Expr { pos, kind: ExprKind::Index(Box::new(e), Box::new(index)) };
            } else {
                return Ok(e);
            }
        }
    }

    fn field_inits(&mut self) -> Res<Vec<FieldInit>> {
        self.need_sym("{")?;
        let mut out = vec![];
        loop {
            self.skip_lines();
            if self.eat_sym("}") {
                return Ok(out);
            }
            let pos = self.pos();
            let name = self.lower_name("a field name")?;
            self.need_sym("=")?;
            out.push(FieldInit { pos, name, value: self.expr()? });
            self.skip_lines();
            if !self.eat_sym(",") && !self.at_sym("}") {
                return self.unexpected("',' or '}'");
            }
        }
    }

    fn primary(&mut self) -> Res<Expr> {
        let pos = self.pos();
        let kind = match self.peek().clone() {
            Tok::Whole(n) => {
                self.next();
                ExprKind::Whole(n)
            }
            Tok::Real(n) => {
                self.next();
                ExprKind::Real(n)
            }
            Tok::Word("true") => {
                self.next();
                ExprKind::Truth(true)
            }
            Tok::Word("false") => {
                self.next();
                ExprKind::Truth(false)
            }
            Tok::Word("self") => {
                self.next();
                ExprKind::SelfBody
            }
            Tok::Text(parts) => {
                self.next();
                ExprKind::Text(self.text_parts(parts)?)
            }
            Tok::Word("launch") => {
                self.next();
                let name = self.upper_name("a body name")?;
                let inits = if self.at_sym("{") { self.field_inits()? } else { vec![] };
                ExprKind::Launch(name, inits)
            }
            Tok::Word("not") => {
                return err_hint(pos, "'not' needs brackets here", "write it like this: (not ready) == other")
            }
            Tok::Name(_) if self.at_table() => {
                let (key, value) = self.table_type()?;
                ExprKind::EmptyTable(key, value)
            }
            Tok::Name(n) if n == "read" && matches!(self.peek_next(), Tok::Name(_) | Tok::Word("list")) => {
                self.next();
                let ty = self.type_name()?;
                if !matches!(self.peek(), Tok::Name(n) if n == "from") {
                    return self.unexpected("'from'");
                }
                self.next();
                ExprKind::Read(ty, Box::new(self.postfix()?))
            }
            Tok::Name(_) if self.at_field() => {
                self.next();
                self.next();
                let kind = self.name("a kind of number, like f32")?;
                let new = matches!(self.peek(), Tok::Name(n) if n == "with");
                if !new && !matches!(self.peek(), Tok::Name(n) if n == "from") {
                    return self.unexpected("'with' and how many, or 'from' and what to make it from");
                }
                self.next();
                ExprKind::Numbers(kind, new, Box::new(self.postfix()?))
            }
            Tok::Name(n) if n == "crew" && matches!(self.peek_next(), Tok::Word("of")) => {
                self.next();
                self.next();
                let call = self.postfix()?;
                if !matches!(call.kind, ExprKind::Call(..)) {
                    return err_hint(
                        call.pos,
                        "a crew needs a function of yours to work on",
                        "write it like this: parts = crew of paint(k) for k in 0 to 7",
                    );
                }
                self.need_word("for")?;
                let name = self.lower_name("a variable name")?;
                self.need_word("in")?;
                let first = self.expr()?;
                self.need_word("to")?;
                ExprKind::Crew(Box::new(call), name, Box::new(first), Box::new(self.expr()?))
            }
            Tok::Name(n) if self.test && n == "did" && matches!(self.peek_next(), Tok::Name(_)) => {
                self.next();
                let dock = Expr { pos: self.pos(), kind: ExprKind::Name(self.lower_name("a dock name")?) };
                self.need_sym(".")?;
                let what = self.name("an action of this dock")?;
                let args = if self.eat_sym("(") { Some(self.args()?) } else { None };
                ExprKind::Did(Box::new(dock), what, args)
            }
            Tok::Name(n) => {
                self.next();
                if n == "schema_of" && self.at_sym("(") && matches!(self.peek_next(), Tok::Name(s) if starts_upper(s)) {
                    // The only one that takes the name of a shape.
                    self.next();
                    let (pos, shape) = (self.pos(), self.upper_name("a shape")?);
                    self.need_sym(")")?;
                    ExprKind::Call(n, vec![Expr { pos, kind: ExprKind::Name(shape) }])
                } else if self.eat_sym("(") {
                    ExprKind::Call(n, self.args()?)
                } else if starts_upper(&n) {
                    if !self.at_sym("{") {
                        return err_hint(
                            pos,
                            format!("'{n}' is a kind of thing, not a value"),
                            format!("make one with '{n} {{ ... }}' for a shape or 'launch {n}' for a body"),
                        );
                    }
                    ExprKind::Shape(n, self.field_inits()?)
                } else {
                    ExprKind::Name(n)
                }
            }
            Tok::Sym("(") => {
                self.next();
                let e = self.expr()?;
                self.need_sym(")")?;
                return Ok(e);
            }
            Tok::Sym("[") => {
                self.next();
                if self.eat_sym("]") {
                    if !self.eat_word("of") {
                        return err_hint(pos, "an empty list needs a type", "write it like this: [] of whole");
                    }
                    ExprKind::EmptyList(self.type_name()?)
                } else {
                    self.skip_lines();
                    let mut out = vec![self.expr()?];
                    if self.at_word("to") {
                        return self.table_after(pos, out.pop().unwrap());
                    }
                    self.skip_lines();
                    while self.eat_sym(",") {
                        self.skip_lines();
                        if self.at_sym("]") {
                            break;
                        }
                        out.push(self.expr()?);
                        self.skip_lines();
                    }
                    self.need_sym("]")?;
                    ExprKind::List(out)
                }
            }
            _ => return self.unexpected("a value"),
        };
        Ok(Expr { pos, kind })
    }

    /// The rest of a table, once its first key was read.
    fn table_after(&mut self, pos: Pos, first: Expr) -> Res<Expr> {
        self.need_word("to")?;
        let mut out = vec![(first, self.expr()?)];
        self.skip_lines();
        while self.eat_sym(",") {
            self.skip_lines();
            if self.at_sym("]") {
                break;
            }
            let key = self.expr()?;
            self.need_word("to")?;
            out.push((key, self.expr()?));
            self.skip_lines();
        }
        self.need_sym("]")?;
        Ok(Expr { pos, kind: ExprKind::Table(out) })
    }

    fn text_parts(&mut self, parts: Vec<Part>) -> Res<Vec<TextPart>> {
        let mut out = vec![];
        for part in parts {
            out.push(match part {
                Part::Lit(s) => TextPart::Lit(s),
                Part::Code(code, pos) => {
                    if code.trim().is_empty() {
                        return err_hint(pos, "'{ }' in text is empty", "put a value inside, or write \\{ for a plain brace");
                    }
                    let mut p = Parser { toks: lex(&code, pos)?, i: 0, depth: self.depth, test: self.test };
                    let e = p.expr()?;
                    if p.peek() != &Tok::End {
                        return p.unexpected("'}'");
                    }
                    TextPart::Code(e)
                }
            });
        }
        Ok(out)
    }
}

/// Whether a value is written out, so that it is known before the program runs.
fn fixed(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Whole(_) | ExprKind::Real(_) | ExprKind::Truth(_) => true,
        ExprKind::Text(parts) => parts.iter().all(|p| matches!(p, TextPart::Lit(_))),
        ExprKind::Neg(x) => matches!(x.kind, ExprKind::Whole(_) | ExprKind::Real(_)),
        _ => false,
    }
}
