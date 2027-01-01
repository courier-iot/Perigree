//! Turns Core into machine code for 64-bit Linux and Windows. The instructions
//! have neutral names here; asm.rs knows their form on each kind of chip.
//!
//! How compiled code works:
//! - Every value is 8 bytes: a number, or the address of a text, list, shape or body.
//! - Those four count their uses and are freed when nothing uses them. Changing
//!   a list or shape that has other uses copies it first.
//! - Results arrive in VALUE. Values passed to a function are pushed in order and
//!   belong to that function. In a body's code SELF is the body. Busy number
//!   variables live in KEPT1 to KEPT3 (ARM has more), and in SELF elsewhere.
//!   Every function puts those registers back before it returns.
//! - runtime.peri supplies the rest, with linux.peri or windows.peri, and is
//!   compiled along with the program.

use crate::ast::BinOp;
use crate::check::{carries, check_runtime, phone_result, DOCK_SIGNALS, GIVES_REASON};
use crate::core::*;
use crate::holds::{self, counted_from, List, Wish, REACH};
use crate::error::{err_hint, err, location, Error, Pos, Res};
use crate::inline::{improve, only_used};
use crate::kept;
use crate::parser::parse;
use crate::run::bad_roll;
use crate::program::HEADERS;
use crate::steps;
use crate::asm::*;
use std::collections::HashMap;


/// What a program without gradients, curves, fonts and layers has instead of paths.peri.
const PLAIN: &str = "fn gd_fainter(color: whole, part: whole) -> whole {\n  return color\n}\nfn gd_box(left: whole, top: whole, right: whole, bottom: whole, color: whole) { }\nfn gd_round(x: real, y: real, right: real, bottom: real, corner: real, color: whole) { }\nfn gd_hoop(x: real, y: real, outer: real, inner: real, color: whole) { }\nfn gd_line(x1: real, y1: real, x2: real, y2: real, thickness: real, color: whole) { }\nfn gd_triangle(x1: real, y1: real, x2: real, y2: real, x3: real, y3: real, color: whole) { }\nfn gd_dot(p: whole, x: whole, y: whole, color: whole, much: whole) { }\nfn ft_on() -> truth {\n  return false\n}\nfn ft_text_width(t: whole, size: real) -> real {\n  return 0.0\n}\nfn ft_write(t: whole, x: real, y: real, size: real, color: whole) { }\nfn cv_new_path() { }\nfn cv_move_to(x: real, y: real) { }\nfn cv_line_to(x: real, y: real) { }\nfn cv_curve_to(cx: real, cy: real, x: real, y: real) { }\nfn cv_bend_to(cx: real, cy: real, dx: real, dy: real, x: real, y: real) { }\nfn cv_arc_to(x: real, y: real, radius: real, from: real, degrees: real) { }\nfn cv_close_path() { }\nfn cv_use_font(font: whole) { }\nfn cv_draw_on(number: whole) { }\nfn ly_home() { }\nfn ly_leave(picture: whole) { }\nfn ly_quick(picture: whole, left: whole, top: whole, wide: whole, high: whole) -> truth {\n  return false\n}\nfn cv_face() -> whole {\n  return ui_get(76)\n}\n";

/// What an app that has nothing to do with others has instead of others.peri.
const ALONE: &str = "fn ot_first() { }\nfn ot_told(what: whole, thing: whole) {\n  if thing != 0 {\n    jv_do(22, thing, 0, 0, 0)\n  }\n}\nfn ot_more_state(maker: whole) { }\nfn ot_more_note(maker: whole) { }\nfn ot_pressed(n: whole) { }\n";

/// The same for computers, which have nothing like it.
const NO_OTHERS: &str = "fn ph_share(words: whole) {\n  ph_copy(words)\n}\nfn ph_has(app: whole) -> truth {\n  return false\n}\nfn ph_tell(app: whole, action: whole, words: whole, numbers: whole) -> truth {\n  return false\n}\nfn ph_old_settings(name: whole) -> whole {\n  return rt_table()\n}\nfn mu_buttons(names: whole) { }\nfn wg_show(number: whole, columns: whole, rows: whole) { }\nfn wg_buttons(parts: whole) { }\nfn wg_width() -> real {\n  return 0.0\n}\nfn wg_height() -> real {\n  return 0.0\n}\nfn pg_open(address: whole) {\n  ph_open(address)\n}\nfn pg_close() { }\nfn pg_cookies(address: whole) -> whole {\n  return rt_text(0, 0)\n}\nfn pg_forget() { }\nfn ph_small(width: real, height: real) { }\nfn ph_old_secret(key: whole, path: whole) -> whole {\n  return rt_text(0, 0)\n}\nfn ph_last_end() -> whole {\n  return rt_text(0, 0)\n}\n";

/// What music without even loudness and levels has instead of ears.peri.
const DEAF: &str = "fn er_mixed(p: whole, count: whole) { }\nfn er_heard(p: whole, count: whole) { }\nfn er_off() { }\n";

/// What a program without portals has instead of portal.peri.
const NO_PORTAL: &str = "fn pt_look() -> truth {\n  return false\n}\nfn pt_any() -> truth {\n  return false\n}\nfn pt_near(q: whole, kind: whole, p: whole, count: whole) { }\nfn pt_gone(q: whole) { }\n";

/// What an app that shows no videos has instead of stage.peri.
const NO_STAGE: &str = "fn st_told(env: whole, what: whole, value: whole, thing: whole) { }\nfn st_over() { }\nfn vd_show(place: whole) { }\n";

/// What an app that doesn't put videos on its canvas has instead of frames.peri.
const NO_FRAMES: &str = "fn vf_stop() { }\nfn vf_tick() { }\nfn vf_picture() -> whole {\n  return 0\n}\n";

/// What computers have instead of frames.peri and state.peri.
const NO_STATE: &str = "fn vf_picture() -> whole {\n  return 0\n}\nfn vd_picture() -> whole {\n  return 0\n}\nfn ph_volume() -> real {\n  return -1.0\n}\nfn ph_set_volume(share: real) { }\nfn ph_metered() -> truth {\n  return false\n}\nfn ph_country() -> whole {\n  return os_country()\n}\nfn ph_dark_signs(yes: truth) { }\nfn ph_back_leaves(yes: truth) { }\n";

/// What programs have that don't look for a chip at a phone's USB cable.
/// The cable on Windows, which says that it can't be used there.
const NOT_YET: &str = "fn os_wire_open(s: whole) -> whole {\n  tk_failed(s, 4, raw_addr(\"Windows can't talk with a chip yet; Linux and phones can\"))\n  return -1\n}\nfn os_wire_get(s: whole, p: whole, room: whole) -> whole {\n  return -1\n}\nfn os_wire_put(s: whole, p: whole, count: whole) -> whole {\n  return -1\n}\nfn os_wire_close(s: whole) { }\n";
/// The same without Wi-Fi, and without near.
const NO_WIFI: &str = "fn wf_doors() -> truth {\n  return false\n}\nfn ch_door(n: whole) -> whole {\n  return 0\n}\nfn ch_again(code: whole) { }\nfn ch_quiet(yes: truth) { }\nfn wf_on() -> truth {\n  return false\n}\nfn wf_look() -> truth {\n  return false\n}\n";
const NO_HARBOR: &str = "fn hb_open() -> truth {\n  return false\n}\nfn hb_look() -> truth {\n  return false\n}\n";
const NO_NEAR: &str = "fn cm_quit() { }\nfn cm_look() -> truth {\n  return false\n}\nfn nr_open() -> truth {\n  return false\n}\nfn nr_look() -> truth {\n  return false\n}\n";
/// And without wifi.updates and wifi.update.
const NO_RENEW: &str = "fn up_look() -> truth {\n  return false\n}\nfn up_met(q: whole) { }\nfn up_note(why: whole) { }\nfn up_heard(q: whole, p: whole, count: whole) -> truth {\n  return false\n}\nfn up_said(p: whole, count: whole) { }\nfn up_place(s: whole) -> whole {\n  return 0\n}\nfn up_take(q: whole, p: whole, count: whole) -> truth {\n  return true\n}\n";
const NO_CABLE: &str = "fn tk_look() -> truth {\n  return false\n}\nfn tk_on() -> truth {\n  return false\n}\n";
/// What small chips have without the camera dock, or without sending what it sees.
const NO_EYE: &str = "fn cm_there() -> truth {\n  return false\n}\n";
const NO_SHOW: &str = "fn cm_look() -> truth {\n  return false\n}\nfn cm_feed(s: whole, q: whole) -> truth {\n  return false\n}\nfn cm_quit() { }\n";
/// What programs on a small chip have that don't use the sensors dock.
const NO_SENSORS: &str = "fn sn_look() -> truth {\n  return false\n}\nfn sn_waits() -> truth {\n  return false\n}\n";
/// And those without a microphone.
const NO_MIC: &str = "fn mc_waits() -> truth {\n  return false\n}\nfn mc_now() -> truth {\n  return false\n}\n";
/// And those without a memory card.
const NO_CARD: &str = "fn os_open(path: whole, how: whole) -> whole {\n  return -2\n}\n\nfn os_get(file: whole, p: whole, size: whole) -> whole {\n  return -2\n}\n\nfn os_put(file: whole, p: whole, count: whole) -> whole {\n  return -2\n}\n\nfn os_close(file: whole) { }\n\nfn os_names(path: whole) -> whole {\n  return -2\n}\n";
/// Signs of life between a program and what it starts, where that isn't there yet.
const NO_HEART: &str = "fn ht_beat() { }\nfn ht_patience() -> whole {\n  return -1\n}\nfn ht_ready(r: whole) { }\nfn ht_give(settings: whole) { }\nfn ht_given() { }\nfn ht_look(r: whole) { }\nfn ht_over(r: whole) { }\n";
const NO_BOARD: &str = "fn cb_file() -> whole {\n  return -1\n}\nfn tl_board() -> whole {\n  return rt_text(0, 0)\n}\n";

/// What computers have instead of deck.peri, when there is no music.
const QUIET: &str = "fn mu_feed() { }\nfn mu_stay() -> truth {\n  return false\n}\nfn mu_ahead(samples: whole) { }\nfn mu_fading() -> whole {\n  return -1\n}\nfn mu_fade() { }\nfn mu_heard() -> truth {\n  return false\n}\nfn mu_check() -> truth {\n  return false\n}\nfn mu_watched() -> truth {\n  return false\n}\nfn mu_allowed() -> truth {\n  return false\n}\nfn mu_background(yes: truth) { }\nfn mu_label(title: whole, artist: whole) { }\nfn mu_picture(path: whole) { }\n";

/// The kind of computer a program is for.
#[derive(Clone, Copy, PartialEq)]
pub enum System {
    Linux,
    LinuxArm,
    Windows,
    Android,
    /// A small chip without an operating system.
    Esp32C3,
    /// The older ESP32, with another processor.
    Esp32,
    /// An Arduino Uno. It has a way of its own to machine code: avr.rs.
    Uno,
}

impl System {
    /// The kind of computer this is, or the nearest we can build for.
    pub fn here() -> System {
        if cfg!(windows) {
            System::Windows
        } else if cfg!(target_arch = "aarch64") {
            System::LinuxArm
        } else {
            System::Linux
        }
    }

    /// Whether it is a small chip without an operating system.
    pub fn small(self) -> bool {
        matches!(self, System::Esp32C3 | System::Esp32 | System::Uno)
    }

    pub fn chip(self) -> Chip {
        match self {
            System::LinuxArm | System::Android => Chip::Arm64,
            System::Esp32C3 => Chip::Riscv,
            System::Esp32 => Chip::Xtensa,
            System::Uno => unreachable!("avr.rs makes programs for it"),
            System::Linux | System::Windows => Chip::X64,
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            System::Linux => "64-bit Linux",
            System::LinuxArm => "64-bit ARM Linux",
            System::Windows => "64-bit Windows",
            System::Android => "64-bit Android phones",
            System::Esp32C3 => "the ESP32-C3 chip",
            System::Esp32 => "the ESP32 chip",
            System::Uno => "an Arduino Uno",
        }
    }
}
/// Globals, the output and input buffers, then more globals for apps and
/// windows; see runtime.peri and canvas.peri.
const GLOBAL_BYTES: usize = 256 * 8 + 2 * 65536 + 512 * 8;
/// The first global that holds links from docks; see canvas.peri.
const DOCK_LINKS: usize = 16640 + 200;
/// The same on a small chip; see chip.peri.
const CHIP_LINKS: usize = 512;
const CHIP_GLOBAL_BYTES: usize = 808 * 8;
/// The older ESP32 also keeps what comes over the cable there.
const ESP32_GLOBAL_BYTES: usize = (816 + 256) * 8;
const STACK_BYTES: i64 = 512 << 20;
/// The sizes of the fixed parts of a list and a body.
const LIST: i32 = 24;
const BODY: i32 = 56;

/// What goes with a program that has a window or makes sounds.
#[derive(Default)]
pub struct Extras {
    /// What the window's title says.
    pub title: String,
    /// Names and contents of files packed in. Android apps have them elsewhere.
    pub files: Vec<(String, Vec<u8>)>,
    /// For a preview inside another app: the folder that it has to stay in.
    pub fence: Option<String>,
    /// For the flight recorder: where the recording is, and whether to play it.
    pub tape: Option<(String, bool)>,
}

/// `shown` is the file name and source to use in messages about problems.
/// Without it, nothing from the source goes in except what the program needs.
pub fn build(program: &Program, system: System, shown: Option<(&str, &str)>, extras: &Extras) -> Vec<u8> {
    let program = &improve(&only_used(program));
    let made = attempt(program, system, shown, extras, false).or_else(|| attempt(program, system, shown, extras, true));
    made.expect("far jumps always reach")
}

/// Where the code of a program for Linux is in memory.
pub const CODE_FROM: u64 = crate::program::CODE_AT + HEADERS as u64;

/// From here on, code is of this line or, without one, of this function of the runtime.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Mark {
    pub at: usize,
    pub name: String,
    pub pos: Pos,
}

/// A program for this computer, and what each part of its code is from.
pub fn build_mapped(program: &Program, shown: Option<(&str, &str)>, extras: &Extras) -> (Vec<u8>, Vec<Mark>) {
    SPOTS.with(|s| *s.borrow_mut() = Some(vec![]));
    let bytes = build(program, System::here(), shown, extras);
    (bytes, SPOTS.with(|s| s.borrow_mut().take()).unwrap())
}

thread_local! {
    static SPOTS: std::cell::RefCell<Option<Vec<Mark>>> = const { std::cell::RefCell::new(None) };
}

fn has_dock(program: &Program, name: &str) -> bool {
    program.docks.iter().any(|d| d == name)
}

/// Whether the program runs on top of the part for Wi-Fi. On an ESP32 that part also starts the
/// fast clock, without which a microphone has no beat.
pub fn needs_radio(program: &Program, system: System) -> bool {
    has_dock(program, "wifi") || has_dock(program, "camera") || system == System::Esp32 && hears(program)
}

fn hears(program: &Program) -> bool {
    program.uses.contains("sn_loud") || program.uses.contains("sn_claps")
}

/// near.peri and what it takes from vault.peri. The part for Wi-Fi does the slow things.
fn near_for_chips() -> String {
    let vault = kept::text("vault.peri");
    let mut out = [kept::text("near.peri"), kept::text("near_chip.peri"), NO_PORTAL, ""].join("\n");
    for name in ["room", "digit", "big", "put_big", "hash_start", "block", "hash_end", "mac_key", "mac", "wipe"] {
        let from = vault.find(&format!("fn vl_{name}(")).expect("in vault.peri");
        let to = from + vault[from..].find("\n}\n").unwrap() + 3;
        out += &vault[from..to].replace("os_map(", "nr_map(");
    }
    out
}

fn attempt(
    program: &Program,
    system: System,
    shown: Option<(&str, &str)>,
    extras: &Extras,
    far: bool,
) -> Option<Vec<u8>> {
    let mut g = Gen {
        bold: 0,
        font: 0,
        packed: 0,
        fence: 0,
        title: 0,
        system,
        p: program,
        shown,
        a: Asm::new(system.chip(), far),
        names: HashMap::new(),
        texts: HashMap::new(),
        types: vec![],
        visible: vec![],
        tools: vec![],
        tell: false,
        on_screen: vec![],
        extra: String::new(),
        body: None,
        slots: vec![],
        places: vec![],
        in_frame: 0,
        hidden: 0,
        drops: vec![],
        open: vec![],
        done: 0,
        stubs: vec![],
        in_runtime: false,
        crews: vec![],
        tape: extras.tape.as_ref().map_or(0, |t| if t.1 { 2 } else { 1 }),
        taping: false,
        tape_at: 0,
        line: Pos::default(),
        ranges: vec![],
        holds: vec![],
        hold_places: vec![],
    };
    SPOTS.with(|s| s.borrow_mut().iter_mut().for_each(|s| s.clear()));
    g.a.begins = if system == System::Windows { 0 } else { HEADERS };
    // Windows, touch, pictures and sounds. An app always has a screen of its own.
    let small = system.small();
    let eye = small && has_dock(program, "camera");
    let air = small && needs_radio(program, system);
    let rich = system == System::Android || program.native && !small;
    // Songs take a lot of code, which most programs don't need.
    let music = system != System::Android && (program.phone.contains(&"music") || program.phone.contains(&"fx")) || program.uses.contains("mu_save_wav");
    let has = |names: &[&str]| names.iter().any(|n| program.uses.contains(n));
    // So do gradients, curves, fonts and layers.
    let fancy = has(&["cv_linear", "cv_radial", "cv_sweep", "cv_fill", "cv_stroke", "cv_font", "cv_bold", "cv_layer"]);
    if small && program.phone.contains(&"near") {
        g.title = g.text(&extras.title);
    }
    if rich {
        // The font is the first thing in the data.
        g.font = g.a.data.len();
        g.a.data.extend(kept::bytes("font.bin"));
        g.bold = g.a.data.len();
        if has(&["cv_bold"]) {
            g.a.data.extend(kept::bytes("bold.bin"));
        } else {
            g.a.data.extend([0; 8]);
        }
        g.title = g.text(&extras.title);
        if system != System::Android {
            // The letters' license has to come along. In apps it is a file.
            g.a.data.extend(kept::bytes("font/OFL.txt"));
            // So does the one of libopus, which the Opus part follows.
            if music {
                g.a.data.extend(kept::bytes("licenses/libopus.txt"));
            }
        }
        g.packed = g.pack_files(if system == System::Android && extras.fence.is_none() { &[] } else { &extras.files });
    }
    g.fence = g.text(extras.fence.as_deref().unwrap_or_default());
    if let Some((path, _)) = &extras.tape {
        g.tape_at = g.text(path);
    }
    let start = g.start();
    let all = program.fns.len() + program.bodies.len();
    for (i, f) in program.fns.iter().enumerate() {
        steps::part(10, 40, i, all, || format!("fn {} at {:#010x}", f.name, g.a.code.len()));
        g.routine(&format!("fn {i}"), f, None);
    }
    for (b, body) in program.bodies.iter().enumerate() {
        steps::part(10, 40, program.fns.len() + b, all, || format!("body {} at {:#010x}", body.name, g.a.code.len()));
        for (h, r) in body.handlers.iter().enumerate() {
            g.routine(&format!("on {b} {h}"), r, Some(b));
            g.deliverer(b, h, r);
        }
    }
    g.routine("mission", &program.mission, None);
    for b in 0..program.bodies.len() {
        g.body_helpers(b);
    }
    let mut play = String::new();
    for n in 0..DOCK_SIGNALS.len() {
        if rich || small && ["clock", "pins", "cable", "sensors", "wifi", "near", "camera"].contains(&DOCK_SIGNALS[n].0) {
            g.emitter(&format!("cv_emit{n}"), &carries(n), false);
            if g.tape != 0 {
                // The recorder writes each signal down before it goes out, and can send it again.
                let (mut note, mut next, mut all) = (format!("tp_event({n})\n"), String::new(), String::new());
                for (i, t) in carries(n).iter().enumerate() {
                    note += &format!("{}(v{i})\n", g.tape_name(t, "note"));
                    next += &format!("v{i} = {}()\n", g.tape_name(t, "next"));
                    all += &format!("v{i}, ");
                }
                let begin = g.extra.rfind(&format!("fn cv_emit{n}(")).expect("just made");
                let at = begin + g.extra[begin..].find("{\n").unwrap() + 2;
                g.extra.insert_str(at, &format!("if raw_load(raw_global(246)) == 1 {{\n{note}}}\n"));
                play += &format!("if n == {n} {{\n{next}cv_emit{n}({all}raw_load(raw_global({})))\n}}\n", DOCK_LINKS + n);
            }
        }
    }
    if g.tape != 0 {
        g.extra += &format!("fn tp_play(n: whole) {{\n{play}}}\n");
    }
    if g.crews.is_empty() {
        g.type_helpers();
    } else {
        g.workers();
    }

    let near = near_for_chips();
    // Updates come to a room like those of near.
    let close = program.phone.contains(&"near") || has(&["wf_updates", "wf_update"]);
    let linux = kept::text("linux.peri");
    let mut os = match system {
        System::Linux | System::LinuxArm => vec![linux, kept::text("shelves.peri"), kept::text("terminal.peri")],
        System::Windows => vec![kept::text("windows.peri"), kept::text("shelves.peri")],
        System::Uno => unreachable!("avr.rs makes programs for it"),
        System::Esp32C3 | System::Esp32 => vec![
            kept::text("chip.peri"),
            if system == System::Esp32 { kept::text("esp32.peri") } else { kept::text("c3.peri") },
            if program.phone.contains(&"cable") { kept::text("talk_chip.peri") } else { NO_CABLE },
            if has(&["pn_beside"]) { kept::text("beside.peri") } else { "" },
            if ["sensors", "display"].iter().any(|d| has_dock(program, d)) || has(&["pn_beside"]) { kept::text("sensors.peri") } else { NO_SENSORS },
            if has_dock(program, "display") { kept::text("display.peri") } else { "" },
            if has_dock(program, "motors") { kept::text("motors.peri") } else { "" },
            match system {
                _ if !has_dock(program, "lights") => "",
                System::Esp32 => kept::text("lights.peri lights_esp32.peri"),
                _ => kept::text("lights.peri lights_c3.peri"),
            },
            match system {
                _ if !hears(program) => NO_MIC,
                System::Esp32 => kept::text("mic.peri mic_esp32.peri"),
                _ => kept::text("mic.peri mic_c3.peri"),
            },
            if has(&["fl_card", "fl_format", "pn_beside"]) { kept::text("card.peri") } else if has(&["files", "nr_show"]) { kept::text("keep.peri") } else { NO_CARD },
            if air { kept::text("wifi.peri") } else { NO_WIFI },
            if !close { NO_NEAR } else { &near },
            match close {
                true if has(&["nr_show"]) => kept::text("near_file.peri"),
                true => "fn nr_feed_file(q: whole) -> truth {\n  return false\n}\n",
                false => "",
            },
            if has(&["wf_updates", "wf_update"]) { kept::text("renew.peri") } else { NO_RENEW },
            if has(&["wf_update"]) { kept::text("renew_file.peri") } else { "" },
            if eye { kept::text("eye.peri") } else { NO_EYE },
            match close {
                true if eye => kept::text("eye_near.peri"),
                true => NO_SHOW,
                false => "",
            },
        ],
        System::Android => vec![linux, kept::text("shelves.peri"), kept::text("android.peri"), kept::text("services.peri"), kept::text("fetch.peri"), kept::text("background.peri"), kept::text("child.peri"), kept::text("keyboard.peri"), kept::text("photos.peri"), kept::text("camera.peri"), kept::text("fx.peri"), kept::text("tuner.peri")],
    };
    if rich {
        os.extend([kept::text("canvas.peri"), kept::text("pictures.peri"), kept::text("sounds.peri"), kept::text("web.peri"), kept::text("lines.peri"), kept::text("moments.peri"), kept::text("tools.peri"), kept::text("png.peri"), kept::text("save.peri"), kept::text("zip.peri"), kept::text("vault.peri"), kept::text("strong.peri"), kept::text("near.peri"), kept::text("near_large.peri"), kept::text("near_show.peri"), kept::text("qr.peri")]);
        if music {
            os.extend([kept::text("tunes.peri"), kept::text("ogg.peri"), kept::text("opus.peri")]);
        }
    }
    if rich {
        if system == System::Android {
            os.push(if has(&["mu_play"]) { kept::text("begin.peri") } else { "fn bg_song(r: whole) { }\nfn mu_over() { }\n" });
            os.push(if has(&["mu_ready", "mu_background"]) { kept::text("art.peri") } else { "fn bg_art(r: whole) { }\nfn ar_image(song: whole) -> whole {\n  return 0\n}\n" });
        }
        if system == System::Android {
            let shows = ["vd_watch", "vd_open", "vd_close", "vd_title", "vd_colors", "vd_neighbors", "vd_begin_at", "vd_place", "vd_playing", "vd_subtitles"];
            os.push(if has(&shows) { kept::text("stage.peri") } else { NO_STAGE });
        }
        if system == System::Android {
            os.push(if has(&["ph_dark_signs", "ph_back_leaves"]) { kept::text("manner.peri") } else { "fn mn_apply() { }\nfn mn_again() { }\n" });
            os.push(NO_HEART);
            os.push(if has(&["tl_board", "tk_open"]) { kept::text("board.peri") } else { NO_BOARD });
            os.push(if has(&["vd_picture"]) { kept::text("frames.peri") } else { NO_FRAMES });
            os.push(if has(&["ph_volume", "ph_set_volume", "ph_metered", "ph_country"]) { kept::text("state.peri") } else { "" });
        } else {
            os.push(NO_STATE);
            os.push(NO_BOARD);
        }
        os.extend(match system {
            _ if !program.phone.contains(&"cable") => [NO_CABLE, ""],
            System::Android => [kept::text("talk.peri"), kept::text("talk_phone.peri")],
            System::Windows => [kept::text("talk.peri"), NOT_YET],
            _ => [kept::text("talk.peri"), kept::text("talk_linux.peri")],
        });
        os.push(if has(&["mu_words"]) { kept::text("words.peri") } else { "" });
        os.push(if fancy { kept::text("paths.peri") } else { PLAIN });
        let others = has(&["ph_share", "ph_has", "ph_tell", "ph_old_settings", "ph_old_secret", "ph_last_end", "ph_small", "mu_buttons", "phone.asked", "music.plugged"])
            || ["widget", "page"].iter().any(|d| program.phone.contains(d));
        let safe = has(&["vl_keep", "vl_kept", "vl_drop"]);
        let ears = has(&["fx_even", "fx_listen", "fx_levels"]);
        let others = others || system == System::Android && (safe || ears);
        os.push(match (system, others) {
            (System::Android, true) => kept::text("others.peri bars.peri"),
            (System::Android, false) => ALONE,
            _ => "fn ot_first() { }\n",
        });
        if system == System::Android && program.phone.contains(&"widget") {
            os.push(kept::text("wake.peri"));
        }
        if system != System::Android {
            if others {
                os.push(NO_OTHERS);
            }
            if safe {
                os.push(kept::text("safe.peri"));
            }
            if music {
                os.push(if ears { kept::text("ears.peri bars.peri") } else { DEAF });
            }
        }
        if program.phone.contains(&"portal") {
            os.push(kept::text("portal.peri"));
            os.extend(match system {
                System::Windows => vec![kept::text("portal32.peri")],
                System::Android => vec![kept::text("wall.peri"), "fn os_app() -> truth {\n  return true\n}\n"],
                _ => vec![kept::text("wall.peri"), "fn os_app() -> truth {\n  return false\n}\n"],
            });
        } else {
            os.push(NO_PORTAL);
        }
        os.push(if system == System::Windows { kept::text("winsock.peri") } else { kept::text("net.peri") });
        os.push(if program.phone.contains(&"harbor") { kept::text("harbor.peri") } else { NO_HARBOR });
    }
    if rich && system != System::Android {
        os.extend([kept::text("window.peri"), kept::text("curl.peri"), kept::text("jpeg.peri")]);
        os.extend(if music { [kept::text("deck.peri"), kept::text("station.peri"), kept::text("songs.peri")] } else { [QUIET, "", ""] });
        if system == System::Windows {
            os.push(kept::text("user32.peri"));
        } else {
            os.extend([kept::text("child.peri"), kept::text("process.peri"), kept::text("x11.peri")]);
        }
        if system != System::Windows {
            os.push(kept::text("heart.peri"));
        } else {
            os.push(NO_HEART);
        }
    } else if !matches!(system, System::Esp32C3 | System::Esp32) {
        // A chip writes it down; see chip.peri.
        os.push("fn os_show_problem(t: whole) { }");
    }
    // Where more memory comes from when what we have is used up; chip.peri has its own way.
    if !small {
        os.push("fn rt_more(room: whole) {\n  raw_store(raw_global(0), rt_map(4194304))\n  raw_store(raw_global(1), raw_load(raw_global(0)) + 4194304)\n}\n");
    }
    // How much waits to be shown, or to be read by keyboard.ask.
    os.push(if small { "fn os_hold() -> whole {\n  return 1024\n}\n" } else { "fn os_hold() -> whole {\n  return 65536\n}\n" });
    let os = os.join("\n");
    steps::say(42, &format!("reading the support code for {}", system.describe()));
    let arm = match system.chip() {
        Chip::X64 => "",
        Chip::Arm64 => kept::text("arm.peri"),
        Chip::Riscv | Chip::Xtensa => kept::text("arm.peri root.peri"),
    };
    let runtime = kept::text("runtime.peri");
    let crew = match system {
        _ if g.crews.is_empty() => String::new(),
        System::Windows => kept::text("crew.peri crew_windows.peri").into(),
        _ => {
            let begin = if system == System::Android { "ndk_pthread_create(raw_global(205), 0, entry_cr_work(), p) == 0" } else { "raw_worker(p) > 0" };
            let size = crate::asm::WORKER_STACK + 4096;
            let worker = format!("fn os_cr_worker() -> truth {{\n  p = os_map({size})\n  return p != 0 and {begin}\n}}\n");
            kept::text("crew.peri crew_linux.peri").to_string() + &worker
        }
    };
    let fields = match system {
        _ if !program.uses.iter().any(|u| u.starts_with("fd_")) => "",
        System::Windows => kept::text("fields.peri fields_windows.peri"),
        _ => kept::text("fields.peri fields_linux.peri"),
    };
    let (runtime, tape) = match g.tape {
        0 => (runtime.to_string(), ""),
        _ => {
            let fields = if fields.is_empty() { "" } else { " fields_tape.peri" };
            (runtime.replace("fn rt_stop_with(t: whole) {\n", "fn rt_stop_with(t: whole) {\n  tp_stopped(t)\n"), kept::text(&format!("tape.peri{fields}")))
        }
    };
    let text = format!("{runtime}\n{os}\n{arm}\n{tape}\n{crew}\n{fields}\n{}\nmission {{ }}\n", g.extra);
    let ready = |e: Vec<Error>| -> Program { panic!("runtime: {}", e[0].render("runtime.peri", &text)) };
    let runtime = parse(&text).map_err(|e| vec![*e]).and_then(|i| check_runtime(&i)).unwrap_or_else(ready);
    g.runtime(&improve(&runtime));
    if !g.crews.is_empty() {
        // The workers' copy. It leaves alone how often something is used if that was lent, and it can't stop the program by itself.
        let text = text.replace("fn rt_stop_with(", "fn rt_stopped_with(").replace("fn cr_stop(", "fn rt_stop_with(");
        let text = text.replace("fn rt_keep(", "fn rt_kept(").replace("fn cr_more(", "fn rt_keep(");
        let text = lending(&text);
        let theirs = parse(&text).map_err(|e| vec![*e]).and_then(|i| check_runtime(&i)).unwrap_or_else(ready);
        g.a.lent = true;
        g.runtime(&improve(&theirs));
        let work = g.name("cr_work");
        g.a.lent = false;
        if matches!(system, System::Windows | System::Android) {
            let l = g.name("entry_cr_work");
            g.a.here(l);
            g.a.worker_entry(work);
        }
    }
    if let Some(l) = g.names.get("quick").copied() {
        g.a.quick_code(l, if system.chip() == Chip::Arm64 { include_bytes!("quick.arm") } else { include_bytes!("quick.x64") }, if system == System::Windows { 0 } else { HEADERS });
    }
    if let Some(l) = g.names.get("forge").copied() {
        g.a.quick_code(l, if system.chip() == Chip::Arm64 { include_bytes!("forge.arm") } else { include_bytes!("forge.x64") }, if system == System::Windows { 0 } else { HEADERS });
    }
    let (mut created, mut wake) = (None, None);
    if system == System::Android {
        created = Some(g.android_entries(&runtime));
        wake = g.names.get("entry_ui_wake").copied();
    }
    let g_fault = g.names.get("fault").copied();
    let Gen { a, .. } = g;
    steps::say(86, &format!("joining {} bytes of code and {} of data", a.code.len(), a.data.len()));
    match system {
        System::Linux | System::LinuxArm => a.linux_program(start, GLOBAL_BYTES),
        System::Esp32C3 => a.chip_program(start, CHIP_GLOBAL_BYTES, air),
        System::Esp32 => Some(a.esp32_program(start, g_fault.expect("it has one"), ESP32_GLOBAL_BYTES, air, eye)),
        System::Windows => Some(a.windows_program(start, GLOBAL_BYTES, STACK_BYTES as u64, program.canvas)),
        System::Android => a.android_library(created.unwrap(), wake, GLOBAL_BYTES),
        System::Uno => None,
    }
}

#[derive(Clone, Copy)]
enum Simple {
    Number(i32),
    Slot(u8, i32),
    /// A variable that lives in a register: one of the KEPT ones or, outside bodies, SELF.
    Reg(u8),
    /// The same for a real number, in a real register.
    Float(u8),
}

/// Something 'return', 'stop' and 'skip' may have to leave.
enum Open {
    Loop { again: Label, out: Label },
    Orbit(usize, usize),
}

enum Stub {
    Text(usize),
    /// Position in SECOND, list in VALUE.
    Index(usize),
    /// How far up the stack the key is, and whether it is a text.
    Key(usize, bool, usize),
    /// A function failed; the message is in global 200.
    Failed(usize),
    /// The unreadable text is on top of the stack.
    Read(usize),
    /// The problem is in VALUE, and the path this far up the stack.
    File(i32, usize, usize),
    /// The list or shape in VALUE is used elsewhere too, and its place is in THIRD. Copy it, then go on.
    Copy(Type, Label, Pos),
    /// What is held isn't known yet. Find it, then go on.
    /// It may be for a position in it, which then has to be there too.
    Hold(Box<Hold>, Pos, Option<(Ex, Pos)>, Label, Pos),
}

/// A row or shape that stays in a register while a loop runs; see holds.rs.
#[derive(Clone)]
struct Hold {
    wish: Wish,
    place: Simple,
    /// What the list is, and what is held.
    list: Type,
    held: Type,
    known: Known,
    /// The last round of the loop, if a row is only held when it reaches that far.
    last: Option<(usize, Simple)>,
}

/// Whether what is held is there at this point of the code.
#[derive(Clone, Copy, PartialEq)]
enum Known {
    /// Its register still has something else.
    Not,
    /// It is there, or 0.
    Maybe,
    Yes,
}

struct Gen<'p> {
    /// What the loop around this holds, and where such things can go.
    holds: Vec<Hold>,
    hold_places: Vec<Simple>,
    /// The same for the bold letters.
    bold: usize,
    /// Where the font is in the data, for apps.
    font: usize,
    /// Where packed files and the title are.
    packed: usize,
    fence: usize,
    title: usize,
    system: System,
    p: &'p Program,
    shown: Option<(&'p str, &'p str)>,
    a: Asm,
    names: HashMap<String, Label>,
    texts: HashMap<String, usize>,
    /// Lists, shapes and bodies that need helper functions.
    types: Vec<Type>,
    /// Which of those are ever shown. Only they bring their names along.
    visible: Vec<usize>,
    /// Extra helper functions for some of those types.
    tools: Vec<(usize, &'static str)>,
    /// Whether to say what went wrong when something fails.
    tell: bool,
    /// Signals linked to the screen somewhere: body, signal.
    on_screen: Vec<(usize, usize)>,
    /// Helper functions, written as Perigree source.
    extra: String,

    // About the routine being compiled:
    body: Option<usize>,
    slots: Vec<Type>,
    /// Where each slot lives.
    places: Vec<Simple>,
    /// How many 8-byte steps of the frame hold variables; loop places come after.
    in_frame: usize,
    hidden: usize,
    drops: Vec<(i32, Type)>,
    open: Vec<Open>,
    done: Label,
    stubs: Vec<(Label, Stub)>,
    in_runtime: bool,
    /// 1 to write down what comes from outside, 2 to play that again, and whether the next action is written down already.
    tape: u8,
    taping: bool,
    tape_at: usize,
    /// The loops around what is being made.
    ranges: Vec<Range>,
    /// Only for profiling: the line that is being made.
    line: Pos,
    /// The functions that crews work on. While the workers' copy is made, 'a.lent' is true.
    crews: Vec<usize>,
}

/// The support code as workers need it: one use fewer only if the value wasn't lent.
fn lending(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let less = line.trim_start().strip_prefix("raw_store(").and_then(|l| {
            let (what, rest) = l.split_once(", raw_load(")?;
            (rest == format!("{what}) - 1)")).then_some(what)
        });
        match less {
            // cr_less itself stays as it is.
            Some(what) if !line.starts_with("    raw_store(p,") || !out.ends_with("if raw_load(p) < 4294967296 {\n") => out += &format!("cr_less({what})"),
            _ => out += line,
        }
        out.push('\n');
    }
    out
}

/// Loops keep their place in extra slots; this many are needed.
fn loops(code: &Code) -> usize {
    code.iter()
        .map(|s| match s {
            St::If(arms, last) => arms.iter().map(|a| loops(&a.1)).sum::<usize>() + loops(last),
            St::While(_, c) | St::Orbit(_, _, c) | St::Rescue(_, _, _, c) => loops(c),
            St::ForRange(_, _, _, c) | St::ForEach(_, _, c) => 2 + loops(c),
            St::Crew(c) => loops(&c.prepare) + loops(&c.alone),
            _ => 0,
        })
        .sum()
}

/// The number that Linux on this chip gives a system call.
fn linux_number(name: &str, chip: Chip) -> i32 {
    let (x64, arm64) = match name {
        "sys_read" => (0, 63),
        "sys_write" => (1, 64),
        "sys_lseek" => (8, 62),
        "sys_close" => (3, 57),
        "sys_mmap" => (9, 222),
        "sys_munmap" => (11, 215),
        "sys_exit" => (231, 94),
        "sys_ioctl" => (16, 29),
        "sys_clock" => (228, 113),
        "sys_fstatfs" => (138, 44),
        "sys_getdents" => (217, 61),
        "sys_openat" => (257, 56),
        "sys_faccessat" => (269, 48),
        "sys_unlinkat" => (263, 35),
        "sys_mkdirat" => (258, 34),
        "sys_renameat" => (264, 38),
        "sys_clone" => (56, 220),
        "sys_sigaction" => (13, 134),
        "sys_dup3" => (292, 24),
        "sys_execve" => (59, 221),
        "sys_kill" => (62, 129),
        "sys_setsid" => (112, 157),
        "sys_getuid" => (102, 174),
        "sys_stat" => (262, 79),
        "sys_prctl" => (157, 167),
        "sys_prlimit" => (302, 261),
        "sys_symlinkat" => (266, 36),
        "sys_readlinkat" => (267, 78),
        "sys_getcwd" => (79, 17),
        "sys_wait4" => (61, 260),
        "sys_pipe" => (293, 59),
        "sys_chdir" => (80, 49),
        "sys_mprotect" => (10, 226),
        "sys_mremap" => (25, 216),
        "sys_random" => (318, 278),
        "sys_affinity" => (204, 123),
        "sys_futex" => (202, 98),
        "sys_bind" => (49, 200),
        "sys_listen" => (50, 201),
        "sys_accept" => (288, 242),
        "sys_getsockname" => (51, 204),
        "sys_sendto" => (44, 206),
        "sys_recvfrom" => (45, 207),
        "sys_setsockopt" => (54, 208),
        "sys_fchmodat" => (268, 53),
        "sys_sigmask" => (14, 135),
        "sys_sigstack" => (131, 132),
        "sys_ppoll" => (271, 73),
        "sys_socket" => (41, 198),
        "sys_connect" => (42, 203),
        "sys_fcntl" => (72, 25),
        // Not a call, but the flag that says to open only folders.
        "sys_folder" => (0x10000, 0x4000),
        _ => unreachable!("{name}"),
    };
    match chip {
        Chip::X64 => x64,
        Chip::Arm64 => arm64,
        Chip::Riscv | Chip::Xtensa => unreachable!("there is no Linux in a small chip"),
    }
}

/// How many bytes a raw function loads or stores.
fn raw_size(name: &str) -> i32 {
    match name {
        "raw_four" | "raw_set_four" => 4,
        "raw_byte" | "raw_set_byte" => 1,
        _ => 8,
    }
}

/// Whether an address depends on variables only, and not on what is in memory.
fn steady_address(e: &Ex) -> bool {
    match e {
        Ex::Whole(_) | Ex::Local(_) => true,
        Ex::WholeOp(_, a, b, _) => steady_address(a) && steady_address(b),
        Ex::Builtin(Builtin::Raw("raw_global"), args, _) => steady_address(&args[0]),
        _ => false,
    }
}

/// Estimate how often each slot is used, counting a loop as ten rounds.
struct Uses(Vec<u64>);

impl Uses {
    fn slot(&mut self, n: usize, times: u64) {
        self.0[n] = self.0[n].saturating_add(times);
    }

    fn ex(&mut self, e: &Ex, times: u64) {
        if let Ex::Local(n) = e {
            self.slot(*n, times);
        }
        if let Ex::With(first, _) = e {
            first.iter().for_each(|x| self.slot(x.0, times));
        }
        e.parts(&mut |x| self.ex(x, times));
    }

    fn code(&mut self, code: &Code, times: u64) {
        let inner = times.saturating_mul(10);
        for s in code {
            match s {
                St::Trial(_) => unreachable!("only in tests"),
                St::Line(_) => {}
                St::Create(n, e) => {
                    self.slot(*n, times);
                    self.ex(e, times);
                }
                St::Set(p, e) | St::Add(p, e) => {
                    if let Root::Local(n) = p.root {
                        self.slot(n, times);
                    }
                    for s in &p.path {
                        if let Step::Index(e, _) = s {
                            self.ex(e, times);
                        }
                    }
                    self.ex(e, times);
                }
                St::Remove(p) => {
                    for s in &p.path {
                        if let Step::Index(e, _) = s {
                            self.ex(e, times);
                        }
                    }
                }
                St::Rescue(slot, e, _, code) => {
                    slot.iter().for_each(|n| self.slot(*n, times));
                    self.ex(e, times);
                    self.code(code, times);
                }
                St::If(arms, last) => {
                    for (c, code) in arms {
                        self.ex(c, times);
                        self.code(code, times);
                    }
                    self.code(last, times);
                }
                St::While(c, code) => {
                    self.ex(c, inner);
                    self.code(code, inner);
                }
                St::Orbit(_, _, code) => self.code(code, times),
                St::ForRange(n, a, z, code) => {
                    self.slot(*n, inner * 2);
                    self.ex(a, times);
                    self.ex(z, times);
                    self.code(code, inner);
                }
                St::ForEach(n, e, code) => {
                    self.slot(*n, inner);
                    self.ex(e, times);
                    self.code(code, inner);
                }
                St::Return(Some(e)) | St::Do(e) | St::Fail(e, ..) => self.ex(e, times),
                St::Crew(c) => {
                    self.code(&c.prepare, times);
                    self.code(&c.alone, times);
                    self.code(&c.tidy, times);
                }
                St::Return(None) | St::Stop | St::Skip => {}
                St::Link(e, _, to, _) => {
                    self.ex(e, times);
                    if let Target::Handler(e, _) = to {
                        self.ex(e, times);
                    }
                }
                St::LinkDock(_, e, _, _) => self.ex(e, times),
                St::Send(e, _, args, _) => {
                    self.ex(e, times);
                    args.iter().for_each(|e| self.ex(e, times));
                }
                St::Emit(_, args) => args.iter().for_each(|e| self.ex(e, times)),
            }
        }
    }
}

/// A multiplier and shift that do the same as dividing by d, for |d| >= 2.
/// The method is from Warren's "Hacker's Delight".
fn divide_by(d: i64) -> (i64, u8) {
    let two63 = 1u128 << 63;
    let size = d.unsigned_abs() as u128;
    let t = two63 + (d < 0) as u128;
    let limit = t - 1 - t % size;
    let mut p = 63;
    loop {
        p += 1;
        let power = 1u128 << p;
        if power > limit * (size - power % size) {
            let m = ((power + size - power % size) / size) as u64 as i64;
            return (if d < 0 { m.wrapping_neg() } else { m }, (p - 64) as u8);
        }
    }
}

/// The function that finds a key in a table.
fn find_key(key: &Type) -> &'static str {
    if *key == Type::Text { "rt_find_text" } else { "rt_find_whole" }
}

/// The processor's condition for whole numbers, and its opposite.
fn conditions(op: BinOp) -> (u8, u8) {
    match op {
        BinOp::Eq => (E, NE),
        BinOp::Ne => (NE, E),
        BinOp::Lt => (L, GE),
        BinOp::Le => (LE, G),
        BinOp::Gt => (G, LE),
        _ => (GE, L),
    }
}

/// What is known about the variable of a loop.
struct Range {
    var: usize,
    /// The least it can be.
    first: i64,
    /// It is always this much below the length of this list, or more.
    list: Option<((bool, usize), i64)>,
}

/// A variable or field that is a list itself: whether it is a field, and which.
fn whole_list(x: &Ex) -> Option<(bool, usize)> {
    match x {
        Ex::Local(n) => Some((false, *n)),
        Ex::Field(n) => Some((true, *n)),
        _ => None,
    }
}

/// Whether a step can give a list another length, or put another list in its place.
fn resizes(s: &St, list: (bool, usize)) -> bool {
    let this = |p: &Place| list == match p.root {
        Root::Local(n) => (false, n),
        Root::Field(n) => (true, n),
    };
    let slot = |n: usize| list == (false, n);
    match s {
        St::Create(n, _) | St::ForRange(n, ..) | St::ForEach(n, ..) => slot(*n),
        St::Set(p, _) | St::Add(p, _) => p.path.is_empty() && this(p),
        St::Remove(p) => p.path.len() == 1 && this(p),
        St::Rescue(a, _, b, _) => a.is_some_and(slot) || b.is_some_and(slot),
        St::Orbit(from, to, _) => !list.0 && (*from..*to).contains(&list.1),
        St::Crew(_) => true,
        _ => false,
    }
}

impl<'p> Gen<'p> {
    fn name(&mut self, name: &str) -> Label {
        let workers;
        let name = if self.a.lent && !name.starts_with("entry_") && name != "quick" && name != "forge" {
            workers = format!("w:{name}");
            &workers
        } else {
            name
        };
        if let Some(l) = self.names.get(name) {
            return *l;
        }
        let l = self.a.label();
        self.names.insert(name.into(), l);
        l
    }

    /// Call a function whose values are already pushed.
    fn call(&mut self, name: &str, count: usize) {
        let l = self.name(name);
        self.a.call(l);
        self.a.discard(count);
    }

    /// Store a text in the program file. Its use count never runs out.
    fn text(&mut self, s: &str) -> usize {
        if let Some(at) = self.texts.get(s) {
            return *at;
        }
        let d = &mut self.a.data;
        d.resize(d.len().next_multiple_of(8), 0);
        let at = d.len();
        d.extend((1i64 << 62 | 1 << 30).to_le_bytes()); // small chips only look at the lower half
        d.extend((s.len() as i64).to_le_bytes());
        d.extend(s.as_bytes());
        self.texts.insert(s.into(), at);
        at
    }

    /// Put files in the program; window.peri says how. Gives where they start.
    fn pack_files(&mut self, files: &[(String, Vec<u8>)]) -> usize {
        let mut list = (files.len() as i64).to_le_bytes().to_vec();
        let mut all: Vec<u8> = vec![];
        let from = 8 + files.len() * 32;
        for (name, data) in files {
            for part in [name.as_bytes(), data] {
                list.extend(((from + all.len()) as i64).to_le_bytes());
                list.extend((part.len() as i64).to_le_bytes());
                all.extend(part);
            }
        }
        let d = &mut self.a.data;
        d.resize(d.len().next_multiple_of(8), 0);
        let at = d.len();
        d.extend(list);
        d.extend(all);
        at
    }

    fn push_text(&mut self, s: &str) {
        let at = self.text(s);
        self.a.data_address(at);
        self.a.push(VALUE);
    }

    // ---- types ----

    fn type_id(&mut self, t: &Type) -> usize {
        if let Some(i) = self.types.iter().position(|x| x == t) {
            return i;
        }
        self.types.push(t.clone());
        self.types.len() - 1
    }

    fn free_name(&mut self, t: &Type) -> String {
        if let Type::Numbers(_) = t {
            return "fd_free".into();
        }
        if *t == Type::Text { "rt_text_free".into() } else { format!("t{}_free", self.type_id(t)) }
    }

    /// The function that shows a value; inside lists and shapes, text gets quotes.
    fn show_name(&mut self, t: &Type, inside: bool) -> String {
        match t {
            Type::Whole => "rt_put_whole".into(),
            Type::Real => "rt_put_real".into(),
            Type::Truth => "rt_put_truth".into(),
            Type::Text if inside => "rt_put_quoted".into(),
            Type::Text => "rt_put".into(),
            Type::Numbers(_) => "fd_show".into(),
            _ => {
                let id = self.type_id(t);
                if !self.visible.contains(&id) {
                    self.visible.push(id);
                }
                format!("t{id}_show")
            }
        }
    }

    /// Perigree code that ends one use of a value.
    fn drop_source(&mut self, t: &Type, value: &str) -> String {
        if !counted(t) {
            return String::new();
        }
        let free = self.free_name(t);
        format!("raw_store({value}, raw_load({value}) - 1)\nif raw_load({value}) == 0 {{\n{free}({value})\n}}\n")
    }

    fn same_source(&mut self, t: &Type, a: &str, b: &str) -> String {
        match t {
            Type::Real => format!("raw_real({a}) == raw_real({b})"),
            Type::Text => format!("rt_text_same({a}, {b})"),
            Type::Numbers(_) => format!("fd_same({a}, {b})"),
            Type::List(_) | Type::Table(..) | Type::Shape(_) => format!("t{}_same({a}, {b})", self.type_id(t)),
            _ => format!("{a} == {b}"),
        }
    }

    /// Write the helper functions for every type in use.
    fn type_helpers(&mut self) {
        let (mut i, mut v, mut n) = (0, 0, 0);
        // Writing one helper can call for another.
        while i < self.types.len() || v < self.visible.len() || n < self.tools.len() {
            if i == self.types.len() && n < self.tools.len() {
                let (id, name) = self.tools[n];
                self.tool_helper(id, name);
                n += 1;
                continue;
            }
            if i == self.types.len() {
                self.show_helper(self.visible[v]);
                v += 1;
                continue;
            }
            let t = self.types[i].clone();
            let (mut free, mut copy, mut same) = (String::new(), String::new(), String::new());
            match &t {
                Type::List(inner) => {
                    let item = "item = raw_load(p + 24 + i * 8)";
                    let each = "for i in 0 to raw_load(p + 8) - 1 {";
                    if counted(inner) {
                        free = format!("{each}\n{item}\n{}}}\n", self.drop_source(inner, "item"));
                        copy = format!("{each}\nrt_keep(raw_load(p + 24 + i * 8))\n}}\n");
                    }
                    free += "rt_list_free(p)\n";
                    copy += "return rt_list_copy(p)\n";
                    let eq = self.same_source(inner, "raw_load(p + 24 + i * 8)", "raw_load(q + 24 + i * 8)");
                    same = format!("if raw_load(p + 8) != raw_load(q + 8) {{\nreturn false\n}}\n{each}\nif not ({eq}) {{\nreturn false\n}}\n}}\nreturn true\n");
                }
                Type::Table(key, value) => {
                    let (keys, values) = (Type::List(key.clone()), Type::List(value.clone()));
                    free = "keys = raw_load(p + 16)\nvalues = raw_load(p + 24)\n".into();
                    free += &self.drop_source(&keys, "keys");
                    free += &self.drop_source(&values, "values");
                    free += "rt_index_free(p)\nrt_free(p, 48)\n";
                    copy = "return rt_table_copy(p)\n".into();
                    let find = find_key(key);
                    let eq = self.same_source(value, "raw_load(values + i * 8)", "raw_load(raw_load(q + 24) + 24 + n * 8)");
                    same = format!("if raw_load(p + 8) != raw_load(q + 8) {{\nreturn false\n}}\nkeys = raw_load(p + 16) + 24\nvalues = raw_load(p + 24) + 24\nfor i in 0 to raw_load(p + 8) - 1 {{\nn = {find}(q, raw_load(keys + i * 8))\nif n < 0 {{\nreturn false\n}}\nif not ({eq}) {{\nreturn false\n}}\n}}\nreturn true\n");
                }
                Type::Shape(id) => {
                    let shape = &self.p.shapes[*id];
                    let size = 8 + shape.fields.len() * 8;
                    copy = format!("q = rt_shape({size})\nraw_copy(q + 8, p + 8, {})\nraw_store(p, raw_load(p) - 1)\n", size - 8);
                    for (n, (_, ty)) in shape.fields.iter().enumerate() {
                        let at = 8 + n * 8;
                        if counted(ty) {
                            free += &format!("f{n} = raw_load(p + {at})\n{}", self.drop_source(ty, &format!("f{n}")));
                            copy += &format!("rt_keep(raw_load(p + {at}))\n");
                        }
                        let eq = self.same_source(ty, &format!("raw_load(p + {at})"), &format!("raw_load(q + {at})"));
                        same += &format!("if not ({eq}) {{\nreturn false\n}}\n");
                    }
                    free += &format!("rt_free(p, {size})\n");
                    copy += "return q\n";
                    same += "return true\n";
                }
                Type::Body(_) => free += "rt_free(p, raw_load(p + 16))\n",
                _ => unreachable!("only counted types have helpers"),
            }
            self.extra += &format!("fn t{i}_free(p: whole) {{\n{free}}}\n");
            if !matches!(t, Type::Body(_)) {
                self.extra += &format!("fn t{i}_copy(p: whole) -> whole {{\n{copy}}}\n");
                self.extra += &format!("fn t{i}_same(p: whole, q: whole) -> truth {{\n{same}}}\n");
            }
            i += 1;
        }
    }

    /// The name of a helper that only some programs need.
    fn tool(&mut self, t: &Type, name: &'static str) -> String {
        let id = self.type_id(t);
        if !self.tools.contains(&(id, name)) {
            self.tools.push((id, name));
        }
        format!("t{id}_{name}")
    }

    fn tool_helper(&mut self, id: usize, name: &str) {
        let source = match (name, self.types[id].clone()) {
            // Make sure nothing else uses the list in this slot, and give it.
            ("ours", _) => format!("(slot: whole) -> whole {{
p = raw_load(slot)
if raw_load(p) > 1 {{
q = t{id}_copy(p)
raw_store(slot, q)
return q
}}
return p
}}"),
            // For the flight recorder: write a value down, and read it again.
            ("note", Type::List(i)) => {
                let one = self.tape_name(&i, "note");
                format!("(p: whole) {{\ntp_number(108, raw_load(p + 8))\nfor i in 0 to raw_load(p + 8) - 1 {{\n{one}(raw_load(p + 24 + i * 8))\n}}\n}}")
            }
            ("next", Type::List(i)) => {
                let one = self.tape_name(&i, "next");
                format!("() -> whole {{\nq = rt_list(tp_take(108))\nfor i in 0 to raw_load(q + 8) - 1 {{\nraw_store(q + 24 + i * 8, {one}())\n}}\nreturn q\n}}")
            }
            ("note", Type::Table(k, v)) => {
                let (k, v) = (self.tape_name(&Type::List(k), "note"), self.tape_name(&Type::List(v), "note"));
                format!("(p: whole) {{\ntp_number(107, raw_load(p + 8))\n{k}(raw_load(p + 16))\n{v}(raw_load(p + 24))\n}}")
            }
            ("next", Type::Table(k, v)) => {
                let (k, v) = (self.tape_name(&Type::List(k), "next"), self.tape_name(&Type::List(v), "next"));
                format!("() -> whole {{\ncount = tp_take(107)\nkeys = {k}()\nvalues = {v}()\nq = rt_alloc(48)\nraw_store(q, 1)\nraw_store(q + 8, count)\nraw_store(q + 16, keys)\nraw_store(q + 24, values)\nraw_store(q + 32, 0)\nraw_store(q + 40, 0)\nreturn q\n}}")
            }
            // Lend a value to the workers, or take it back: 'by' goes to every count of uses inside.
            ("lend", t) => {
                let program = self.p;
                let shapes = &program.shapes;
                let mut inside = |t: &Type, value: &str| match t {
                    Type::Text => format!("raw_store({value}, raw_load({value}) + by)\n"),
                    Type::Numbers(_) => format!("fd_lend({value}, by)\n"),
                    t if counted(t) => format!("{}({value}, by)\n", self.tool(t, "lend")),
                    _ => String::new(),
                };
                let more = match &t {
                    Type::List(i) if counted(i) => format!("for i in 0 to raw_load(p + 8) - 1 {{\n{}}}\n", inside(i, "raw_load(p + 24 + i * 8)")),
                    Type::Table(k, v) => {
                        // Workers can't make the index when they first need it.
                        let find = find_key(k);
                        let index = format!("if raw_load(p + 8) > 0 {{\n{find}(p, raw_load(raw_load(p + 16) + 24))\n}}\n").replace(&format!("{find}("), &format!("first = {find}("));
                        let (keys, values) = (Type::List(k.clone()), Type::List(v.clone()));
                        index + &inside(&keys, "raw_load(p + 16)") + &inside(&values, "raw_load(p + 24)")
                    }
                    Type::Shape(s) => {
                        let fields = shapes[*s].fields.clone();
                        fields.iter().enumerate().map(|(n, (_, t))| inside(t, &format!("raw_load(p + {})", 8 + n * 8))).collect()
                    }
                    _ => String::new(),
                };
                format!("(p: whole, by: whole) {{\nraw_store(p, raw_load(p) + by)\n{more}}}")
            }
            // A copy that shares nothing with the first one.
            ("clone", t) => {
                let program = self.p;
                let shapes = &program.shapes;
                let mut inside = |t: &Type, value: &str| match t {
                    Type::Text => format!("rt_text({value} + 16, raw_load({value} + 8))"),
                    Type::Numbers(_) => format!("fd_clone({value})"),
                    t if counted(t) => format!("{}({value})", self.tool(t, "clone")),
                    _ => value.into(),
                };
                match &t {
                    Type::List(i) if counted(i) => {
                        let one = inside(i, "raw_load(p + 24 + i * 8)");
                        format!("(p: whole) -> whole {{\nq = rt_list(raw_load(p + 8))\nfor i in 0 to raw_load(p + 8) - 1 {{\nraw_store(q + 24 + i * 8, {one})\n}}\nreturn q\n}}")
                    }
                    Type::List(_) => "(p: whole) -> whole {\nq = rt_list(raw_load(p + 8))\nraw_copy(q + 24, p + 24, raw_load(p + 8) * 8)\nreturn q\n}".into(),
                    Type::Table(k, v) => {
                        let keys = inside(&Type::List(k.clone()), "raw_load(p + 16)");
                        let values = inside(&Type::List(v.clone()), "raw_load(p + 24)");
                        format!("(p: whole) -> whole {{\nq = rt_alloc(48)\nraw_store(q, 1)\nraw_store(q + 8, raw_load(p + 8))\nraw_store(q + 16, {keys})\nraw_store(q + 24, {values})\nraw_store(q + 32, 0)\nraw_store(q + 40, 0)\nreturn q\n}}")
                    }
                    Type::Shape(s) => {
                        let fields = shapes[*s].fields.clone();
                        let all: String = fields.iter().enumerate().map(|(n, (_, t))| {
                            let at = 8 + n * 8;
                            format!("raw_store(q + {at}, {})\n", inside(t, &format!("raw_load(p + {at})")))
                        }).collect();
                        format!("(p: whole) -> whole {{\nq = rt_shape({})\n{all}return q\n}}", 8 + fields.len() * 8)
                    }
                    _ => unreachable!("only values have copies"),
                }
            }
            ("has", Type::List(inner)) => {
                let eq = self.same_source(&inner, "raw_load(p + 24 + i * 8)", "what");
                format!("(p: whole, what: whole) -> truth {{
for i in 0 to raw_load(p + 8) - 1 {{
if {eq} {{
return true
}}
}}
return false
}}")
            }
            ("cut", Type::List(inner)) => {
                let drop = self.drop_source(&inner, "old");
                format!("(p: whole, n: whole) {{
old = raw_load(p + 24 + n * 8)
{drop}rt_close(p, n)
}}")
            }
            (_, Type::Table(key, value)) => {
                let find = find_key(&key);
                let keys = self.tool(&Type::List(key.clone()), "ours");
                let values = self.tool(&Type::List(value.clone()), "ours");
                let drop_key = self.drop_source(&key, "key");
                let drop_old = self.drop_source(&value, "old");
                let hash = if *key == Type::Text { "rt_hash_text" } else { "rt_hash_whole" };
                match name {
                    // The key and value are given away.
                    "put" => format!("(p: whole, key: whole, value: whole) {{
n = {find}(p, key)
values = {values}(p + 24)
if n >= 0 {{
old = raw_load(values + 24 + n * 8)
raw_store(values + 24 + n * 8, value)
{drop_old}{drop_key}return
}}
{keys}(p + 16)
rt_push(p + 16, key)
rt_push(p + 24, value)
raw_store(p + 8, raw_load(p + 8) + 1)
rt_index_add(p, {hash}(key))
}}"),
                    "spot" => format!("(p: whole, key: whole) -> whole {{
n = {find}(p, key)
if n < 0 {{
return 0
}}
return {values}(p + 24) + 24 + n * 8
}}"),
                    _ => {
                        let drop_key = self.drop_source(&key, "old_key");
                        format!("(p: whole, key: whole) {{
n = {find}(p, key)
if n < 0 {{
return
}}
keys = {keys}(p + 16)
values = {values}(p + 24)
old_key = raw_load(keys + 24 + n * 8)
old = raw_load(values + 24 + n * 8)
{drop_key}{drop_old}rt_close(keys, n)
rt_close(values, n)
raw_store(p + 8, raw_load(p + 8) - 1)
rt_index_free(p)
}}")
                    }
                }
            }
            _ => unreachable!("no such helper"),
        };
        self.extra += &format!("fn t{id}_{name}{source}\n");
    }

    fn show_helper(&mut self, id: usize) {
        let show = match self.types[id].clone() {
            Type::List(inner) => {
                let one = self.show_name(&inner, true);
                format!("rt_put_byte(91)\nfor i in 0 to raw_load(p + 8) - 1 {{\nif i > 0 {{\nrt_put(raw_addr(\", \"))\n}}\n{one}(raw_load(p + 24 + i * 8))\n}}\nrt_put_byte(93)\n")
            }
            Type::Table(key, value) => {
                let (one, two) = (self.show_name(&key, true), self.show_name(&value, true));
                format!("rt_put_byte(91)\nfor i in 0 to raw_load(p + 8) - 1 {{\nif i > 0 {{\nrt_put(raw_addr(\", \"))\n}}\n{one}(raw_load(raw_load(p + 16) + 24 + i * 8))\nrt_put(raw_addr(\" to \"))\n{two}(raw_load(raw_load(p + 24) + 24 + i * 8))\n}}\nrt_put_byte(93)\n")
            }
            Type::Shape(s) if self.p.shapes[s].secret => "rt_put(raw_addr(\"<hidden>\"))\n".into(),
            Type::Shape(s) => {
                let shape = &self.p.shapes[s];
                let mut show = format!("rt_put(raw_addr(\"{} \\{{ \"))\n", shape.name);
                for (n, (name, ty)) in shape.fields.iter().enumerate() {
                    let one = self.show_name(ty, true);
                    let comma = if n > 0 { ", " } else { "" };
                    show += &format!("rt_put(raw_addr(\"{comma}{name} = \"))\n{one}(raw_load(p + {}))\n", 8 + n * 8);
                }
                show + if shape.fields.is_empty() { "rt_put_byte(125)\n" } else { "rt_put(raw_addr(\" \\}\"))\n" }
            }
            Type::Body(b) => {
                let name = &self.p.bodies[b].name;
                format!("rt_put(raw_addr(\"{name} #\"))\nrt_put_whole(raw_load(p + 24))\n")
            }
            _ => unreachable!("only counted types have helpers"),
        };
        self.extra += &format!("fn t{id}_show(p: whole) {{\n{show}}}\n");
    }

    fn links_at(&self, body: usize, signal: usize) -> i32 {
        BODY + (self.p.bodies[body].fields.len() + signal) as i32 * 8
    }

    /// A function that sends a signal to everything linked to it.
    fn emitter(&mut self, function: &str, params: &[Type], to_screen: bool) {
        let names: String = (0..params.len()).map(|n| format!("v{n}: whole, ")).collect();
        let mut keep = String::new();
        let mut fill = String::new();
        let mut drop = String::new();
        for (n, t) in params.iter().enumerate() {
            if counted(t) {
                keep += &format!("rt_keep(v{n})\n");
            }
            fill += &format!("raw_store(m + {}, v{n})\n", n * 8);
            drop += &self.drop_source(t, &format!("v{n}"));
        }
        let screen = match params {
            [t] if to_screen => {
                let show = self.show_name(t, false);
                format!("if code <= 2 {{\nmark = raw_load(raw_global(3))\n{show}(v0)\nif code == 1 {{\nrt_print_line(mark)\n}} else {{\nrt_print(mark)\n}}\n}} else ")
            }
            _ => String::new(),
        };
        self.extra += &format!(
            "fn {function}({names}links: whole) {{
if links != 0 {{
i = 0
while i < raw_load(links + 8) {{
code = raw_load(links + 24 + i * 8)
target = raw_load(links + 32 + i * 8)
{screen}if raw_load(target + 8) == 0 {{
rt_tidy(links)
skip
}} else {{
{keep}m = rt_post(target, code, {})
{fill}}}
set i = i + 2
}}
}}
{drop}}}
",
            params.len()
        );
    }

    /// Cleaning up a body when its orbit ends, and sending each of its signals.
    fn body_helpers(&mut self, b: usize) {
        let body = &self.p.bodies[b];
        let mut clean = String::new();
        for (n, f) in body.fields.iter().enumerate() {
            if counted(&f.ty) {
                clean += &format!("f{n} = raw_load(p + {})\n{}", BODY + n as i32 * 8, self.drop_source(&f.ty, &format!("f{n}")));
            }
        }
        for (s, sig) in body.emits.iter().enumerate() {
            clean += &format!("rt_links_free(raw_load(p + {}))\n", self.links_at(b, s));
            self.emitter(&format!("b{b}_emit{s}"), &sig.params, self.on_screen.contains(&(b, s)));
        }
        self.extra += &format!("fn b{b}_clean(p: whole) {{\n{clean}}}\n");
    }

    // ---- routines ----

    /// Where the program begins: get a roomy stack, then run the mission.
    fn start(&mut self) -> Label {
        let start = self.name("entry_program");
        self.a.here(start);
        match self.system {
            System::Linux | System::LinuxArm | System::Android => self.a.linux_stack(STACK_BYTES as u32),
            System::Windows => {
                // Windows gives us the size asked for in the file. Keep 4 MB spare.
                self.a.limit_below_top(STACK_BYTES as i32 - (4 << 20));
            }
            System::Esp32C3 | System::Esp32 | System::Uno => {
                let fault = self.name("fault");
                self.a.r_begin(if self.system == System::Esp32 { ESP32_GLOBAL_BYTES } else { CHIP_GLOBAL_BYTES }, fault, needs_radio(self.p, self.system));
                self.call("os_begin", 0);
            }
        }
        self.a.set(SELF, 0);
        self.call("rt_start", 0);
        if self.system.small() {
            self.call("ch_watched", 0);
            self.call("mission", 0);
            if ["tm_ring", "pn_watch", "tk_open", "sn_remote", "sn_dial", "sn_claps", "wf_join", "wf_host"].iter().any(|n| self.p.uses.contains(n)) {
                self.call("ch_run", 0);
            }
            self.call("rt_finish", 0);
            let (fault, stop) = (self.name("fault"), self.name("ch_fault"));
            self.a.r_fault(fault, stop);
            return start;
        }
        let canvas = self.p.canvas;
        if canvas && self.tape != 2 {
            self.call("cv_open", 0);
        }
        // Only now: what a window says while it opens reaches nobody, because the mission hasn't linked anything yet.
        if self.tape != 0 {
            self.a.data_address(self.tape_at);
            self.a.push(VALUE);
            self.a.set(VALUE, self.tape as i64);
            self.a.push(VALUE);
            self.call("tp_begin", 2);
        }
        if self.tape == 2 {
            self.call("mission", 0);
            self.call("tp_run", 0);
            self.call("rt_finish", 0);
            return start;
        }
        self.call("mission", 0);
        if canvas {
            self.call("cv_run", 0);
            if self.system != System::Android {
                self.call("wn_stay", 0);
            }
        }
        if !canvas && (self.p.phone.contains(&"web") || self.p.phone.contains(&"tools") || self.p.phone.contains(&"portal") || self.p.phone.contains(&"near") || self.p.phone.contains(&"harbor") || self.p.phone.contains(&"cable") || self.p.uses.contains("tm_ring")) {
            self.call("wb_run", 0);
        }
        if self.system != System::Android && !self.p.phone.is_empty() {
            self.call("sd_wait", 0);
        }
        self.call("rt_finish", 0);
        start
    }

    /// Make the functions that Android calls. Gives the first one it calls.
    fn android_entries(&mut self, runtime: &Program) -> Label {
        let web = runtime.fns.iter().any(|f| f.name == "wk_main");
        let mut entry = |name: &str| {
            let l = self.name(&format!("entry_{name}"));
            let function = self.name(name);
            let r = runtime.fns.iter().find(|f| f.name == name).expect("in android.peri");
            self.a.here(l);
            self.a.android_entry(r.params.len(), function);
            l
        };
        for name in ["destroy", "window", "redraw", "no_window", "queue", "no_queue", "space", "output", "input", "start", "stop", "pause", "resume"] {
            entry(&format!("ui_{name}"));
        }
        if web {
            entry("wk_main");
            entry("ui_tell");
        }
        for name in ["wk_art", "wk_song", "wk_free", "ui_beat", "ui_wake"] {
            if runtime.fns.iter().any(|f| f.name == name) {
                entry(name);
            }
        }
        entry("ui_create")
    }

    fn runtime(&mut self, runtime: &Program) {
        // Runtime code can't fail or use the program's types, so only names differ.
        if !self.system.small() && !self.a.lent {
            for (n, f) in runtime.fns.iter().enumerate() {
                steps::part(45, 85, n, runtime.fns.len(), || format!("runtime {} at {:#010x}", f.name, self.a.code.len()));
                self.routine_with(&f.name, f, None, Some(runtime));
            }
            return;
        }
        // A small chip has no room to spare, so only what is called goes in.
        let mut left: Vec<&Routine> = runtime.fns.iter().collect();
        loop {
            let (now, later): (Vec<_>, Vec<_>) = left.into_iter().partition(|f| self.names.contains_key(&if self.a.lent { format!("w:{}", f.name) } else { f.name.clone() }));
            if now.is_empty() {
                return;
            }
            for f in now {
                steps::part(45, 85, runtime.fns.len() - later.len(), runtime.fns.len(), || format!("runtime {} at {:#010x}", f.name, self.a.code.len()));
                self.routine_with(&f.name, f, None, Some(runtime));
            }
            left = later;
        }
    }

    /// Where a slot kept in memory is. Counted values always are.
    fn slot_at(&self, n: usize) -> i32 {
        match self.places[n] {
            Simple::Slot(_, at) => at,
            _ => unreachable!("counted values stay in memory"),
        }
    }

    fn hidden_at(&self, n: usize) -> i32 {
        -8 * (self.in_frame + n + 1) as i32
    }

    /// Decide which variables get registers and where the others go.
    /// Gives the registers used.
    fn arrange(&mut self, r: &Routine) -> (Vec<u8>, usize, usize) {
        let mut uses = Uses(vec![0; self.slots.len()]);
        uses.code(&r.code, 1);
        let mut order: Vec<usize> = (0..self.slots.len())
            .filter(|n| !counted(&self.slots[*n]) && uses.0[*n] >= 6)
            .collect();
        order.sort_by_key(|n| std::cmp::Reverse(uses.0[*n]));
        let (mut reals, order): (Vec<usize>, Vec<usize>) = order.into_iter().partition(|n| self.slots[*n] == Type::Real);
        reals.truncate(KEPT_REALS.len());
        // In a body, SELF is the body.
        let mut free = vec![KEPT1, KEPT2, KEPT3];
        if self.body.is_none() {
            free.insert(0, SELF);
        }
        match self.system.chip() {
            Chip::X64 => free.extend(KEPT_X64),
            Chip::Arm64 => free.extend(KEPT_ARM),
            Chip::Riscv | Chip::Xtensa => free.extend(KEPT_RISCV),
        }
        let mut used: Vec<u8> = free[..order.len().min(free.len())].to_vec();
        let (items, lists) = if self.in_runtime || self.system.small() { (0, 0) } else { self.most_holds(&r.code) };
        let spare = &free[used.len()..];
        let spare = &spare[..spare.len().min(items + lists)];
        self.hold_places = spare.iter().map(|r| Simple::Reg(*r)).collect();
        let registers = used.len();
        let params = r.params.len();
        self.places = vec![];
        // Those with something to free come first; see routine_with.
        let clear = (0..self.slots.len()).filter(|n| *n >= params && counted(&self.slots[*n])).count();
        let (mut cleared, mut plain) = (0, clear);
        for n in 0..self.slots.len() {
            self.places.push(if let Some(i) = order.iter().take(registers).position(|x| *x == n) {
                Simple::Reg(used[i])
            } else if let Some(i) = reals.iter().position(|x| *x == n) {
                Simple::Float(KEPT_REALS[i])
            } else if n < params {
                Simple::Slot(FRAME, 16 + (params - 1 - n) as i32 * 8)
            } else {
                let next = if counted(&self.slots[n]) { &mut cleared } else { &mut plain };
                *next += 1;
                Simple::Slot(FRAME, -8 * *next as i32)
            });
        }
        for _ in spare.len()..items {
            plain += 1;
            self.hold_places.push(Simple::Slot(FRAME, -8 * plain as i32));
        }
        used.extend(spare);
        self.in_frame = plain;
        (used, reals.len(), clear)
    }

    fn routine(&mut self, name: &str, r: &'p Routine, body: Option<usize>) {
        self.routine_with(name, r, body, None);
    }

    fn routine_with(&mut self, name: &str, r: &Routine, body: Option<usize>, runtime: Option<&Program>) {
        self.body = body;
        self.slots = r.slots.iter().map(|s| s.1.clone()).collect();
        self.in_runtime = runtime.is_some();
        let (used, reals, clear) = self.arrange(r);
        self.hidden = 0;
        self.drops = vec![];
        self.done = self.a.label();
        for n in 0..self.slots.len() {
            if counted(&self.slots[n]) {
                self.drops.push((self.slot_at(n), self.slots[n].clone()));
            }
        }
        let l = self.name(name);
        self.a.here(l);
        self.line = Pos::default();
        self.mark(Some(name));
        self.a.enter();
        let frame = self.in_frame + loops(&r.code);
        // What gets freed at the end has to begin empty. Numbers don't, but Windows wants large
        // pieces of the stack to be touched in order.
        let plain = self.in_frame - clear;
        let clear = if plain > 200 { self.in_frame } else { clear };
        for _ in 0..clear {
            self.a.push_number(0);
        }
        self.a.reserve(self.in_frame - clear);
        for _ in self.in_frame..frame {
            self.a.push_number(0);
        }
        for reg in &used {
            self.a.push(*reg); // whoever called us may be using it
        }
        for real in &KEPT_REALS[..reals] {
            self.a.real_to(VALUE, *real);
            self.a.push(VALUE);
        }
        for n in 0..r.params.len() {
            let at = 16 + (r.params.len() - 1 - n) as i32 * 8;
            match self.places[n] {
                Simple::Reg(reg) => self.a.load(reg, FRAME, at),
                Simple::Float(real) => self.a.real_load(real, FRAME, at),
                _ => {}
            }
        }
        match r.code.split_last() {
            // Nothing is left to jump over then.
            Some((St::Return(e), rest)) => {
                for s in rest {
                    self.st(s, runtime);
                }
                if let Some(e) = e {
                    self.ex(e, runtime);
                }
            }
            _ => self.code_in(&r.code, runtime),
        }
        let done = self.done;
        self.a.here(done);
        let drops = std::mem::take(&mut self.drops);
        if !drops.is_empty() {
            self.a.push(VALUE);
            for (at, t) in drops {
                self.a.load(VALUE, FRAME, at);
                self.drop_rax(&t, true);
            }
            self.a.pop(VALUE);
        }
        for (n, reg) in used.iter().enumerate() {
            self.a.load(*reg, FRAME, -8 * (frame + n + 1) as i32);
        }
        for (n, real) in KEPT_REALS[..reals].iter().enumerate() {
            self.a.real_load(*real, FRAME, -8 * (frame + used.len() + n + 1) as i32);
        }
        self.a.leave();
        // Some of them need others.
        while !self.stubs.is_empty() {
        for (l, stub) in std::mem::take(&mut self.stubs) {
            self.a.here(l);
            match stub {
                Stub::Text(at) => {
                    self.a.data_address(at);
                    self.a.push(VALUE);
                    self.call("rt_stop_with", 1);
                }
                Stub::Index(at) => {
                    self.a.push(SECOND);
                    self.a.push_mem(VALUE, 8); // push the length
                    self.a.data_address(at);
                    self.a.push(VALUE);
                    self.call("rt_bad_index", 3);
                }
                Stub::Failed(at) => {
                    self.a.data_address(at);
                    self.a.push(VALUE);
                    self.call("rt_failed", 1);
                }
                Stub::Key(up, text, at) => {
                    self.a.push_mem(TOP, up as i32 * 8);
                    self.a.data_address(at);
                    self.a.push(VALUE);
                    self.call(if text { "rt_bad_key_text" } else { "rt_bad_key_whole" }, 2);
                }
                Stub::File(path, deed, place) => {
                    self.a.push_mem(TOP, path);
                    self.a.push(VALUE);
                    for at in [deed, place] {
                        self.a.data_address(at);
                        self.a.push(VALUE);
                    }
                    self.call("rt_bad_file", 4);
                }
                Stub::Read(at) => {
                    self.a.data_address(at);
                    self.a.push(VALUE);
                    self.call("rt_bad_text", 2);
                }
                Stub::Copy(t, back, line) => {
                    self.line = line;
                    self.mark(None);
                    let reals = if self.system.small() { 1 } else { REAL_TEMPS };
                    self.a.push(THIRD);
                    self.a.push(SECOND);
                    for r in 0..reals {
                        self.a.real_to(THIRD, r);
                        self.a.push(THIRD);
                    }
                    self.a.push(VALUE);
                    let copy = format!("t{}_copy", self.type_id(&t));
                    self.call(&copy, 1);
                    for r in (0..reals).rev() {
                        self.a.pop(THIRD);
                        self.a.real_from(r, THIRD);
                    }
                    self.a.pop(SECOND);
                    self.a.pop(THIRD);
                    self.a.store(THIRD, 0, VALUE);
                    self.a.jump(back);
                }
                Stub::Hold(hold, pos, inside, back, line) => {
                    self.line = line;
                    self.mark(None);
                    self.find_held(&hold, pos);
                    if let Some((i, pos)) = inside {
                        self.ex_beside(&i);
                        self.check_index(pos);
                    }
                    self.a.jump(back);
                }
            }
        }
        }
    }

    /// The workers' copy of the program's functions, and what hands them their values.
    fn workers(&mut self) {
        let crews = self.crews.clone();
        self.a.lent = true;
        for f in &crews {
            let l = self.name(&format!("crew {f}"));
            self.a.here(l);
            self.a.enter();
            // The addresses of the lists are on the program's stack, the last one lowest.
            let params = &self.p.fns[*f].params;
            for n in 0..params.len() {
                self.a.global_address(226 * 8);
                self.a.load(VALUE, VALUE, 0);
                self.a.load(VALUE, VALUE, (params.len() - 1 - n) as i32 * 8);
                self.a.load(SECOND, FRAME, 16);
                self.a.load_spot(8, VALUE, Spot { base: VALUE, eights: Some(SECOND), at: 24 });
                self.a.push(VALUE);
            }
            self.call(&format!("fn {f}"), params.len());
            self.a.leave();
        }
        // Only what they call, and what that calls.
        let mut made = vec![false; self.p.fns.len()];
        while let Some(f) = (0..made.len()).find(|f| !made[*f] && self.names.contains_key(&format!("w:fn {f}"))) {
            made[f] = true;
            self.routine(&format!("fn {f}"), &self.p.fns[f], None);
        }
        let work = self.name("cr_work");
        self.a.lent = false;
        let _ = work;
        self.type_helpers();
    }

    /// Hand a crew its work and wait for it.
    fn crew(&mut self, c: &Crew, rt: Option<&Program>) {
        self.code_in(&c.prepare, rt);
        if !self.crews.contains(&c.function) {
            self.crews.push(c.function);
        }
        let lend = |g: &mut Self, by: i64| {
            for list in &c.lists {
                let t = g.slots[*list].clone();
                let name = g.tool(&t, "lend");
                g.a.push_mem(FRAME, g.slot_at(*list));
                g.a.set(VALUE, by);
                g.a.push(VALUE);
                g.call(&name, 2);
            }
        };
        lend(self, 1 << 50);
        for list in &c.lists {
            self.a.push_mem(FRAME, self.slot_at(*list));
        }
        // The place of the last one is the address of them all.
        self.a.move_reg(THIRD, TOP);
        self.a.push(THIRD);
        for slot in [c.from, c.to] {
            self.set_simple(VALUE, self.places[slot]);
            self.a.push(VALUE);
        }
        self.a.push_mem(TOP, 16);
        let ret = self.p.fns[c.function].ret.clone();
        self.a.lent = true;
        let function = self.name(&format!("crew {}", c.function));
        self.a.lent = false;
        self.a.code_address(function);
        self.a.push(VALUE);
        if counted(&ret) {
            let free = self.free_name(&ret);
            self.a.lent = true;
            let l = self.name(&free);
            self.a.lent = false;
            self.a.code_address(l);
            self.a.push(VALUE);
            let clone = match ret {
                Type::Text => "rt_text_clone".to_string(),
                Type::Numbers(_) => "fd_clone".to_string(),
                _ => self.tool(&ret, "clone"),
            };
            let l = self.name(&clone);
            self.a.code_address(l);
        } else {
            self.a.set(VALUE, 0);
            self.a.push(VALUE);
        }
        self.a.push(VALUE);
        self.call("cr_run", 6);
        self.a.discard(c.lists.len() + 1);
        let t = self.slots[c.out].clone();
        self.replace(self.places[c.out], &t);
        lend(self, -(1 << 50));
        self.code_in(&c.tidy, rt);
    }

    /// Unpacks a message and runs the 'on' block it is for.
    fn deliverer(&mut self, b: usize, h: usize, r: &Routine) {
        let l = self.name(&format!("deliver {b} {h}"));
        self.a.here(l);
        self.line = Pos::default();
        self.mark(Some("deliver"));
        self.a.enter();
        let full = self.too_deep(&r.name, Pos::default());
        self.a.compare_stack_limit();
        self.a.jump_if(B, full);
        let count = r.params.len();
        for n in 0..count {
            self.a.load(VALUE, FRAME, 16);
            self.a.push_mem(VALUE, 24 + n as i32 * 8);
        }
        self.a.push_mem(FRAME, 16);
        self.a.set(VALUE, 24 + count as i64 * 8);
        self.a.push(VALUE);
        self.call("rt_free", 2);
        self.call(&format!("on {b} {h}"), count);
        self.a.leave();
        for (l, stub) in std::mem::take(&mut self.stubs) {
            self.a.here(l);
            if let Stub::Text(at) = stub {
                self.a.data_address(at);
                self.a.push(VALUE);
                self.call("rt_stop_with", 1);
            }
        }
    }

    // ---- problems while running ----

    fn stub(&mut self, stub: Stub) -> Label {
        let l = self.a.label();
        self.stubs.push((l, stub));
        l
    }

    /// Somewhere to jump to that shows this problem and stops.
    fn problem(&mut self, r: Res<()>) -> Label {
        let shown = if self.in_runtime {
            "Problem: Perigree's own support code failed. This is a bug in Perigree.\n".into()
        } else {
            let e = r.unwrap_err();
            let hint = e.hint.map(|h| format!("\nTry: {h}\n")).unwrap_or_default();
            format!("Problem: {}{}{hint}", e.message, self.place(e.pos))
        };
        let at = self.text(&shown);
        self.stub(Stub::Text(at))
    }

    /// Where a problem is: with the source line, or only its number in a sealed build.
    fn place(&self, pos: Pos) -> String {
        match self.shown {
            Some((file, source)) => location(pos, file, source),
            None if pos.line == 0 => "\n".into(),
            None => {
                let of = if pos.file > 0 { format!(" of file {}", pos.file + 1) } else { String::new() };
                format!("\n  at line {}, column {}{of}\n", pos.line, pos.col)
            }
        }
    }

    fn bad_index(&mut self, pos: Pos) -> Label {
        let place = self.place(pos);
        let at = self.text(&place);
        self.stub(Stub::Index(at))
    }

    fn too_big(&mut self, pos: Pos) -> Label {
        self.problem(err_hint(pos, "this whole number got too large to hold", "use a real if you need bigger numbers"))
    }

    fn too_deep(&mut self, name: &str, pos: Pos) -> Label {
        let who = if self.shown.is_some() { format!("'{name}'") } else { "a function".into() };
        self.problem(err_hint(
            pos,
            format!("{who} keeps calling itself and never finishes"),
            "check that it has a case that returns without calling itself again",
        ))
    }

    // ---- values in VALUE ----

    fn keep_rax(&mut self) {
        self.a.keep();
    }

    /// End one use of the value in VALUE.
    fn drop_rax(&mut self, t: &Type, maybe_empty: bool) {
        if !counted(t) {
            return;
        }
        let l = self.a.label();
        if maybe_empty {
            self.a.test(VALUE);
            self.a.jump_if(E, l);
        }
        self.a.unkeep();
        self.a.jump_if(NE, l);
        self.a.push(VALUE);
        let free = self.free_name(t);
        self.call(&free, 1);
        self.a.here(l);
    }

    /// End one use of the value on top of the stack, leaving VALUE alone.
    fn drop_top(&mut self, t: &Type) {
        self.a.push(VALUE);
        self.a.load(VALUE, TOP, 8);
        self.drop_rax(t, false);
        self.a.pop(VALUE);
        self.a.discard(1);
    }

    fn type_of(&self, e: &Ex) -> Type {
        self.type_of_in(e, None)
    }

    fn type_of_in(&self, e: &Ex, rt: Option<&Program>) -> Type {
        use Builtin::*;
        match e {
            Ex::Whole(_) | Ex::NegWhole(..) | Ex::WholeOp(..) => Type::Whole,
            Ex::Real(_) | Ex::NegReal(_) | Ex::RealOp(..) => Type::Real,
            Ex::Truth(_) | Ex::Not(_) | Ex::And(..) | Ex::Or(..) => Type::Truth,
            Ex::WholeCmp(..) | Ex::RealCmp(..) | Ex::Same(..) | Ex::Did(..) => Type::Truth,
            Ex::Text(_) | Ex::Join(_) => Type::Text,
            Ex::Local(n) => self.slots[*n].clone(),
            Ex::Field(n) => self.p.bodies[self.body.unwrap()].fields[*n].ty.clone(),
            Ex::SelfBody => Type::Body(self.body.unwrap()),
            Ex::List(t, _) => Type::List(Box::new(t.clone())),
            Ex::Shape(id, _) => Type::Shape(*id),
            Ex::Launch(id, _) => Type::Body(*id),
            Ex::Call(f, ..) => rt.unwrap_or(self.p).fns[*f].ret.clone(),
            Ex::Member(x, n) => match self.type_of(x) {
                Type::Shape(id) => self.p.shapes[id].fields[*n].1.clone(),
                _ => unreachable!("checked: shape"),
            },
            Ex::Index(x, ..) => match self.type_of(x) {
                Type::List(t) | Type::Table(_, t) => *t,
                Type::Numbers(n) => n.one(),
                _ => unreachable!("checked: list or table"),
            },
            Ex::Table(k, v, _) => Type::Table(Box::new(k.clone()), Box::new(v.clone())),
            Ex::Else(_, x) => self.type_of(x),
            Ex::Builtin(Keys, args, _) => match self.type_of(&args[0]) {
                Type::Table(k, _) => Type::List(k),
                _ => unreachable!("checked: table"),
            },
            Ex::Builtin(b, ..) => match b {
                Letters | Split => Type::List(Box::new(Type::Text)),
                Join | Letter | Trim | Part | Cut => Type::Text,
                IsWhole | IsNumber | Has | Starts | Ends => Type::Truth,
                TextToReal | WholeToReal | Sin | Cos | Sqrt | AbsReal | MinReal | MaxReal => Type::Real,
                _ => Type::Whole,
            },
            Ex::Choose(_, a, _) => self.type_of_in(a, rt),
            Ex::With(_, x) => self.type_of_in(x, rt),
            // What kind of field these give follows from their values.
            Ex::Dock(Dock::Phone("fd_part", _), args, _) => self.type_of_in(&args[0], rt),
            Ex::Dock(Dock::Phone("fd_new" | "fd_wholes" | "fd_reals" | "fd_bytes" | "fd_as", _), args, _) => match args[0] {
                Ex::Whole(n) => Type::Numbers(NUMS[n as usize].1),
                _ => unreachable!("checked: a kind"),
            },
            Ex::Dock(d, ..) => match d {
                Dock::KeyboardAsk => Type::Text,
                Dock::ClockNow | Dock::ClockLocal => Type::Whole,
                Dock::DiceRoll => Type::Whole,
                Dock::Phone(name, _) => phone_result(name),
                Dock::FilesExists => Type::Truth,
                Dock::FilesRead => Type::Text,
                Dock::FilesList => Type::List(Box::new(Type::Text)),
                _ => Type::Nothing,
            },
        }
    }

    /// Numbers the processor can use directly, without working anything out first.
    fn simple(&self, e: &Ex) -> Option<Simple> {
        match e {
            Ex::Whole(n) => i32::try_from(*n).ok().map(Simple::Number),
            Ex::NegWhole(x, _) => match **x {
                Ex::Whole(n) => i32::try_from(-n).ok().map(Simple::Number),
                _ => None,
            },
            Ex::Truth(b) => Some(Simple::Number(*b as i32)),
            Ex::Builtin(Builtin::Raw(name), ..) if name.starts_with("sys_") => {
                Some(Simple::Number(linux_number(name, self.system.chip())))
            }
            Ex::Local(n) if !counted(&self.slots[*n]) => Some(self.places[*n]),
            Ex::Field(n) if !counted(&self.type_of(e)) => Some(Simple::Slot(SELF, BODY + *n as i32 * 8)),
            _ => None,
        }
    }

    fn set_simple(&mut self, reg: u8, s: Simple) {
        match s {
            Simple::Number(n) => self.a.set(reg, n as i64),
            Simple::Slot(base, at) => self.a.load(reg, base, at),
            Simple::Reg(from) => self.a.math_reg(Math::Move, reg, from),
            Simple::Float(from) => self.a.real_to(reg, from),
        }
    }

    /// Add, subtract or compare VALUE with an operand.
    fn with_simple(&mut self, op: Math, s: Simple) {
        self.reg_with_simple(op, VALUE, s)
    }

    /// The same for any register.
    fn reg_with_simple(&mut self, op: Math, reg: u8, s: Simple) {
        match s {
            Simple::Number(n) => self.a.math_reg_number(op, reg, n),
            Simple::Slot(base, at) => self.a.math_mem(op, reg, base, at),
            Simple::Reg(from) => self.a.math_reg(op, reg, from),
            Simple::Float(_) => unreachable!("checked: whole numbers"),
        }
    }

    fn push_value(&mut self, e: &Ex, rt: Option<&Program>) {
        match self.simple(e) {
            Some(Simple::Number(n)) => self.a.push_number(n),
            Some(Simple::Slot(base, at)) => self.a.push_mem(base, at),
            Some(Simple::Reg(from)) => self.a.push(from),
            Some(Simple::Float(from)) => {
                self.a.real_to(VALUE, from);
                self.a.push(VALUE);
            }
            None => {
                self.ex(e, rt);
                self.a.push(VALUE);
            }
        }
    }

    /// First value in VALUE, second in SECOND.
    fn pair(&mut self, a: &Ex, b: &Ex, rt: Option<&Program>) {
        if let Some(s) = self.simple(b) {
            self.ex(a, rt);
            self.set_simple(SECOND, s);
        } else if let Some(s) = self.simple(a) {
            // Nothing in b can change a variable, so a can wait.
            self.ex(b, rt);
            self.a.move_reg(SECOND, VALUE);
            self.set_simple(VALUE, s);
        } else if rt.is_none() && !self.system.small() && self.leaves_third(b) {
            self.ex(a, rt);
            self.a.move_reg(THIRD, VALUE);
            self.ex(b, rt);
            self.a.move_reg(SECOND, VALUE);
            self.a.move_reg(VALUE, THIRD);
        } else {
            self.push_value(a, rt);
            self.ex(b, rt);
            self.a.move_reg(SECOND, VALUE);
            self.a.pop(VALUE);
        }
    }

    /// Whether working this out only needs VALUE and SECOND.
    fn leaves_third(&self, e: &Ex) -> bool {
        if self.simple(e).is_some() {
            return true;
        }
        match e {
            Ex::Local(_) | Ex::Field(_) => true,
            Ex::Member(x, _) => self.steady(x) && self.leaves_third(x),
            Ex::Index(x, i, _) => {
                // What is ours may have to be copied first.
                self.steady(x) && matches!(self.type_of(x), Type::List(_)) && !self.holds.iter().any(|h| h.wish.ours) && self.leaves_third(x) && self.leaves_third(i)
            }
            Ex::WholeOp(BinOp::Add | BinOp::Sub | BinOp::Mul, a, b, _) => {
                (self.simple(a).is_some() && self.leaves_third(b)) || (self.simple(b).is_some() && self.leaves_third(a))
            }
            _ => false,
        }
    }

    /// The numbers that are added to a variable or taken away from it, if it is that and the variable isn't in them.
    fn added<'e>(&self, e: &'e Ex, to: u8, out: &mut Vec<(Math, &'e Ex, Pos)>) -> bool {
        match e {
            Ex::WholeOp(op @ (BinOp::Add | BinOp::Sub), a, b, pos) => {
                let first = matches!(self.simple(a), Some(Simple::Reg(from)) if from == to);
                if !first && !self.added(a, to, out) || self.mentions(b, to) {
                    return false;
                }
                out.push((if *op == BinOp::Add { Math::Add } else { Math::Subtract }, b, *pos));
                true
            }
            _ => false,
        }
    }

    fn mentions(&self, e: &Ex, reg: u8) -> bool {
        let mut found = matches!(e, Ex::Local(_)) && matches!(self.simple(e), Some(Simple::Reg(r)) if r == reg);
        if let Ex::With(first, _) = e {
            found |= first.iter().any(|f| matches!(self.places[f.0], Simple::Reg(r) if r == reg));
        }
        e.parts(&mut |x| found |= self.mentions(x, reg));
        found
    }

    /// Compare two whole numbers, setting the processor's flags.
    fn compare(&mut self, a: &Ex, b: &Ex, rt: Option<&Program>) {
        if let Some(s) = self.simple(b) {
            if let Some(Simple::Reg(reg)) = self.simple(a) {
                return self.reg_with_simple(Math::Compare, reg, s);
            }
            self.ex(a, rt);
            self.with_simple(Math::Compare, s);
        } else {
            self.pair(a, b, rt);
            self.a.compare_pair();
        }
    }

    /// VALUE = 1 if the condition holds, otherwise 0.
    fn flag(&mut self, cc: u8) {
        self.a.flag(cc);
    }

    fn jump_unless(&mut self, e: &Ex, to: Label, rt: Option<&Program>) {
        match e {
            Ex::WholeCmp(op, a, b) => {
                self.compare(a, b, rt);
                self.a.jump_if(conditions(*op).1, to);
            }
            Ex::RealCmp(op, a, b) => {
                let (a, b) = self.reals(a, b, rt);
                self.a.real_jump(*op, a, b, false, to);
            }
            Ex::And(a, b) => {
                self.jump_unless(a, to, rt);
                let known = self.known();
                self.jump_unless(b, to, rt);
                self.know(&known);
            }
            Ex::Or(a, b) => {
                let (second, yes) = (self.a.label(), self.a.label());
                self.jump_unless(a, second, rt);
                self.a.jump(yes);
                self.a.here(second);
                let known = self.known();
                self.jump_unless(b, to, rt);
                self.know(&known);
                self.a.here(yes);
            }
            Ex::Not(x) => {
                let no = self.a.label();
                self.jump_unless(x, no, rt);
                self.a.jump(to);
                self.a.here(no);
            }
            _ => {
                self.ex(e, rt);
                self.a.test_truth();
                self.a.jump_if(E, to);
            }
        }
    }

    fn jump_when(&mut self, e: &Ex, to: Label, rt: Option<&Program>) {
        match e {
            Ex::WholeCmp(op, a, b) => {
                self.compare(a, b, rt);
                self.a.jump_if(conditions(*op).0, to);
            }
            Ex::RealCmp(op, a, b) => {
                let (a, b) = self.reals(a, b, rt);
                self.a.real_jump(*op, a, b, true, to);
            }
            Ex::And(a, b) => {
                let no = self.a.label();
                self.jump_unless(a, no, rt);
                let known = self.known();
                self.jump_when(b, to, rt);
                self.know(&known);
                self.a.here(no);
            }
            Ex::Or(a, b) => {
                self.jump_when(a, to, rt);
                let known = self.known();
                self.jump_when(b, to, rt);
                self.know(&known);
            }
            Ex::Not(x) => self.jump_unless(x, to, rt),
            _ => {
                self.ex(e, rt);
                self.a.test_truth();
                self.a.jump_if(NE, to);
            }
        }
    }

    /// Get a value just to look at. True means it must be dropped afterwards.
    fn look(&mut self, e: &Ex, rt: Option<&Program>) -> bool {
        if let Some(s) = self.simple(e) {
            self.set_simple(VALUE, s);
            return false;
        }
        if !self.holds.is_empty() && rt.is_none() {
            let held = match e {
                Ex::Index(x, i, pos) => holds::list_of(x).is_some_and(|l| self.held(l, Some(i), *pos)),
                _ => holds::list_of(e).is_some_and(|l| self.held(l, None, Pos::default())),
            };
            if held {
                return false;
            }
        }
        match e {
            Ex::Local(n) => {
                let at = self.slot_at(*n);
                self.a.load(VALUE, FRAME, at);
                false
            }
            Ex::Field(n) => {
                self.a.load(VALUE, SELF, BODY + *n as i32 * 8);
                false
            }
            Ex::Member(x, n) if self.steady(x) => {
                self.look(x, rt);
                self.a.load(VALUE, VALUE, 8 + *n as i32 * 8);
                false
            }
            Ex::Index(x, i, pos) if self.steady(x) && rt.is_none() && matches!(self.type_of(x), Type::List(_)) => {
                let spot = self.item_spot(x, i, *pos, rt);
                self.a.load_spot(8, VALUE, spot);
                false
            }
            Ex::Index(x, i, pos) if self.steady(x) => {
                let from = self.type_of(x);
                self.look(x, rt);
                self.item(&from, i, *pos, rt);
                false
            }
            _ => {
                self.ex(e, rt);
                counted(&self.type_of_in(e, rt))
            }
        }
    }

    /// Part of a variable, which stays put while we look at it.
    fn steady(&self, e: &Ex) -> bool {
        match e {
            Ex::Local(_) | Ex::Field(_) => true,
            Ex::Member(x, _) | Ex::Index(x, ..) => self.steady(x),
            _ => false,
        }
    }

    /// VALUE = item of the list or table in VALUE.
    fn item(&mut self, from: &Type, i: &Ex, pos: Pos, rt: Option<&Program>) {
        if let Type::Table(key, _) = from {
            self.a.push(VALUE);
            let owned = self.look(i, rt);
            self.a.push(VALUE);
            self.call(find_key(key), 0);
            let bad = self.bad_key(0, key, pos);
            self.a.test(VALUE);
            self.a.jump_if(S, bad);
            if owned { self.drop_top(key) } else { self.a.discard(1) }
            self.a.move_reg(SECOND, VALUE);
            self.a.pop(VALUE);
            self.a.load(VALUE, VALUE, 24);
            return self.a.load_item(LIST);
        }
        self.position(i, pos, rt);
        if let Type::Numbers(_) = from {
            self.a.push(VALUE);
            self.a.push(SECOND);
            return self.call("fd_at", 2);
        }
        self.a.load_item(LIST);
    }

    /// Where an item of a list is that stays put, made sure that it is there.
    fn item_spot(&mut self, x: &Ex, i: &Ex, pos: Pos, rt: Option<&Program>) -> Spot {
        if let Some((var, more)) = self.proven(x, i) {
            // The loop around it only counts up to what is there.
            self.look(x, rt);
            let reg = match self.places[var] {
                Simple::Reg(reg) => reg,
                place => {
                    self.set_simple(SECOND, place);
                    SECOND
                }
            };
            return Spot { base: VALUE, eights: Some(reg), at: LIST + more * 8 };
        }
        if let (Ex::Index(list, row, at), None) = (x, rt) {
            if let Some(spot) = self.reached(list, row, *at, i, pos) {
                return spot;
            }
        }
        if self.simple(i).is_none() && self.quiet(i) && matches!(x, Ex::Local(_) | Ex::Field(_)) {
            // Working out the position can't change the list, so that can wait.
            self.ex(i, rt);
            self.a.move_reg(SECOND, VALUE);
            self.look(x, rt);
            self.check_index(pos);
        } else {
            self.look(x, rt);
            self.position(i, pos, rt);
        }
        Spot { base: VALUE, eights: Some(SECOND), at: LIST }
    }

    /// Whether a position is always in a list, because of a loop around it: the loop's variable, and what comes on top.
    fn proven(&self, x: &Ex, i: &Ex) -> Option<(usize, i32)> {
        let list = whole_list(x)?;
        let (var, more) = counted_from(i)?;
        let range = self.ranges.iter().rev().find(|r| r.var == var)?;
        let (of, below) = range.list?;
        (of == list && range.first + more >= 0 && more < below && REACH.contains(&more)).then_some((var, more as i32))
    }

    /// What is known about a loop's variable while its steps run.
    fn range(&self, var: usize, first: &Ex, last: &Ex, code: &Code) -> Range {
        let least = match first {
            Ex::Whole(n) => *n,
            _ => counted_from(first).and_then(|(v, more)| self.ranges.iter().rev().find(|r| r.var == v).map(|r| r.first.saturating_add(more))).unwrap_or(i64::MIN),
        };
        let list = match last {
            Ex::WholeOp(BinOp::Sub, a, b, _) => match (&**a, &**b) {
                (Ex::Builtin(Builtin::Length, of, _), Ex::Whole(n)) if *n >= 1 && matches!(self.type_of(&of[0]), Type::List(_)) => whole_list(&of[0]).map(|l| (l, *n)),
                _ => None,
            },
            _ => None,
        };
        Range { var, first: least.max(-1_000_000), list: list.filter(|l| !self.in_runtime && !crate::inline::any_step(code, &|s| resizes(s, l.0))) }
    }

    /// SECOND = a position in the list in VALUE, which stays there.
    fn position(&mut self, i: &Ex, pos: Pos, rt: Option<&Program>) {
        if let Some(s) = self.simple(i) {
            self.set_simple(SECOND, s);
        } else {
            self.a.push(VALUE);
            self.ex(i, rt);
            self.a.move_reg(SECOND, VALUE);
            self.a.pop(VALUE);
        }
        self.check_index(pos);
    }

    /// Somewhere to jump to when a table doesn't have the key that is this far up.
    fn bad_key(&mut self, up: usize, key: &Type, pos: Pos) -> Label {
        let place = self.place(pos);
        let hint = "\nTry: check first with has(...), or add: else ...\n";
        let at = self.text(&format!("{place}{hint}"));
        self.stub(Stub::Key(up, *key == Type::Text, at))
    }

    /// Stop unless SECOND is a position in the list in VALUE.
    fn check_index(&mut self, pos: Pos) {
        let bad = self.bad_index(pos);
        self.a.math_mem(Math::Compare, SECOND, VALUE, 8);
        self.a.jump_if(AE, bad); // unsigned, so this catches negatives too
    }

    /// Add a value to the text being built.
    fn show(&mut self, e: &Ex) {
        if let Ex::Text(s) = e {
            self.push_text(s);
            return self.call("rt_put", 1);
        }
        let t = self.type_of(e);
        let owned = self.look(e, None);
        self.a.push(VALUE);
        let show = self.show_name(&t, false);
        self.call(&show, 0);
        if owned { self.drop_top(&t) } else { self.a.discard(1) }
    }

    /// Remember how much text has been built so far.
    fn push_mark(&mut self) {
        self.own_global(3);
        self.a.push_mem(VALUE, 0);
    }

    fn print(&mut self, e: &Ex, line: bool) {
        self.push_mark();
        match e {
            // Build it straight into the output.
            Ex::Join(parts) => parts.iter().for_each(|p| self.show(p)),
            _ => self.show(e),
        }
        self.call(if line { "rt_print_line" } else { "rt_print" }, 1);
    }

    /// Work out a value; the result in VALUE is ours to keep or drop.
    fn ex(&mut self, e: &Ex, rt: Option<&Program>) {
        if let Some(s) = self.simple(e) {
            return self.set_simple(VALUE, s);
        }
        match e {
            Ex::Did(..) => unreachable!("only in tests"),
            Ex::Whole(n) => self.a.set(VALUE, *n),
            Ex::Real(n) => self.a.set(VALUE, n.to_bits() as i64),
            Ex::Truth(b) => self.a.set(VALUE, *b as i64),
            Ex::Text(s) => {
                let at = self.text(s);
                self.a.data_address(at);
            }
            Ex::Join(parts) => {
                self.push_mark();
                for p in parts {
                    self.show(p);
                }
                self.call("rt_take", 1);
            }
            Ex::SelfBody => {
                self.a.move_reg(VALUE, SELF);
                self.keep_rax();
            }
            Ex::Local(_) | Ex::Field(_) => {
                self.look(e, rt);
                self.keep_rax();
            }
            Ex::Member(x, _) | Ex::Index(x, ..) if self.steady(x) => {
                let t = self.type_of(e);
                self.look(e, rt);
                if counted(&t) {
                    self.keep_rax();
                }
            }
            Ex::Member(x, _) | Ex::Index(x, ..) => {
                let (whole, part) = (self.type_of(x), self.type_of(e));
                self.ex(x, rt);
                self.a.push(VALUE);
                match e {
                    Ex::Index(_, i, pos) => self.item(&whole, i, *pos, rt),
                    Ex::Member(_, n) => self.a.load(VALUE, VALUE, 8 + *n as i32 * 8),
                    _ => unreachable!(),
                }
                if counted(&part) {
                    self.keep_rax();
                }
                self.drop_top(&whole);
            }
            Ex::List(_, es) => {
                for e in es {
                    self.push_value(e, rt);
                }
                self.a.set(VALUE, es.len() as i64);
                self.a.push(VALUE);
                self.call("rt_list", 1);
                for n in (0..es.len()).rev() {
                    self.a.pop(SECOND);
                    self.a.store(VALUE, LIST + n as i32 * 8, SECOND);
                }
            }
            Ex::Shape(id, fs) => {
                for (_, e) in fs {
                    self.push_value(e, rt);
                }
                let size = 8 + self.p.shapes[*id].fields.len() as i64 * 8;
                self.a.set(VALUE, size);
                self.a.push(VALUE);
                self.call("rt_shape", 1);
                for (n, _) in fs.iter().rev() {
                    self.a.pop(SECOND);
                    self.a.store(VALUE, 8 + *n as i32 * 8, SECOND);
                }
            }
            Ex::Launch(id, given) => self.launch(*id, given),
            Ex::NegWhole(x, pos) => {
                self.ex(x, rt);
                let big = self.too_big(*pos);
                self.a.negate();
                self.a.jump_overflow(big);
            }
            Ex::Not(x) => {
                self.ex(x, rt);
                self.a.flip_truth();
            }
            Ex::And(..) | Ex::Or(..) => {
                let (no, end) = (self.a.label(), self.a.label());
                self.jump_unless(e, no, rt);
                self.a.set(VALUE, 1);
                self.a.jump(end);
                self.a.here(no);
                self.a.set(VALUE, 0);
                self.a.here(end);
            }
            Ex::WholeCmp(op, a, b) => {
                self.compare(a, b, rt);
                self.flag(conditions(*op).0);
            }
            Ex::WholeOp(op, a, b, pos) => self.whole_op(*op, a, b, *pos, rt),
            Ex::RealCmp(op, a, b) => {
                let (a, b) = self.reals(a, b, rt);
                self.a.real_move(1, b);
                self.a.real_move(0, a);
                self.a.real_compare(*op);
            }
            Ex::RealOp(BinOp::Mod, a, b, pos) => {
                self.pair(a, b, rt);
                let zero = self.problem(err(*pos, "you can't divide by zero"));
                self.a.test_real_zero();
                self.a.jump_if(E, zero);
                if self.system.chip() == Chip::X64 {
                    return self.a.real_mod();
                }
                self.a.push(VALUE);
                self.a.push(SECOND);
                self.call("rt_real_mod", 2);
            }
            Ex::RealOp(..) | Ex::NegReal(_) | Ex::Builtin(Builtin::Sqrt | Builtin::WholeToReal | Builtin::AbsReal, ..) => {
                self.real(e, 0, rt);
                self.a.real_to(VALUE, 0);
            }
            Ex::Table(_, _, all) => {
                let put = (!all.is_empty()).then(|| self.tool(&self.type_of(e), "put"));
                self.call("rt_table", 0);
                self.a.push(VALUE);
                for (k, v) in all {
                    self.a.push_mem(TOP, 0);
                    self.push_value(k, rt);
                    self.push_value(v, rt);
                    self.call(put.as_ref().unwrap(), 3);
                }
                self.a.pop(VALUE);
            }
            Ex::Else(x, other) => {
                let (failed, end) = (self.a.label(), self.a.label());
                let tell = std::mem::replace(&mut self.tell, false);
                let known = self.known();
                self.attempt(x, failed);
                self.tell = tell;
                self.a.jump(end);
                self.a.here(failed);
                self.know(&known);
                self.ex(other, rt);
                self.know(&known);
                self.a.here(end);
            }
            Ex::Choose(c, a, b) => {
                let (other, end) = (self.a.label(), self.a.label());
                self.jump_unless(c, other, rt);
                let known = self.known();
                self.ex(a, rt);
                self.a.jump(end);
                self.a.here(other);
                self.know(&known);
                self.ex(b, rt);
                self.know(&known);
                self.a.here(end);
            }
            Ex::With(first, x) => {
                self.fill(first, rt);
                self.ex(x, rt);
            }
            Ex::Same(yes, a, b) => self.same(*yes, a, b, rt),
            Ex::Call(f, args, pos, risky) => {
                // What goes into a secret stays out of a recording.
                let hide = self.tape == 1 && rt.is_none() && matches!(self.p.fns[*f].ret, Type::Shape(s) if self.p.shapes[s].secret);
                for on in [1, 0] {
                    if hide {
                        self.a.set(VALUE, on);
                        self.a.push(VALUE);
                        self.call("tp_hide", 1);
                    }
                    if on == 1 {
                        for a in args {
                            self.push_value(a, rt);
                        }
                    }
                }
                match rt {
                    Some(rt) => self.call(&rt.fns[*f].name, args.len()),
                    None => {
                        let full = self.too_deep(&self.p.fns[*f].name, *pos);
                        self.a.compare_stack_limit();
                        self.a.jump_if(B, full);
                        self.call(&format!("fn {f}"), args.len());
                        if *risky {
                            let place = self.place(*pos);
                            let at = self.text(&place);
                            let failed = self.stub(Stub::Failed(at));
                            self.jump_failed(failed);
                        }
                    }
                }
            }
            Ex::Builtin(Builtin::Raw(name), args, _) => self.raw(name, args, rt),
            Ex::Builtin(b, args, pos) => self.builtin(*b, args, *pos, rt),
            Ex::Dock(d, args, _) if self.tape == 2 && self.outside(*d) => {
                if *d == Dock::KeyboardAsk {
                    self.print(&args[0], false);
                    self.call_named("tp_want", *d);
                } else {
                    self.play(*d, args);
                }
                let t = self.type_of(e);
                if t != Type::Nothing {
                    let name = self.tape_name(&t, "next");
                    self.call(&name, 0);
                }
            }
            Ex::Dock(d, ..) if self.outside(*d) && !std::mem::take(&mut self.taping) => {
                self.call_named("tp_trying", *d);
                self.taping = true;
                self.ex(e, rt);
                let t = self.type_of(e);
                self.note(&t, *d);
            }
            Ex::Dock(d, args, pos) => match d {
                Dock::ScreenShow => self.print(&args[0], true),
                Dock::ScreenWrite => self.print(&args[0], false),
                Dock::ClockNow => self.call("os_now", 0),
                Dock::ClockLocal => self.call("os_local", 0),
                Dock::Phone(f, _) if GIVES_REASON.contains(f) => {
                    self.call_looking(f, args);
                    let place = self.place(*pos);
                    let at = self.text(&place);
                    let failed = self.stub(Stub::Failed(at));
                    self.jump_failed(failed);
                }
                Dock::Phone(_, true) => self.files(*d, args, *pos),
                Dock::Phone(name, false) => self.call_looking(name, args),
                Dock::DiceRoll => {
                    self.push_value(&args[0], rt);
                    self.push_value(&args[1], rt);
                    let bad = self.problem(bad_roll(*pos));
                    self.a.load(VALUE, TOP, 8);
                    self.a.math_mem(Math::Compare, VALUE, TOP, 0);
                    self.a.jump_if(G, bad);
                    self.call("rt_roll", 2);
                }
                Dock::FilesExists => self.call_looking("os_exists", args),
                Dock::FilesRead
                | Dock::FilesSave
                | Dock::FilesAppend
                | Dock::FilesRemove
                | Dock::FilesFolder
                | Dock::FilesMove
                | Dock::FilesList => self.files(*d, args, *pos),
                Dock::KeyboardAsk => {
                    self.print(&args[0], false);
                    self.call("rt_ask", 0);
                    let ended = self.problem(err(*pos, "the keyboard input ended before an answer came"));
                    let odd = self.problem(err(*pos, "the keyboard could not be read: stream did not contain valid UTF-8"));
                    self.a.compare_small(VALUE, 1);
                    self.a.jump_if(B, ended);
                    self.a.jump_if(E, odd);
                }
            },
        }
    }

    /// VALUE = the address of a global: a worker's own, in the workers' copy.
    fn own_global(&mut self, n: usize) {
        if self.a.lent { self.a.worker_global(n * 8) } else { self.a.global_address(n * 8) }
    }

    // ---- the flight recorder; see tape.peri ----

    /// Whether what this gives comes from outside, so that a recording needs it.
    fn outside(&self, d: Dock) -> bool {
        self.tape != 0
            && match d {
                Dock::ScreenShow | Dock::ScreenWrite => false,
                Dock::Phone(f, _) => !(f.starts_with("fd_") && !["fd_map", "fd_save", "fd_append"].contains(&f)) && !["cv_color", "cv_see_through"].contains(&f),
                _ => true,
            }
    }

    fn call_named(&mut self, function: &str, d: Dock) {
        let name = if let Dock::Phone(f, _) = d { f.to_string() } else { format!("{d:?}") };
        self.push_text(&name);
        self.call(function, 1);
    }

    /// The function that writes a value down, or reads the next one.
    fn tape_name(&mut self, t: &Type, what: &'static str) -> String {
        match t {
            Type::Whole => format!("tp_{what}_whole"),
            Type::Real => format!("tp_{what}_real"),
            Type::Truth => format!("tp_{what}_truth"),
            Type::Text => format!("tp_{what}_text"),
            Type::Numbers(_) => format!("fd_{what}"),
            _ => self.tool(t, what),
        }
    }

    /// Write VALUE down, and leave it as it is.
    fn note(&mut self, t: &Type, d: Dock) {
        if *t == Type::Nothing {
            return self.call_named("tp_worked", d);
        }
        self.a.push(VALUE);
        self.call_named("tp_worked", d);
        let name = self.tape_name(t, "note");
        self.call(&name, 0);
        self.a.pop(VALUE);
    }

    /// An action while playing: its values are worked out as always, but nothing is done with them.
    fn play(&mut self, d: Dock, args: &[Ex]) {
        for a in args {
            let owned = self.look(a, None);
            self.a.push(VALUE);
            if owned { self.drop_top(&self.type_of(a)) } else { self.a.discard(1) }
        }
        self.call_named("tp_want", d);
    }

    /// Jump if a function that just ended has failed, leaving VALUE alone.
    fn jump_failed(&mut self, to: Label) {
        self.a.push(VALUE);
        self.own_global(200);
        self.a.load(SECOND, VALUE, 0);
        self.a.pop(VALUE);
        self.a.test(SECOND);
        self.a.jump_if(NE, to);
    }

    fn whole_op(&mut self, op: BinOp, a: &Ex, b: &Ex, pos: Pos, rt: Option<&Program>) {
        let quick = self.simple(b);
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                match (quick, op) {
                    (Some(s), BinOp::Add) => {
                        self.ex(a, rt);
                        self.with_simple(Math::Add, s);
                    }
                    (Some(s), BinOp::Sub) => {
                        self.ex(a, rt);
                        self.with_simple(Math::Subtract, s);
                    }
                    // The other way around it is the same, and a number at hand can wait.
                    _ if op == BinOp::Add && self.simple(a).is_some() && !self.in_runtime => {
                        self.ex(b, rt);
                        self.with_simple(Math::Add, self.simple(a).unwrap());
                    }
                    _ => {
                        self.pair(a, b, rt);
                        self.a.pair_math(op);
                    }
                }
                // The runtime only works with sizes and addresses, which always fit.
                if !self.in_runtime {
                    let big = self.too_big(pos);
                    self.a.jump_overflow(big);
                }
            }
            _ if matches!(quick, Some(Simple::Number(n)) if n.unsigned_abs() >= 2) => {
                let Some(Simple::Number(n)) = quick else { unreachable!() };
                self.ex(a, rt);
                self.divide(n, op == BinOp::Mod);
            }
            _ => {
                self.pair(a, b, rt);
                let safe = matches!(quick, Some(Simple::Number(n)) if n != 0 && n != -1);
                let (divide, end) = (self.a.label(), self.a.label());
                if !safe {
                    let zero = self.problem(err(pos, "you can't divide by zero"));
                    self.a.test(SECOND);
                    self.a.jump_if(E, zero);
                    // Dividing the smallest number by -1 would crash the processor.
                    self.a.compare_small(SECOND, -1);
                    self.a.jump_if(NE, divide);
                    if op == BinOp::Div {
                        let big = self.too_big(pos);
                        self.a.negate();
                        self.a.jump_overflow(big);
                    } else {
                        self.a.set(VALUE, 0);
                    }
                    self.a.jump(end);
                }
                self.a.here(divide);
                self.a.divide_pair();
                if op == BinOp::Mod {
                    self.a.move_reg(VALUE, THIRD);
                }
                self.a.here(end);
            }
        }
    }

    /// Divide VALUE by a known number. Multiplying instead is several times faster.
    fn divide(&mut self, n: i32, rest: bool) {
        if self.system.small() {
            self.a.set(SECOND, n as i64);
            self.a.divide_pair();
            if rest {
                self.a.move_reg(VALUE, THIRD);
            }
            return;
        }
        let (m, shift) = divide_by(n as i64);
        self.a.move_reg(SECOND, VALUE);
        self.a.set(THIRD, m);
        self.a.multiply_high();
        if n > 0 && m < 0 {
            self.a.adjust_high(true);
        } else if n < 0 && m > 0 {
            self.a.adjust_high(false);
        }
        self.a.finish_divide(shift);
        if rest {
            self.a.rest_of(n);
        }
    }

    // ---- real numbers ----
    //
    // Calculations with reals use the temporary real registers like a small stack: a
    // value goes in register 'r', and what is needed to work it out in those above it.
    // Calling a function may change all of them. Values that need no calls are 'quiet'.

    /// Whether a value that isn't real can be worked out without calling anything or
    /// using real registers.
    fn quiet(&self, e: &Ex) -> bool {
        match e {
            Ex::Whole(_) | Ex::Truth(_) => true,
            Ex::Local(n) => !counted(&self.slots[*n]) && self.slots[*n] != Type::Real,
            Ex::Field(_) => !counted(&self.type_of(e)) && self.type_of(e) != Type::Real,
            Ex::NegWhole(x, _) | Ex::Not(x) => self.quiet(x),
            Ex::WholeOp(_, a, b, _) | Ex::WholeCmp(_, a, b) | Ex::And(a, b) | Ex::Or(a, b) => self.quiet(a) && self.quiet(b),
            Ex::Member(..) | Ex::Index(..) => !counted(&self.type_of(e)) && self.type_of(e) != Type::Real && self.quiet_part(e),
            Ex::Builtin(Builtin::Length, args, _) => matches!(self.type_of(&args[0]), Type::List(_)) && self.quiet_part(&args[0]),
            Ex::Builtin(Builtin::Raw(name), args, _) => {
                name.starts_with("sys_")
                    || matches!(
                        *name,
                        "raw_load" | "raw_byte" | "raw_four" | "raw_and" | "raw_xor" | "raw_shl" | "raw_shr" | "raw_global"
                    ) && args.iter().all(|a| self.quiet(a))
            }
            _ => false,
        }
    }

    /// The same for finding a part of a variable.
    fn quiet_part(&self, e: &Ex) -> bool {
        match e {
            Ex::Local(_) | Ex::Field(_) => true,
            Ex::Member(x, _) => self.quiet_part(x),
            Ex::Index(x, i, _) => self.quiet_part(x) && matches!(self.type_of(x), Type::List(_)) && self.quiet(i),
            _ => false,
        }
    }

    /// How many real registers a real value needs, if it is quiet.
    fn needs(&self, e: &Ex) -> Option<u8> {
        match e {
            Ex::Real(_) | Ex::Local(_) | Ex::Field(_) => Some(1),
            Ex::Member(..) | Ex::Index(..) => self.quiet_part(e).then_some(1),
            Ex::RealOp(op, a, b, _) if *op != BinOp::Mod => Some(self.needs(a)?.max(self.needs(b)? + 1)),
            Ex::NegReal(x) => self.needs(x),
            Ex::Builtin(Builtin::AbsReal, args, _) => self.needs(&args[0]),
            Ex::Builtin(Builtin::Sqrt, args, _) => Some(self.needs(&args[0])?.max(2)),
            Ex::Builtin(Builtin::WholeToReal | Builtin::Raw("raw_real"), args, _) => self.quiet(&args[0]).then_some(1),
            _ => None,
        }
    }

    /// Work out a real value into a temporary register. Those below it stay as they
    /// are if the value is quiet.
    fn real(&mut self, e: &Ex, r: u8, rt: Option<&Program>) {
        match self.simple(e) {
            Some(Simple::Float(from)) => return self.a.real_move(r, from),
            Some(Simple::Slot(base, at)) => return self.a.real_load(r, base, at),
            _ => {}
        }
        match e {
            Ex::Real(n) if n.to_bits() == 0 => self.a.real_zero(r),
            Ex::Real(n) if self.a.real_number(r, *n) => {}
            Ex::RealOp(op, a, b, pos) if *op != BinOp::Mod => {
                let fits = |n: Option<u8>| n.is_some_and(|n| r + 1 + n <= REAL_TEMPS);
                if matches!(self.simple(b), Some(Simple::Float(_) | Simple::Slot(..))) || fits(self.needs(b)) {
                    self.real(a, r, rt);
                    return self.real_with(*op, r, b, r + 1, *pos, rt);
                }
                if matches!(**a, Ex::Real(_)) || self.simple(a).is_some() {
                    // Nothing in b can change a variable, so a can wait.
                    self.real(b, r, rt);
                    self.a.real_move(r + 1, r);
                    self.real(a, r, rt);
                } else {
                    self.real(a, r, rt);
                    self.a.real_to(VALUE, r);
                    self.a.push(VALUE);
                    self.real(b, r, rt);
                    self.a.real_move(r + 1, r);
                    self.a.pop(VALUE);
                    self.a.real_from(r, VALUE);
                }
                self.real_nonzero(*op, r + 1, b, *pos);
                self.a.real_op(*op, r, r + 1);
            }
            Ex::NegReal(x) => {
                self.real(x, r, rt);
                self.a.real_to(VALUE, r);
                self.a.flip_sign();
                self.a.real_from(r, VALUE);
            }
            Ex::Builtin(Builtin::AbsReal, args, _) => {
                self.real(&args[0], r, rt);
                self.a.real_to(VALUE, r);
                self.a.clear_sign();
                self.a.real_from(r, VALUE);
            }
            Ex::Builtin(Builtin::Sqrt, args, pos) => {
                self.real(&args[0], r, rt);
                let negative = self.problem(err(*pos, "a negative number has no square root"));
                if self.system.small() {
                    self.a.real_zero(r + 1);
                    self.a.real_jump(BinOp::Lt, r, r + 1, true, negative);
                    self.a.real_to(VALUE, r);
                    self.a.push(VALUE);
                    self.call("rt_root", 1);
                    self.a.real_from(r, VALUE);
                    return;
                }
                self.a.square_root(r, negative);
            }
            Ex::Builtin(Builtin::WholeToReal, args, _) => {
                self.ex(&args[0], rt);
                self.a.whole_to_real(r);
            }
            Ex::Builtin(Builtin::Raw("raw_real"), args, _) => match &args[0] {
                Ex::Builtin(Builtin::Raw("raw_load"), at, _) => {
                    let spot = self.spot(&at[0], rt);
                    self.a.real_spot(true, r, spot);
                }
                bits => {
                    self.ex(bits, rt);
                    self.a.real_from(r, VALUE);
                }
            },
            Ex::Member(x, n) if self.steady(x) => {
                self.look(x, rt);
                self.a.real_load(r, VALUE, 8 + *n as i32 * 8);
            }
            Ex::Index(x, i, pos) if self.steady(x) && matches!(self.type_of(x), Type::List(_)) => {
                let spot = self.item_spot(x, i, *pos, rt);
                self.a.real_spot(true, r, spot);
            }
            Ex::With(first, x) => {
                self.fill(first, rt);
                self.real(x, r, rt);
            }
            Ex::Choose(c, a, b) => {
                let (other, end) = (self.a.label(), self.a.label());
                self.jump_unless(c, other, rt);
                let known = self.known();
                self.real(a, r, rt);
                self.a.jump(end);
                self.a.here(other);
                self.know(&known);
                self.real(b, r, rt);
                self.know(&known);
                self.a.here(end);
            }
            _ => {
                self.ex(e, rt);
                self.a.real_from(r, VALUE);
            }
        }
    }

    /// Add a quiet value to a real register, or take it away and so on, with 'spare'
    /// and those above it free to use.
    fn real_with(&mut self, op: BinOp, to: u8, b: &Ex, spare: u8, pos: Pos, rt: Option<&Program>) {
        if let Some(Simple::Float(from)) = self.simple(b) {
            self.real_nonzero(op, from, b, pos);
            return self.a.real_op(op, to, from);
        }
        if op != BinOp::Div {
            if let Some(Simple::Slot(base, at)) = self.simple(b) {
                return self.a.real_op_mem(op, to, base, at);
            }
            if let Ex::Member(x, n) = b {
                self.look(x, rt);
                return self.a.real_op_mem(op, to, VALUE, 8 + *n as i32 * 8);
            }
        }
        self.real(b, spare, rt);
        self.real_nonzero(op, spare, b, pos);
        self.a.real_op(op, to, spare);
    }

    /// Stop before dividing by zero.
    fn real_nonzero(&mut self, op: BinOp, r: u8, b: &Ex, pos: Pos) {
        if op != BinOp::Div || matches!(b, Ex::Real(n) if *n != 0.0) {
            return;
        }
        let zero = self.problem(err(pos, "you can't divide by zero"));
        self.a.real_to(SECOND, r);
        self.a.test_real_zero();
        self.a.jump_if(E, zero);
    }

    /// Two reals to compare. Gives the registers they are in.
    fn reals(&mut self, a: &Ex, b: &Ex, rt: Option<&Program>) -> (u8, u8) {
        if let Some(Simple::Float(a)) = self.simple(a) {
            if let Some(Simple::Float(b)) = self.simple(b) {
                return (a, b);
            }
            self.real(b, 0, rt);
            return (a, 0);
        }
        if let Some(Simple::Float(b)) = self.simple(b) {
            self.real(a, 0, rt);
            return (0, b);
        }
        if self.needs(b).is_some_and(|n| n < REAL_TEMPS) {
            self.real(a, 0, rt);
            self.real(b, 1, rt);
        } else {
            self.real(a, 0, rt);
            self.a.real_to(VALUE, 0);
            self.a.push(VALUE);
            self.real(b, 0, rt);
            self.a.real_move(1, 0);
            self.a.pop(VALUE);
            self.a.real_from(0, VALUE);
        }
        (0, 1)
    }

    /// Whether it is better to work this out in a real register.
    fn in_reals(e: &Ex) -> bool {
        match e {
            Ex::RealOp(op, ..) => *op != BinOp::Mod,
            Ex::NegReal(_) | Ex::Builtin(Builtin::Sqrt | Builtin::WholeToReal | Builtin::AbsReal, ..) => true,
            Ex::With(_, x) => Self::in_reals(x),
            _ => false,
        }
    }

    /// Give a variable a new value, which isn't counted.
    fn give(&mut self, place: Simple, e: &Ex, rt: Option<&Program>) {
        match (place, e) {
            // Changing it by something can happen where it is.
            (Simple::Float(to), Ex::RealOp(op, a, b, pos))
                if *op != BinOp::Mod && matches!(self.simple(a), Some(Simple::Float(from)) if from == to) =>
            {
                if self.needs(b).is_some_and(|n| n <= REAL_TEMPS) {
                    return self.real_with(*op, to, b, 0, *pos, rt);
                }
                self.real(b, 0, rt);
                self.real_nonzero(*op, 0, b, *pos);
                self.a.real_op(*op, to, 0);
            }
            (Simple::Float(to), _) if matches!(self.simple(e), Some(Simple::Float(_))) => {
                let Some(Simple::Float(from)) = self.simple(e) else { unreachable!() };
                self.a.real_move(to, from);
            }
            (Simple::Float(to), _) => {
                self.real(e, 0, rt);
                self.a.real_give(to, 0);
            }
            (Simple::Reg(to), Ex::WholeOp(op @ (BinOp::Add | BinOp::Sub), a, b, pos))
                if matches!(self.simple(a), Some(Simple::Reg(from)) if from == to) && self.simple(b).is_some() =>
            {
                let math = if *op == BinOp::Add { Math::Add } else { Math::Subtract };
                let b = self.simple(b).unwrap();
                self.reg_with_simple(math, to, b);
                if !self.in_runtime {
                    let big = self.too_big(*pos);
                    self.a.jump_overflow(big);
                }
            }
            (Simple::Reg(to), Ex::WholeOp(op @ (BinOp::Add | BinOp::Sub), a, b, pos))
                if !self.in_runtime && matches!(self.simple(a), Some(Simple::Reg(from)) if from == to) =>
            {
                self.ex(b, rt);
                self.a.math_reg(if *op == BinOp::Add { Math::Add } else { Math::Subtract }, to, VALUE);
                let big = self.too_big(*pos);
                self.a.jump_overflow(big);
            }
            // The program ends if it gets too large on the way, so nobody sees it halfway.
            (Simple::Reg(to), _) if !self.in_runtime && !self.system.small() && self.added(e, to, &mut vec![]) => {
                let mut all = vec![];
                self.added(e, to, &mut all);
                for (math, b, pos) in all {
                    if let Some(s) = self.simple(b) {
                        self.reg_with_simple(math, to, s);
                    } else {
                        self.ex(b, rt);
                        self.a.math_reg(math, to, VALUE);
                    }
                    let big = self.too_big(pos);
                    self.a.jump_overflow(big);
                }
            }
            (Simple::Slot(base, at), _) if Self::in_reals(e) => {
                self.real(e, 0, rt);
                self.a.real_store(base, at, 0);
            }
            _ => {
                self.ex(e, rt);
                self.replace(place, &Type::Whole);
            }
        }
    }

    /// Fill the variables that come before a value; see inline.rs.
    fn fill(&mut self, first: &[(usize, Ex)], rt: Option<&Program>) {
        for (slot, e) in first {
            self.give(self.places[*slot], e, rt);
        }
    }

    /// Whether a place can be found without anything on the stack: every position is
    /// at hand, only the first may still have to be worked out, and there are no tables.
    fn plain(&self, p: &Place) -> bool {
        let mut t = self.root(&p.root).1;
        let mut first = true;
        for s in &p.path {
            t = match (s, t) {
                (Step::Member(i), Type::Shape(id)) => self.p.shapes[id].fields[*i].1.clone(),
                (Step::Index(i, _), Type::List(inner)) => {
                    if self.simple(i).is_none() && !(first && self.quiet(i)) {
                        return false;
                    }
                    first = false;
                    *inner
                }
                _ => return false,
            };
        }
        true
    }

    /// Follow a plain place: VALUE = its address. What is in the real registers stays there.
    fn find_plain(&mut self, p: &Place, rt: Option<&Program>) {
        let (Simple::Slot(base, at), mut t) = self.root(&p.root) else { unreachable!("has parts") };
        let list = match p.root {
            Root::Local(n) => (false, n),
            Root::Field(n) => (true, n),
        };
        let mut from = 0;
        if let (Some(Step::Index(i, pos)), true) = (p.path.first(), p.path.len() > 1 && !self.holds.is_empty()) {
            if let (Some(Step::Index(j, to)), 2, Type::List(row)) = (p.path.get(1), p.path.len(), &t) {
                let of = if list.0 { Ex::Field(list.1) } else { Ex::Local(list.1) };
                if let (Type::List(_), Some(spot)) = (&**row, self.reached(&of, i, *pos, j, *to)) {
                    let Some(reg) = spot.eights else { unreachable!("has a position") };
                    self.a.math_reg(Math::Move, SECOND, reg);
                    return self.a.item_address(spot.at);
                }
            }
            if self.held(list, Some(i), *pos) {
                let Type::List(inner) = t else { unreachable!("a list is held") };
                t = *inner;
                from = 1;
            }
        }
        if from == 0 {
            self.a.address(VALUE, base, at);
        }
        for (n, s) in p.path.iter().enumerate().skip(from) {
            // What is held is ours already.
            if n > 0 && n == from {
            } else {
                self.make_ours(&t);
            }
            t = match (s, t) {
                (Step::Member(i), Type::Shape(id)) => {
                    self.a.address(VALUE, VALUE, 8 + *i as i32 * 8);
                    self.p.shapes[id].fields[*i].1.clone()
                }
                (Step::Index(i, pos), Type::List(inner)) => {
                    let list = if list.0 { Ex::Field(list.1) } else { Ex::Local(list.1) };
                    match self.proven(&list, i).filter(|_| n == 0) {
                        Some((var, more)) => {
                            self.set_simple(SECOND, self.places[var]);
                            self.a.item_address(LIST + more * 8);
                        }
                        None => {
                            self.position(i, *pos, rt);
                            self.a.item_address(LIST);
                        }
                    }
                    *inner
                }
                _ => unreachable!("checked: plain"),
            };
        }
    }

    fn same(&mut self, yes: bool, a: &Ex, b: &Ex, rt: Option<&Program>) {
        let t = self.type_of(a);
        let mine = self.look(a, rt);
        self.a.push(VALUE);
        let also = self.look(b, rt);
        self.a.push(VALUE);
        match &t {
            Type::Text => self.call("rt_text_same", 0),
            Type::Numbers(_) => self.call("fd_same", 0),
            Type::List(_) | Type::Table(..) | Type::Shape(_) => {
                let name = format!("t{}_same", self.type_id(&t));
                self.call(&name, 0);
            }
            _ => {
                self.a.math_mem(Math::Compare, VALUE, TOP, 8);
                self.flag(E);
            }
        }
        for owned in [also, mine] {
            if owned { self.drop_top(&t) } else { self.a.discard(1) }
        }
        if !yes {
            self.a.flip_truth();
        }
    }

    /// Look at values, call a runtime function with them, then let them go.
    fn call_looking(&mut self, name: &str, args: &[Ex]) {
        let owned: Vec<bool> = args
            .iter()
            .map(|a| {
                let owned = self.look(a, None);
                self.a.push(VALUE);
                owned
            })
            .collect();
        self.call(name, 0);
        for (a, owned) in args.iter().zip(owned).rev() {
            if owned { self.drop_top(&self.type_of(a)) } else { self.a.discard(1) }
        }
    }

    /// Use a file, stopping with the reason if that fails.
    fn files(&mut self, dock: Dock, args: &[Ex], pos: Pos) {
        let owned = self.file_call(dock, args);
        let deed = self.text(&format!("\" can't be {}: ", dock.deed()));
        let place = self.place(pos);
        let place = self.text(&place);
        let bad = self.stub(Stub::File((args.len() as i32 - 1) * 8, deed, place));
        self.a.test(VALUE);
        self.a.jump_if(S, bad);
        self.let_go(args, &owned);
    }

    /// Push the values for a file action and do it. A negative VALUE is a problem.
    fn file_call(&mut self, dock: Dock, args: &[Ex]) -> Vec<bool> {
        let name = match dock {
            Dock::Phone(name, _) => name,
            Dock::FilesRead => "rt_file_read",
            Dock::FilesSave => "rt_file_save",
            Dock::FilesAppend => "rt_file_append",
            Dock::FilesRemove => "os_remove",
            Dock::FilesList => "rt_file_list",
            Dock::FilesFolder => "os_make_folder",
            Dock::FilesMove => "os_move",
            _ => unreachable!("not about files"),
        };
        let mut owned = vec![];
        for a in args {
            owned.push(self.look(a, None));
            self.a.push(VALUE);
        }
        self.call(name, 0);
        owned
    }

    /// Drop values that were pushed, leaving VALUE alone.
    fn let_go(&mut self, args: &[Ex], owned: &[bool]) {
        for (a, owned) in args.iter().zip(owned).rev() {
            if *owned { self.drop_top(&self.type_of(a)) } else { self.a.discard(1) }
        }
    }

    /// Work out something that can fail. If it does, tidy up and jump away,
    /// leaving a message in global 200 if someone wants to know.
    fn attempt(&mut self, e: &Ex, failed: Label) {
        let (bad, end) = (self.a.label(), self.a.label());
        match e {
            Ex::Dock(d, args, _) if self.tape == 2 && self.outside(*d) => {
                if *d == Dock::KeyboardAsk {
                    self.print(&args[0], false);
                    self.call_named("tp_want", *d);
                } else {
                    self.play(*d, args);
                }
                self.a.test(VALUE);
                self.a.jump_if(E, bad);
                let t = self.type_of(e);
                if t != Type::Nothing {
                    let name = self.tape_name(&t, "next");
                    self.call(&name, 0);
                }
                self.a.jump(end);
                self.a.here(bad);
                if !self.tell {
                    self.call("rt_unsay", 0);
                }
            }
            Ex::Dock(d, ..) if self.outside(*d) && !std::mem::take(&mut self.taping) => {
                self.taping = true;
                self.attempt(e, bad);
                let t = self.type_of(e);
                self.note(&t, *d);
                self.a.jump(end);
                self.a.here(bad);
                self.call_named("tp_failed", *d);
            }
            Ex::Index(x, i, _) => {
                let from = self.type_of(x);
                if x.can_fail() { self.attempt(x, failed) } else { self.ex(x, None) }
                self.a.push(VALUE);
                let owned = self.look(i, None);
                self.a.push(VALUE);
                let (key, found) = match &from {
                    Type::Table(key, found) => {
                        self.call(find_key(key), 0);
                        self.a.test(VALUE);
                        self.a.jump_if(S, bad);
                        self.a.move_reg(SECOND, VALUE);
                        self.a.load(VALUE, TOP, 8);
                        self.a.load(VALUE, VALUE, 24);
                        ((**key).clone(), (**found).clone())
                    }
                    Type::List(found) => {
                        self.a.move_reg(SECOND, VALUE);
                        self.a.load(VALUE, TOP, 8);
                        self.a.math_mem(Math::Compare, SECOND, VALUE, 8);
                        self.a.jump_if(AE, bad);
                        (Type::Nothing, (**found).clone())
                    }
                    Type::Numbers(kind) => {
                        self.a.move_reg(SECOND, VALUE);
                        self.a.load(VALUE, TOP, 8);
                        self.a.math_mem(Math::Compare, SECOND, VALUE, 8);
                        self.a.jump_if(AE, bad);
                        self.call("fd_at", 0);
                        (Type::Nothing, kind.one())
                    }
                    _ => unreachable!("checked: list or table"),
                };
                if !matches!(from, Type::Numbers(_)) {
                    self.a.load_item(LIST);
                }
                if counted(&found) {
                    self.keep_rax();
                }
                let tidy = |g: &mut Self| {
                    if owned && counted(&key) { g.drop_top(&key) } else { g.a.discard(1) }
                    g.drop_top(&from);
                };
                tidy(self);
                self.a.jump(end);
                self.a.here(bad);
                if self.tell {
                    self.a.push_mem(TOP, 0);
                    match key {
                        Type::Text => self.call("rt_say_key_text", 1),
                        Type::Whole => self.call("rt_say_key_whole", 1),
                        _ => {
                            self.a.load(VALUE, TOP, 16);
                            self.a.push_mem(VALUE, 8);
                            self.call("rt_say_index", 2);
                        }
                    }
                }
                tidy(self);
            }
            Ex::Member(x, n) => {
                let (whole, part) = (self.type_of(x), self.type_of(e));
                self.attempt(x, failed);
                self.a.push(VALUE);
                self.a.load(VALUE, VALUE, 8 + *n as i32 * 8);
                if counted(&part) {
                    self.keep_rax();
                }
                return self.drop_top(&whole);
            }
            Ex::Call(f, args, pos, _) => {
                if self.p.fns[*f].name.starts_with("lib_read_") && args[0].can_fail() {
                    // 'read A from files.read(b) else c' is about both.
                    self.attempt(&args[0], failed);
                    self.a.push(VALUE);
                } else {
                    // The values of the call may have calls of their own.
                    for a in args {
                        self.push_value(a, None);
                    }
                }
                let full = self.too_deep(&self.p.fns[*f].name, *pos);
                self.a.compare_stack_limit();
                self.a.jump_if(B, full);
                self.call(&format!("fn {f}"), args.len());
                self.jump_failed(bad);
                self.a.jump(end);
                self.a.here(bad);
                if !self.tell {
                    self.call("rt_unsay", 0);
                }
            }
            Ex::Builtin(b, args, _) => {
                let (read, what) = if *b == Builtin::TextToWhole {
                    ("rt_read_whole", "\" isn't a whole number")
                } else {
                    ("rt_read_real", "\" isn't a number")
                };
                let owned = self.look(&args[0], None);
                self.a.push(VALUE);
                self.call(read, 0);
                self.a.test_truth();
                self.a.jump_if(E, bad);
                self.own_global(12);
                self.a.load(VALUE, VALUE, 0);
                let tidy = |g: &mut Self| if owned { g.drop_top(&Type::Text) } else { g.a.discard(1) };
                tidy(self);
                self.a.jump(end);
                self.a.here(bad);
                if self.tell {
                    self.a.push_mem(TOP, 0);
                    self.push_text(what);
                    self.call("rt_say_text", 2);
                }
                tidy(self);
            }
            Ex::Dock(Dock::KeyboardAsk, args, _) => {
                self.print(&args[0], false);
                self.call("rt_ask", 0);
                let odd = self.a.label();
                self.a.compare_small(VALUE, 1);
                self.a.jump_if(B, bad);
                self.a.jump_if(NE, end);
                self.a.here(odd);
                if self.tell {
                    self.push_text("the keyboard could not be read: stream did not contain valid UTF-8");
                    self.call("rt_say", 1);
                }
                self.a.jump(failed);
                self.a.here(bad);
                if self.tell {
                    self.push_text("the keyboard input ended before an answer came");
                    self.call("rt_say", 1);
                }
            }
            Ex::Dock(Dock::Phone(f, _), args, _) if GIVES_REASON.contains(f) => {
                self.call_looking(f, args);
                self.jump_failed(bad);
                self.a.jump(end);
                self.a.here(bad);
                if !self.tell {
                    self.call("rt_unsay", 0);
                }
            }
            Ex::Dock(d, args, _) => {
                let owned = self.file_call(*d, args);
                self.a.test(VALUE);
                self.a.jump_if(S, bad);
                self.let_go(args, &owned);
                self.a.jump(end);
                self.a.here(bad);
                if self.tell {
                    self.a.push_mem(TOP, (args.len() as i32 - 1) * 8);
                    self.a.push(VALUE);
                    self.push_text(&format!("\" can't be {}: ", d.deed()));
                    self.call("rt_say_file", 3);
                }
                self.let_go(args, &owned);
            }
            _ => unreachable!("checked: can fail"),
        }
        self.a.jump(failed);
        self.a.here(end);
    }

    fn builtin(&mut self, b: Builtin, args: &[Ex], pos: Pos, rt: Option<&Program>) {
        match b {
            Builtin::Length if self.type_of(&args[0]) == Type::Text => self.call_looking("rt_text_length", args),
            Builtin::Length => {
                let t = self.type_of(&args[0]);
                let owned = self.look(&args[0], rt);
                self.a.push(VALUE);
                self.a.load(VALUE, VALUE, 8);
                if owned { self.drop_top(&t) } else { self.a.discard(1) }
            }
            Builtin::Has => match self.type_of(&args[0]) {
                Type::Table(key, _) => {
                    self.call_looking(find_key(&key), args);
                    self.a.compare_small(VALUE, 0);
                    self.flag(GE);
                }
                list => {
                    let has = self.tool(&list, "has");
                    self.call_looking(&has, args);
                }
            },
            Builtin::Keys => self.call_looking("rt_keys", args),
            Builtin::Code => self.call_looking("rt_code", args),
            Builtin::Letter => self.call_looking("rt_letter", args),
            Builtin::Find => self.call_looking("rt_find_letters", args),
            Builtin::Trim => self.call_looking("rt_trim", args),
            Builtin::Starts => self.call_looking("rt_starts", args),
            Builtin::Ends => self.call_looking("rt_ends", args),
            Builtin::Part => self.call_looking("rt_part", args),
            Builtin::ByteAt => self.call_looking("rt_byte_at", args),
            Builtin::Cut => self.call_looking("rt_cut", args),
            Builtin::Stop => self.call_looking("rt_stop", args),
            Builtin::Letters => self.call_looking("rt_letters", args),
            Builtin::Split => {
                let mine = self.look(&args[0], rt);
                self.a.push(VALUE);
                let also = self.look(&args[1], rt);
                self.a.push(VALUE);
                let empty = self.problem(err_hint(
                    pos,
                    "split needs something to split on",
                    "to get single letters, use letters(...)",
                ));
                self.a.compare_mem_zero(VALUE, 8); // cmp length, 0
                self.a.jump_if(E, empty);
                self.call("rt_split", 0);
                for owned in [also, mine] {
                    if owned { self.drop_top(&Type::Text) } else { self.a.discard(1) }
                }
            }
            Builtin::Join => self.call_looking("rt_join", args),
            Builtin::IsWhole => self.call_looking("rt_read_whole", args),
            Builtin::IsNumber => self.call_looking("rt_read_real", args),
            Builtin::TextToWhole | Builtin::TextToReal => {
                let (read, what, hint) = if b == Builtin::TextToWhole {
                    ("rt_read_whole", "isn't a whole number", "check it first with is_whole(...)")
                } else {
                    ("rt_read_real", "isn't a number", "check it first with is_number(...)")
                };
                let owned = self.look(&args[0], rt);
                self.a.push(VALUE);
                self.call(read, 0);
                let rest = format!("\" {what}{}\nTry: {hint}\n", self.place(pos));
                let at = self.text(&rest);
                let bad = self.stub(Stub::Read(at));
                self.a.test_truth();
                self.a.jump_if(E, bad);
                self.own_global(12);
                self.a.load(VALUE, VALUE, 0);
                if owned { self.drop_top(&Type::Text) } else { self.a.discard(1) }
            }
            Builtin::RealToWhole | Builtin::Round => {
                self.push_value(&args[0], rt);
                self.call("rt_fits", 0);
                let big = self.too_big(pos);
                self.a.test_truth();
                self.a.jump_if(E, big);
                if b == Builtin::Round {
                    self.call("rt_round", 1);
                } else {
                    self.a.pop(VALUE);
                    self.a.real_to_whole();
                }
            }
            Builtin::Sin | Builtin::Cos => {
                self.push_value(&args[0], rt);
                self.call(if b == Builtin::Sin { "rt_sin" } else { "rt_cos" }, 1);
            }
            Builtin::AbsWhole => {
                self.ex(&args[0], rt);
                let (big, end) = (self.too_big(pos), self.a.label());
                self.a.test(VALUE);
                self.a.jump_if(NS, end);
                self.a.negate();
                self.a.jump_overflow(big);
                self.a.here(end);
            }
            Builtin::MinWhole | Builtin::MaxWhole => {
                self.pair(&args[0], &args[1], rt);
                self.a.choose(b == Builtin::MinWhole);
            }
            Builtin::MinReal | Builtin::MaxReal => {
                self.push_value(&args[0], rt);
                self.push_value(&args[1], rt);
                self.call(if b == Builtin::MinReal { "rt_min_real" } else { "rt_max_real" }, 2);
            }
            Builtin::Sqrt | Builtin::WholeToReal | Builtin::AbsReal | Builtin::Raw(_) => unreachable!("handled earlier"),
        }
    }

    /// Call a Windows function by its rules: four values in registers, the
    /// others on the stack above 32 spare bytes, and the stack lined up to 16.
    fn windows_call(&mut self, name: &str, args: &[Ex], rt: Option<&Program>) {
        for a in args {
            self.push_value(a, rt);
        }
        self.a.call_windows(name, args.len());
        self.a.discard(args.len());
    }

    fn raw(&mut self, name: &str, args: &[Ex], rt: Option<&Program>) {
        if let Some(import) = name.strip_prefix("win_") {
            return self.windows_call(import, args, rt);
        }
        if let Some(import) = name.strip_prefix("ndk_").or(name.strip_prefix("ndkf_")) {
            for a in args {
                self.push_value(a, rt);
            }
            return self.a.call_android(import, args.len(), name.starts_with("ndkf_"));
        }
        if name == "raw_call" {
            for a in args {
                self.push_value(a, rt);
            }
            return self.a.call_address(args.len() - 1);
        }
        if name == "raw_rest" {
            return self.a.r_rest();
        }
        if name.starts_with("entry_") {
            let l = self.name(name);
            return self.a.code_address(l);
        }
        if let "raw_title" | "raw_packed" | "raw_fence" = name {
            let at = match name {
                "raw_title" => self.title,
                "raw_packed" => self.packed,
                _ => self.fence,
            };
            return self.a.data_address(at);
        }
        if let "raw_font" | "raw_bold" = name {
            let at = if name == "raw_font" { self.font } else { self.bold };
            return self.a.data_address(at);
        }
        if let ("raw_worker", Some(block)) = (name, args.first()) {
            self.ex(block, rt);
            let lent = std::mem::replace(&mut self.a.lent, true);
            let l = self.name("cr_work");
            self.a.lent = lent;
            return self.a.worker(l);
        }
        if let ("raw_main", Ex::Whole(n)) = (name, &args[0]) {
            return self.a.global_address(*n as usize * 8);
        }
        if let ("raw_global", true, Ex::Whole(n)) = (name, self.a.lent, &args[0]) {
            return self.a.worker_global(*n as usize * 8);
        }
        if let ("raw_global", Ex::Whole(n)) = (name, &args[0]) {
            return self.a.global_address(*n as usize * 8);
        }
        if let "raw_load" | "raw_four" | "raw_byte" = name {
            let spot = self.spot(&args[0], rt);
            return self.a.load_spot(raw_size(name), VALUE, spot);
        }
        if let "raw_store" | "raw_set_four" | "raw_set_byte" = name {
            if self.raw_store(raw_size(name), &args[0], &args[1], rt) {
                return;
            }
        }
        if let ("raw_shl" | "raw_shr", Some(Ex::Whole(n @ 1..=63))) = (name, args.get(1)) {
            self.ex(&args[0], rt);
            return self.a.shift_by(name == "raw_shl", *n as u32);
        }
        if args.len() == 2 {
            self.pair(&args[0], &args[1], rt);
        } else {
            for a in &args[..args.len() - 1] {
                self.push_value(a, rt);
            }
            self.ex(&args[args.len() - 1], rt);
        }
        match name {
            "raw_store" => self.a.store(VALUE, 0, SECOND),
            "raw_set_byte" => self.a.store_byte(),
            "raw_set_four" => self.a.store_four(),
            "raw_and" => self.a.and_pair(),
            "raw_xor" => self.a.xor_pair(),
            "raw_forge" => {
                let l = self.name("forge");
                self.a.quick(l);
            }
            "raw_single" => self.a.from_single(),
            "raw_narrow" => self.a.to_single(),
            "raw_take" => self.a.take(),
            "raw_ask" => {
                self.a.push(SECOND);
                self.a.call_reg(VALUE);
                self.a.discard(1);
            }
            "raw_shl" => self.a.shift_pair(true),
            "raw_shr" => self.a.shift_pair(false),
            "raw_bits" | "raw_real" | "raw_addr" => {}
            "raw_trunc" => self.a.real_to_whole(),
            "raw_copy" => self.a.copy(),
            "raw_blend" => self.a.blend(),
            "raw_quick" => {
                let l = self.name("quick");
                self.a.quick(l);
            }
            "raw_run" => {
                // Values: code, body, message. The body goes in SELF meanwhile.
                self.a.pop(SECOND);
                self.a.pop(THIRD);
                self.a.push(SELF);
                self.a.move_reg(SELF, SECOND);
                self.a.push(VALUE);
                self.a.call_reg(THIRD);
                self.a.discard(1);
                self.a.pop(SELF);
            }
            "raw_syscall" => self.a.system_call(),
            "raw_jump" => self.a.jump_away(),
            _ => unreachable!("raw: {name}"),
        }
    }

    /// Work out an address in as few steps as the processor allows. The result may use
    /// VALUE and SECOND.
    fn spot(&mut self, e: &Ex, rt: Option<&Program>) -> Spot {
        let (mut at, mut eights, mut others) = (0i64, None, vec![]);
        let mut todo = vec![e];
        while let Some(x) = todo.pop() {
            match x {
                Ex::WholeOp(BinOp::Add, a, b, _) => todo.extend([&**b, &**a]),
                Ex::WholeOp(BinOp::Sub, a, b, _) if matches!(**b, Ex::Whole(_)) => {
                    let Ex::Whole(n) = **b else { unreachable!() };
                    at -= n;
                    todo.push(a);
                }
                Ex::Whole(n) => at += n,
                Ex::WholeOp(BinOp::Mul, a, b, _)
                    if eights.is_none() && matches!(**b, Ex::Whole(8)) && matches!(self.simple(a), Some(Simple::Reg(_) | Simple::Slot(..))) =>
                {
                    eights = self.simple(a);
                }
                x => others.push(x),
            }
        }
        if i32::try_from(at).is_err() || others.is_empty() {
            self.ex(e, rt);
            return Spot { base: VALUE, eights: None, at: 0 };
        }
        let mut base = VALUE;
        match (&others[..], self.simple(others[0])) {
            ([_], Some(Simple::Reg(reg))) => base = reg,
            _ => {
                self.ex(others[0], rt);
                for x in &others[1..] {
                    if let Some(s) = self.simple(x) {
                        self.with_simple(Math::Add, s);
                    } else {
                        self.a.push(VALUE);
                        self.ex(x, rt);
                        self.a.pop(SECOND);
                        self.a.pair_math(BinOp::Add);
                    }
                }
            }
        }
        let eights = eights.map(|s| match s {
            Simple::Reg(reg) => reg,
            s => {
                self.set_simple(SECOND, s);
                SECOND
            }
        });
        Spot { base, eights, at: at as i32 }
    }

    /// Store something at an address, if that can be done quickly.
    fn raw_store(&mut self, size: i32, to: &Ex, e: &Ex, rt: Option<&Program>) -> bool {
        if let Some(s) = self.simple(e).filter(|s| !matches!(s, Simple::Float(_))) {
            let spot = self.spot(to, rt);
            let reg = if let Simple::Reg(reg) = s { reg } else { THIRD };
            if reg == THIRD {
                self.set_simple(THIRD, s);
            }
            self.a.store_spot(size, reg, spot);
            return true;
        }
        // Working out the value could change what the address depends on.
        if !self.quiet(to) {
            return false;
        }
        match e {
            Ex::Builtin(Builtin::Raw("raw_bits"), args, _) if size == 8 => {
                if self.needs(&args[0]).is_none() && !steady_address(to) {
                    return false;
                }
                self.real(&args[0], 0, rt);
                let spot = self.spot(to, rt);
                self.a.real_spot(false, 0, spot);
            }
            _ => {
                let calm = self.quiet(e);
                if !calm && !steady_address(to) {
                    return false;
                }
                self.ex(e, rt);
                self.a.push(VALUE);
                let spot = self.spot(to, rt);
                self.a.pop(THIRD);
                self.a.store_spot(size, THIRD, spot);
            }
        }
        true
    }

    // ---- bodies ----

    fn launch(&mut self, id: usize, given: &[(usize, Ex)]) {
        let body = &self.p.bodies[id];
        let mut order = vec![];
        for (n, e) in given {
            self.push_value(e, None);
            order.push(*n);
        }
        for (n, f) in body.fields.iter().enumerate() {
            if !given.iter().any(|g| g.0 == n) {
                self.push_value(&f.start, None);
                order.push(n);
            }
        }
        let size = self.links_at(id, body.emits.len());
        self.a.set(VALUE, size as i64);
        self.a.push(VALUE);
        let clean = self.name(&format!("b{id}_clean"));
        self.a.code_address(clean);
        self.a.push(VALUE);
        self.call("rt_body", 2);
        for n in order.into_iter().rev() {
            self.a.pop(SECOND);
            self.a.store(VALUE, BODY + n as i32 * 8, SECOND);
        }
        for s in 0..body.emits.len() {
            let at = self.links_at(id, s);
            self.a.set(SECOND, 0);
            self.a.store(VALUE, at, SECOND);
        }
    }

    /// Push a body, stopping if its orbit has ended. Gives its kind.
    fn push_body(&mut self, e: &Ex, pos: Pos) -> usize {
        let Type::Body(id) = self.type_of(e) else { unreachable!("checked: body") };
        self.ex(e, None);
        self.a.push(VALUE);
        let what = if self.shown.is_some() { &self.p.bodies[id].name } else { "body" };
        let gone = self.problem(err_hint(
            pos,
            format!("this {what} is gone, because the orbit it was launched in has ended"),
            "launch it outside the orbit if it needs to last longer",
        ));
        self.a.compare_mem_zero(VALUE, 8); // cmp alive, 0
        self.a.jump_if(E, gone);
        id
    }

    fn end_orbit(&mut self, from: usize, to: usize) {
        self.call("rt_orbit_end", 0);
        for n in from..to {
            let t = self.slots[n].clone();
            if counted(&t) {
                let at = self.slot_at(n);
                self.a.load(VALUE, FRAME, at);
                self.a.set(SECOND, 0);
                self.a.store(FRAME, at, SECOND);
                self.drop_rax(&t, true);
            }
        }
    }

    // ---- statements ----

    fn code_in(&mut self, code: &Code, rt: Option<&Program>) {
        let line = self.line;
        let known = self.known();
        for s in code {
            self.st(s, rt);
        }
        self.know(&known);
        if self.line != line {
            // What comes next belongs to what these steps are inside of.
            self.line = line;
            self.mark(None);
        }
    }

    /// Only for profiling: from here on, code is of 'self.line'.
    fn mark(&self, name: Option<&str>) {
        SPOTS.with(|s| {
            if let Some(all) = &mut *s.borrow_mut() {
                all.push(Mark { at: self.a.code.len(), name: name.unwrap_or_default().into(), pos: self.line });
            }
        });
    }

    /// Store VALUE in a variable, letting go of what was there.
    fn replace(&mut self, place: Simple, t: &Type) {
        let (base, at) = match place {
            Simple::Slot(base, at) => (base, at),
            Simple::Reg(reg) => return self.a.math_reg(Math::Move, reg, VALUE),
            Simple::Float(real) => return self.a.real_from(real, VALUE),
            Simple::Number(_) => unreachable!("not a variable"),
        };
        if counted(t) {
            self.a.swap(VALUE, base, at); // xchg
            self.drop_rax(t, true);
        } else {
            self.a.store(base, at, VALUE);
        }
    }

    fn root(&self, r: &Root) -> (Simple, Type) {
        match r {
            Root::Local(n) => (self.places[*n], self.slots[*n].clone()),
            Root::Field(n) => (Simple::Slot(SELF, BODY + *n as i32 * 8), self.p.bodies[self.body.unwrap()].fields[*n].ty.clone()),
        }
    }

    /// VALUE holds the address of a list or shape's slot. Copy the list or shape
    /// if anything else uses it, then put its own address in VALUE.
    fn make_ours(&mut self, t: &Type) {
        self.a.move_reg(THIRD, VALUE);
        self.a.load(VALUE, VALUE, 0);
        self.a.compare_uses();
        // Hardly ever, so that is out of the way.
        let back = self.a.label();
        let copy = self.stub(Stub::Copy(t.clone(), back, self.line));
        self.a.jump_if(NE, copy);
        self.a.here(back);
    }

    // ---- what loops hold; see holds.rs ----

    /// What a loop without loops in it can hold.
    fn wishes(&self, code: &Code, condition: Option<&Ex>, var: Option<usize>) -> Vec<Wish> {
        if self.in_runtime || self.system.small() {
            return vec![];
        }
        let kind = |l: List| match self.list_type(l) {
            Type::List(i) => Some(matches!(*i, Type::List(_) | Type::Shape(_))),
            Type::Shape(_) => Some(false),
            _ => None,
        };
        holds::wishes(code, condition, var, &kind, &|e| counted(&self.type_of(e)))
    }

    fn list_type(&self, l: List) -> Type {
        if l.0 { self.p.bodies[self.body.unwrap()].fields[l.1].ty.clone() } else { self.slots[l.1].clone() }
    }

    /// The most items and lists that any loop holds at a time.
    fn most_holds(&self, code: &Code) -> (usize, usize) {
        let mut most = (0, 0);
        let mut more = |new: (usize, usize)| most = (most.0.max(new.0), most.1.max(new.1));
        for s in code {
            let (inner, condition, var) = match s {
                St::While(c, code) => (code, Some(c), None),
                St::ForRange(n, _, _, code) | St::ForEach(n, _, code) => (code, None, Some(*n)),
                St::If(arms, last) => {
                    arms.iter().for_each(|a| more(self.most_holds(&a.1)));
                    more(self.most_holds(last));
                    continue;
                }
                St::Orbit(_, _, code) | St::Rescue(_, _, _, code) => {
                    more(self.most_holds(code));
                    continue;
                }
                St::Crew(c) => {
                    more(self.most_holds(&c.prepare));
                    more(self.most_holds(&c.alone));
                    continue;
                }
                _ => continue,
            };
            more(self.most_holds(inner));
            let all = self.wishes(inner, condition, var);
            let items = all.iter().filter(|w| w.index.is_some()).count();
            more((items, all.len() - items));
        }
        most
    }

    /// Before a loop: decide what it holds, and find what is the same in all of its rounds.
    fn begin_holds(&mut self, code: &Code, condition: Option<&Ex>, var: Option<usize>, last: Option<(i64, Simple)>) {
        let all = self.wishes(code, condition, var);
        let mut places = self.hold_places.clone().into_iter();
        for wish in all {
            let list = self.list_type(wish.list);
            let held = match (&wish.index, &list) {
                (Some(_), Type::List(i)) => (**i).clone(),
                _ => list.clone(),
            };
            let place = match places.next() {
                Some(place) if wish.index.is_some() || matches!(place, Simple::Reg(_)) => place,
                _ => continue,
            };
            let known = if wish.index.is_none() {
                self.load_list(wish.list);
                Known::Yes
            } else if !wish.each {
                self.a.set(VALUE, 0);
                Known::Maybe
            } else {
                Known::Not
            };
            if known != Known::Not {
                self.keep_held(place);
            }
            let last = wish.reach.zip(last).filter(|((least, _), (first, _))| first + least >= 0).map(|(_, (_, end))| (var.unwrap(), end));
            self.holds.push(Hold { wish, place, list, held, known, last });
        }
    }

    /// At the start of each round. Here, nothing is known of the round before.
    fn round_holds(&mut self) {
        for n in 0..self.holds.len() {
            let h = &self.holds[n];
            let place = h.place;
            if h.wish.index.is_none() {
                continue;
            }
            self.holds[n].known = if !h.wish.each {
                Known::Maybe
            } else if h.wish.direct {
                Known::Not
            } else {
                self.a.set(VALUE, 0);
                self.keep_held(place);
                Known::Maybe
            };
        }
    }

    fn keep_held(&mut self, place: Simple) {
        match place {
            Simple::Reg(r) => self.a.math_reg(Math::Move, r, VALUE),
            Simple::Slot(base, at) => self.a.store(base, at, VALUE),
            _ => unreachable!("a register or a slot"),
        }
    }

    fn load_list(&mut self, l: List) {
        let (Simple::Slot(base, at), _) = self.root(&if l.0 { Root::Field(l.1) } else { Root::Local(l.1) }) else { unreachable!("a list") };
        self.a.load(VALUE, base, at);
    }

    /// What is known, to go back to after steps that may not have run.
    fn known(&self) -> Vec<Known> {
        self.holds.iter().map(|h| h.known).collect()
    }

    fn know(&mut self, all: &[Known]) {
        self.holds.iter_mut().zip(all).for_each(|(h, k)| h.known = *k);
    }

    /// The register that holds this, if it is there for sure or can be: VALUE then has the same.
    fn held(&mut self, list: List, index: Option<&Ex>, pos: Pos) -> bool {
        self.held_for(list, index, pos, None)
    }

    fn held_for(&mut self, list: List, index: Option<&Ex>, pos: Pos, inside: Option<(Ex, Pos)>) -> bool {
        let fits = |h: &Hold| {
            h.wish.list == list
                && match (&h.wish.index, index) {
                    (None, None) => true,
                    (Some(a), Some(b)) => holds::same_index(a, b),
                    _ => false,
                }
        };
        let Some(n) = self.holds.iter().position(fits) else { return false };
        let place = self.holds[n].place;
        match self.holds[n].known {
            Known::Yes => self.set_simple(VALUE, place),
            Known::Not => {
                let h = self.holds[n].clone();
                self.find_held(&h, pos);
            }
            Known::Maybe => {
                let back = self.a.label();
                let find = self.stub(Stub::Hold(Box::new(self.holds[n].clone()), pos, inside, back, self.line));
                self.set_simple(VALUE, place);
                self.a.test(VALUE);
                self.a.jump_if(E, find);
                self.a.here(back);
            }
        }
        if self.holds[n].last.is_none() {
            self.holds[n].known = Known::Yes;
        }
        true
    }

    /// Find what is to be held, and hold it. VALUE has it too.
    fn find_held(&mut self, h: &Hold, pos: Pos) {
        let index = h.wish.index.as_ref().expect("lists are there from the start");
        let list = if h.wish.list.0 { Ex::Field(h.wish.list.1) } else { Ex::Local(h.wish.list.1) };
        let proven = self.proven(&list, index);
        if proven.is_none() {
            self.ex(index, None);
            self.a.move_reg(SECOND, VALUE);
        }
        if h.wish.ours {
            let (Simple::Slot(base, at), _) = self.root(&if h.wish.list.0 { Root::Field(h.wish.list.1) } else { Root::Local(h.wish.list.1) }) else {
                unreachable!("a list")
            };
            self.a.address(VALUE, base, at);
            self.make_ours(&h.list);
        } else {
            self.load_list(h.wish.list);
        }
        let mut at = LIST;
        match proven {
            Some((var, more)) => {
                self.set_simple(SECOND, self.places[var]);
                at += more * 8;
            }
            None => self.check_index(pos),
        }
        if h.wish.ours {
            self.a.item_address(at);
            self.make_ours(&h.held);
        } else {
            self.a.load_spot(8, VALUE, Spot { base: VALUE, eights: Some(SECOND), at });
        }
        let short = self.a.label();
        if let (Some((_, last)), Some((_, most))) = (h.last, h.wish.reach) {
            // One that is too short for the last round isn't held, so that each position is checked.
            self.a.load(SECOND, VALUE, 8);
            self.a.math_reg_number(Math::Subtract, SECOND, most as i32 + 1);
            self.reg_with_simple(Math::Compare, SECOND, last);
            self.a.jump_if(L, short);
        }
        self.keep_held(h.place);
        self.a.here(short);
    }

    /// SECOND = a position that is easy to work out, while VALUE stays.
    fn ex_beside(&mut self, i: &Ex) {
        let (var, more) = counted_from(i).expect("looked at before");
        self.set_simple(SECOND, self.places[var]);
        if more != 0 {
            self.a.math_reg_number(Math::Add, SECOND, more as i32);
        }
    }

    /// An item of a row that is held, if one look at the row's length is enough for the whole loop. VALUE = the row.
    fn reached(&mut self, list: &Ex, row: &Ex, at: Pos, i: &Ex, pos: Pos) -> Option<Spot> {
        let (list, (var, more)) = (holds::list_of(list)?, counted_from(i)?);
        let h = self.holds.iter().find(|h| h.wish.list == list && h.wish.index.as_ref().is_some_and(|x| holds::same_index(x, row)))?;
        let (least, most) = h.wish.reach?;
        if h.last?.0 != var || !(least..=most).contains(&more) {
            return None;
        }
        self.held_for(list, Some(row), at, Some((i.clone(), pos)));
        let reg = match self.places[var] {
            Simple::Reg(reg) => reg,
            place => {
                self.set_simple(SECOND, place);
                SECOND
            }
        };
        Some(Spot { base: VALUE, eights: Some(reg), at: LIST + more as i32 * 8 })
    }

    /// Follow the first 'steps' steps to a place: VALUE = its address. All its
    /// positions and keys are pushed, and their types are given.
    fn find(&mut self, p: &Place, steps: usize, rt: Option<&Program>) -> (Type, Vec<Type>) {
        let mut keys = vec![];
        for s in &p.path {
            if let Step::Index(e, _) = s {
                self.push_value(e, rt);
                keys.push(self.type_of_in(e, rt));
            }
        }
        let count = keys.len();
        let (Simple::Slot(base, at), mut t) = self.root(&p.root) else { unreachable!("has parts") };
        self.a.address(VALUE, base, at);
        let mut n = 0;
        for s in &p.path[..steps] {
            self.make_ours(&t);
            match (s, t) {
                (Step::Index(_, pos), Type::Table(key, inner)) => {
                    let up = count - 1 - n;
                    let spot = self.tool(&Type::Table(key.clone(), inner.clone()), "spot");
                    self.a.push(VALUE);
                    self.a.push_mem(TOP, (up as i32 + 1) * 8);
                    self.call(&spot, 2);
                    let bad = self.bad_key(up, &key, *pos);
                    self.a.test(VALUE);
                    self.a.jump_if(E, bad);
                    n += 1;
                    t = *inner;
                }
                (Step::Member(i), Type::Shape(id)) => {
                    self.a.address(VALUE, VALUE, 8 + *i as i32 * 8);
                    t = self.p.shapes[id].fields[*i].1.clone();
                }
                (Step::Index(_, pos), Type::List(inner)) => {
                    self.a.load(SECOND, TOP, (count - 1 - n) as i32 * 8);
                    self.check_index(*pos);
                    self.a.item_address(LIST);
                    n += 1;
                    t = *inner;
                }
                _ => unreachable!("checked: has parts"),
            }
        }
        (t, keys)
    }

    /// Drop the positions and keys that find() pushed, leaving VALUE alone.
    fn drop_keys(&mut self, keys: &[Type]) {
        if keys.iter().any(counted) {
            for key in keys.iter().rev() {
                if counted(key) { self.drop_top(key) } else { self.a.discard(1) }
            }
        } else {
            self.a.discard(keys.len());
        }
    }

    /// The type of the list, table or shape that the last step of a place is in.
    fn holder(&self, p: &Place) -> Type {
        let mut t = self.root(&p.root).1;
        for s in &p.path[..p.path.len() - 1] {
            t = match (s, t) {
                (Step::Member(i), Type::Shape(id)) => self.p.shapes[id].fields[*i].1.clone(),
                (Step::Index(..), Type::List(inner) | Type::Table(_, inner)) => *inner,
                _ => unreachable!("checked: has parts"),
            };
        }
        t
    }

    /// Leave orbits back to the given depth, keeping VALUE.
    fn leave(&mut self, depth: usize) {
        let ends: Vec<(usize, usize)> = self.open[depth..]
            .iter()
            .rev()
            .filter_map(|o| if let Open::Orbit(a, b) = o { Some((*a, *b)) } else { None })
            .collect();
        if ends.is_empty() {
            return;
        }
        self.a.push(VALUE);
        for (from, to) in ends {
            self.end_orbit(from, to);
        }
        self.a.pop(VALUE);
    }

    fn looped(&mut self, again: Label, out: Label, code: &Code, rt: Option<&Program>) {
        self.open.push(Open::Loop { again, out });
        self.code_in(code, rt);
        self.open.pop();
    }

    fn st(&mut self, s: &St, rt: Option<&Program>) {
        let hot = self.a.hot;
        if matches!(s, St::While(..) | St::ForRange(..) | St::ForEach(..)) {
            self.a.hot = true;
        }
        self.step(s, rt);
        self.a.hot = hot;
    }

    fn step(&mut self, s: &St, rt: Option<&Program>) {
        match s {
            St::Trial(_) => unreachable!("only in tests"),
            St::Line(pos) => {
                self.line = *pos;
                self.mark(None);
            }
            St::Create(n, e) if !counted(&self.slots[*n]) => self.give(self.places[*n], e, rt),
            St::Create(n, e) => {
                self.ex(e, rt);
                let t = self.slots[*n].clone();
                self.replace(self.places[*n], &t);
            }
            St::Set(p, e) if p.path.is_empty() => {
                let (place, t) = self.root(&p.root);
                if !counted(&t) {
                    return self.give(place, e, rt);
                }
                self.ex(e, rt);
                self.replace(place, &t);
            }
            St::Set(p, e) if matches!(self.holder(p), Type::Numbers(_)) => {
                self.push_value(e, rt);
                let (_, keys) = self.find(p, p.path.len() - 1, rt);
                self.a.push(VALUE);
                self.a.push_mem(TOP, 8);
                self.a.push_mem(TOP, (keys.len() as i32 + 2) * 8);
                let Some(Step::Index(_, pos)) = p.path.last() else { unreachable!("checked: a place in a field") };
                let place = self.place(*pos);
                self.push_text(&place);
                self.call("fd_put", 4);
                self.drop_keys(&keys);
                self.a.discard(1);
            }
            St::Set(p, e) if matches!(self.holder(p), Type::Table(..)) => {
                self.push_value(e, rt);
                let (t, mut keys) = self.find(p, p.path.len() - 1, rt);
                self.make_ours(&t);
                let put = self.tool(&t, "put");
                self.a.push(VALUE);
                self.a.push_mem(TOP, 8);
                self.a.push_mem(TOP, (keys.len() as i32 + 2) * 8);
                self.call(&put, 3);
                // The table has the last key and the value now.
                keys.pop();
                self.a.discard(1);
                self.drop_keys(&keys);
                self.a.discard(1);
            }
            St::Remove(p) => {
                let (t, keys) = self.find(p, p.path.len() - 1, rt);
                self.make_ours(&t);
                if let (Type::List(_), Some(Step::Index(_, pos))) = (&t, p.path.last()) {
                    self.a.load(SECOND, TOP, 0);
                    self.check_index(*pos);
                }
                let cut = self.tool(&t, "cut");
                self.a.push(VALUE);
                self.a.push_mem(TOP, 8);
                self.call(&cut, 2);
                self.drop_keys(&keys);
            }
            St::Rescue(slot, e, problem, code) => {
                let (failed, end) = (self.a.label(), self.a.label());
                let tell = std::mem::replace(&mut self.tell, problem.is_some());
                let known = self.known();
                self.attempt(e, failed);
                self.tell = tell;
                let t = self.type_of(e);
                match slot {
                    Some(n) => self.replace(self.places[*n], &t),
                    None => self.drop_rax(&t, false),
                }
                self.a.jump(end);
                self.a.here(failed);
                self.know(&known);
                if let Some(n) = problem {
                    self.call("rt_said", 0);
                    self.replace(self.places[*n], &Type::Text);
                }
                self.code_in(code, rt);
                self.a.here(end);
            }
            St::Set(p, e) if self.plain(p) && !counted(&self.type_of_in(e, rt)) => {
                // Most often it is a number at hand, or a real to work out.
                if let Some(s) = self.simple(e).filter(|s| !matches!(s, Simple::Float(_))) {
                    self.find_plain(p, rt);
                    self.set_simple(SECOND, s);
                    self.a.store(VALUE, 0, SECOND);
                } else if self.type_of_in(e, rt) == Type::Real {
                    self.real(e, 0, rt);
                    self.find_plain(p, rt);
                    self.a.real_store(VALUE, 0, 0);
                } else {
                    self.ex(e, rt);
                    self.a.push(VALUE);
                    self.find_plain(p, rt);
                    self.a.pop(SECOND);
                    self.a.store(VALUE, 0, SECOND);
                }
            }
            St::Set(p, e) => {
                self.push_value(e, rt);
                let (t, keys) = self.find(p, p.path.len(), rt);
                self.drop_keys(&keys);
                self.a.pop(SECOND);
                if counted(&t) {
                    self.a.swap(SECOND, VALUE, 0);
                    self.a.move_reg(VALUE, SECOND);
                    self.drop_rax(&t, false);
                } else {
                    self.a.store(VALUE, 0, SECOND);
                }
            }
            St::Add(p, e) => {
                let quick = self.simple(e).filter(|s| !matches!(s, Simple::Float(_)) && p.path.is_empty());
                let t = if quick.is_some() {
                    let (place, t) = self.root(&p.root);
                    let Simple::Slot(base, at) = place else { unreachable!("a list") };
                    self.a.address(VALUE, base, at);
                    t
                } else {
                    self.push_value(e, rt);
                    let (t, keys) = self.find(p, p.path.len(), rt);
                    self.drop_keys(&keys);
                    t
                };
                self.make_ours(&t);
                // THIRD still holds the slot's address, which growing needs.
                let fits = self.a.label();
                self.a.load(SECOND, VALUE, 8);
                self.a.math_mem(Math::Compare, SECOND, VALUE, 16);
                self.a.jump_if(L, fits);
                self.a.push(THIRD);
                self.a.push(VALUE);
                self.call("rt_list_grow", 1);
                self.a.pop(THIRD);
                self.a.store(THIRD, 0, VALUE);
                self.a.load(SECOND, VALUE, 8);
                self.a.here(fits);
                match quick {
                    Some(s) => self.set_simple(THIRD, s),
                    None => self.a.pop(THIRD),
                }
                self.a.store_item(LIST);
                self.a.count_up(VALUE, 8); // inc length
            }
            St::If(arms, last) => {
                let end = self.a.label();
                let mut known = self.known();
                for (n, (c, code)) in arms.iter().enumerate() {
                    let next = self.a.label();
                    self.jump_unless(c, next, rt);
                    if n == 0 {
                        known = self.known();
                    }
                    self.code_in(code, rt);
                    self.a.jump(end);
                    self.a.here(next);
                }
                self.code_in(last, rt);
                self.know(&known);
                self.a.here(end);
            }
            St::While(c, code) => {
                // Test once before the loop and again at its end, to jump less.
                let (top, again, out) = (self.a.label(), self.a.label(), self.a.label());
                let holds = std::mem::take(&mut self.holds);
                self.begin_holds(code, Some(c), None, None);
                self.jump_unless(c, out, rt);
                self.a.here(top);
                self.round_holds();
                self.looped(again, out, code, rt);
                self.a.here(again);
                self.round_holds();
                self.jump_when(c, top, rt);
                self.a.here(out);
                self.holds = holds;
            }
            St::ForRange(slot, first, last, code) => {
                let end_at = self.hidden_at(self.hidden);
                self.hidden += 2;
                let place = self.places[*slot];
                let (top, again, out) = (self.a.label(), self.a.label(), self.a.label());
                let end = match self.simple(last) {
                    Some(Simple::Number(n)) => {
                        self.ex(first, rt);
                        Simple::Number(n)
                    }
                    _ => {
                        self.push_value(first, rt);
                        self.ex(last, rt);
                        self.a.store(FRAME, end_at, VALUE);
                        self.a.pop(VALUE);
                        Simple::Slot(FRAME, end_at)
                    }
                };
                self.replace(place, &Type::Whole);
                self.with_simple(Math::Compare, end);
                self.a.jump_if(G, out);
                let holds = std::mem::take(&mut self.holds);
                let range = self.range(*slot, first, last, code);
                self.begin_holds(code, None, Some(*slot), Some((range.first, end)));
                // Counting comes first, and the first time jumps over it, so each round after that has only one jump.
                let body = self.a.label();
                self.a.jump(body);
                self.a.here(top);
                // Checked before adding, so it can't overflow.
                if let Simple::Reg(reg) = place {
                    self.a.math_reg_number(Math::Add, reg, 1);
                } else {
                    self.set_simple(VALUE, place);
                    self.a.add_one();
                    self.replace(place, &Type::Whole);
                }
                self.a.here(body);
                self.ranges.push(range);
                self.round_holds();
                self.looped(again, out, code, rt);
                self.ranges.pop();
                self.holds = holds;
                self.a.here(again);
                if let Simple::Reg(reg) = place {
                    self.reg_with_simple(Math::Compare, reg, end);
                } else {
                    self.set_simple(VALUE, place);
                    self.with_simple(Math::Compare, end);
                }
                self.a.jump_if(L, top);
                self.a.here(out);
            }
            St::ForEach(slot, e, code) => {
                let (list_at, count_at) = (self.hidden_at(self.hidden), self.hidden_at(self.hidden + 1));
                self.hidden += 2;
                let list = self.type_of(e);
                self.drops.push((list_at, list.clone()));
                let item = self.slots[*slot].clone();
                let place = self.places[*slot];
                let (again, out) = (self.a.label(), self.a.label());
                self.ex(e, rt);
                self.a.store(FRAME, list_at, VALUE);
                self.a.set(VALUE, 0);
                self.a.store(FRAME, count_at, VALUE);
                let holds = std::mem::take(&mut self.holds);
                self.begin_holds(code, None, Some(*slot), None);
                self.a.here(again);
                self.a.load(VALUE, FRAME, list_at);
                self.a.load(SECOND, FRAME, count_at);
                self.a.math_mem(Math::Compare, SECOND, VALUE, 8);
                self.a.jump_if(GE, out);
                self.a.count_up(FRAME, count_at); // inc
                self.a.load_item(LIST);
                if counted(&item) {
                    self.keep_rax();
                }
                self.replace(place, &item);
                self.round_holds();
                self.looped(again, out, code, rt);
                self.holds = holds;
                self.a.jump(again);
                self.a.here(out);
                self.a.set(VALUE, 0);
                self.replace(Simple::Slot(FRAME, list_at), &list);
            }
            St::Crew(c) if self.system.small() || self.a.lent => self.code_in(&c.alone, rt),
            St::Crew(c) => self.crew(c, rt),
            St::Orbit(from, to, code) => {
                self.call("rt_orbit_begin", 0);
                self.open.push(Open::Orbit(*from, *to));
                self.code_in(code, rt);
                self.open.pop();
                self.end_orbit(*from, *to);
            }
            St::Return(e) => {
                if let Some(e) = e {
                    self.ex(e, rt);
                }
                self.leave(0);
                let done = self.done;
                self.a.jump(done);
            }
            St::Fail(e, pos, in_function) => {
                self.ex(e, rt);
                self.a.push(VALUE);
                if *in_function {
                    self.call("rt_say", 1);
                    self.leave(0);
                    self.a.set(VALUE, 0);
                    let done = self.done;
                    self.a.jump(done);
                } else {
                    self.call("rt_say", 1);
                    let place = self.place(*pos);
                    self.push_text(&place);
                    self.call("rt_failed", 1);
                }
            }
            St::Stop | St::Skip => {
                let depth = self.open.iter().rposition(|o| matches!(o, Open::Loop { .. })).unwrap();
                self.leave(depth);
                let Open::Loop { again, out } = self.open[depth] else { unreachable!() };
                self.a.jump(if matches!(s, St::Stop) { out } else { again });
            }
            St::Link(from, signal, to, pos) => {
                let id = self.push_body(from, *pos);
                let code = match to {
                    Target::Handler(e, h) => {
                        let kind = self.push_body(e, *pos);
                        Ok(self.name(&format!("deliver {kind} {h}")))
                    }
                    Target::Screen(d) => {
                        self.on_screen.push((id, *signal));
                        self.a.set(VALUE, 0);
                        self.a.push(VALUE);
                        Err(if *d == Dock::ScreenShow { 1 } else { 2 })
                    }
                };
                // Stack: from, to. The link takes over our use of 'to'.
                self.a.load(VALUE, TOP, 8);
                let at = self.links_at(id, *signal);
                self.a.address(VALUE, VALUE, at);
                self.a.push(VALUE);
                match code {
                    Ok(l) => self.a.code_address(l),
                    Err(n) => self.a.set(VALUE, n),
                }
                self.a.push(VALUE);
                self.a.push_mem(TOP, 16);
                self.call("rt_link", 4);
                self.drop_top(&Type::Body(id));
            }
            St::LinkDock(signal, to, h, pos) => {
                let id = self.push_body(to, *pos);
                let links = if self.system.small() { CHIP_LINKS } else { DOCK_LINKS };
                self.a.global_address((links + signal) * 8);
                self.a.push(VALUE);
                let l = self.name(&format!("deliver {id} {h}"));
                self.a.code_address(l);
                self.a.push(VALUE);
                self.a.push_mem(TOP, 16);
                self.call("rt_link", 4);
            }
            St::Send(to, h, args, pos) => {
                let id = self.push_body(to, *pos);
                for a in args {
                    self.push_value(a, rt);
                }
                self.a.push_mem(TOP, args.len() as i32 * 8);
                let l = self.name(&format!("deliver {id} {h}"));
                self.a.code_address(l);
                self.a.push(VALUE);
                self.a.set(VALUE, args.len() as i64);
                self.a.push(VALUE);
                self.call("rt_post", 3);
                for n in (0..args.len()).rev() {
                    self.a.pop(SECOND);
                    self.a.store(VALUE, n as i32 * 8, SECOND);
                }
                self.drop_top(&Type::Body(id));
            }
            St::Emit(signal, args) => {
                let id = self.body.unwrap();
                // The links are looked up after the values, but are pushed first.
                for a in args {
                    self.push_value(a, rt);
                }
                let at = self.links_at(id, *signal);
                self.a.push_mem(SELF, at);
                self.call(&format!("b{id}_emit{signal}"), args.len() + 1);
            }
            St::Do(e) => {
                let t = self.type_of_in(e, rt);
                self.ex(e, rt);
                self.drop_rax(&t, false);
            }
        }
    }

}
