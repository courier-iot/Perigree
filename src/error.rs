//! Errors, written for people first.

use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
    /// 0 for the program's own file, or which of the files it uses.
    pub file: u32,
}

/// Names and contents of the files a program uses, for showing problems.
static USED: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);

/// Remember a file. Gives the number for places in it.
pub fn remember(name: &str, source: &str) -> u32 {
    let mut used = USED.lock().unwrap();
    used.push((name.into(), source.into()));
    used.len() as u32
}

/// Whether a place is in what Perigree adds to a program by itself.
pub fn built_in(pos: Pos) -> bool {
    pos.file > 0 && USED.lock().unwrap()[pos.file as usize - 1].0.starts_with("Perigree's ")
}

/// The file a place is in, given the program's own.
pub fn whose(pos: Pos, file: &str, source: &str) -> (String, String) {
    match pos.file {
        0 => (file.into(), source.into()),
        n => USED.lock().unwrap()[n as usize - 1].clone(),
    }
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

pub fn json_text(s: &str) -> String {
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
            let (name, source) = whose(e.pos, file, source);
            let line = source.lines().nth((e.pos.line as usize).wrapping_sub(1)).unwrap_or("");
            format!(
                "\n    {{\"kind\": {}, \"line\": {}, \"column\": {}, \"message\": {}, \"hint\": {}, \"source\": {}, \"file\": {}}}",
                json_text(e.kind),
                e.pos.line,
                e.pos.col,
                json_text(&e.message),
                e.hint.as_deref().map_or("null".into(), json_text),
                json_text(line),
                json_text(&name)
            )
        })
        .collect();
    let end = if list.is_empty() { "" } else { "\n  " };
    format!(
        "{{\n  \"perigree\": {},\n  \"file\": {},\n  \"ok\": {},\n  \"problems\": [{}{end}]\n}}\n",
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
        let hint = self.hint.as_ref().map(|h| format!("\nTry: {h}\n")).unwrap_or_default();
        format!("Problem: {}{}{hint}", self.message, location(self.pos, file, source))
    }
}

/// Where a problem is, starting with the line break after its message.
pub fn location(pos: Pos, file: &str, source: &str) -> String {
    let (file, source) = whose(pos, file, source);
    if pos.line == 0 {
        return format!("\n  in {file}\n");
    }
    let mut out = format!("\n  in {file}, line {}, column {}\n", pos.line, pos.col);
    if let Some(line) = source.lines().nth(pos.line as usize - 1) {
        let number = pos.line.to_string();
        // Keep tabs so the pointer lines up in any terminal.
        let pad: String = line
            .chars()
            .take(pos.col.saturating_sub(1) as usize)
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();
        out += &format!("\n  {number} | {line}\n");
        out += &format!("  {} | {pad}^\n", " ".repeat(number.len()));
    }
    out
}
