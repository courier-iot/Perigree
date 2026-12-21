//! Errors, written for people first.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

#[derive(Debug)]
pub struct Error {
    pub pos: Pos,
    pub message: String,
    pub hint: Option<String>,
}

pub type Res<T> = Result<T, Box<Error>>;

pub fn err<T>(pos: Pos, message: impl Into<String>) -> Res<T> {
    Err(Box::new(Error { pos, message: message.into(), hint: None }))
}

pub fn err_hint<T>(pos: Pos, message: impl Into<String>, hint: impl Into<String>) -> Res<T> {
    Err(Box::new(Error { pos, message: message.into(), hint: Some(hint.into()) }))
}

impl Error {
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
