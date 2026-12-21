//! Turns source text into tokens.

use crate::error::{err, err_hint, Pos, Res};

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Lit(String),
    /// Code found between { and } inside a text value.
    Code(String, Pos),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Name(String),
    Word(&'static str),
    Whole(i64),
    Real(f64),
    Text(Vec<Part>),
    Sym(&'static str),
    Comment(String),
    Newline,
    End,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub pos: Pos,
}

pub const WORDS: &[&str] = &[
    "dock", "shape", "fn", "body", "emits", "on", "mission", "launch", "link", "send", "emit",
    "set", "add", "to", "if", "else", "while", "for", "in", "return", "stop", "skip", "true",
    "false", "and", "or", "not", "mod", "list", "of", "self", "orbit",
];

pub const SYMS: &[&str] = &[
    "->", "==", "!=", "<=", ">=", "=", "<", ">", "+", "-", "*", "/", "(", ")", "[", "]", "{", "}",
    ",", ":", ".",
];

pub fn lex(source: &str, start: Pos) -> Res<Vec<Token>> {
    let chars: Vec<char> = source.chars().collect();
    let mut lx = Lexer { chars, i: 0, pos: start, brackets: vec![], out: vec![] };
    lx.run()?;
    Ok(lx.out)
}

struct Lexer {
    chars: Vec<char>,
    i: usize,
    pos: Pos,
    brackets: Vec<&'static str>,
    out: Vec<Token>,
}

impl Lexer {
    fn peek(&self, n: usize) -> char {
        self.chars.get(self.i + n).copied().unwrap_or('\0')
    }

    fn bump(&mut self) -> char {
        let c = self.chars[self.i];
        self.i += 1;
        if c == '\n' {
            self.pos.line += 1;
            self.pos.col = 1;
        } else {
            self.pos.col += 1;
        }
        c
    }

    fn run(&mut self) -> Res<()> {
        while self.i < self.chars.len() {
            let c = self.peek(0);
            let pos = self.pos;
            if c == '\n' {
                self.bump();
                // Line breaks inside ( ) and [ ] do not end a statement.
                if !matches!(self.brackets.last(), Some(&"(") | Some(&"[")) {
                    self.out.push(Token { tok: Tok::Newline, pos });
                }
            } else if c.is_whitespace() || c == '\u{feff}' {
                self.bump();
            } else if c == '/' && self.peek(1) == '/' {
                let mut s = String::new();
                while self.i < self.chars.len() && self.peek(0) != '\n' {
                    s.push(self.bump());
                }
                let body = s[2..].trim_end();
                let body = body.strip_prefix(' ').unwrap_or(body).to_string();
                self.out.push(Token { tok: Tok::Comment(body), pos });
            } else if c.is_ascii_digit() {
                self.number(pos)?;
            } else if c.is_alphabetic() || c == '_' {
                let mut s = String::new();
                while self.peek(0).is_alphanumeric() || self.peek(0) == '_' {
                    s.push(self.bump());
                }
                let tok = match WORDS.iter().find(|w| **w == s) {
                    Some(w) => Tok::Word(w),
                    None => Tok::Name(s),
                };
                self.out.push(Token { tok, pos });
            } else if c == '"' {
                self.text(pos)?;
            } else {
                self.symbol(pos, c)?;
            }
        }
        self.out.push(Token { tok: Tok::End, pos: self.pos });
        Ok(())
    }

    fn symbol(&mut self, pos: Pos, c: char) -> Res<()> {
        let found = SYMS
            .iter()
            .find(|s| s.chars().enumerate().all(|(n, sc)| self.peek(n) == sc));
        let Some(&s) = found else {
            return match c {
                '%' => err_hint(pos, "'%' is not used in Perigree", "write 'mod', as in: 7 mod 2"),
                '&' | '|' | '!' => err_hint(
                    pos,
                    format!("'{c}' is not used in Perigree"),
                    "write the words 'and', 'or' and 'not'",
                ),
                ';' => err_hint(pos, "';' is not used in Perigree", "end the statement with a new line"),
                '\'' => err_hint(pos, "text uses double quotes", "write \"like this\""),
                _ => err(pos, format!("I don't know the character '{c}'")),
            };
        };
        for _ in 0..s.len() {
            self.bump();
        }
        match s {
            "(" | "[" | "{" => self.brackets.push(s),
            ")" | "]" | "}" => {
                self.brackets.pop();
            }
            _ => {}
        }
        self.out.push(Token { tok: Tok::Sym(s), pos });
        Ok(())
    }

    fn number(&mut self, pos: Pos) -> Res<()> {
        let mut s = String::new();
        let mut real = false;
        loop {
            let c = self.peek(0);
            if c.is_ascii_digit() || c == '_' {
                self.bump();
                if c != '_' {
                    s.push(c);
                }
            } else if c == '.' && !real && self.peek(1).is_ascii_digit() {
                real = true;
                s.push(self.bump());
            } else {
                break;
            }
        }
        if self.peek(0).is_alphabetic() {
            return err(self.pos, "a number can't run straight into a letter");
        }
        let tok = if real {
            match s.parse::<f64>() {
                Ok(v) if v.is_finite() => Tok::Real(v),
                _ => return err(pos, "this number is too large"),
            }
        } else {
            match s.parse::<i64>() {
                Ok(v) => Tok::Whole(v),
                Err(_) => {
                    return err_hint(
                        pos,
                        "this whole number is too large",
                        format!("the largest whole number is {}", i64::MAX),
                    )
                }
            }
        };
        self.out.push(Token { tok, pos });
        Ok(())
    }

    fn text(&mut self, start: Pos) -> Res<()> {
        self.bump();
        let mut parts = vec![];
        let mut lit = String::new();
        loop {
            if self.i >= self.chars.len() || self.peek(0) == '\n' {
                return err_hint(
                    start,
                    "this text is never closed",
                    "add a \" at the end; write \\n for a line break inside text",
                );
            }
            let pos = self.pos;
            match self.bump() {
                '"' => break,
                '\\' => {
                    let e = if self.i < self.chars.len() { self.bump() } else { '\0' };
                    lit.push(match e {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '"' | '\\' | '{' | '}' => e,
                        _ => {
                            return err_hint(
                                pos,
                                "unknown escape in text",
                                "use \\n, \\t, \\r, \\\", \\\\, \\{ or \\}",
                            )
                        }
                    });
                }
                '}' => {
                    return err_hint(pos, "'}' in text has no matching '{'", "write \\} for a plain brace")
                }
                '{' => {
                    let code_pos = self.pos;
                    let mut code = String::new();
                    // What we are inside of: '}' for code, '"' for a text in it.
                    let mut inside = vec!['}'];
                    loop {
                        let c = self.peek(0);
                        if c == '\0' || c == '\n' || inside.len() > 100 {
                            return err_hint(pos, "'{' in text is never closed", "write \\{ for a plain brace");
                        }
                        let in_text = inside.last() == Some(&'"');
                        if inside.last() == Some(&c) {
                            inside.pop();
                            if inside.is_empty() {
                                self.bump();
                                break;
                            }
                        } else if c == '{' {
                            inside.push('}');
                        } else if c == '"' {
                            inside.push('"');
                        } else if c == '\\' && in_text && self.peek(1) != '\n' && self.peek(1) != '\0' {
                            code.push(self.bump());
                        }
                        code.push(self.bump());
                    }
                    if !lit.is_empty() {
                        parts.push(Part::Lit(std::mem::take(&mut lit)));
                    }
                    parts.push(Part::Code(code, code_pos));
                }
                c => lit.push(c),
            }
        }
        if !lit.is_empty() || parts.is_empty() {
            parts.push(Part::Lit(lit));
        }
        self.out.push(Token { tok: Tok::Text(parts), pos: start });
        Ok(())
    }
}
