//! What 'dock bridge' and 'tool' stand for. A tool is an 'on' that an AI may use too, so each becomes two: the
//! ordinary one, and one that also knows who asked and gives an answer. The rest is Perigree, in bridge.peri.

use crate::ast::*;
use crate::error::{err, err_hint, remember, Pos, Res};
use crate::format::type_text;
use crate::parser::parse_file;
use std::collections::HashMap;

const BRIDGE: &str = include_str!("bridge.peri");
/// What the bridge itself needs.
const DOCKS: [&str; 5] = ["harbor", "clock", "files", "vault", "bridge"];
/// Docks that reach beyond the program, and single actions that can't be taken back.
const FAR: [&str; 3] = ["tools", "portal", "bridge"];
const FINAL: [(&str, &str); 7] =
    [("files", "remove"), ("files", "move"), ("phone", "install"), ("phone", "tell"), ("photos", "remove"), ("music", "remove"), ("vault", "drop")];

fn at(pos: Pos, kind: StmtKind) -> Stmt {
    Stmt { pos, blank_before: false, kind, trailing: None }
}

fn ex(pos: Pos, kind: ExprKind) -> Expr {
    Expr { pos, kind }
}

fn name(pos: Pos, n: &str) -> Expr {
    ex(pos, ExprKind::Name(n.into()))
}

fn words(pos: Pos, t: &str) -> Expr {
    ex(pos, ExprKind::Text(vec![TextPart::Lit(t.into())]))
}

fn member(pos: Pos, kind: MemberKind) -> Member {
    Member { pos, blank_before: false, kind, trailing: None }
}

fn typed(pos: Pos, n: &str, t: &str) -> Param {
    Param { pos, name: n.into(), ty: TypeName { pos, kind: TypeKind::Named(t.into()) } }
}

/// Go through all steps, also those inside others. What is given back takes a step's place.
fn each(block: &mut Block, change: &mut dyn FnMut(Stmt) -> Vec<Stmt>) {
    let old = std::mem::take(block);
    for mut s in old {
        match &mut s.kind {
            StmtKind::If(arms, last) => {
                arms.iter_mut().for_each(|a| each(&mut a.1, change));
                if let Some(b) = last {
                    each(b, change);
                }
            }
            StmtKind::Rescue(_, _, b) | StmtKind::While(_, b) | StmtKind::Orbit(b) | StmtKind::ForRange(_, _, _, b) | StmtKind::ForEach(_, _, b) => each(b, change),
            _ => {}
        }
        block.extend(change(s));
    }
}

/// The first thing that a tool shouldn't do without being asked, in these steps or in what they call.
/// 'known' has the functions as "name" and what bodies hear as ".name".
fn risky(block: &Block, known: &HashMap<String, Vec<Block>>, seen: &mut Vec<String>) -> Option<String> {
    let text = crate::format::format(&[Item { pos: Pos::default(), blank_before: false, kind: ItemKind::Mission(block.clone()), trailing: None }]);
    use crate::lexer::Tok;
    let tokens: Vec<Tok> = crate::lexer::lex(&text, Pos::default()).unwrap_or_default().into_iter().map(|t| t.tok).collect();
    let word = |t: &Tok| match t {
        Tok::Name(n) => Some(n.to_string()),
        Tok::Word(n) => Some(n.to_string()),
        _ => None,
    };
    for (i, t) in tokens.iter().enumerate() {
        let Some(what) = word(t) else { continue };
        let dot = i > 0 && matches!(tokens[i - 1], Tok::Sym("."));
        if dot && i > 1 {
            if let Some(dock) = word(&tokens[i - 2]) {
                if FAR.contains(&dock.as_str()) || FINAL.contains(&(dock.as_str(), what.as_str())) {
                    return Some(format!("{dock}.{what}"));
                }
            }
        }
        if !matches!(tokens.get(i + 1), Some(Tok::Sym("("))) {
            continue;
        }
        let what = if dot { format!(".{what}") } else { what };
        if let (Some(blocks), false) = (known.get(&what), seen.contains(&what)) {
            seen.push(what);
            if let Some(found) = blocks.iter().find_map(|b| risky(b, known, seen)) {
                return Some(found);
            }
        }
    }
    None
}

/// Text for inside JSON, and that JSON inside Perigree source.
fn quoted(t: &str) -> String {
    let mut out = String::from("\"");
    for c in t.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            c if (c as u32) < 32 => out.push(' '),
            c => out.push(c),
        }
    }
    out + "\""
}

fn source(t: &str) -> String {
    let mut out = String::from("\"");
    for c in t.chars() {
        match c {
            '"' | '\\' | '{' | '}' => out.extend(['\\', c]),
            '\n' => out += "\\n",
            c => out.push(c),
        }
    }
    out + "\""
}

/// What an AI's app has to send for a type.
fn schema(t: &TypeName, shapes: &HashMap<String, Vec<Param>>, open: &mut Vec<String>) -> Res<String> {
    Ok(match &t.kind {
        TypeKind::List(i) => format!("{{\"type\": \"array\", \"items\": {}}}", schema(i, shapes, open)?),
        TypeKind::Table(k, v) if matches!(&k.kind, TypeKind::Named(n) if n == "text") => {
            format!("{{\"type\": \"object\", \"additionalProperties\": {}}}", schema(v, shapes, open)?)
        }
        TypeKind::Named(n) => match n.as_str() {
            "whole" => "{\"type\": \"integer\"}".into(),
            "real" => "{\"type\": \"number\"}".into(),
            "text" => "{\"type\": \"string\"}".into(),
            "truth" => "{\"type\": \"boolean\"}".into(),
            n => match shapes.get(n) {
                Some(parts) if !open.contains(&n.to_string()) => {
                    open.push(n.into());
                    let out = object(parts, shapes, open)?;
                    open.pop();
                    out
                }
                _ => return err_hint(t.pos, format!("an AI can't send {n}"), "a tool takes text, numbers, truths, lists, tables by text, and shapes of those"),
            },
        },
        _ => return err_hint(t.pos, format!("an AI can't send {}", type_text(t)), "a tool takes text, numbers, truths, lists, tables by text, and shapes of those"),
    })
}

fn object(parts: &[Param], shapes: &HashMap<String, Vec<Param>>, open: &mut Vec<String>) -> Res<String> {
    let mut all = vec![];
    for p in parts {
        all.push(format!("{}: {}", quoted(&p.name), schema(&p.ty, shapes, open)?));
    }
    let needs: Vec<String> = parts.iter().map(|p| quoted(&p.name)).collect();
    Ok(format!("{{\"type\": \"object\", \"properties\": {{{}}}, \"required\": [{}], \"additionalProperties\": false}}", all.join(", "), needs.join(", ")))
}

/// Docks that are bodies written in Perigree: the dock, the body, what it is in, and the docks it needs itself.
const WRITTEN: [(&str, &str, &str, &[&str]); 2] =
    [("recall", "Recall", include_str!("recall.peri"), &["vault", "files", "forge"]), ("race", "Race", include_str!("race.peri"), &["clock"])];

fn written(items: &mut Vec<Item>, dock: &str, body: &str, source: &str, needs: &[&str]) -> Res<()> {
    let mut there: Vec<String> = vec![];
    for i in items.iter() {
        if let ItemKind::Dock(names) = &i.kind {
            there.extend(names.iter().map(|n| n.0.clone()));
        }
    }
    if !there.iter().any(|d| d == dock) {
        let own = items.iter().any(|i| matches!(&i.kind, ItemKind::Body(n, _) if n == body));
        for i in items.iter() {
            let (ItemKind::Mission(block) | ItemKind::Test(Test { block, .. })) = &i.kind else { continue };
            for s in block {
                if matches!(&s.kind, StmtKind::Create(_, e) if matches!(&e.kind, ExprKind::Launch(b, _) if b == body)) && !own {
                    return err_hint(s.pos, format!("a {body} needs its dock"), format!("add at the top: dock {dock}"));
                }
            }
        }
        return Ok(());
    }
    for i in items.iter_mut() {
        if let ItemKind::Dock(names) = &mut i.kind {
            if let Some(n) = names.iter().position(|n| n.0 == dock) {
                let pos = names.remove(n).1;
                names.extend(needs.iter().filter(|d| !there.contains(&d.to_string())).map(|d| (d.to_string(), pos)));
            }
        }
    }
    items.retain(|i| !matches!(&i.kind, ItemKind::Dock(names) if names.is_empty()));
    items.extend(parse_file(source, remember(&format!("Perigree's {dock}"), source)).map_err(|e| e.or_kind("syntax"))?);
    Ok(())
}

pub fn build(items: &mut Vec<Item>) -> Res<()> {
    for (dock, body, source, needs) in WRITTEN {
        written(items, dock, body, source, needs)?;
    }
    let wanted = items.iter().any(|i| matches!(&i.kind, ItemKind::Dock(names) if names.iter().any(|n| n.0 == "bridge")));
    if !wanted {
        for i in items.iter() {
            if let ItemKind::Body(_, ms) = &i.kind {
                if let Some(m) = ms.iter().find(|m| matches!(m.kind, MemberKind::Tool(_))) {
                    return err_hint(m.pos, "tools are for an AI, and nothing lets one in yet", "add at the top: dock bridge");
                }
            }
        }
        return Ok(());
    }
    // The docks that come with it, unless they are there already.
    let mut there: Vec<String> = vec![];
    for i in items.iter() {
        if let ItemKind::Dock(names) = &i.kind {
            there.extend(names.iter().map(|n| n.0.clone()));
        }
    }
    for i in items.iter_mut() {
        if let ItemKind::Dock(names) = &mut i.kind {
            if let Some(n) = names.iter().position(|n| n.0 == "bridge") {
                let pos = names.remove(n).1;
                names.extend(DOCKS.iter().filter(|d| **d != "bridge" && !there.contains(&d.to_string())).map(|d| (d.to_string(), pos)));
            }
        }
    }
    items.retain(|i| !matches!(&i.kind, ItemKind::Dock(names) if names.is_empty()));
    let mut shapes = HashMap::new();
    for i in items.iter() {
        if let ItemKind::Shape(n, ms) = &i.kind {
            shapes.insert(n.clone(), ms.iter().filter_map(|m| if let MemberKind::Typed(p) = &m.kind { Some(p.clone()) } else { None }).collect::<Vec<_>>());
        }
    }
    let mut known: HashMap<String, Vec<Block>> = HashMap::new();
    for i in items.iter() {
        match &i.kind {
            ItemKind::Fn(n, _, _, b) => known.entry(n.clone()).or_default().push(b.clone()),
            ItemKind::Body(_, ms) => {
                for m in ms {
                    match &m.kind {
                        MemberKind::On(n, _, b) => known.entry(format!(".{n}")).or_default().push(b.clone()),
                        MemberKind::Tool(t) => known.entry(format!(".{}", t.name)).or_default().push(t.block.clone()),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let (mut list, mut rules, mut made, mut seen) = (vec![], String::new(), vec![], HashMap::<String, String>::new());
    for i in items.iter_mut() {
        let ItemKind::Body(body, ms) = &mut i.kind else { continue };
        if !ms.iter().any(|m| matches!(m.kind, MemberKind::Tool(_))) {
            continue;
        }
        let place = i.pos;
        let (mut out, mut extra, mut arms) = (vec![], vec![], vec![]);
        for m in ms.drain(..) {
            let MemberKind::Tool(t) = m.kind else {
                out.push(m);
                continue;
            };
            let pos = m.pos;
            if let Some(other) = seen.insert(t.name.clone(), body.clone()) {
                return err_hint(pos, format!("{other} has a tool called '{}' already", t.name), "an AI sees all tools in one list, so each needs a name of its own");
            }
            if t.level != "ask" && !t.anyway {
                if let Some(what) = risky(&t.block, &known, &mut vec![]) {
                    return err_hint(
                        pos,
                        format!("nobody gets asked about '{}', but it uses {what}, which can do a lot of harm", t.name),
                        format!("make it 'tool ask', so that someone says yes each time. If you are sure: 'tool {} anyway'", t.level),
                    );
                }
            }
            if t.what.trim().is_empty() {
                return err(pos, format!("say what '{}' does, or an AI can't know when to use it", t.name));
            }
            let reads = t.level == "look";
            list.push(format!(
                "{{\"name\": {}, \"description\": {}, \"inputSchema\": {}, \"annotations\": {{\"readOnlyHint\": {reads}, \"destructiveHint\": {}, \"openWorldHint\": false}}}}",
                quoted(&t.name),
                quoted(&(t.what.clone() + if t.level == "ask" { " (The owner has to say yes each time.)" } else { "" })),
                object(&t.params, &shapes, &mut vec![])?,
                !reads
            ));
            rules += &format!("if tool == {} {{\nreturn BridgeRule {{ known = true, level = \"{}\", every = {:?} }}\n}}\n", source(&t.name), t.level, t.every);
            // The ordinary one: what it would tell an AI isn't of use to anyone here.
            let mut plain = t.block.clone();
            each(&mut plain, &mut |s| match s.kind {
                StmtKind::Return(Some(_)) | StmtKind::Fail(_) => vec![at(s.pos, StmtKind::Return(None))],
                _ => vec![s],
            });
            out.push(Member { pos, blank_before: m.blank_before, kind: MemberKind::On(t.name.clone(), t.params.clone(), plain), trailing: None });
            // And the one for the AI.
            let told = |pos: Pos, fine: bool, e: Expr| at(pos, StmtKind::Emit("told".into(), vec![name(pos, "lib_visit"), ex(pos, ExprKind::Truth(fine)), e]));
            let mut asked = t.block;
            each(&mut asked, &mut |s| match s.kind {
                StmtKind::Return(e) => vec![told(s.pos, true, e.unwrap_or_else(|| words(s.pos, "Done"))), at(s.pos, StmtKind::Return(None))],
                StmtKind::Fail(e) => vec![told(s.pos, false, e), at(s.pos, StmtKind::Return(None))],
                _ => vec![s],
            });
            if !matches!(asked.last().map(|s| &s.kind), Some(StmtKind::Return(_))) {
                asked.push(told(pos, true, words(pos, "Done")));
            }
            let mut params = vec![typed(pos, "lib_visit", "whole")];
            params.extend(t.params.iter().cloned());
            extra.push(member(pos, MemberKind::On(format!("lib_tool_{}", t.name), params, asked)));
            // Its values arrive as JSON. A shape reads them.
            let shape = format!("LibTool_{}", t.name);
            let mut code = String::new();
            for p in &t.params {
                code += &format!("if not has(lib_all.fields, {}) {{\nemit told(lib_visit, false, {})\nreturn\n}}\n", source(&p.name), source(&format!("'{}' is missing", p.name)));
            }
            if t.params.is_empty() {
                code += &format!("send self.lib_tool_{}(lib_visit)\n", t.name);
            } else {
                code += &format!("lib_v = read {shape} from lib_values else lib_problem {{\nemit told(lib_visit, false, \"these values don't fit: {{lib_problem}}\")\nreturn\n}}\n");
                let all: Vec<String> = t.params.iter().map(|p| format!("lib_v.{}", p.name)).collect();
                code += &format!("send self.lib_tool_{}(lib_visit, {})\n", t.name, all.join(", "));
                let fields = t.params.iter().map(|p| member(p.pos, MemberKind::Typed(p.clone()))).collect();
                made.push(Item { pos, blank_before: false, kind: ItemKind::Shape(shape, fields), trailing: None });
            }
            arms.push(format!("if tool == {} {{\n{code}}}\n", source(&t.name)));
        }
        let hear = format!(
            "body X {{\nemits told(visit: whole, fine: truth, words: text)\non tools(lib_visit: whole, tool: text, lib_values: text) {{\nlib_all = read_json(lib_values) else {{\nreturn\n}}\n{}}}\n}}\n",
            arms.concat()
        );
        let mut hear = parse_file(&hear, remember("the tools of this program", &hear)).expect("made well");
        if let ItemKind::Body(_, more) = &mut hear[0].kind {
            out.append(more);
        }
        for m in out.iter().filter(|m| matches!(&m.kind, MemberKind::Field(n, _) if n == "tools" || n == "told")) {
            return err(m.pos, format!("a body with tools has something of its own called 'tools' and 'told', in {body}"));
        }
        let _ = place;
        out.append(&mut extra);
        *ms = out;
    }
    // Its own signals get linked where it is launched.
    for i in items.iter_mut() {
        let ItemKind::Mission(block) = &mut i.kind else { continue };
        each(block, &mut |s| {
            let pos = s.pos;
            let dot = |a: &str, b: &str| ex(pos, ExprKind::Member(Box::new(name(pos, a)), b.into()));
            match &s.kind {
                StmtKind::Create(n, e) if matches!(&e.kind, ExprKind::Launch(b, _) if b == "Bridge") => {
                    let begin = ex(pos, ExprKind::Method(Box::new(name(pos, n)), "begin".into(), vec![]));
                    let more = vec![
                        at(pos, StmtKind::Link(dot("harbor", "asked"), dot(n, "asked"))),
                        at(pos, StmtKind::Link(dot("clock", "rang"), dot(n, "rang"))),
                        at(pos, StmtKind::Send(begin)),
                    ];
                    [vec![s], more].concat()
                }
                StmtKind::Link(from, to) => {
                    let back = match (&from.kind, &to.kind) {
                        (ExprKind::Member(b, called), ExprKind::Member(x, tools)) if called == "called" && tools == "tools" => Some(at(
                            pos,
                            StmtKind::Link(ex(pos, ExprKind::Member(x.clone(), "told".into())), ex(pos, ExprKind::Member(b.clone(), "told".into()))),
                        )),
                        _ => None,
                    };
                    let mut all = vec![s];
                    all.extend(back);
                    all
                }
                _ => vec![s],
            }
        });
    }
    let more = format!(
        "{BRIDGE}\nfn lib_bridge_tools() -> text {{\nreturn {}\n}}\nfn lib_bridge_rule(tool: text) -> BridgeRule {{\n{rules}return BridgeRule {{ known = false, level = \"off\", every = 0.0 }}\n}}\n",
        source(&format!("[{}]", list.join(", ")))
    );
    items.extend(parse_file(&more, remember("Perigree's bridge", &more)).map_err(|e| e.or_kind("syntax"))?);
    items.extend(made);
    Ok(())
}
