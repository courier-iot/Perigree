//! Puts a program together from its own file and the ones it uses.

use crate::ast::{Item, ItemKind, MemberKind, TypeKind, TypeName};
use crate::error::{err, err_hint, remember, Error, Res};
use crate::format::{format, type_text};
use crate::lexer::{lex, Part, Tok, Token};
use crate::parser::{parse, parse_file};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const LIBRARY: &str = concat!(include_str!("library.peri"), "\n", include_str!("guide.peri"));

/// What the library has, for "did you mean" hints.
pub const LIBRARY_NAMES: &[&str] = &[
    "floor", "power", "exp", "log", "raise", "angle", "replace", "upper", "lower", "date_of", "time_of", "read_time", "read_json", "json_at",
    "json_text", "json_number", "json_whole", "json_truth", "json_list", "json_quote", "write_json", "pieces_of", "calls_of", "guide_of", "answer_begin", "answer_needs",
    "answer_scores", "answer_add", "answer_text", "secret", "reveal", "save_safely",
];

/// All parts of a program. What a used file holds comes where it is used. The
/// parts of the library it needs come last; the number says where they start.
/// Tests only come along when they are wanted: they never end up in a program.
pub fn load(file: &str, source: &str, tests: bool) -> Result<(Vec<Item>, usize), Vec<Error>> {
    let items = parse(source).map_err(|e| vec![*e.or_kind("syntax")])?;
    let mut all = Loader { seen: vec![], docks: vec![], out: vec![] };
    all.seen.extend(Path::new(file).canonicalize());
    all.take(items, Path::new(file), false).map_err(|e| vec![*e.or_kind("rule")])?;
    if !tests {
        all.out.retain(|i| !matches!(i.kind, ItemKind::Test(_)));
    }
    let own = all.out.len();
    crate::bridge::build(&mut all.out).map_err(|e| vec![*e.or_kind("rule")])?;
    add_library(&mut all.out).map_err(|e| vec![*e.or_kind("name")])?;
    Ok((all.out, own))
}

/// Every name in some source, also inside texts.
fn names_in(tokens: &[Token], out: &mut HashSet<String>) {
    for t in tokens {
        match &t.tok {
            Tok::Name(n) => {
                out.insert(n.clone());
            }
            Tok::Text(parts) => {
                for p in parts {
                    if let Part::Code(code, pos) = p {
                        names_in(&lex(code, *pos).unwrap_or_default(), out);
                    }
                }
            }
            _ => {}
        }
    }
}

fn names_of(item: &Item) -> HashSet<String> {
    let mut out = HashSet::new();
    names_in(&lex(&format(std::slice::from_ref(item)), item.pos).unwrap_or_default(), &mut out);
    out
}

fn own_name(item: &Item) -> Option<&str> {
    match &item.kind {
        ItemKind::Fn(n, ..) | ItemKind::Shape(n, _) | ItemKind::Body(n, _) => Some(n),
        _ => None,
    }
}

fn add_library(items: &mut Vec<Item>) -> Res<()> {
    let mut wanted: HashSet<String> = HashSet::new();
    items.iter().for_each(|i| wanted.extend(names_of(i)));
    let mine: HashSet<String> = items.iter().filter_map(|i| own_name(i).map(String::from)).collect();
    let (writes, reads) = (wanted.contains("to_json"), wanted.contains("read") && wanted.contains("from"));
    if wanted.contains("sort") {
        wanted.extend(["text", "whole", "real"].map(|t| format!("lib_sort_{t}")));
    }
    let mut made = String::new();
    if writes || reads {
        made = json_functions(items, writes, reads);
        wanted.extend(["read_json", "json_quote", "lib_json_to_whole", "lib_json", "Json"].map(String::from));
    }
    let mut library = parse_file(LIBRARY, remember("Perigree's library", LIBRARY)).expect("the library is valid");
    if !made.is_empty() {
        let extra = parse_file(&made, remember("Perigree's JSON support", &made)).expect("made well");
        for i in &extra {
            wanted.extend(names_of(i));
            wanted.extend(own_name(i).map(String::from));
        }
        library.extend(extra);
    }
    let mut needed = vec![false; library.len()];
    loop {
        let mut more = false;
        for (n, item) in library.iter().enumerate() {
            let Some(name) = own_name(item) else { continue };
            if needed[n] || !wanted.contains(name) || mine.contains(name) {
                continue;
            }
            needed[n] = true;
            more = true;
            wanted.extend(names_of(item));
        }
        if !more {
            break;
        }
    }
    // The library's functions must get the library's own shapes and helpers.
    for (n, item) in library.iter().enumerate() {
        for name in own_name(item).filter(|_| needed[n]).into_iter().flat_map(|_| names_of(item)) {
            let shape = ["Json", "Date", "Pieces", "Guide", "Answer", "Secret", "json_at", "json_quote", "write_json", "read_json"].contains(&name.as_str());
            if shape && mine.contains(&name) {
                let pos = items.iter().find(|i| own_name(i) == Some(&name)).map(|i| i.pos).unwrap_or_default();
                return err_hint(
                    pos,
                    format!("Perigree has a '{name}' of its own, which this program uses too"),
                    "give yours another name",
                );
            }
        }
    }
    let mut keep = needed.into_iter();
    library.retain(|_| keep.next().unwrap());
    items.extend(library);
    Ok(())
}

/// Write the functions that turn this program's types into JSON and back.
fn json_functions(items: &[Item], writes: bool, reads: bool) -> String {
    let shapes: Vec<(&str, Vec<(&str, &TypeName)>)> = items
        .iter()
        .filter_map(|i| {
            let ItemKind::Shape(name, members) = &i.kind else { return None };
            let fields = members.iter().filter_map(|m| match &m.kind {
                MemberKind::Typed(p) => Some((p.name.as_str(), &p.ty)),
                _ => None,
            });
            Some((name.as_str(), fields.collect()))
        })
        .collect();
    let named = |n: &str| TypeName { pos: Default::default(), kind: TypeKind::Named(n.into()) };
    let list = |t: TypeName| TypeName { pos: Default::default(), kind: TypeKind::List(Box::new(t)) };
    let table = |k: &str, t: TypeName| TypeName {
        pos: Default::default(),
        kind: TypeKind::Table(Box::new(named(k)), Box::new(t)),
    };
    let mut todo: Vec<TypeName> = vec![];
    for n in ["whole", "real", "text", "truth"].into_iter().chain(shapes.iter().map(|s| s.0)) {
        todo.extend([named(n), list(named(n)), table("text", named(n)), table("whole", named(n))]);
    }
    todo.extend(shapes.iter().flat_map(|s| s.1.iter().map(|f| f.1.clone())));
    let mut seen: Vec<String> = vec![];
    let mut out = String::new();
    while let Some(t) = todo.pop() {
        let name = type_text(&t);
        if seen.contains(&name) || !can_be_json(&t, &shapes, &mut vec![]) {
            continue;
        }
        let id = |t: &TypeName| type_text(t).replace(' ', "_");
        let me = id(&t);
        let (write, read) = match &t.kind {
            TypeKind::Numbers(_) => unreachable!("not in JSON"),
            TypeKind::Named(n) if n == "text" => ("return json_quote(v)".into(), PLAIN.replace("KIND", "text").replace("ZERO", "\"\"").replace("VALUE", "j.text")),
            TypeKind::Named(n) if n == "truth" => ("return \"{v}\"".into(), PLAIN.replace("KIND", "truth").replace("ZERO", "false").replace("VALUE", "j.text == \"true\"")),
            TypeKind::Named(n) if n == "whole" => (
                "return \"{v}\"".into(),
                "if j.kind == \"nothing\" {\nreturn 0\n}\nn = lib_json_to_whole(j) else problem {\nfail problem\n}\nreturn n".into(),
            ),
            TypeKind::Named(n) if n == "real" => (
                "if v - v != 0.0 {\nreturn \"null\"\n}\nreturn \"{v}\"".into(),
                PLAIN.replace("KIND", "number").replace("ZERO", "0.0").replace("VALUE", "to_real(j.text)"),
            ),
            TypeKind::Named(n) => {
                let fields = &shapes.iter().find(|s| s.0 == n).expect("a shape").1;
                let mut write = String::new();
                let mut read = String::from("if j.kind != \"table\" and j.kind != \"nothing\" {\nfail \"this isn't a table but a {j.kind}\"\n}\n");
                let mut parts = vec![];
                let mut inits = vec![];
                for (i, (f, ty)) in fields.iter().enumerate() {
                    todo.push((*ty).clone());
                    write += &format!("p{i} = lib_to_json_{}(v.{f})\n", id(ty));
                    parts.push(format!("\\\"{f}\\\":{{p{i}}}"));
                    read += &format!("p{i} = lib_from_json_{}(j.fields[\"{f}\"] else lib_json(\"nothing\", \"\")) else problem {{\nfail \"'{f}': {{problem}}\"\n}}\n", id(ty));
                    inits.push(format!("{f} = p{i}"));
                }
                write += &format!("return \"\\{{{}\\}}\"", parts.join(","));
                read += &format!("return {n} {{ {} }}", inits.join(", "));
                (write, read)
            }
            TypeKind::List(inner) => {
                todo.push((**inner).clone());
                (
                    format!("parts = [] of text\nfor x in v {{\nadd lib_to_json_{}(x) to parts\n}}\nreturn \"[{{join(parts, \",\")}}]\"", id(inner)),
                    format!("if j.kind != \"list\" and j.kind != \"nothing\" {{\nfail \"this isn't a list but a {{j.kind}}\"\n}}\nout = [] of {}\nfor x in j.items {{\ny = lib_from_json_{}(x) else problem {{\nfail \"item {{length(out)}}: {{problem}}\"\n}}\nadd y to out\n}}\nreturn out", type_text(inner), id(inner)),
                )
            }
            TypeKind::Table(key, inner) => {
                todo.push((**inner).clone());
                let whole = type_text(key) == "whole";
                let (to_key, from_key) = if whole {
                    ("\"\\\"{k}\\\"\"", "to_whole(k) else {\nfail \"'{k}' isn't a whole number\"\n}")
                } else {
                    ("json_quote(k)", "k")
                };
                (
                    format!("parts = [] of text\nfor k in keys(v) {{\na = {to_key}\nadd \"{{a}}:{{lib_to_json_{}(v[k])}}\" to parts\n}}\nreturn \"\\{{{{join(parts, \",\")}}\\}}\"", id(inner)),
                    format!("if j.kind != \"table\" and j.kind != \"nothing\" {{\nfail \"this isn't a table but a {{j.kind}}\"\n}}\nout = {name}\nfor k in keys(j.fields) {{\na = {from_key}\ny = lib_from_json_{}(j.fields[k]) else problem {{\nfail \"'{{k}}': {{problem}}\"\n}}\nset out[a] = y\n}}\nreturn out", id(inner)),
                )
            }
        };
        if writes {
            out += &format!("fn lib_to_json_{me}(v: {name}) -> text {{\n{write}\n}}\n");
        }
        if reads {
            out += &format!("fn lib_from_json_{me}(j: Json) -> {name} {{\n{read}\n}}\n");
            out += &format!("fn lib_read_{me}(t: text) -> {name} {{\nj = read_json(t) else problem {{\nfail problem\n}}\nv = lib_from_json_{me}(j) else problem {{\nfail problem\n}}\nreturn v\n}}\n");
        }
        seen.push(name);
    }
    out
}

/// How simple values are read.
const PLAIN: &str = "if j.kind == \"nothing\" {\nreturn ZERO\n}\nif j.kind != \"KIND\" {\nfail \"this isn't a KIND but a {j.kind}\"\n}\nreturn VALUE";

/// Bodies can't be written out, and neither can shapes that hold them.
fn can_be_json(t: &TypeName, shapes: &[(&str, Vec<(&str, &TypeName)>)], open: &mut Vec<String>) -> bool {
    match &t.kind {
        TypeKind::Numbers(_) => false,
        TypeKind::List(inner) => can_be_json(inner, shapes, open),
        TypeKind::Table(_, inner) => can_be_json(inner, shapes, open),
        TypeKind::Named(n) => {
            if ["whole", "real", "text", "truth"].contains(&n.as_str()) || open.contains(n) {
                return true;
            }
            open.push(n.clone());
            shapes.iter().find(|s| s.0 == n).is_some_and(|s| s.1.iter().all(|f| can_be_json(f.1, shapes, open)))
        }
    }
}

struct Loader {
    /// Files that are in already.
    seen: Vec<PathBuf>,
    docks: Vec<String>,
    out: Vec<Item>,
}

impl Loader {
    fn take(&mut self, items: Vec<Item>, file: &Path, used: bool) -> Res<()> {
        for mut item in items {
            match &mut item.kind {
                ItemKind::Use(name) => {
                    let path = file.parent().unwrap_or(Path::new("")).join(&*name);
                    let source = match std::fs::read_to_string(&path) {
                        Ok(s) => s,
                        Err(e) => return err(item.pos, format!("I can't read \"{name}\": {e}")),
                    };
                    let real = path.canonicalize().unwrap_or(path.clone());
                    if self.seen.contains(&real) {
                        continue;
                    }
                    self.seen.push(real);
                    let shown = path.to_string_lossy().replace('\\', "/");
                    let inside = parse_file(&source, remember(&shown, &source)).map_err(|e| e.or_kind("syntax"))?;
                    self.take(inside, &path, true)?;
                }
                ItemKind::Mission(_) if used => {
                    return err_hint(
                        item.pos,
                        "only the program's own file has a mission, and this one is used by another",
                        "move the steps to a function or body that the program can use",
                    );
                }
                ItemKind::Dock(names) => {
                    // Several files may ask for the same dock.
                    if used {
                        names.retain(|n| !self.docks.contains(&n.0));
                    } else {
                        let taken: Vec<String> = self.docks.clone();
                        names.retain(|n| !taken.contains(&n.0) || self.own(&n.0));
                    }
                    self.docks.extend(names.iter().map(|n| n.0.clone()));
                    if !names.is_empty() {
                        self.out.push(item);
                    }
                }
                _ => self.out.push(item),
            }
        }
        Ok(())
    }

    /// Whether the program's own file asked for this dock, so again is a mistake.
    fn own(&self, dock: &str) -> bool {
        self.out.iter().any(|i| {
            i.pos.file == 0 && matches!(&i.kind, ItemKind::Dock(names) if names.iter().any(|n| n.0 == dock))
        })
    }
}
