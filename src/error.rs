//! Errors, written for people first.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

#[derive(Debug)]
pub struct Error {
    pub pos: Pos,
    /// syntax, name, type, rule or running. Tools can rely on these words.
    pub kind: &'static str,
    pub message: String,
    pub hint: Option<String>,
}

pub type Res<T> = Result<T, Box<Error>>;

pub fn err<T>(pos: Pos, message: impl Into<String>) -> Res<T> {
    Err(Box::new(Error { pos, kind: "", message: message.into(), hint: None }))
}

pub fn err_hint<T>(pos: Pos, message: impl Into<String>, hint: impl Into<String>) -> Res<T> {
    Err(Box::new(Error { pos, kind: "", message: message.into(), hint: Some(hint.into()) }))
}

/// Say what kind of problem this is, unless it is already known.
pub fn kind<T>(kind: &'static str, r: Res<T>) -> Res<T> {
    r.map_err(|e| e.or_kind(kind))
}

fn json_text(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            '\r' => out += "\\r",
            '\t' => out += "\\t",
            c if (c as u32) < 0x20 => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

/// The same problems as data, for editors and AI tools.
pub fn to_json(file: &str, source: &str, problems: &[Error]) -> String {
    let list: Vec<String> = problems
        .iter()
        .map(|e| {
            let line = source.lines().nth((e.pos.line as usize).wrapping_sub(1)).unwrap_or("");
            format!(
                "\n    {{\"kind\": {}, \"line\": {}, \"column\": {}, \"message\": {}, \"hint\": {}, \"source\": {}}}",
                json_text(e.kind),
                e.pos.line,
                e.pos.col,
                json_text(&e.message),
                e.hint.as_deref().map_or("null".into(), json_text),
                json_text(line)
            )
        })
        .collect();
    let end = if list.is_empty() { "" } else { "\n  " };
    format!(
        "{{\n  \"perigee\": {},\n  \"file\": {},\n  \"ok\": {},\n  \"problems\": [{}{end}]\n}}\n",
        json_text(env!("CARGO_PKG_VERSION")),
        json_text(file),
        problems.is_empty(),
        list.join(",")
    )
}

impl Error {
    pub fn or_kind(mut self: Box<Self>, kind: &'static str) -> Box<Self> {
        if self.kind.is_empty() {
            self.kind = kind;
        }
        self
    }

    /// Show the message, the line it happened on and a pointer to the spot.
    pub fn render(&self, file: &str, source: &str) -> String {
        let mut out = format!("Problem: {}\n", self.message);
        out += &format!("  in {}, line {}, column {}\n", file, self.pos.line, self.pos.col);
        if let Some(line) = source.lines().nth(self.pos.line.saturating_sub(1) as usize) {
            let number = self.pos.line.to_string();
            // Keep tabs so the pointer lines up in any terminal.
            let pad: String = line
                .chars()
                .take(self.pos.col.saturating_sub(1) as usize)
                .map(|c| if c == '\t' { '\t' } else { ' ' })
                .collect();
            out += &format!("\n  {} | {}\n", number, line);
            out += &format!("  {} | {}^\n", " ".repeat(number.len()), pad);
        }
        if let Some(hint) = &self.hint {
            out += &format!("\nTry: {}\n", hint);
        }
        out
    }
}
