//! Lets an AI app use the boards on someone's desk: write a program to one and read what it says.
//!
//! It speaks MCP, an open standard for this, over the web. Only this computer can reach it directly;
//! a tunnel like Tailscale's Funnel gives it a public address. Everyone who uses it needs a key, it can
//! only do things with boards, it shows all that is done, and it ends by itself.
//!
//! A phone can lend its board: 'perigree lend' there asks here, over the Tailscale network, what to do.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The version of MCP without sessions, and those before it, which begin with 'initialize'.
const NEW: &str = "2026-07-28";
const OLD: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
/// The most that someone may send: a program and some words around it.
const MOST_BODY: usize = 1 << 20;
const MOST_HEAD: usize = 16 << 10;
/// The most that is kept of what a program says.
const MOST_SAID: usize = 20_000;
const KINDS: [&str; 3] = ["uno", "esp32-c3", "esp32"];
const PORT: u16 = 8787;

// ---- JSON ----

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Nothing,
    Truth(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

impl Json {
    pub fn read(text: &str) -> Option<Json> {
        let mut r = Reader { bytes: text.as_bytes(), at: 0 };
        let value = r.value(0)?;
        r.space();
        (r.at == r.bytes.len()).then_some(value)
    }

    fn get(&self, name: &str) -> &Json {
        match self {
            Json::Map(all) => all.iter().find(|p| p.0 == name).map_or(&Json::Nothing, |p| &p.1),
            _ => &Json::Nothing,
        }
    }

    fn text(&self) -> Option<&str> {
        if let Json::Text(t) = self { Some(t) } else { None }
    }

    fn number(&self) -> Option<f64> {
        if let Json::Number(n) = self { Some(*n) } else { None }
    }

    pub fn write(&self) -> String {
        match self {
            Json::Nothing => "null".into(),
            Json::Truth(t) => t.to_string(),
            Json::Number(n) => n.to_string(),
            Json::Text(t) => quoted(t),
            Json::List(all) => format!("[{}]", all.iter().map(Json::write).collect::<Vec<_>>().join(",")),
            Json::Map(all) => format!("{{{}}}", all.iter().map(|(k, v)| format!("{}:{}", quoted(k), v.write())).collect::<Vec<_>>().join(",")),
        }
    }
}

fn quoted(t: &str) -> String {
    let mut out = String::from('"');
    for c in t.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            c if (c as u32) < 32 || c == '\u{7f}' => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn text(t: impl Into<String>) -> Json {
    Json::Text(t.into())
}

fn map(all: Vec<(&str, Json)>) -> Json {
    Json::Map(all.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        while self.bytes.get(self.at).is_some_and(|b| b" \t\r\n".contains(b)) {
            self.at += 1;
        }
    }

    fn take(&mut self, what: &str) -> Option<()> {
        self.bytes[self.at..].starts_with(what.as_bytes()).then(|| self.at += what.len())
    }

    fn value(&mut self, deep: usize) -> Option<Json> {
        // Nobody needs more, and each level takes some of the stack.
        if deep > 40 {
            return None;
        }
        self.space();
        match *self.bytes.get(self.at)? {
            b'n' => self.take("null").map(|_| Json::Nothing),
            b't' => self.take("true").map(|_| Json::Truth(true)),
            b'f' => self.take("false").map(|_| Json::Truth(false)),
            b'"' => self.words().map(Json::Text),
            b'[' => {
                self.at += 1;
                let mut all = vec![];
                loop {
                    self.space();
                    if all.is_empty() && self.take("]").is_some() {
                        return Some(Json::List(all));
                    }
                    all.push(self.value(deep + 1)?);
                    self.space();
                    if self.take("]").is_some() {
                        return Some(Json::List(all));
                    }
                    self.take(",")?;
                }
            }
            b'{' => {
                self.at += 1;
                let mut all: Vec<(String, Json)> = vec![];
                loop {
                    self.space();
                    if all.is_empty() && self.take("}").is_some() {
                        return Some(Json::Map(all));
                    }
                    let name = self.words()?;
                    self.space();
                    self.take(":")?;
                    let value = self.value(deep + 1)?;
                    all.push((name, value));
                    self.space();
                    if self.take("}").is_some() {
                        return Some(Json::Map(all));
                    }
                    self.take(",")?;
                }
            }
            _ => {
                let start = self.at;
                while self.bytes.get(self.at).is_some_and(|b| b"+-.eE0123456789".contains(b)) {
                    self.at += 1;
                }
                let n: f64 = std::str::from_utf8(&self.bytes[start..self.at]).ok()?.parse().ok()?;
                n.is_finite().then_some(Json::Number(n))
            }
        }
    }

    fn four(&mut self) -> Option<u32> {
        let digits = std::str::from_utf8(self.bytes.get(self.at..self.at + 4)?).ok()?;
        self.at += 4;
        u32::from_str_radix(digits, 16).ok()
    }

    fn words(&mut self) -> Option<String> {
        self.take("\"")?;
        let mut out = vec![];
        loop {
            let b = *self.bytes.get(self.at)?;
            self.at += 1;
            match b {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let b = *self.bytes.get(self.at)?;
                    self.at += 1;
                    let c = match b {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'"' | b'\\' | b'/' => b as char,
                        b'u' => {
                            let mut code = self.four()?;
                            // Letters beyond the first 65536 come in two halves.
                            if (0xD800..0xDC00).contains(&code) {
                                self.take("\\u")?;
                                let low = self.four()?;
                                code = 0x10000 + (code - 0xD800 << 10) + low.checked_sub(0xDC00).filter(|l| *l < 1024)?;
                            }
                            char::from_u32(code)?
                        }
                        _ => return None,
                    };
                    out.extend(c.to_string().as_bytes());
                }
                b if b < 32 => return None,
                b => out.push(b),
            }
        }
    }
}

// ---- the web, as much of it as needed ----

struct Request {
    method: String,
    path: String,
    heads: HashMap<String, String>,
    body: String,
}

/// Reads until a moment, so that nobody can keep a place by sending a letter now and then.
struct Until<'a>(&'a TcpStream, Instant);

impl Read for Until<'_> {
    fn read(&mut self, room: &mut [u8]) -> std::io::Result<usize> {
        let left = self.1.saturating_duration_since(Instant::now());
        self.0.set_read_timeout(Some(left.max(Duration::from_millis(1))))?;
        self.0.read(room)
    }
}

impl Request {
    fn head(&self, name: &str) -> Option<&str> {
        self.heads.get(name).map(String::as_str)
    }

    fn read(stream: &TcpStream) -> Option<Request> {
        let mut from = BufReader::new(Until(stream, Instant::now() + Duration::from_secs(15)));
        let mut line = || -> Option<String> {
            let mut bytes = vec![];
            (&mut from).take(MOST_HEAD as u64).read_until(b'\n', &mut bytes).ok()?;
            bytes.ends_with(b"\n").then(|| String::from_utf8_lossy(&bytes).trim_end().to_string())
        };
        let first = line()?;
        let mut first = first.split(' ');
        let (method, path) = (first.next()?.to_string(), first.next()?.to_string());
        let mut heads = HashMap::new();
        for n in 0.. {
            let line = line()?;
            if line.is_empty() {
                break;
            }
            if n > 100 {
                return None;
            }
            let (name, value) = line.split_once(':')?;
            heads.insert(name.to_ascii_lowercase(), value.trim().to_string());
        }
        let size: usize = heads.get("content-length").map_or(Some(0), |n| n.parse().ok())?;
        if size > MOST_BODY || heads.contains_key("transfer-encoding") {
            return None;
        }
        let mut body = vec![0; size];
        from.read_exact(&mut body).ok()?;
        Some(Request { method, path, heads, body: String::from_utf8(body).ok()? })
    }
}

fn answer(stream: &mut TcpStream, status: u32, body: Option<&Json>) {
    let words = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        403 => "Forbidden",
        405 => "Method Not Allowed",
        503 => "Service Unavailable",
        _ => "Not Found",
    };
    let body = body.map(Json::write).unwrap_or_default();
    let kind = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
    let _ = stream.write_all(format!("HTTP/1.1 {status} {words}\r\n{kind}Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
}

/// Ask another computer something. Only for the phone, which asks this program on the other side.
fn ask(address: &str, code: &str, body: &Json) -> Result<Json, String> {
    let to = address.to_socket_addrs().ok().and_then(|mut a| a.next()).ok_or(format!("{address} isn't an address, like 100.101.102.103"))?;
    let mut stream = TcpStream::connect_timeout(&to, Duration::from_secs(8)).map_err(|e| format!("{address} doesn't answer: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(40)));
    let body = body.write();
    stream
        .write_all(format!("POST /lend HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes())
        .map_err(|e| e.to_string())?;
    let mut all = String::new();
    stream.take(MOST_BODY as u64 * 2).read_to_string(&mut all).map_err(|e| format!("{address} stopped answering: {e}"))?;
    let status = all.split(' ').nth(1).unwrap_or("");
    match all.split_once("\r\n\r\n") {
        Some((_, body)) if status == "200" => Json::read(body).ok_or("I don't understand the answer".into()),
        _ if status == "404" => Err("LOCKED".into()),
        _ => Err(format!("{address} answered with {status}")),
    }
}

// ---- what can be done with a board ----

/// Something to do with a board, as it also goes to a phone.
struct Job<'a>(&'a Json);

impl Job<'_> {
    fn seconds(&self) -> f64 {
        let n = self.0.get("seconds").number().unwrap_or(5.0);
        n.clamp(0.0, 60.0)
    }

    /// Do it with the board at this port. Gives what is to be said about it.
    fn done(&self, port: &str) -> Result<String, String> {
        match self.0.get("do").text() {
            Some("look") => {
                let mut args = vec!["board", "--port", port];
                if *self.0.get("closer") == Json::Truth(true) {
                    args.insert(1, "--closer");
                }
                own(&args, None, 0.0, 60.0)
            }
            Some("listen") => own(&["listen", "--port", port], self.0.get("say").text(), self.seconds(), 0.0),
            Some("run") => self.run(port),
            _ => Err("I can't do that".into()),
        }
    }

    fn run(&self, port: &str) -> Result<String, String> {
        let kind = match self.0.get("kind").text() {
            Some(kind) => kind.to_string(),
            None => {
                let about = own(&["board", "--port", port], None, 0.0, 60.0)?;
                let kind = about.lines().find_map(|l| l.strip_prefix("Programs for it: --for ")).map(str::trim);
                kind.ok_or_else(|| format!("Perigree can't make programs for this board.\n\n{about}"))?.to_string()
            }
        };
        if !KINDS.contains(&kind.as_str()) {
            return Err(format!("kind has to be one of {}", KINDS.join(", ")));
        }
        let source = self.0.get("source").text().ok_or("source is missing: the text of a program")?;
        // Another file would be one of this computer, and what is in those is nobody else's business.
        if let Ok(items) = crate::parser::parse(source) {
            if items.iter().any(|i| matches!(i.kind, crate::ast::ItemKind::Use(_))) {
                return Err("a program that comes from outside can't use other files\n\nTry: put all of it in one".into());
            }
        }
        let folder = Folder::new()?;
        let (from, to) = (folder.0.join("main.peri"), folder.0.join("program"));
        std::fs::write(&from, source).map_err(|e| e.to_string())?;
        let to = to.with_extension(if kind == "uno" { "hex" } else { "bin" });
        let (from, to) = (from.to_string_lossy().into_owned(), to.to_string_lossy().into_owned());
        let made = own(&["build", "--for", &kind, &from, "-o", &to], None, 0.0, 120.0).map_err(|e| e.replace(&from, "main.peri"))?;
        let said = own(&["flash", &to, "--port", port, "--steps"], self.0.get("say").text(), self.seconds(), 150.0)?;
        // Lines that only say how far it is end with 100, and then the program speaks.
        let (steps, words) = said.split_once("100 on the ").map_or((said.as_str(), ""), |(a, b)| (a, b.split_once('\n').map_or("", |p| p.1)));
        let notes: Vec<&str> = steps.lines().filter(|l| ["begin again", "restart it", "got lost"].iter().any(|w| l.contains(w)) || l.contains("press its")).collect();
        let size = made.split_once('(').and_then(|p| p.1.split_once(')')).map_or("", |p| p.0);
        let words = if words.trim().is_empty() { "(nothing)".into() } else { words.trim_end().to_string() };
        Ok(format!("It is on the board and running ({size}).{}\n\nIn {} seconds it said:\n{words}", notes.iter().map(|n| format!("\n{n}")).collect::<String>(), self.seconds()))
    }
}

/// A folder that is gone afterwards.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new() -> Result<Folder, String> {
        let name = format!("perigree-{}", secret(12)?);
        // On a phone only the app's own folder can be written to, which is where we start.
        let path = std::env::temp_dir().join(&name);
        if std::fs::create_dir(&path).is_ok() {
            return Ok(Folder(path));
        }
        std::fs::create_dir(&name).map_err(|e| format!("I can't make a folder: {e}"))?;
        Ok(Folder(name.into()))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Another process of this program: started afresh, or split off.
struct Other {
    typed: Box<dyn Write>,
    said: Vec<Box<dyn Read + Send>>,
    what: What,
}

enum What {
    Fresh(std::process::Child),
    #[cfg(target_os = "linux")]
    Split(i32),
}

impl Other {
    /// Whether it ended, and then if all went well.
    fn ended(&mut self) -> Result<Option<bool>, String> {
        match &mut self.what {
            What::Fresh(child) => child.try_wait().map(|s| s.map(|s| s.success())).map_err(|e| e.to_string()),
            #[cfg(target_os = "linux")]
            What::Split(id) => {
                let mut how = 0;
                match unsafe { system::waitpid(*id, &mut how, 1) } {
                    0 => Ok(None),
                    n if n == *id => Ok(Some(how == 0)),
                    _ => Err("I lost track of what I started".into()),
                }
            }
        }
    }

    fn stop(&mut self) {
        match &mut self.what {
            What::Fresh(child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            #[cfg(target_os = "linux")]
            What::Split(id) => unsafe {
                system::kill(*id, 9);
                system::waitpid(*id, &mut 0, 0);
            },
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    extern "C" {
        pub fn fork() -> i32;
        pub fn dup2(from: i32, to: i32) -> i32;
        pub fn _exit(code: i32) -> !;
        pub fn waitpid(id: i32, how: *mut i32, options: i32) -> i32;
        pub fn kill(id: i32, signal: i32) -> i32;
        fn prctl(what: i32, ...) -> i32;
    }

    /// End when the one who started this ends, whatever the reason.
    pub fn end_with_parent() {
        unsafe { prctl(1, 9 as std::ffi::c_ulong) };
    }

    /// Whether the file that the system knows as ours really holds this program. On a phone, a Perigree that
    /// arrived later is loaded by the app that uses it, and then it is that app's.
    pub fn is_own_file() -> bool {
        let Ok(known) = std::fs::read_link("/proc/self/exe") else { return false };
        let here = is_own_file as *const () as usize;
        let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
        maps.lines().any(|line| {
            let range = line.split(' ').next().and_then(|r| r.split_once('-'));
            let range = range.and_then(|(a, b)| Some(usize::from_str_radix(a, 16).ok()?..usize::from_str_radix(b, 16).ok()?));
            range.is_some_and(|r| r.contains(&here)) && line.ends_with(&*known.to_string_lossy())
        })
    }
}

/// Have what we start end together with us, also if we get killed.
fn tied(command: &mut Command) -> &mut Command {
    #[cfg(target_os = "linux")]
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(command, || {
            system::end_with_parent();
            Ok(())
        });
    }
    command
}

fn other(args: &[&str]) -> Result<Other, String> {
    #[cfg(target_os = "linux")]
    if !system::is_own_file() || std::env::var_os("PERIGREE_SPLIT").is_some() {
        return split(args);
    }
    let bad = |e: std::io::Error| format!("I can't start perigree: {e}");
    let path = std::env::current_exe().map_err(bad)?;
    let mut child = tied(Command::new(path).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())).spawn().map_err(bad)?;
    Ok(Other {
        typed: Box::new(child.stdin.take().unwrap()),
        said: vec![Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())],
        what: What::Fresh(child),
    })
}

/// Split this process in two, where one does what 'args' say. Only 'lend' needs this: besides the one who
/// calls, it has a thread that waits for input and holds nothing that the new process could wait for.
#[cfg(target_os = "linux")]
fn split(args: &[&str]) -> Result<Other, String> {
    use std::os::fd::AsRawFd;
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let mut pairs = vec![];
    for _ in 0..3 {
        pairs.push(std::os::unix::net::UnixStream::pair().map_err(|e| e.to_string())?);
    }
    let id = unsafe { system::fork() };
    if id < 0 {
        return Err(format!("I can't start perigree: {}", std::io::Error::last_os_error()));
    }
    if id == 0 {
        system::end_with_parent();
        for (n, pair) in pairs.iter().enumerate() {
            unsafe { system::dup2(pair.1.as_raw_fd(), n as i32) };
        }
        drop(pairs);
        let fine = std::panic::catch_unwind(|| crate::command(&args) == std::process::ExitCode::SUCCESS).unwrap_or(false);
        let _ = std::io::stdout().flush();
        unsafe { system::_exit(!fine as i32) };
    }
    let mut ours = pairs.into_iter().map(|p| p.0);
    Ok(Other { typed: Box::new(ours.next().unwrap()), said: ours.map(|p| Box::new(p) as Box<dyn Read + Send>).collect(), what: What::Split(id) })
}

/// Run this program itself with other values. If it goes on by itself, like 'listen', it gets so many
/// seconds after it said that a program runs, or from the start.
fn own(args: &[&str], say: Option<&str>, seconds: f64, patience: f64) -> Result<String, String> {
    let mut child = other(args)?;
    let said = Arc::new(Mutex::new(Vec::new()));
    let readers: Vec<_> = std::mem::take(&mut child.said).into_iter().map(|mut from| {
        let said = said.clone();
        std::thread::spawn(move || {
            let mut room = [0; 4096];
            while let Ok(n @ 1..) = from.read(&mut room) {
                let mut all = said.lock().unwrap();
                all.extend(&room[..n]);
                if all.len() > MOST_SAID * 2 {
                    let more = all.len() - MOST_SAID;
                    all.drain(..more);
                }
            }
        })
    }).collect();
    let goes_on = ["listen", "flash"].contains(&args[0]);
    let start = Instant::now();
    let mut running = (args[0] == "listen").then_some(start);
    let mut say = say;
    let status = loop {
        if let Some(status) = child.ended()? {
            break Some(status);
        }
        if goes_on && running.is_none() && said.lock().unwrap().windows(11).any(|w| w == b"100 on the ") {
            running = Some(Instant::now());
        }
        if let (Some(since), Some(words)) = (running, say) {
            // An Uno restarts when someone opens its port, and hears nothing meanwhile.
            if since.elapsed().as_secs_f64() > 2.5_f64.min(seconds / 2.0) {
                let to = &mut child.typed;
                let _ = to.write_all(words.as_bytes()).and_then(|_| to.write_all(b"\n")).and_then(|_| to.flush());
                say = None;
            }
        }
        let over = running.map_or(start.elapsed().as_secs_f64() > patience, |since| since.elapsed().as_secs_f64() >= seconds);
        if over {
            child.stop();
            break None;
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    readers.into_iter().for_each(|r| drop(r.join()));
    let said = String::from_utf8_lossy(&said.lock().unwrap()).replace('\r', "\n");
    let said = shortened(&said);
    match status {
        Some(false) => Err(said.trim().to_string()),
        None if running.is_none() => Err(format!("this took too long, so I stopped it\n\n{}", said.trim())),
        _ => Ok(said),
    }
}

fn shortened(said: &str) -> String {
    if said.len() <= MOST_SAID {
        return said.to_string();
    }
    let mut at = said.len() - MOST_SAID;
    while !said.is_char_boundary(at) {
        at += 1;
    }
    format!("(the beginning is left out)\n{}", &said[at..])
}

// ---- keys ----

/// So many letters and digits that nobody can guess.
fn secret(count: usize) -> Result<String, String> {
    const SIGNS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = vec![0; count];
    getrandom::getrandom(&mut bytes).map_err(|e| format!("this computer has no good dice: {e}"))?;
    Ok(bytes.iter().map(|b| SIGNS[*b as usize & 31] as char).collect())
}

/// Whether two are the same, without telling by its time how much of them is.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

/// A key from last time, or a new one that is kept.
fn kept(name: &str, count: usize, new: bool) -> Result<String, String> {
    let home = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".config")));
    let folder = home.ok_or("I don't know where to keep the key: HOME isn't set")?.join("perigree");
    let path = folder.join(name);
    if !new {
        if let Some(key) = std::fs::read_to_string(&path).ok().map(|k| k.trim().to_string()).filter(|k| k.len() == count) {
            return Ok(key);
        }
    }
    let key = secret(count)?;
    let bad = |e: std::io::Error| format!("I can't keep the key in {}: {e}", path.display());
    std::fs::create_dir_all(&folder).map_err(bad)?;
    let _ = std::fs::remove_file(&path);
    let mut how = std::fs::OpenOptions::new();
    how.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    how.open(&path).and_then(|mut f| f.write_all(key.as_bytes())).map_err(bad)?;
    Ok(key)
}

// ---- the side that AI apps talk to ----

/// A board that a phone lends.
struct Lent {
    about: String,
    seen: Instant,
    jobs: VecDeque<(u64, Json)>,
    answers: HashMap<u64, (bool, String)>,
}

#[derive(Default)]
struct Boards {
    lent: HashMap<String, Lent>,
    busy: HashSet<String>,
    count: u64,
}

struct Desk {
    key: String,
    code: String,
    end: Instant,
    boards: Mutex<Boards>,
    news: Condvar,
    open: Mutex<usize>,
}

/// How long a phone may be silent before its board counts as gone.
const SILENT: Duration = Duration::from_secs(60);

impl Desk {
    fn boards(&self) -> MutexGuard<'_, Boards> {
        self.boards.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn over(&self) -> bool {
        Instant::now() >= self.end
    }

    /// The boards there are: a name, and what is known.
    fn list(&self) -> Vec<(String, String)> {
        let mut all: Vec<(String, String)> = crate::flash::ports().into_iter().map(|p| (p, "at this computer".into())).collect();
        let boards = self.boards();
        for (name, lent) in &boards.lent {
            if lent.seen.elapsed() < SILENT {
                all.push((name.clone(), format!("lent by a phone. {}", lent.about.lines().next().unwrap_or(""))));
            }
        }
        all.sort();
        all
    }

    /// Do something with a board, wherever that is.
    fn work(&self, job: &Json) -> Result<String, String> {
        let all = self.list();
        let names: Vec<&str> = all.iter().map(|b| b.0.as_str()).collect();
        let name = match (job.get("board").text(), &names[..]) {
            (_, []) => return Err("no board is there\n\nTry: ask the person to plug one in, or to lend the one at their phone".into()),
            (Some(name), all) if all.contains(&name) => name.to_string(),
            (Some(name), all) => return Err(format!("there is no board {name}, only {}", all.join(", "))),
            (None, [one]) => one.to_string(),
            (None, all) => return Err(format!("say which board: {}", all.join(", "))),
        };
        if !self.boards().busy.insert(name.clone()) {
            return Err(format!("{name} is in use by another request\n\nTry: again in a moment"));
        }
        let done = self.work_at(&name, job);
        self.boards().busy.remove(&name);
        done
    }

    fn work_at(&self, name: &str, job: &Json) -> Result<String, String> {
        let mut boards = self.boards();
        if !boards.lent.contains_key(name) {
            drop(boards);
            return Job(job).done(&format!("/dev/{name}"));
        }
        boards.count += 1;
        let id = boards.count;
        boards.lent.get_mut(name).unwrap().jobs.push_back((id, job.clone()));
        self.news.notify_all();
        let end = Instant::now() + Duration::from_secs(220);
        loop {
            let Some(lent) = boards.lent.get_mut(name) else { return Err("the phone took its board back".into()) };
            if let Some((fine, words)) = lent.answers.remove(&id) {
                return if fine { Ok(words) } else { Err(words) };
            }
            if Instant::now() > end {
                lent.jobs.retain(|j| j.0 != id);
                return Err("the phone didn't answer in time\n\nTry: ask the person whether the Forge still lends it".into());
            }
            boards = self.news.wait_timeout(boards, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// A phone says that its board is there, maybe with an answer, and waits for what to do.
    fn lend(&self, said: &Json) -> Json {
        let name: String = said.get("name").text().unwrap_or("phone").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(24).collect();
        let name = if name.is_empty() || name.starts_with("tty") { "phone".to_string() } else { name };
        let mut boards = self.boards();
        if *said.get("over") == Json::Truth(true) {
            boards.lent.remove(&name);
            self.news.notify_all();
            log(&format!("{name} took its board back"));
            return map(vec![]);
        }
        let new = !boards.lent.contains_key(&name);
        let lent = boards.lent.entry(name.clone()).or_insert_with(|| Lent { about: String::new(), seen: Instant::now(), jobs: VecDeque::new(), answers: HashMap::new() });
        lent.seen = Instant::now();
        if let Some(about) = said.get("about").text() {
            lent.about = about.chars().take(4000).collect();
        }
        if new {
            log(&format!("{name} lends its board: {}", lent.about.lines().next().unwrap_or("not known")));
            // Let it know at once that it got here.
            return map(vec![]);
        }
        if let Some(id) = said.get("id").number() {
            lent.answers.insert(id as u64, (*said.get("fine") == Json::Truth(true), said.get("words").text().unwrap_or("").into()));
            self.news.notify_all();
        }
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            if self.over() {
                return map(vec![("over", Json::Truth(true))]);
            }
            let Some(lent) = boards.lent.get_mut(&name) else { return map(vec![]) };
            lent.seen = Instant::now();
            if let Some((id, job)) = lent.jobs.pop_front() {
                return map(vec![("id", Json::Number(id as f64)), ("job", job)]);
            }
            if Instant::now() > end {
                return map(vec![]);
            }
            boards = self.news.wait_timeout(boards, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Whether someone has the key: as part of the address, or in one of the usual heads.
    fn may(&self, r: &Request) -> bool {
        let path = r.path.split('?').next().unwrap_or("");
        let mut parts = path.split('/').filter(|p| !p.is_empty());
        let (first, second, more) = (parts.next().unwrap_or(""), parts.next(), parts.next());
        if second == Some("mcp") && more.is_none() {
            return same(first, &self.key);
        }
        let sent = r.head("authorization").map(|a| a.strip_prefix("Bearer ").unwrap_or(a)).or_else(|| r.head("x-api-key"));
        first == "mcp" && second.is_none() && sent.is_some_and(|k| same(k, &self.key))
    }

    /// One question of an AI app.
    fn hear(&self, stream: &mut TcpStream) {
        let Some(r) = Request::read(stream) else { return answer(stream, 400, None) };
        if !self.may(&r) {
            // No hint that there is anything here. Guessing takes longer than anyone lives.
            std::thread::sleep(Duration::from_millis(400));
            return answer(stream, 404, None);
        }
        // A page in a browser that someone was lured to. Apps don't send this, or have a safe address.
        if r.head("origin").is_some_and(|o| o != "null" && !o.starts_with("https://") && !o.starts_with("http://localhost") && !o.starts_with("http://127.0.0.1")) {
            return answer(stream, 403, None);
        }
        if r.method != "POST" {
            return answer(stream, 405, None);
        }
        let Some(message) = Json::read(&r.body) else { return answer(stream, 400, Some(&trouble(&Json::Nothing, -32700, "that isn't JSON"))) };
        let (status, body) = self.reply(&message, r.head("mcp-protocol-version"), (r.head("mcp-method"), r.head("mcp-name")));
        answer(stream, status, body.as_ref());
    }

    /// What a message is answered with. Kept apart from the web, so that it can be tested.
    fn reply(&self, message: &Json, version: Option<&str>, heads: (Option<&str>, Option<&str>)) -> (u32, Option<Json>) {
        let id = message.get("id").clone();
        let Some(method) = message.get("method").text() else { return (400, Some(trouble(&id, -32600, "a message needs a method"))) };
        if id == Json::Nothing {
            return (202, None); // only a notice
        }
        let params = message.get("params");
        let inside = params.get("_meta").get("io.modelcontextprotocol/protocolVersion").text();
        let version = version.or(inside).unwrap_or(OLD[2]);
        if version != NEW && !OLD.contains(&version) && method != "initialize" {
            let known: Vec<Json> = [NEW].iter().chain(&OLD).map(|v| text(*v)).collect();
            let data = map(vec![("supported", Json::List(known)), ("requested", text(version))]);
            let Json::Map(mut all) = trouble(&id, -32022, "I don't know this version of MCP") else { unreachable!() };
            if let Some((_, Json::Map(error))) = all.iter_mut().find(|p| p.0 == "error") {
                error.push(("data".into(), data));
            }
            return (400, Some(Json::Map(all)));
        }
        if version == NEW {
            let name = params.get("name").text().filter(|_| method == "tools/call");
            if inside.is_some_and(|v| v != version) || heads.0.is_some_and(|m| m != method) || heads.1.is_some_and(|n| Some(n) != name) {
                return (400, Some(trouble(&id, -32020, "the heads say something else than the message")));
            }
        }
        let fine = |mut result: Vec<(&str, Json)>| {
            result.push(("resultType", text("complete")));
            result.push(("_meta", map(vec![("io.modelcontextprotocol/serverInfo", who())])));
            (200, Some(map(vec![("jsonrpc", text("2.0")), ("id", id.clone()), ("result", map(result))])))
        };
        // Which boards there are changes, but not what can be done.
        let lasting = |mut more: Vec<(&'static str, Json)>| {
            more.extend([("ttlMs", Json::Number(300_000.0)), ("cacheScope", text("private"))]);
            more
        };
        match method {
            "initialize" => {
                let wanted = params.get("protocolVersion").text().filter(|v| OLD.contains(v)).unwrap_or(OLD[0]);
                fine(vec![("protocolVersion", text(wanted)), ("capabilities", map(vec![("tools", map(vec![]))])), ("serverInfo", who()), ("instructions", text(ABOUT))])
            }
            "server/discover" => {
                let known = [NEW].iter().chain(&OLD).map(|v| text(*v)).collect();
                fine(lasting(vec![("supportedVersions", Json::List(known)), ("capabilities", map(vec![("tools", map(vec![]))])), ("instructions", text(ABOUT))]))
            }
            "ping" => (200, Some(map(vec![("jsonrpc", text("2.0")), ("id", id.clone()), ("result", map(vec![]))]))),
            "tools/list" => fine(lasting(vec![("tools", tools())])),
            "tools/call" => {
                let done = self.tool(params.get("name").text().unwrap_or(""), params.get("arguments"));
                let Some(done) = done else { return (200, Some(trouble(&id, -32602, "there is no such tool"))) };
                let failed = done.is_err();
                let words = done.unwrap_or_else(|e| e);
                let block = map(vec![("type", text("text")), ("text", text(words))]);
                fine(vec![("content", Json::List(vec![block])), ("isError", Json::Truth(failed))])
            }
            _ => (if version == NEW { 404 } else { 200 }, Some(trouble(&id, -32601, "I don't know this method"))),
        }
    }

    fn tool(&self, name: &str, args: &Json) -> Option<Result<String, String>> {
        let board = args.get("board").text().unwrap_or("the board").chars().filter(|c| !c.is_control()).take(30).collect::<String>();
        let job = |what: &str| {
            let mut all = if let Json::Map(all) = args { all.clone() } else { vec![] };
            all.retain(|p| p.0 != "do");
            all.push(("do".into(), text(what)));
            Json::Map(all)
        };
        Some(match name {
            "boards" => {
                log("AI: which boards are there?");
                let all = self.list();
                Ok(if all.is_empty() {
                    "No board is there. Ask the person to plug one in, or to lend the one at their phone.".into()
                } else {
                    all.iter().map(|(name, about)| format!("{name}: {about}\n")).collect()
                })
            }
            "look" => {
                log(&format!("AI: look at {board}"));
                self.work(&job("look"))
            }
            "run" => {
                log(&format!("AI: put a program of {} lines on {board}", args.get("source").text().unwrap_or("").lines().count()));
                self.work(&job("run"))
            }
            "listen" => {
                log(&format!("AI: listen to {board}"));
                self.work(&job("listen"))
            }
            "guide" => {
                log("AI: read the guide");
                guide(args.get("chapter").text())
            }
            _ => return None,
        }.inspect_err(|e| log(&format!("    {}", e.lines().next().unwrap_or("")))))
    }
}

fn trouble(id: &Json, code: i32, words: &str) -> Json {
    map(vec![("jsonrpc", text("2.0")), ("id", id.clone()), ("error", map(vec![("code", Json::Number(code as f64)), ("message", text(words))]))])
}

fn who() -> Json {
    map(vec![("name", text("perigree")), ("title", text("Perigree boards")), ("version", text(env!("CARGO_PKG_VERSION")))])
}

const ABOUT: &str = "Small boards (Arduino Uno, ESP32, ESP32-C3) on the person's desk. Programs for them are written in Perigree, a \
language of its own that isn't like others: read the guide first. 'run' replaces the program on a board, so ask before the first time. \
Lights, servos and other parts really move. Never have a pin do something that could hurt someone or break a part.";

/// What an AI app can do here.
fn tools() -> Json {
    let word = |about: &str| map(vec![("type", text("string")), ("description", text(about))]);
    let board = || ("board", word("Name of the board, from the tool boards. Not needed if there is only one."));
    let seconds = || ("seconds", map(vec![("type", text("number")), ("minimum", Json::Number(0.0)), ("maximum", Json::Number(60.0)), ("description", text("How long to listen to what the program says; 5 if left out."))]));
    let say = || ("say", word("A line to send to the program, for those that read what is typed."));
    let tool = |name: &str, title: &str, about: &str, reads: bool, parts: Vec<(&str, Json)>, needs: &[&str]| {
        let hints = map(vec![("title", text(title)), ("readOnlyHint", Json::Truth(reads)), ("destructiveHint", Json::Truth(!reads)), ("idempotentHint", Json::Truth(reads)), ("openWorldHint", Json::Truth(false))]);
        let schema = map(vec![("type", text("object")), ("properties", map(parts)), ("required", Json::List(needs.iter().map(|n| text(*n)).collect())), ("additionalProperties", Json::Truth(false))]);
        map(vec![("name", text(name)), ("title", text(title)), ("description", text(about)), ("inputSchema", schema), ("annotations", hints)])
    };
    Json::List(vec![
        tool("boards", "List boards", "Say which boards are plugged in right now, at the person's computer or lent by their phone.", true, vec![], &[]),
        tool("guide", "Read the Perigree guide", "Read about the Perigree language. Without a chapter it lists all chapters and gives a short start. For boards read 'Small chips', and for an Uno also 'An Arduino Uno'.", true, vec![("chapter", word("The heading of a chapter, as the list has it."))], &[]),
        tool("look", "Look at a board", "Say what a board is: its chip, memory, which pins can be used for what, and what is on it. The program on it starts again.", true, vec![board(), ("closer", map(vec![("type", text("boolean")), ("description", text("For an ESP32: also look for a camera, a memory card and more memory. Nothing should be connected to its pins."))]))], &[]),
        tool("listen", "Listen to a board", "Give what the program on a board says for some seconds. An Uno starts its program again when someone begins to listen.", true, vec![board(), seconds(), say()], &[]),
        tool("run", "Run a program on a board", "Build a Perigree program, write it to a board, start it, and give what it says. This replaces the program that was there. Problems in the source come back with their lines.", false, vec![
            ("source", word("The whole program, as Perigree source. It can't use other files.")),
            board(),
            ("kind", map(vec![("type", text("string")), ("enum", Json::List(KINDS.iter().map(|k| text(*k)).collect())), ("description", text("What the board is. It is asked if this is left out, which takes a few seconds."))])),
            seconds(),
            say(),
        ], &["source"]),
    ])
}

fn guide(chapter: Option<&str>) -> Result<String, String> {
    let spec = crate::kept::text("SPEC.md");
    let all: Vec<(usize, usize, &str)> = {
        let (mut at, mut code) = (0, false);
        spec.lines().filter_map(|line| {
            let here = at;
            at += line.len() + 1;
            code ^= line.starts_with("```");
            let deep = line.bytes().take_while(|b| *b == b'#').count();
            (!code && (1..4).contains(&deep)).then(|| (here, deep, line[deep..].trim()))
        }).collect()
    };
    let Some(chapter) = chapter else {
        let names: String = all.iter().map(|(_, deep, name)| format!("{}- {name}\n", "  ".repeat(deep - 1))).collect();
        return Ok(format!("Chapters:\n{names}\nA program for a board:\n\n{}\nChange a variable with 'set', show with screen.show(\"text {{value}}\"), and leave a loop with 'stop'. \
            Pins on an Uno: the light is 13. On an ESP32-C3 it is often 8, and on when low.\n", include_str!("../examples/uno_button.peri")));
    };
    let wanted = chapter.trim_start_matches('#').trim().to_lowercase();
    let n = all.iter().position(|c| c.2.to_lowercase() == wanted).ok_or_else(|| format!("there is no chapter {chapter}\n\nTry: call this without a chapter, which lists them"))?;
    let end = all[n + 1..].iter().find(|c| c.1 <= all[n].1).map_or(spec.len(), |c| c.0);
    Ok(spec[all[n].0..end].to_string())
}

/// Show what is done here, with the time since the start.
fn log(words: &str) {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let since = START.get_or_init(Instant::now).elapsed().as_secs();
    println!("{:3}:{:02}  {words}", since / 60, since % 60);
    let _ = std::io::stdout().flush();
}

/// Answer whoever comes to a door, until the time is over.
fn door(listener: TcpListener, desk: Arc<Desk>, what: fn(&Desk, &mut TcpStream)) {
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        if desk.over() {
            return;
        }
        let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
        {
            let mut open = desk.open.lock().unwrap_or_else(|e| e.into_inner());
            if *open >= 32 {
                answer(&mut stream, 503, None);
                continue;
            }
            *open += 1;
        }
        let desk = desk.clone();
        // Reading a program can take a lot of stack.
        let work = move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| what(&desk, &mut stream)));
            *desk.open.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        };
        let _ = std::thread::Builder::new().stack_size(crate::run::STACK_BYTES).spawn(work);
    }
}

fn hear_phone(desk: &Desk, stream: &mut TcpStream) {
    let Some(r) = Request::read(stream) else { return answer(stream, 400, None) };
    let sent = r.head("authorization").and_then(|a| a.strip_prefix("Bearer ")).unwrap_or("");
    if r.path != "/lend" || r.method != "POST" || !same(sent, &desk.code) {
        std::thread::sleep(Duration::from_millis(400));
        return answer(stream, 404, None);
    }
    let said = Json::read(&r.body).unwrap_or(Json::Nothing);
    let body = desk.lend(&said);
    answer(stream, 200, Some(&body));
}

/// The options of 'perigree connector'.
pub struct How<'a> {
    pub hours: f64,
    pub new_key: bool,
    pub tunnel: bool,
    pub number: Option<u16>,
    /// Where phones come to, instead of the address in the Tailscale network.
    pub lend_at: Option<&'a str>,
}

pub fn connector(how: &How) -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Err("the connector only works on Linux for now, because boards do too".into());
    }
    let (key, code) = (kept("connector.key", 40, how.new_key)?, kept("lend.code", 12, how.new_key)?);
    let number = how.number.unwrap_or(PORT);
    let taken = |at: &str, e: std::io::Error| format!("I can't listen at {at}: {e}\n\nTry: end the other connector, or choose another number with --at");
    let here = format!("127.0.0.1:{number}");
    let listener = TcpListener::bind(&here).map_err(|e| taken(&here, e))?;
    let desk = Arc::new(Desk { key, code, end: Instant::now() + Duration::from_secs_f64(how.hours * 3600.0), boards: Mutex::default(), news: Condvar::new(), open: Mutex::new(0) });
    let theirs = desk.clone();
    std::thread::spawn(move || door(listener, theirs, Desk::hear));
    log("the connector is on");
    // Phones come to a door of their own, which only the Tailscale network can reach.
    let network = how.lend_at.map(String::from).or_else(|| {
        let out = Command::new("tailscale").args(["ip", "-4"]).output().ok()?;
        let ip = String::from_utf8(out.stdout).ok()?.lines().next()?.trim().to_string();
        (!ip.is_empty()).then(|| format!("{ip}:{}", number + 1))
    });
    let mut tunnel = None;
    let public = if how.tunnel { Some(funnel(number, &mut tunnel)?) } else { None };
    let address = public.unwrap_or_else(|| "https://<the address of your tunnel>".into());
    println!("\nThe address for your AI app. Whoever has it can use your boards, so treat it like a password:\n\n  {}/{}/mcp\n", address.trim_end_matches('/'), desk.key);
    match network.map(|at| TcpListener::bind(&at).map(|l| (l, at.clone())).map_err(|e| taken(&at, e))) {
        Some(Ok((listener, at))) => {
            println!("To lend the board at your phone, open Which board? in Stellar Forge there, and give it:\n\n  address  {at}\n  code     {}\n", desk.code);
            let theirs = desk.clone();
            std::thread::spawn(move || door(listener, theirs, hear_phone));
        }
        Some(Err(e)) => println!("A phone can't lend its board now: {e}\n"),
        None => println!("Tailscale isn't on here, so a phone can't lend its board now.\n"),
    }
    let boards = desk.list();
    println!("Boards here: {}", if boards.is_empty() { "none yet; plug one in at any time".into() } else { boards.iter().map(|b| b.0.as_str()).collect::<Vec<_>>().join(", ") });
    println!("It ends by itself after {} hours, or with Ctrl+C. All that is done shows below.\n", how.hours);
    while !desk.over() {
        std::thread::sleep(Duration::from_millis(500));
        if let Some(child) = &mut tunnel {
            if child.try_wait().is_ok_and(|s| s.is_some()) {
                return Err("the tunnel ended\n\nTry: start the connector again".into());
            }
        }
    }
    if let Some(mut child) = tunnel {
        let _ = child.kill();
        let _ = child.wait();
    }
    log("the time is over, so the connector is off");
    Ok(())
}

/// Have Tailscale give this a public address, for as long as we run.
fn funnel(number: u16, tunnel: &mut Option<std::process::Child>) -> Result<String, String> {
    let child = tied(Command::new("tailscale").args(["funnel", &number.to_string()]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())).spawn();
    let mut child = child.map_err(|_| "Tailscale isn't installed on this computer\n\nTry: https://tailscale.com/download, then 'sudo tailscale up'. With another tunnel, add --no-tunnel")?;
    let (to, from) = std::sync::mpsc::channel();
    for out in [Box::new(child.stdout.take().unwrap()) as Box<dyn Read + Send>, Box::new(child.stderr.take().unwrap())] {
        let to = to.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if to.send(line).is_err() {
                    // Nobody asks any more, but it must not get stuck on a full pipe.
                    continue;
                }
            }
        });
    }
    drop(to);
    let mut heard = String::new();
    log("asking Tailscale for a public address");
    let end = Instant::now() + Duration::from_secs(600);
    while Instant::now() < end {
        match from.recv_timeout(Duration::from_millis(500)) {
            Ok(line) => {
                if let Some(address) = public_address(&line) {
                    *tunnel = Some(child);
                    return Ok(address);
                }
                // The first time it asks to allow this, on a page of its own.
                if !line.trim().is_empty() {
                    println!("  {}", line.trim());
                }
                heard += &line;
                heard.push('\n');
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {}
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let hint = if heard.contains("denied") || heard.contains("operator") || heard.contains("sudo") {
        "sudo tailscale set --operator=$USER, which is only needed once"
    } else {
        "'tailscale status', to see whether it is on. In its admin console, MagicDNS and HTTPS have to be on"
    };
    Err(format!("Tailscale didn't give a public address\n\nTry: {hint}"))
}

/// A line of Tailscale that is only our address there.
fn public_address(line: &str) -> Option<String> {
    let line = line.trim().trim_end_matches('/');
    let name = line.strip_prefix("https://")?;
    (name.ends_with(".ts.net") && !name.contains(['/', ' '])).then(|| line.to_string())
}

// ---- the phone's side ----

/// Lend the board at a port to a connector on another computer.
pub fn lend(address: &str, code: &str, name: &str, port: &str) -> Result<(), String> {
    let address = if address.contains(':') { address.to_string() } else { format!("{address}:{}", PORT + 1) };
    let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    static ENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    // Whoever started this ends it by closing our input.
    #[cfg(unix)]
    let (to, secret, me) = (address.clone(), code.clone(), name.to_string());
    #[cfg(unix)]
    std::thread::spawn(move || {
        // Not through the usual way, because that would be locked for whoever splits off.
        let mut from = std::mem::ManuallyDrop::new(unsafe { <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(0) });
        let mut room = [0; 256];
        while from.read(&mut room).is_ok_and(|n| n > 0) {}
        ENDING.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = ask(&to, &secret, &map(vec![("name", text(me)), ("over", Json::Truth(true))]));
        std::process::exit(0);
    });
    log("looking at the board");
    let about = Job(&map(vec![("do", text("look"))])).done(port).map_err(|e| e.trim_start_matches("Problem: ").to_string())?;
    log(about.lines().next().unwrap_or(""));
    let hello = |more: Vec<(&str, Json)>| {
        let mut all = vec![("name", text(name)), ("about", text(about.as_str()))];
        all.extend(more);
        map(all)
    };
    let mut said = hello(vec![]);
    let mut lost: Option<Instant> = None;
    let mut first = true;
    loop {
        // Don't offer it again while it is being taken back.
        while ENDING.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(1));
        }
        let got = match ask(&address, &code, &said) {
            Ok(got) => got,
            Err(e) if e == "LOCKED" => return Err("the code is wrong\n\nTry: the one that 'perigree connector' shows on the computer".into()),
            Err(e) if first => return Err(format!("{e}\n\nTry: is 'perigree connector' running there, and Tailscale on at both?")),
            Err(e) => {
                let since = *lost.get_or_insert_with(|| {
                    log(&format!("{e}; I keep trying"));
                    Instant::now()
                });
                if since.elapsed() > Duration::from_secs(180) {
                    return Err("the computer is gone, so nobody has the board any more".into());
                }
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }
        };
        if first {
            log("lent. An AI app can use the board now");
            first = false;
        }
        lost = None;
        said = hello(vec![]);
        if *got.get("over") == Json::Truth(true) {
            log("the connector's time is over");
            return Ok(());
        }
        if let Some(id) = got.get("id").number() {
            let job = got.get("job");
            log(match job.get("do").text() {
                Some("run") => "AI: puts a program on it",
                Some("listen") => "AI: listens to it",
                _ => "AI: looks at it",
            });
            let done = Job(job).done(port);
            let fine = done.is_ok();
            let words = done.unwrap_or_else(|e| e);
            if !fine {
                log(&format!("    {}", words.lines().next().unwrap_or("")));
            }
            said = hello(vec![("id", Json::Number(id)), ("fine", Json::Truth(fine)), ("words", text(words))]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk() -> Desk {
        Desk { key: "k".repeat(40), code: "c".repeat(12), end: Instant::now() + Duration::from_secs(60), boards: Mutex::default(), news: Condvar::new(), open: Mutex::new(0) }
    }

    #[test]
    fn json_goes_around() {
        let words = r#"{"a":[1,-2.5,true,null,"é\n\"\\ 🚀"],"b":{}}"#;
        assert_eq!(Json::read(words).unwrap().write(), words);
        assert_eq!(Json::read(r#""\ud83d\ude80\u0041""#).unwrap(), text("🚀A"));
        for bad in ["", "{", "[1,]", "{\"a\" 1}", "\"\\ud83d\"", "1 2", "nul", "\"\n\"", &"[".repeat(5000)] {
            assert_eq!(Json::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_with_the_key() {
        let d = desk();
        let ask = |path: &str, heads: &[(&str, &str)]| d.may(&Request { method: "POST".into(), path: path.into(), heads: heads.iter().map(|h| (h.0.to_string(), h.1.to_string())).collect(), body: String::new() });
        let key = &d.key.clone();
        assert!(ask(&format!("/{key}/mcp"), &[]) && ask(&format!("/{key}/mcp?x=1"), &[]));
        assert!(ask("/mcp", &[("authorization", &format!("Bearer {key}"))]) && ask("/mcp", &[("x-api-key", key)]));
        for path in ["/", "/mcp", "//mcp", &format!("/{key}"), &format!("/{key}x/mcp"), &format!("/{}/mcp", &key[1..]), &format!("/{key}/mcp/x")] {
            assert!(!ask(path, &[]), "{path}");
        }
        assert!(!ask("/mcp", &[("authorization", "Bearer "), ("x-api-key", key)]));
    }

    #[test]
    fn old_and_new_apps_are_understood() {
        let d = desk();
        let say = |words: &str, version: Option<&str>| {
            let (status, body) = d.reply(&Json::read(words).unwrap(), version, (None, None));
            (status, body.map(|b| b.write()).unwrap_or_default())
        };
        let (status, body) = say(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#, None);
        assert!(status == 200 && body.contains(r#""protocolVersion":"2025-06-18""#) && body.contains(r#""tools":{}"#), "{body}");
        assert_eq!(say(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, None), (202, String::new()));
        let (status, body) = say(r#"{"jsonrpc":"2.0","id":"x","method":"server/discover"}"#, Some(NEW));
        assert!(status == 200 && body.contains(r#""supportedVersions":["2026-07-28""#) && body.contains(r#""resultType":"complete""#), "{body}");
        let (status, body) = say(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, Some("2030-01-01"));
        assert!(status == 400 && body.contains("-32022") && body.contains(r#""requested":"2030-01-01""#), "{body}");
        assert_eq!(say(r#"{"jsonrpc":"2.0","id":2,"method":"nope"}"#, Some(NEW)).0, 404);
        let (_, body) = say(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#, None);
        for name in ["boards", "guide", "look", "listen", "run"] {
            assert!(body.contains(&format!(r#""name":"{name}""#)), "{body}");
        }
        let wrong = Json::read(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"run"}}"#).unwrap();
        assert_eq!(d.reply(&wrong, Some(NEW), (Some("tools/call"), Some("boards"))).0, 400);
        let (_, body) = say(r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"guide","arguments":{"chapter":"An Arduino Uno"}}}"#, None);
        assert!(body.contains("ATmega328P") && body.contains(r#""isError":false"#) && !body.contains("### A camera board"), "{body}");
        assert!(say(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"rm"}}"#, None).1.contains("no such tool"));
    }

    #[test]
    fn programs_from_outside_cant_read_files() {
        let job = map(vec![("do", text("run")), ("kind", text("uno")), ("source", text("use \"/etc/passwd\"\nmission { }\n"))]);
        assert!(Job(&job).done("/dev/null").unwrap_err().contains("can't use other files"));
        let job = map(vec![("do", text("run")), ("kind", text("android")), ("source", text("mission { }\n"))]);
        assert!(Job(&job).done("/dev/null").unwrap_err().contains("one of uno"));
    }

    #[test]
    fn a_phone_lends_its_board() {
        let d = Arc::new(desk());
        let phone = d.clone();
        let one = std::thread::spawn(move || {
            let hello = |more: Vec<(&str, Json)>| map([vec![("name", text("phone")), ("about", text("Arduino Uno"))], more].concat());
            assert_eq!(phone.lend(&hello(vec![])), map(vec![]));
            let got = phone.lend(&hello(vec![]));
            assert_eq!(got.get("job").get("do").text(), Some("look"));
            // It says how it went, and takes the board back.
            phone.boards().lent.get_mut("phone").unwrap().answers.insert(got.get("id").number().unwrap() as u64, (true, "fine".into()));
            phone.news.notify_all();
            std::thread::sleep(Duration::from_millis(300));
            phone.lend(&hello(vec![("over", Json::Truth(true))]));
        });
        while !d.boards().lent.contains_key("phone") {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(d.work(&map(vec![("do", text("look")), ("board", text("phone"))])), Ok("fine".into()));
        one.join().unwrap();
        assert!(!d.boards().lent.contains_key("phone"));
    }

    #[test]
    fn finds_the_public_address() {
        assert_eq!(public_address("https://mint.tail1234.ts.net/").as_deref(), Some("https://mint.tail1234.ts.net"));
        for other in ["Available on the internet:", "https://login.tailscale.com/f/funnel?node=x", "|-- proxy http://127.0.0.1:8787", "https://evil.example/x.ts.net"] {
            assert_eq!(public_address(other), None);
        }
    }
}
