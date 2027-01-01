//! Simple repairs for mistakes that have one sensible answer, and the facts about the language as data. Both are
//! mostly for an AI, or for an editor that offers them with a button.
//!
//! What is offered was tried first: a repair only counts if its problem is gone and nothing before it got worse.

use crate::error::{json_text, Error};
use crate::{check, load};

pub struct Fix {
    pub line: u32,
    pub col: u32,
    pub problem: String,
    pub what: String,
    pub before: String,
    pub after: String,
}

fn problems(file: &str, source: &str) -> Vec<Error> {
    match load::load(file, source, true) {
        Err(e) => e,
        Ok((items, _)) => check::check(&items).err().unwrap_or_default(),
    }
}

/// Where a line and column are in the source, in bytes.
fn place(source: &str, line: u32, col: u32) -> Option<usize> {
    let start: usize = source.split_inclusive('\n').take(line.checked_sub(1)? as usize).map(str::len).sum();
    let rest = source.get(start..)?;
    let line = rest.split('\n').next()?;
    let at = line.char_indices().map(|c| c.0).chain([line.len()]).nth(col.checked_sub(1)? as usize)?;
    Some(start + at)
}

fn in_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The end of a value that begins here: a number, a text or a name with what belongs to it.
fn value_end(source: &str, at: usize) -> usize {
    let bytes = source.as_bytes();
    let mut i = at;
    let mut open = 0;
    let mut quoted = false;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if quoted => i += 1,
            b'"' => {
                quoted = !quoted;
                if !quoted && open == 0 {
                    return i + 1;
                }
            }
            _ if quoted => {}
            b'(' | b'[' => open += 1,
            b')' | b']' if open > 0 => open -= 1,
            b')' | b']' | b',' | b'\n' | b'}' | b' ' if open == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

/// The beginning of a value that ends here.
fn value_start(source: &str, end: usize) -> usize {
    let bytes = source.as_bytes();
    let mut i = end;
    let mut open = 0;
    while i > 0 {
        match bytes[i - 1] {
            b')' | b']' => open += 1,
            b'(' | b'[' if open > 0 => open -= 1,
            b'(' | b'[' | b',' | b'\n' | b'{' | b' ' if open == 0 => return i,
            _ => {}
        }
        i -= 1;
    }
    i
}

fn as_real(value: &str) -> String {
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        format!("{value}.0")
    } else if value.starts_with('(') && value.ends_with(')') {
        format!("to_real{value}")
    } else {
        format!("to_real({value})")
    }
}

fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let rest = &text[text.find(from)? + from.len()..];
    Some(&rest[..rest.find(to)?])
}

/// What could mend this: a few words, and the source after it.
fn ideas(source: &str, e: &Error) -> Vec<(String, String)> {
    let mut out = vec![];
    let Some(at) = place(source, e.pos.line, e.pos.col) else { return out };
    let hint = e.hint.clone().unwrap_or_default();
    let mut swap = |from: usize, to: usize, new: &str, what: String| out.push((what, format!("{}{new}{}", &source[..from], &source[to..])));
    let name_end = |from: usize| from + source[from..].find(|c| !in_name(c)).unwrap_or(source.len() - from);
    if let Some(right) = between(&hint, "did you mean '", "'") {
        // It can be the name here, or one a little further on in this line.
        // Nearly the same says little about names of one or two letters.
        if let Some(wrong) = between(&e.message, "'", "'").filter(|w| w.chars().count() > 2) {
            let line_end = at + source[at..].find('\n').unwrap_or(source.len() - at);
            if let Some(n) = source[at..line_end].match_indices(wrong).map(|m| at + m.0).find(|n| name_end(*n) == n + wrong.len()) {
                swap(n, n + wrong.len(), right, format!("write '{right}' instead of '{wrong}'"));
            }
        }
    }
    if let (Some(wrong), Some(all)) = (between(&e.message, " dock has no '", "'"), hint.strip_prefix("it has: ")) {
        let names: Vec<&str> = all.split(", ").flat_map(|n| n.split(" and ")).collect();
        if let Some(right) = check::closest_name(wrong, &names) {
            if let Some(n) = source[at..].find(&format!(".{wrong}")).map(|n| at + n + 1) {
                swap(n, n + wrong.len(), right, format!("write '{right}' instead of '{wrong}'"));
            }
        }
    }
    if e.message.contains("must be real, but this is whole") {
        let end = value_end(source, at);
        swap(at, end, &as_real(&source[at..end]), "make it a real number".into());
    }
    if e.message.contains(" must be text, but this is ") {
        let end = value_end(source, at);
        swap(at, end, &format!("\"{{{}}}\"", &source[at..end]), "put it inside a text".into());
    }
    if e.message.contains("can't mix whole and real") || e.message.contains("can't mix real and whole") {
        if e.message.contains("mix whole") {
            let end = source[..at].trim_end().len();
            let start = value_start(source, end);
            swap(start, end, &as_real(&source[start..end]), "make the first number a real one".into());
        } else {
            let after = at + source[at..].find(|c: char| !"+-*/<>=!mod".contains(c)).unwrap_or(1);
            let start = after + (source[after..].len() - source[after..].trim_start().len());
            let end = value_end(source, start);
            swap(start, end, &as_real(&source[start..end]), "make the second number a real one".into());
        }
    }
    if e.message.ends_with("already exists") && hint.contains("write: set ") {
        swap(at, at, "set ", "change the one that is there, with 'set'".into());
    }
    if e.message.ends_with(" to change") {
        if let Some(n) = source[..at].rfind("set ") {
            swap(n, n + 4, "", "create it, without 'set'".into());
        }
    }
    if let Some(dock) = hint.strip_prefix("add this at the top: dock ") {
        let what = format!("ask for the {dock} dock");
        match source.lines().position(|l| l.starts_with("dock ")).and_then(|n| place(source, n as u32 + 1, 1)) {
            Some(n) => {
                let line = &source[n..n + source[n..].find('\n').unwrap_or(source.len() - n)];
                let end = n + line.find("//").map_or(line, |c| &line[..c]).trim_end().len();
                swap(end, end, &format!(", {dock}"), what);
            }
            None => swap(0, 0, &format!("dock {dock}\n\n"), what),
        }
    }
    if e.message.contains("but found '='") && source[at..].starts_with('=') {
        swap(at, at + 1, "==", "compare with '=='".into());
    }
    out
}

fn better(old: &[Error], new: &[Error], mended: &Error) -> bool {
    if new.is_empty() || old[0].kind != "syntax" && new[0].kind != "syntax" && new.len() < old.len() {
        return true;
    }
    // This one is gone, and what shows now was hidden behind it, further down.
    if old[0].kind != "syntax" && new[0].kind != "syntax" {
        let same = |a: &Error, b: &Error| a.message == b.message && a.pos.line == b.pos.line;
        return !new.iter().any(|e| same(e, mended)) && new.iter().filter(|e| !old.iter().any(|o| same(o, e))).all(|e| (e.pos.line, e.pos.col) > (mended.pos.line, mended.pos.col));
    }
    // Reading stops at the first mistake in how it is written, so there it counts how far it gets.
    old[0].kind == "syntax" && (new[0].kind != "syntax" || (new[0].pos.line, new[0].pos.col) > (old[0].pos.line, old[0].pos.col))
}

/// Mend what can be mended. Gives the new source, what was done, and what is left.
pub fn mend(file: &str, source: &str) -> (String, Vec<Fix>, Vec<Error>) {
    let (mut now, mut fixes) = (source.to_string(), vec![]);
    let mut left = problems(file, &now);
    let mut seen = vec![now.clone()];
    'again: while !left.is_empty() && fixes.len() < 200 {
        for e in left.iter().filter(|e| e.pos.file == 0) {
            for (what, new) in ideas(&now, e) {
                let after = problems(file, &new);
                if better(&left, &after, e) && !seen.contains(&new) {
                    seen.push(new.clone());
                    let line = |s: &str, n: u32| s.lines().nth(n as usize - 1).unwrap_or("").to_string();
                    // A dock goes into another line than the one with the problem.
                    let n = now.lines().zip(new.lines()).position(|(a, b)| a != b).map_or(e.pos.line, |n| n as u32 + 1);
                    fixes.push(Fix { line: n, col: e.pos.col, problem: e.message.clone(), what, before: line(&now, n), after: line(&new, n) });
                    now = new;
                    left = after;
                    continue 'again;
                }
            }
        }
        break;
    }
    (now, fixes, left)
}

pub fn to_json(file: &str, source: &str, fixes: &[Fix], left: &[Error]) -> String {
    let all: Vec<String> = fixes
        .iter()
        .map(|f| {
            format!(
                "\n    {{\"line\": {}, \"column\": {}, \"problem\": {}, \"what\": {}, \"before\": {}, \"after\": {}}}",
                f.line, f.col, json_text(&f.problem), json_text(&f.what), json_text(&f.before), json_text(&f.after)
            )
        })
        .collect();
    let end = if all.is_empty() { "" } else { "\n  " };
    let rest = crate::error::to_json(file, source, left);
    let from = rest.find("  \"problems\"").expect("it has them");
    format!(
        "{{\n  \"perigree\": \"{}\",\n  \"file\": {},\n  \"ok\": {},\n  \"fixes\": [{}{end}],\n  \"source\": {},\n{}",
        env!("CARGO_PKG_VERSION"), json_text(file), left.is_empty(), all.join(","), json_text(source), &rest[from..]
    )
}

// ---- the language as data ----

/// The words of a table row that is about this action or signal.
fn about(spec: &str, name: &str) -> Option<String> {
    let row = spec.lines().find(|l| l.starts_with("| ") && (l.contains(&format!("`{name}(")) || l.contains(&format!("`{name}`"))) && l.split(" | ").next().is_some_and(|c| c.contains(name)))?;
    let words = row.split_once(" | ")?.1.trim_end_matches('|').trim().replace(" | ", ". ");
    Some(words.replace('`', ""))
}

pub fn facts() -> String {
    let spec = crate::kept::text("SPEC.md");
    let (actions, signals) = crate::ACTIONS.split_once("\n\n").expect("both");
    let one = |line: &str| {
        let name = line.split('(').next().unwrap_or(line);
        let gives = check::gives_named(name).map_or(String::new(), |g| format!(", \"gives\": {}", json_text(&g)));
        let words = about(spec, name).map_or(String::new(), |w| format!(", \"about\": {}", json_text(&w)));
        let fails = check::can_fail_named(name);
        format!("\n    {{\"name\": {}, \"form\": {}{gives}, \"can_fail\": {fails}{words}}}", json_text(name), json_text(line))
    };
    let list = |part: &str| part.lines().filter(|l| !l.trim().is_empty()).map(one).collect::<Vec<_>>().join(",");
    let docks: Vec<String> = check::dock_names().map(|(n, has)| format!("\n    {{\"name\": {}, \"has\": {}}}", json_text(n), json_text(has))).collect();
    let mut chapters = vec![];
    for part in spec.split("\n## ").skip(1) {
        let (title, words) = part.split_once('\n').unwrap_or((part, ""));
        let examples: Vec<String> = words.split("```").skip(1).step_by(2).map(|e| json_text(e.trim_start_matches(|c: char| c.is_alphabetic()).trim_matches('\n'))).collect();
        chapters.push(format!("\n    {{\"title\": {}, \"text\": {}, \"examples\": [{}]}}", json_text(title), json_text(words.trim()), examples.join(", ")));
    }
    let words = |all: &[&str]| all.iter().map(|w| json_text(w)).collect::<Vec<_>>().join(", ");
    format!(
        "{{\n  \"perigree\": \"{}\",\n  \"types\": [{}],\n  \"field_kinds\": [{}],\n  \"reserved_words\": [{}],\n  \"special_where_they_start\": [{}],\n  \"kinds_of_problems\": [{}],\n  \"docks\": [{}\n  ],\n  \"actions\": [{}\n  ],\n  \"signals\": [{}\n  ],\n  \"chapters\": [{}\n  ]\n}}\n",
        env!("CARGO_PKG_VERSION"),
        words(&["whole", "real", "text", "truth", "list of T", "table of text to T", "table of whole to T", "field of K", "a shape", "a body"]),
        words(&crate::core::NUMS.map(|n| n.0)),
        words(crate::lexer::WORDS),
        words(&["use", "table", "remove", "fail", "read", "crew", "field", "tool", "test", "pledge"]),
        words(&["syntax", "name", "type", "rule", "running"]),
        docks.join(","),
        list(actions),
        list(signals),
        chapters.join(",")
    )
}
