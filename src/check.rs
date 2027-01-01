//! Checks a program and turns it into Core.

use crate::ast::*;
use crate::core::{self, Trial, Builtin, Code, Dock, Ex, Num, Place, Program, Root, Routine, Signal, St, Step, Target, Type, NUMS};
use crate::error::{err, err_hint, kind, Error, Pos, Res};
use crate::lexer::{lex, Tok};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

const DOCKS: &[(&str, &str)] = &[
    ("screen", "show and write"),
    ("keyboard", "ask"),
    ("clock", "now, local, ticks, wait, ring, forget, frozen and cause"),
    ("files", "exists, read, save, append, remove, list, make_folder, move, read_base64, save_base64, size, allow, room, part, more, line, close, add_base64, zip, unzip, packed, card and format_card"),
    ("dice", "roll, share, seed and place"),
    (
        "canvas",
        "width, height, clear, box, round_box, circle, ring, line, glow, write, text_width, color, see_through, load, picture, picture_width, picture_height, disc, window, only, everywhere, triangle, linear, radial, sweep, new_path, move_to, line_to, curve_to, bend_to, arc_to, close_path, fill, stroke, font, use_font, bold, layer, draw_on, typing, open and forget",
    ),
    ("sound", "play, tone, slide and noise"),
    (
        "music",
        "ask, allowed, songs, title, artist, album, seconds, cover, ready, file, added, track, genre, size, words, play, play_file, remove, remove_all, copy, keep, picture, radio, pause, resume, seek, position, length, playing, volume, repeat, background, label and buttons",
    ),
    ("phone", "buzz, stay_awake, open, notify, remind, forget, work, rest, pick, export, hide, keyboard, copy, paste, share, has, tell, old_settings, old_secret, last_end, small, volume, set_volume, metered, country, dark_signs, back_leaves, install, preview and close"),
    ("widget", "show, buttons, width and height"),
    ("page", "open, close, cookies and forget"),
    ("web", "get, ask, save, fetch, upload and read"),
    ("forge", "dot, plus, multiply, plus_scaled, scale, silu, gelu, exp, softmax, times, times_packed, pack, unpack, matmul, norm, angles, turn, attend, pick, best, surprise and join"),
    ("harbor", "open, close, address, content, header, value, answer, begin, more, finish, file, safe, accept, call, tell and hang_up"),
    ("tools", "run, open, say, end, silent and board"),
    ("portal", "open, say, finish, close, running, internet, graphics, folder, limit, setting, tool, mend, wall, offer and reach"),
    ("codes", "rows and read"),
    ("fx", "bands, band, bass, wide, louder, room, speed, pitch, balance, fade, even, listen, levels and off"),
    ("videos", "ask, allowed, all, name, album, time, seconds, small, watch, open, close, title, colors, neighbors, begin_at, place, playing, subtitles, song, picture and keep"),
    ("camera", "ask, allowed, open, close, picture, snap, light, show, wide, flip, mirror, wire and problem"),
    ("vault", "lock, unlock, lock_file, unlock_file, new_password, lock_age, lock_twice, unlock_twice, codes, recover, key, hash, hash_file, keep, kept and drop"),
    ("photos", "ask, allowed, all, name, album, time, small and large"),
    ("near", "code, family, host, address, search, join, visit, say, tell, leave, show, picture, keep and update"),
    ("pins", "turn, read, watch, pulse, glow, tone, servo, volts, heat and beside"),
    ("cable", "open, tell and close"),
    ("wifi", "join, host, guests, leave, address, strength, tries, trouble, updates and update"),
    ("display", "open, show, clear, write, width, dot, line, box, bright, turn and shift"),
    ("lights", "chain, color, wheel, fill, fade, dim and show"),
    ("motors", "driver, coils, speed, plan, go, move, home, guard, ignore, place and rest"),
    ("sensors", "air_heat, air_damp, probe_heat, distance, motion, time, set_time, remote, dial, loud and claps"),
];

/// What the files dock can do: name, action, how many texts it takes, result.
const FILES: &[(&str, Dock, usize, Type)] = &[
    ("exists", Dock::FilesExists, 1, Type::Truth),
    ("read", Dock::FilesRead, 1, Type::Text),
    ("save", Dock::FilesSave, 2, Type::Nothing),
    ("append", Dock::FilesAppend, 2, Type::Nothing),
    ("remove", Dock::FilesRemove, 1, Type::Nothing),
    ("list", Dock::FilesList, 1, Type::Text), // really a list of text
    ("make_folder", Dock::FilesFolder, 1, Type::Nothing),
    ("move", Dock::FilesMove, 2, Type::Nothing),
];

/// What the docks for apps and windows can do: the function in canvas.peri or
/// a file near it, dock, name, what it takes, result.
pub const PHONE: &[(&str, &str, &str, &[Type], Type)] = {
    use Type::*;
    const F: Type = Numbers(Num::F32);
    const B: Type = Numbers(Num::U8);
    const ANY: Type = Numbers(Num::Any);
    &[
        ("fd_dot", "forge", "dot", &[F, F], Real),
        ("fd_add", "forge", "plus", &[F, F], F),
        ("fd_mul", "forge", "multiply", &[F, F], F),
        ("fd_add_scaled", "forge", "plus_scaled", &[F, F, Real], F),
        ("fd_scale", "forge", "scale", &[F, Real], F),
        ("fd_silu", "forge", "silu", &[F], F),
        ("fd_gelu", "forge", "gelu", &[F], F),
        ("fd_exp", "forge", "exp", &[F], F),
        ("fd_softmax", "forge", "softmax", &[F, Whole], F),
        ("fd_times", "forge", "times", &[ANY, F, Whole], F),
        ("fd_times_packed", "forge", "times_packed", &[B, Whole, F, Whole], F),
        ("fd_pack", "forge", "pack", &[F, Whole], B),
        ("fd_unpack", "forge", "unpack", &[B, Whole], F),
        ("fd_matmul", "forge", "matmul", &[F, F, Whole], F),
        ("fd_norm", "forge", "norm", &[F, F, Real], F),
        ("fd_angles", "forge", "angles", &[Whole, Whole, Whole, Real], F),
        ("fd_turn", "forge", "turn", &[F, F, Whole, Truth], F),
        ("fd_attend", "forge", "attend", &[F, F, F, Whole, Whole, Whole], F),
        ("fd_pick", "forge", "pick", &[F, Real, Whole, Real, Real], Whole),
        ("fd_best", "forge", "best", &[F], Whole),
        ("fd_surprise", "forge", "surprise", &[F, ANY], Real),
        ("fd_join", "forge", "join", &[Nothing], F),
        ("fd_map", "files", "map", &[Text], B),
        ("fd_save", "files", "save_field", &[Text, ANY], Nothing),
        ("fd_append", "files", "append_field", &[Text, ANY], Nothing),
        ("cv_width", "canvas", "width", &[], Real),
        ("cv_height", "canvas", "height", &[], Real),
        ("cv_clear", "canvas", "clear", &[Whole], Nothing),
        ("cv_box", "canvas", "box", &[Real, Real, Real, Real, Whole], Nothing),
        ("cv_round_box", "canvas", "round_box", &[Real, Real, Real, Real, Real, Whole], Nothing),
        ("cv_circle", "canvas", "circle", &[Real, Real, Real, Whole], Nothing),
        ("cv_ring", "canvas", "ring", &[Real, Real, Real, Real, Whole], Nothing),
        ("cv_line", "canvas", "line", &[Real, Real, Real, Real, Real, Whole], Nothing),
        ("cv_glow", "canvas", "glow", &[Real, Real, Real, Whole], Nothing),
        ("cv_write", "canvas", "write", &[Text, Real, Real, Real, Whole], Nothing),
        ("cv_text_width", "canvas", "text_width", &[Text, Real], Real),
        ("cv_color", "canvas", "color", &[Whole, Whole, Whole], Whole),
        ("cv_see_through", "canvas", "see_through", &[Whole, Real], Whole),
        ("cv_window", "canvas", "window", &[Real, Real], Nothing),
        ("cv_only", "canvas", "only", &[Real, Real, Real, Real], Nothing),
        ("cv_everywhere", "canvas", "everywhere", &[], Nothing),
        ("cv_triangle", "canvas", "triangle", &[Real, Real, Real, Real, Real, Real, Whole], Nothing),
        ("cv_typing", "canvas", "typing", &[Truth], Nothing),
        // The last of these three is really a list of whole.
        ("cv_linear", "canvas", "linear", &[Real, Real, Real, Real, Nothing], Whole),
        ("cv_radial", "canvas", "radial", &[Real, Real, Real, Nothing], Whole),
        ("cv_sweep", "canvas", "sweep", &[Real, Real, Real, Nothing], Whole),
        ("cv_new_path", "canvas", "new_path", &[], Nothing),
        ("cv_move_to", "canvas", "move_to", &[Real, Real], Nothing),
        ("cv_line_to", "canvas", "line_to", &[Real, Real], Nothing),
        ("cv_curve_to", "canvas", "curve_to", &[Real, Real, Real, Real], Nothing),
        ("cv_bend_to", "canvas", "bend_to", &[Real, Real, Real, Real, Real, Real], Nothing),
        ("cv_arc_to", "canvas", "arc_to", &[Real, Real, Real, Real, Real], Nothing),
        ("cv_close_path", "canvas", "close_path", &[], Nothing),
        ("cv_fill", "canvas", "fill", &[Whole], Nothing),
        ("cv_stroke", "canvas", "stroke", &[Real, Whole], Nothing),
        ("cv_font", "canvas", "font", &[Text], Whole),
        ("cv_use_font", "canvas", "use_font", &[Whole], Nothing),
        ("cv_bold", "canvas", "bold", &[Truth], Nothing),
        ("cv_layer", "canvas", "layer", &[Real, Real], Whole),
        ("cv_draw_on", "canvas", "draw_on", &[Whole], Nothing),
        ("cv_open_file", "canvas", "open", &[Text], Whole),
        ("cv_save", "canvas", "save", &[Whole, Text], Whole),
        ("cv_forget", "canvas", "forget", &[Whole], Nothing),
        ("cv_load", "canvas", "load", &[Text], Whole),
        ("cv_picture", "canvas", "picture", &[Whole, Real, Real, Real, Real], Nothing),
        ("pc_wide", "canvas", "picture_width", &[Whole], Whole),
        ("pc_high", "canvas", "picture_height", &[Whole], Whole),
        // Its last one is really a list of whole.
        ("pc_dots", "canvas", "dots", &[Whole, Whole, Nothing], Whole),
        ("pc_colors", "canvas", "colors", &[Whole], Whole), // really a list of whole
        ("cv_disc", "canvas", "disc", &[Whole, Real, Real, Real, Real], Nothing),
        ("sd_play", "sound", "play", &[Text, Real], Nothing),
        ("sd_tone", "sound", "tone", &[Real, Real, Real], Nothing),
        ("sd_slide", "sound", "slide", &[Real, Real, Real, Real], Nothing),
        ("sd_noise", "sound", "noise", &[Real, Real], Nothing),
        ("mu_ask", "music", "ask", &[], Nothing),
        ("mu_allowed", "music", "allowed", &[], Truth),
        ("mu_folder", "music", "folder", &[Text], Nothing),
        ("mu_songs", "music", "songs", &[], Whole), // really a list of whole
        ("mu_title", "music", "title", &[Whole], Text),
        ("mu_artist", "music", "artist", &[Whole], Text),
        ("mu_album", "music", "album", &[Whole], Text),
        ("mu_seconds", "music", "seconds", &[Whole], Real),
        ("mu_cover", "music", "cover", &[Whole], Whole),
        ("mu_ready", "music", "ready", &[Whole], Truth),
        ("mu_file", "music", "file", &[Whole], Text),
        ("mu_added", "music", "added", &[Whole], Whole),
        ("mu_track", "music", "track", &[Whole], Whole),
        ("mu_genre", "music", "genre", &[Whole], Text),
        ("mu_size", "music", "size", &[Whole], Whole),
        ("mu_words", "music", "words", &[Whole], Text),
        ("mu_remove", "music", "remove", &[Whole], Nothing),
        ("mu_remove_all", "music", "remove_all", &[Nothing], Nothing), // really a list of whole
        ("mu_keep", "music", "keep", &[Text, Text], Truth),
        ("mu_copy", "music", "copy", &[Whole, Text], Truth),
        ("mu_play", "music", "play", &[Whole], Nothing),
        ("mu_play_file", "music", "play_file", &[Text], Nothing),
        ("mu_save_wav", "music", "save_wav", &[Text, Text], Whole),
        ("mu_radio", "music", "radio", &[Text], Nothing),
        ("mu_pause", "music", "pause", &[], Nothing),
        ("mu_resume", "music", "resume", &[], Nothing),
        ("mu_seek", "music", "seek", &[Real], Nothing),
        ("mu_position", "music", "position", &[], Real),
        ("mu_length", "music", "length", &[], Real),
        ("mu_playing", "music", "playing", &[], Truth),
        ("mu_volume", "music", "volume", &[Real], Nothing),
        ("mu_repeat", "music", "repeat", &[Truth], Nothing),
        ("mu_background", "music", "background", &[Truth], Nothing),
        ("mu_label", "music", "label", &[Text, Text], Nothing),
        ("mu_picture", "music", "picture", &[Text], Nothing),
        ("tm_ring", "clock", "ring", &[Text, Real], Nothing),
        ("tm_stop", "clock", "forget", &[Text], Nothing),
        ("tm_wait", "clock", "wait", &[Real], Nothing),
        ("tm_ticks", "clock", "ticks", &[], Whole),
        ("di_seed", "dice", "seed", &[Whole], Nothing),
        ("di_place", "dice", "place", &[], Whole),
        ("di_share", "dice", "share", &[], Real),
        ("tm_frozen", "clock", "frozen", &[], Whole),
        ("tm_cause", "clock", "cause", &[], Text),
        ("tm_memory", "clock", "memory", &[], Whole),
        ("pn_turn", "pins", "turn", &[Whole, Truth], Nothing),
        ("pn_read", "pins", "read", &[Whole], Truth),
        ("pn_watch", "pins", "watch", &[Whole], Nothing),
        ("pn_pulse", "pins", "pulse", &[Whole, Truth, Real], Real),
        ("pn_glow", "pins", "glow", &[Whole, Real], Nothing),
        ("pn_tone", "pins", "tone", &[Whole, Real], Nothing),
        ("pn_servo", "pins", "servo", &[Whole, Real], Nothing),
        ("tk_open", "cable", "open", &[], Nothing),
        ("tk_tell", "cable", "tell", &[Text], Nothing),
        ("tk_close", "cable", "close", &[], Nothing),
        ("pn_beside", "pins", "beside", &[], Text),
        ("mo_driver", "motors", "driver", &[Whole, Whole], Whole),
        ("mo_coils", "motors", "coils", &[Whole, Whole, Whole, Whole], Whole),
        ("mo_speed", "motors", "speed", &[Whole, Whole, Whole], Nothing),
        ("mo_plan", "motors", "plan", &[Whole, Whole], Nothing),
        ("mo_go", "motors", "go", &[], Nothing),
        ("mo_move", "motors", "move", &[Whole, Whole], Nothing),
        ("mo_home", "motors", "home", &[Whole, Whole, Truth, Whole], Nothing),
        ("mo_guard", "motors", "guard", &[Whole, Truth], Nothing),
        ("mo_ignore", "motors", "ignore", &[Whole], Nothing),
        ("mo_place", "motors", "place", &[Whole], Whole),
        ("mo_rest", "motors", "rest", &[Whole], Nothing),
        ("li_chain", "lights", "chain", &[Whole, Whole], Whole),
        ("li_color", "lights", "color", &[Whole, Whole, Whole, Whole, Whole], Nothing),
        ("li_wheel", "lights", "wheel", &[Whole, Whole, Real, Real], Nothing),
        ("li_fill", "lights", "fill", &[Whole, Whole, Whole, Whole], Nothing),
        ("li_fade", "lights", "fade", &[Whole, Real], Nothing),
        ("li_dim", "lights", "dim", &[Whole, Real], Nothing),
        ("li_show", "lights", "show", &[Whole], Nothing),
        ("sn_air_heat", "sensors", "air_heat", &[Whole], Real),
        ("sn_air_damp", "sensors", "air_damp", &[Whole], Real),
        ("sn_probe_heat", "sensors", "probe_heat", &[Whole], Real),
        ("sn_distance", "sensors", "distance", &[Whole, Whole], Real),
        ("sn_motion", "sensors", "motion", &[Whole, Whole], Whole), // really a list of real
        ("sn_time", "sensors", "time", &[Whole, Whole, Whole], Text),
        ("sn_set_time", "sensors", "set_time", &[Whole, Whole, Whole, Text], Nothing),
        ("sn_remote", "sensors", "remote", &[Whole], Nothing),
        ("sn_dial", "sensors", "dial", &[Whole, Whole], Nothing),
        ("sn_loud", "sensors", "loud", &[Whole, Whole, Whole], Real),
        ("sn_claps", "sensors", "claps", &[Whole, Whole, Whole], Nothing),
        ("dp_open", "display", "open", &[Whole, Whole], Nothing),
        ("dp_show", "display", "show", &[], Nothing),
        ("dp_clear", "display", "clear", &[], Nothing),
        ("dp_write", "display", "write", &[Text, Whole, Whole, Whole, Truth], Nothing),
        ("dp_text_width", "display", "width", &[Text, Whole], Whole),
        ("dp_dot", "display", "dot", &[Whole, Whole, Truth], Nothing),
        ("dp_line", "display", "line", &[Whole, Whole, Whole, Whole, Truth], Nothing),
        ("dp_box", "display", "box", &[Whole, Whole, Whole, Whole, Truth], Nothing),
        ("dp_bright", "display", "bright", &[Real], Nothing),
        ("dp_turn", "display", "turn", &[Truth], Nothing),
        ("dp_shift", "display", "shift", &[Whole], Nothing),
        ("fl_card", "files", "card", &[Whole, Whole, Whole, Whole], Nothing),
        ("fl_format", "files", "format_card", &[Whole, Whole, Whole, Whole], Nothing),
        ("tl_open", "tools", "open", &[Text, Text, Nothing], Nothing),
        ("tl_say", "tools", "say", &[Text, Text], Nothing),
        ("pn_volts", "pins", "volts", &[Whole], Real),
        ("pn_heat", "pins", "heat", &[], Real),
        ("ph_notify", "phone", "notify", &[Text, Text, Text], Nothing),
        ("ph_remind", "phone", "remind", &[Text, Whole, Text, Text], Nothing),
        ("ph_forget", "phone", "forget", &[Text], Nothing),
        ("ph_work", "phone", "work", &[Text], Nothing),
        ("ph_rest", "phone", "rest", &[], Nothing),
        ("ph_pick", "phone", "pick", &[Text, Text], Nothing),
        ("ph_export", "phone", "export", &[Text, Text], Nothing),
        ("ph_buzz", "phone", "buzz", &[Real], Nothing),
        ("ph_stay_awake", "phone", "stay_awake", &[Truth], Nothing),
        ("ph_keyboard", "phone", "keyboard", &[Truth], Nothing),
        ("ph_copy", "phone", "copy", &[Text], Nothing),
        ("ph_paste", "phone", "paste", &[], Text),
        ("ph_install", "phone", "install", &[Text], Nothing),
        ("ph_preview", "phone", "preview", &[Text], Nothing),
        ("fl_packed", "files", "packed", &[Text], Text),
        ("fl_unpack", "files", "unpack", &[Text, Text], Whole),
        ("fl_full", "files", "full", &[Text], Text),
        // The third is really a list of text.
        ("tl_run", "tools", "run", &[Text, Text, Nothing, Text], Nothing),
        ("tl_stop", "tools", "end", &[Text], Nothing),
        ("tl_board", "tools", "board", &[], Text),
        ("tl_silent", "tools", "silent", &[Text], Whole),
        // The third is really a list of text.
        ("pt_open", "portal", "open", &[Text, Text, Nothing], Nothing),
        ("pt_say", "portal", "say", &[Text, Text], Nothing),
        ("pt_finish", "portal", "finish", &[Text], Nothing),
        ("pt_close", "portal", "close", &[Text], Nothing),
        ("pt_running", "portal", "running", &[Text], Truth),
        ("pt_internet", "portal", "internet", &[Text, Truth], Nothing),
        ("pt_graphics", "portal", "graphics", &[Text, Truth], Nothing),
        ("pt_folder", "portal", "folder", &[Text, Text, Truth], Nothing),
        ("pt_limit", "portal", "limit", &[Text, Whole, Whole], Nothing),
        ("pt_mend", "portal", "mend", &[Text, Whole], Nothing),
        ("pt_wall", "portal", "wall", &[], Text),
        ("pt_setting", "portal", "setting", &[Text, Text, Text], Nothing),
        ("pt_tool", "portal", "tool", &[Text], Text),
        ("pt_offer", "portal", "offer", &[Text], Nothing),
        ("pt_reach", "portal", "reach", &[Text, Text], Nothing),
        ("ph_share", "phone", "share", &[Text], Nothing),
        ("ph_has", "phone", "has", &[Text], Truth),
        // Words and numbers: tables of text to text, and of text to whole.
        ("ph_tell", "phone", "tell", &[Text, Text, Nothing, Nothing], Truth),
        ("ph_old_settings", "phone", "old_settings", &[Text], Nothing), // really a table
        ("ph_last_end", "phone", "last_end", &[], Text),
        ("ph_volume", "phone", "volume", &[], Real),
        ("ph_set_volume", "phone", "set_volume", &[Real], Nothing),
        ("ph_metered", "phone", "metered", &[], Truth),
        ("ph_country", "phone", "country", &[], Text),
        ("ph_dark_signs", "phone", "dark_signs", &[Truth], Nothing),
        ("ph_back_leaves", "phone", "back_leaves", &[Truth], Nothing),
        ("ph_old_secret", "phone", "old_secret", &[Text, Text], Text),
        ("ph_small", "phone", "small", &[Real, Real], Nothing),
        ("pg_open", "page", "open", &[Text], Nothing),
        ("pg_close", "page", "close", &[], Nothing),
        ("pg_cookies", "page", "cookies", &[Text], Text),
        ("pg_forget", "page", "forget", &[], Nothing),
        ("vl_keep", "vault", "keep", &[Text, Text], Truth),
        ("vl_kept", "vault", "kept", &[Text], Text),
        ("vl_drop", "vault", "drop", &[Text], Nothing),
        ("fx_even", "fx", "even", &[Truth], Nothing),
        ("fx_listen", "fx", "listen", &[Truth], Nothing),
        ("fx_levels", "fx", "levels", &[Whole], Nothing), // really a list of real
        ("mu_buttons", "music", "buttons", &[Nothing], Nothing),
        ("wg_show", "widget", "show", &[Whole, Whole, Whole], Nothing),
        ("wg_buttons", "widget", "buttons", &[Nothing], Nothing), // really a list of whole
        ("wg_width", "widget", "width", &[], Real),
        ("wg_height", "widget", "height", &[], Real),
        ("ph_hide", "phone", "hide", &[], Nothing),
        ("ph_close", "phone", "close", &[], Nothing),
        ("ph_open", "phone", "open", &[Text], Nothing),
        ("hb_begin", "harbor", "open", &[Whole, Text], Truth),
        ("hb_close", "harbor", "close", &[], Nothing),
        ("hb_content", "harbor", "content", &[Whole], Text),
        ("hb_header", "harbor", "header", &[Whole, Text], Text),
        ("hb_value", "harbor", "value", &[Whole, Text], Text),
        ("hb_address", "harbor", "address", &[], Text),
        ("hb_safe", "harbor", "safe", &[Text], Text),
        ("hb_answer", "harbor", "answer", &[Whole, Whole, Text, Text], Nothing),
        ("hb_start", "harbor", "begin", &[Whole, Whole, Text], Nothing),
        ("hb_add", "harbor", "more", &[Whole, Text], Nothing),
        ("hb_end", "harbor", "finish", &[Whole], Nothing),
        ("hb_file", "harbor", "file", &[Whole, Text, Text], Truth),
        ("hb_accept", "harbor", "accept", &[Whole, Text], Truth),
        ("hb_call", "harbor", "call", &[Text, Text], Nothing),
        ("hb_tell", "harbor", "tell", &[Text, Text], Truth),
        ("hb_hang_up", "harbor", "hang_up", &[Text], Nothing),
        ("wb_get", "web", "get", &[Text, Text], Nothing),
        // The fourth is really a table of text to text.
        ("wb_ask", "web", "ask", &[Text, Text, Text, Nothing, Text], Nothing),
        // The third is a table, as for web.ask.
        ("wb_upload", "web", "upload", &[Text, Text, Nothing, Text], Nothing),
        ("fl_base64", "files", "read_base64", &[Text], Text),
        ("cd_read", "codes", "read", &[Text], Text),
        ("qr_rows", "codes", "rows", &[Text], Nothing), // really a list of text
        ("fl_save_base64", "files", "save_base64", &[Text, Text], Whole),
        ("fl_size", "files", "size", &[Text], Whole),
        ("fl_allow", "files", "allow", &[Text], Nothing),
        ("fl_room", "files", "room", &[], Whole),
        ("fl_part", "files", "part", &[Text, Whole, Whole], Text),
        ("ln_more", "files", "more", &[Text], Truth),
        ("ln_line", "files", "line", &[Text], Text),
        ("ln_close", "files", "close", &[Text], Nothing),
        ("fl_add_base64", "files", "add_base64", &[Text, Text], Whole),
        ("vl_lock", "vault", "lock", &[Text, Text], Text),
        ("vl_unlock", "vault", "unlock", &[Text, Text], Text),
        ("vl_lock_file", "vault", "lock_file", &[Text, Text, Text], Whole),
        ("vl_unlock_file", "vault", "unlock_file", &[Text, Text, Text], Whole),
        ("vl_new_password", "vault", "new_password", &[Text, Text, Text], Whole),
        ("vl_lock_age", "vault", "lock_age", &[Text, Text, Text], Whole),
        ("vl_lock_twice", "vault", "lock_twice", &[Text, Text, Text, Text], Whole),
        ("vl_unlock_twice", "vault", "unlock_twice", &[Text, Text, Text, Text], Whole),
        ("vl_codes", "vault", "codes", &[Text], Text),
        ("vl_recover", "vault", "recover", &[Text, Text], Text),
        ("vl_new_key", "vault", "key", &[], Text),
        ("vl_hash", "vault", "hash", &[Text], Text),
        ("vl_hash_file", "vault", "hash_file", &[Text], Text),
        ("ps_ask", "photos", "ask", &[], Nothing),
        ("ps_allowed", "photos", "allowed", &[], Truth),
        ("ps_all", "photos", "all", &[], Whole), // really a list of whole
        ("ps_name", "photos", "name", &[Whole], Text),
        ("ps_album", "photos", "album", &[Whole], Text),
        ("ps_time", "photos", "time", &[Whole], Whole),
        ("ps_small", "photos", "small", &[Whole], Whole),
        ("ps_large", "photos", "large", &[Whole], Whole),
        ("fx_bands", "fx", "bands", &[], Whole), // really a list of whole
        ("fx_band", "fx", "band", &[Whole, Real], Nothing),
        ("fx_bass", "fx", "bass", &[Real], Nothing),
        ("fx_wide", "fx", "wide", &[Real], Nothing),
        ("fx_louder", "fx", "louder", &[Real], Nothing),
        ("fx_room", "fx", "room", &[Whole], Nothing),
        ("fx_speed", "fx", "speed", &[Real], Nothing),
        ("fx_pitch", "fx", "pitch", &[Real], Nothing),
        ("fx_balance", "fx", "balance", &[Real], Nothing),
        ("fx_fade", "fx", "fade", &[Real], Nothing),
        ("fx_off", "fx", "off", &[], Nothing),
        ("vd_ask", "videos", "ask", &[], Nothing),
        ("vd_allowed", "videos", "allowed", &[], Truth),
        ("vd_all", "videos", "all", &[], Whole), // really a list of whole
        ("vd_name", "videos", "name", &[Whole], Text),
        ("vd_album", "videos", "album", &[Whole], Text),
        ("vd_time", "videos", "time", &[Whole], Whole),
        ("vd_seconds", "videos", "seconds", &[Whole], Real),
        ("vd_small", "videos", "small", &[Whole], Whole),
        ("vd_keep", "videos", "keep", &[Text, Text], Truth),
        ("vd_watch", "videos", "watch", &[Whole], Nothing),
        ("vd_open", "videos", "open", &[Text], Nothing),
        ("vd_close", "videos", "close", &[], Nothing),
        ("vd_title", "videos", "title", &[Text, Text], Nothing),
        ("vd_colors", "videos", "colors", &[Whole, Whole], Nothing),
        ("vd_neighbors", "videos", "neighbors", &[Truth, Truth], Nothing),
        ("vd_begin_at", "videos", "begin_at", &[Real], Nothing),
        ("vd_place", "videos", "place", &[], Real),
        ("vd_playing", "videos", "playing", &[], Truth),
        ("vd_subtitles", "videos", "subtitles", &[Text], Nothing),
        ("vd_song", "videos", "song", &[Whole], Whole),
        ("vd_picture", "videos", "picture", &[], Whole),
        ("cm_ask", "camera", "ask", &[], Nothing),
        ("cm_allowed", "camera", "allowed", &[], Truth),
        ("cm_open", "camera", "open", &[Truth], Truth),
        ("cm_close", "camera", "close", &[], Nothing),
        ("cm_picture", "camera", "picture", &[], Whole),
        ("cm_snap", "camera", "snap", &[Text], Nothing),
        ("cm_light", "camera", "light", &[Truth], Nothing),
        ("cm_show", "camera", "show", &[Text], Nothing),
        ("cm_wide", "camera", "wide", &[Whole], Nothing),
        ("cm_flip", "camera", "flip", &[Truth], Nothing),
        ("cm_mirror", "camera", "mirror", &[Truth], Nothing),
        ("cm_tune", "camera", "tune", &[Text, Whole], Nothing),
        ("cm_problem", "camera", "problem", &[], Text),
        ("cm_dark", "camera", "dark", &[], Truth),
        ("cm_wire", "camera", "wire", &[Text, Whole], Nothing),
        ("nr_code", "near", "code", &[], Text),
        ("nr_family", "near", "family", &[Text], Nothing),
        ("wf_join", "wifi", "join", &[Text, Text], Nothing),
        ("wf_host", "wifi", "host", &[Text, Text], Nothing),
        ("wf_guests", "wifi", "guests", &[], Whole),
        ("wf_leave", "wifi", "leave", &[], Nothing),
        ("wf_address", "wifi", "address", &[], Text),
        ("wf_strength", "wifi", "strength", &[], Whole),
        ("wf_tries", "wifi", "tries", &[], Whole),
        ("wf_trouble", "wifi", "trouble", &[], Text),
        ("wf_updates", "wifi", "updates", &[Text, Text], Nothing),
        ("wf_update", "wifi", "update", &[Text], Nothing),
        ("nr_host", "near", "host", &[Text, Text], Nothing),
        ("nr_address", "near", "address", &[], Text),
        ("nr_search", "near", "search", &[], Nothing),
        ("nr_join", "near", "join", &[Text, Text, Text], Nothing),
        ("nr_visit", "near", "visit", &[Text, Text, Text], Nothing),
        ("nr_say", "near", "say", &[Text], Nothing),
        ("nr_tell", "near", "tell", &[Text, Text], Nothing),
        ("nr_leave", "near", "leave", &[], Nothing),
        ("nr_show", "near", "show", &[Text, Text], Truth),
        ("nr_update", "near", "update", &[Text, Text], Truth),
        ("nr_picture", "near", "picture", &[Text], Whole),
        ("nr_keep", "near", "keep", &[Text, Text], Truth),
        ("fl_zip", "files", "zip", &[Text, Text], Whole),
        ("fl_unzip", "files", "unzip", &[Text, Text], Whole),
        // The third is a table here too.
        ("wb_fetch", "web", "fetch", &[Text, Text, Nothing, Text], Nothing),
        ("wb_save", "web", "save", &[Text, Text, Text], Nothing),
        ("wb_read", "web", "read", &[Text], Text),
    ]
};

/// A table with texts to look things up by.
fn words(to: Type) -> Type {
    Type::Table(Box::new(Type::Text), Box::new(to))
}

/// What a signal of a dock carries, where 'Nothing' stands for a table of texts.
pub fn carries(signal: usize) -> Vec<Type> {
    let what = DOCK_SIGNALS[signal].2;
    what.iter().map(|t| if *t == Type::Nothing { words(Type::Text) } else { t.clone() }).collect()
}

/// The dock and the name of the action that a function is for.
pub fn action_named(function: &str) -> Option<(&'static str, &'static str)> {
    PHONE.iter().find(|p| p.0 == function).map(|p| (p.1, p.2))
}

/// What one of those functions gives.
pub fn phone_result(function: &str) -> Type {
    match function {
        "fd_new" | "fd_wholes" | "fd_reals" | "fd_bytes" | "fd_as" | "fd_part" => Type::Numbers(Num::Any),
        "fd_list" => Type::List(Box::new(Type::Real)),
        "fd_list_whole" => Type::List(Box::new(Type::Whole)),
        "fd_text" => Type::Text,
        "ph_old_settings" => words(Type::Text),
        "fx_levels" | "sn_motion" => Type::List(Box::new(Type::Real)),
        "qr_rows" | "vl_codes" => Type::List(Box::new(Type::Text)),
        "mu_songs" | "ps_all" | "vd_all" | "fx_bands" | "pc_colors" => Type::List(Box::new(Type::Whole)),
        _ => PHONE.iter().find(|p| p.0 == function).unwrap().4.clone(),
    }
}

/// Those that can fail with a reason of their own, for 'else'.
pub const GIVES_REASON: &[&str] = &["wb_read", "fl_packed", "fl_unpack", "fl_base64", "fl_save_base64", "fl_part", "ln_more", "ln_line", "fl_add_base64", "cd_read", "qr_rows", "fl_zip", "fl_unzip", "vl_lock", "vl_unlock", "vl_lock_file", "vl_unlock_file", "vl_new_password", "vl_lock_age", "vl_lock_twice", "vl_unlock_twice", "vl_codes", "vl_recover", "vl_new_key", "vl_hash_file", "mu_save_wav", "cv_save", "sn_air_heat", "sn_air_damp", "sn_probe_heat", "sn_distance", "sn_motion", "sn_time", "sn_set_time", "sn_loud", "mo_go", "mo_move", "mo_home", "dp_open", "fl_card", "fl_format", "wf_update", "fd_new", "fd_as", "fd_part", "fd_text", "fd_map", "fd_save", "fd_append", "fd_dot", "fd_add", "fd_mul", "fd_add_scaled", "fd_softmax", "fd_times", "fd_times_packed", "fd_pack", "fd_unpack", "fd_matmul", "fd_norm", "fd_angles", "fd_turn", "fd_attend", "fd_pick", "fd_best", "fd_surprise"];

/// Those that look for a file packed into the app.
const NEEDS_FILE: &[&str] = &["cv_load", "cv_font", "cv_open_file", "sd_play", "mu_play_file"];

/// The signals that docks send, and what they carry. canvas.peri has them in
/// the same order.
pub const DOCK_SIGNALS: &[(&str, &str, &[Type])] = &[
    ("canvas", "touched", &[Type::Real, Type::Real]),
    ("canvas", "moved", &[Type::Real, Type::Real]),
    ("canvas", "released", &[Type::Real, Type::Real]),
    ("canvas", "frame", &[Type::Real]),
    ("canvas", "sized", &[Type::Real, Type::Real]),
    ("music", "finished", &[]),
    ("music", "allowed", &[Type::Truth]),
    ("phone", "hidden", &[]),
    ("phone", "shown", &[]),
    ("phone", "back", &[]),
    ("canvas", "pressed", &[Type::Text]),
    ("canvas", "lifted", &[Type::Text]),
    ("canvas", "scrolled", &[Type::Real]),
    ("canvas", "typed", &[Type::Text]),
    ("web", "answered", &[Type::Text, Type::Text]),
    ("web", "failed", &[Type::Text, Type::Text]),
    ("music", "next", &[]),
    ("music", "previous", &[]),
    ("phone", "picked", &[Type::Text, Type::Text]),
    ("phone", "exported", &[Type::Truth]),
    ("clock", "rang", &[Type::Text]),
    ("tools", "done", &[Type::Text, Type::Whole, Type::Text]),
    ("phone", "installed", &[Type::Truth, Type::Text]),
    ("phone", "previewed", &[Type::Truth]),
    ("photos", "allowed", &[Type::Truth]),
    ("near", "found", &[Type::Text, Type::Text]),
    ("near", "joined", &[Type::Text]),
    ("near", "left", &[Type::Text]),
    ("near", "heard", &[Type::Text, Type::Text]),
    ("near", "failed", &[Type::Text]),
    ("music", "tuned", &[Type::Truth, Type::Text]),
    ("music", "on_air", &[Type::Text]),
    ("videos", "allowed", &[Type::Truth]),
    ("videos", "closed", &[]),
    ("camera", "allowed", &[Type::Truth]),
    ("camera", "saw", &[Type::Text]),
    ("camera", "snapped", &[Type::Truth]),
    ("portal", "heard", &[Type::Text, Type::Text]),
    ("portal", "noted", &[Type::Text, Type::Text]),
    ("portal", "mended", &[Type::Text, Type::Whole]),
    ("portal", "ended", &[Type::Text, Type::Whole, Type::Text]),
    ("music", "removed", &[Type::Truth]),
    ("phone", "asked", &[Type::Text, Type::Nothing]),
    ("music", "pressed", &[Type::Text]),
    ("widget", "changed", &[]),
    ("widget", "touched", &[Type::Whole, Type::Whole]),
    ("page", "arrived", &[Type::Text]),
    ("page", "closed", &[]),
    ("music", "plugged", &[Type::Text, Type::Truth]),
    ("videos", "turned", &[Type::Whole]),
    ("tools", "wrote", &[Type::Text, Type::Text]),
    ("pins", "changed", &[Type::Whole, Type::Truth]),
    ("cable", "joined", &[]),
    ("cable", "heard", &[Type::Text]),
    ("cable", "left", &[]),
    ("cable", "said", &[Type::Text]),
    ("cable", "failed", &[Type::Text]),
    ("sensors", "pressed", &[Type::Whole, Type::Truth]),
    ("sensors", "turned", &[Type::Whole, Type::Whole]),
    ("wifi", "joined", &[Type::Text]),
    ("wifi", "left", &[]),
    ("wifi", "failed", &[Type::Text]),
    ("near", "showed", &[Type::Text, Type::Text]),
    ("sensors", "clapped", &[Type::Whole]),
    ("wifi", "opened", &[Type::Text]),
    ("canvas", "hovered", &[Type::Real, Type::Real]),
    // From 66 on, for harbor.peri.
    ("harbor", "asked", &[Type::Whole, Type::Text, Type::Text]),
    ("harbor", "left", &[Type::Whole]),
    ("harbor", "linked", &[Type::Text]),
    ("harbor", "heard", &[Type::Text, Type::Text]),
    ("harbor", "cut", &[Type::Text, Type::Text]),
];

const BUILTINS: &[&str] = &[
    "length", "letters", "split", "join", "is_whole", "is_number", "to_whole", "to_real", "round",
    "sqrt", "abs", "min", "max", "sin", "cos", "has", "keys", "code", "letter", "find", "trim", "starts", "ends", "part", "to_list", "text_of", "sort", "to_json", "schema_of", "lib_byte", "lib_cut", "lib_stop",
];

/// Raw functions: name, type of each value, how many, result.
const RAW: &[(&str, Type, usize, Type)] = &[
    ("raw_load", Type::Whole, 1, Type::Whole),
    ("raw_store", Type::Whole, 2, Type::Nothing),
    // The next ones are only for uno.peri.
    ("raw_two", Type::Whole, 1, Type::Whole),
    ("raw_set_two", Type::Whole, 2, Type::Nothing),
    ("raw_here", Type::Whole, 0, Type::Whole),
    ("raw_steps", Type::Whole, 0, Type::Whole),
    ("raw_quiet", Type::Truth, 1, Type::Nothing),
    ("raw_digits", Type::Whole, 1, Type::Nothing),
    ("raw_drop", Type::Whole, 2, Type::Nothing),
    ("raw_tenfold", Type::Whole, 2, Type::Whole),
    ("raw_beam", Type::Whole, 1, Type::Whole),
    ("raw_hear", Type::Whole, 1, Type::Whole),
    ("raw_slot", Type::Whole, 1, Type::Whole),
    ("raw_until", Type::Whole, 2, Type::Whole),
    ("raw_air", Type::Whole, 1, Type::Whole),
    ("raw_paint", Type::Whole, 2, Type::Nothing),
    ("raw_wipe", Type::Whole, 2, Type::Nothing),
    ("raw_letters", Type::Whole, 1, Type::Whole),
    ("raw_byte", Type::Whole, 1, Type::Whole),
    ("raw_set_byte", Type::Whole, 2, Type::Nothing),
    ("raw_copy", Type::Whole, 3, Type::Nothing),
    ("raw_blend", Type::Whole, 4, Type::Nothing),
    ("raw_quick", Type::Whole, 1, Type::Nothing),
    ("raw_global", Type::Whole, 1, Type::Whole),
    ("raw_and", Type::Whole, 2, Type::Whole),
    ("raw_xor", Type::Whole, 2, Type::Whole),
    // For crews: one of the program's own globals, a sum that no other core can get between, a function by its address, and a new thread.
    ("raw_main", Type::Whole, 1, Type::Whole),
    ("raw_take", Type::Whole, 2, Type::Whole),
    ("raw_ask", Type::Whole, 2, Type::Whole),
    ("raw_worker", Type::Whole, 1, Type::Whole),
    ("entry_cr_work", Type::Whole, 0, Type::Whole),
    // For fields: forge.c, and numbers of four bytes.
    ("raw_forge", Type::Whole, 1, Type::Nothing),
    ("raw_single", Type::Whole, 1, Type::Real),
    ("raw_narrow", Type::Real, 1, Type::Whole),
    ("sys_affinity", Type::Whole, 0, Type::Whole),
    ("sys_futex", Type::Whole, 0, Type::Whole),
    ("sys_fcntl", Type::Whole, 0, Type::Whole),
    ("sys_lseek", Type::Whole, 0, Type::Whole),
    ("raw_shl", Type::Whole, 2, Type::Whole),
    ("raw_shr", Type::Whole, 2, Type::Whole),
    ("raw_bits", Type::Real, 1, Type::Whole),
    ("raw_real", Type::Whole, 1, Type::Real),
    ("raw_trunc", Type::Real, 1, Type::Whole),
    ("raw_addr", Type::Text, 1, Type::Whole),
    ("raw_run", Type::Whole, 3, Type::Nothing),
    ("raw_rest", Type::Whole, 0, Type::Nothing),
    ("raw_syscall", Type::Whole, 7, Type::Whole),
    ("sys_read", Type::Whole, 0, Type::Whole),
    ("sys_write", Type::Whole, 0, Type::Whole),
    ("sys_close", Type::Whole, 0, Type::Whole),
    ("sys_mmap", Type::Whole, 0, Type::Whole),
    ("sys_munmap", Type::Whole, 0, Type::Whole),
    ("sys_exit", Type::Whole, 0, Type::Whole),
    ("sys_ioctl", Type::Whole, 0, Type::Whole),
    ("sys_clock", Type::Whole, 0, Type::Whole),
    ("sys_fstatfs", Type::Whole, 0, Type::Whole),
    ("sys_getdents", Type::Whole, 0, Type::Whole),
    ("sys_openat", Type::Whole, 0, Type::Whole),
    ("sys_faccessat", Type::Whole, 0, Type::Whole),
    ("sys_unlinkat", Type::Whole, 0, Type::Whole),
    ("sys_mkdirat", Type::Whole, 0, Type::Whole),
    ("sys_renameat", Type::Whole, 0, Type::Whole),
    ("sys_clone", Type::Whole, 0, Type::Whole),
    ("sys_sigaction", Type::Whole, 0, Type::Whole),
    ("sys_dup3", Type::Whole, 0, Type::Whole),
    ("sys_execve", Type::Whole, 0, Type::Whole),
    ("sys_wait4", Type::Whole, 0, Type::Whole),
    ("sys_kill", Type::Whole, 0, Type::Whole),
    ("sys_setsid", Type::Whole, 0, Type::Whole),
    ("sys_getuid", Type::Whole, 0, Type::Whole),
    ("sys_stat", Type::Whole, 0, Type::Whole),
    ("sys_prctl", Type::Whole, 0, Type::Whole),
    ("sys_prlimit", Type::Whole, 0, Type::Whole),
    ("sys_symlinkat", Type::Whole, 0, Type::Whole),
    ("sys_readlinkat", Type::Whole, 0, Type::Whole),
    ("sys_getcwd", Type::Whole, 0, Type::Whole),
    ("sys_folder", Type::Whole, 0, Type::Whole),
    ("sys_socket", Type::Whole, 0, Type::Whole),
    ("sys_connect", Type::Whole, 0, Type::Whole),
    ("raw_title", Type::Whole, 0, Type::Whole),
    ("raw_packed", Type::Whole, 0, Type::Whole),
    ("raw_fence", Type::Whole, 0, Type::Whole),
    ("raw_jump", Type::Whole, 2, Type::Whole),
    ("sys_ppoll", Type::Whole, 0, Type::Whole),
    ("sys_pipe", Type::Whole, 0, Type::Whole),
    ("sys_chdir", Type::Whole, 0, Type::Whole),
    ("sys_mprotect", Type::Whole, 0, Type::Whole),
    ("sys_mremap", Type::Whole, 0, Type::Whole),
    ("sys_random", Type::Whole, 0, Type::Whole),
    ("sys_bind", Type::Whole, 0, Type::Whole),
    ("sys_listen", Type::Whole, 0, Type::Whole),
    ("sys_accept", Type::Whole, 0, Type::Whole),
    ("sys_getsockname", Type::Whole, 0, Type::Whole),
    ("sys_sendto", Type::Whole, 0, Type::Whole),
    ("sys_recvfrom", Type::Whole, 0, Type::Whole),
    ("sys_setsockopt", Type::Whole, 0, Type::Whole),
    ("sys_fchmodat", Type::Whole, 0, Type::Whole),
    ("sys_sigmask", Type::Whole, 0, Type::Whole),
    ("sys_sigstack", Type::Whole, 0, Type::Whole),
    ("raw_four", Type::Whole, 1, Type::Whole),
    ("raw_set_four", Type::Whole, 2, Type::Nothing),
    ("raw_font", Type::Whole, 0, Type::Whole),
    ("raw_bold", Type::Whole, 0, Type::Whole),
    // Addresses that Android can call, for functions in android.peri.
    ("entry_program", Type::Whole, 0, Type::Whole),
    ("entry_ui_destroy", Type::Whole, 0, Type::Whole),
    ("entry_ui_window", Type::Whole, 0, Type::Whole),
    ("entry_ui_redraw", Type::Whole, 0, Type::Whole),
    ("entry_ui_no_window", Type::Whole, 0, Type::Whole),
    ("entry_ui_queue", Type::Whole, 0, Type::Whole),
    ("entry_ui_no_queue", Type::Whole, 0, Type::Whole),
    ("entry_ui_space", Type::Whole, 0, Type::Whole),
    ("entry_ui_output", Type::Whole, 0, Type::Whole),
    ("entry_ui_input", Type::Whole, 0, Type::Whole),
    ("entry_ui_start", Type::Whole, 0, Type::Whole),
    ("entry_ui_stop", Type::Whole, 0, Type::Whole),
    ("entry_ui_pause", Type::Whole, 0, Type::Whole),
    ("entry_ui_tell", Type::Whole, 0, Type::Whole),
    ("entry_wk_main", Type::Whole, 0, Type::Whole),
    ("entry_wk_art", Type::Whole, 0, Type::Whole),
    ("entry_wk_song", Type::Whole, 0, Type::Whole),
    ("entry_wk_free", Type::Whole, 0, Type::Whole),
    ("entry_ui_beat", Type::Whole, 0, Type::Whole),
    ("entry_ui_resume", Type::Whole, 0, Type::Whole),
];

/// Functions in the system that windows.peri and android.peri use: 'win_' or
/// 'ndk_' and the name, or 'ndkf_' if the result is a real of 4 bytes. The
/// first value of 'raw_call' is the address of the function to call.
const SYSTEM: &[&str] = &[
    "raw_call", "ndk_AAssetManager_open", "ndk_AAssetManager_fromJava", "ndk_AAsset_close", "ndk_AAsset_getBuffer",
    "ndk_AAsset_getLength", "ndk_AKeyEvent_getMetaState", "ndk_AKeyEvent_getAction", "ndk_AKeyEvent_getKeyCode",
    "ndk_ANativeActivity_finish", "ndk_ANativeActivity_setWindowFlags",
    "ndk_AConfiguration_new", "ndk_AConfiguration_delete", "ndk_AConfiguration_fromAssetManager",
    "ndk_AConfiguration_getDensity", "ndk_AConfiguration_getScreenWidthDp",
    "ndk_AConfiguration_getScreenHeightDp", "ndk_AInputEvent_getType", "ndk_AInputQueue_attachLooper",
    "ndk_AInputQueue_detachLooper", "ndk_AInputQueue_finishEvent", "ndk_AInputQueue_getEvent",
    "ndk_AInputQueue_preDispatchEvent", "ndk_ALooper_addFd", "ndk_ALooper_forThread",
    "ndk_AMotionEvent_getAction", "ndkf_AMotionEvent_getX", "ndkf_AMotionEvent_getY",
    "ndk_ANativeWindow_lock", "ndk_ANativeWindow_setBuffersGeometry",
    "ndk_ANativeWindow_unlockAndPost", "ndk_pthread_create", "ndk_dlopen", "ndk_dlsym", "ndk_dlerror",
    "win_SystemFunction036", "win_WSAStartup", "win_WSAGetLastError", "win_socket", "win_bind", "win_listen", "win_accept",
    "win_connect", "win_send", "win_recv", "win_sendto", "win_recvfrom", "win_setsockopt", "win_ioctlsocket",
    "win_closesocket", "win_getsockname", "win_getpeername",
    "win_CreateJobObjectW", "win_SetInformationJobObject", "win_AssignProcessToJobObject", "win_TerminateJobObject",
    "win_ResumeThread", "win_GetProcessTimes", "win_GetFileAttributesExW", "win_GetDiskFreeSpaceExW", "win_SHFileOperationW", "win_GetEnvironmentStringsW", "win_GetFullPathNameW", "win_SearchPathW", "win_SetNamedPipeHandleState",
    "win_CreatePipe", "win_SetHandleInformation", "win_GetExitCodeProcess", "win_WaitForSingleObject", "win_TerminateProcess", "win_CreateProcessW", "win_PeekNamedPipe",
    "win_GetSystemDirectoryW", "win_ShellExecuteW", "win_Shell_NotifyIconW", "win_GetOpenFileNameW", "win_GetSaveFileNameW", "win_TranslateMessage",
    "win_CreateDirectoryW", "win_MoveFileExW", "win_FileTimeToLocalFileTime",
    "win_CreateFileMappingW", "win_MapViewOfFile", "win_UnmapViewOfFile", "win_CreateThread", "win_CreateSemaphoreW", "win_ReleaseSemaphore", "win_GetActiveProcessorCount", "win_CloseHandle", "win_CreateFileW", "win_DeleteFileW", "win_RemoveDirectoryW", "win_ExitProcess", "win_FindClose",
    "win_FindFirstFileW", "win_FindNextFileW", "win_GetConsoleMode", "win_GetFileAttributesW",
    "win_GetLastError", "win_GetStdHandle", "win_GetSystemTimeAsFileTime", "win_ReadConsoleW",
    "win_ReadFile", "win_VirtualAlloc", "win_VirtualFree", "win_WriteConsoleW", "win_WriteFile",
    "win_AdjustWindowRectEx", "win_CreateWindowExW", "win_DispatchMessageW",
    "win_GetClientRect", "win_GetDC", "win_GetDeviceCaps",
    "win_GetModuleHandleW", "win_GetProcAddress", "win_GetStockObject",
    "win_IsIconic", "win_IsWindow", "win_LoadCursorW", "win_LoadIconW",
    "win_MsgWaitForMultipleObjects", "win_PeekMessageW", "win_QueryPerformanceCounter",
    "win_QueryPerformanceFrequency", "win_RegisterClassExW", "win_ReleaseCapture",
    "win_ReleaseDC", "win_SetCapture", "win_SetDIBitsToDevice",
    "win_SetProcessDPIAware", "win_SetWindowPos", "win_Sleep",
    "win_timeBeginPeriod", "win_waveOutClose", "win_waveOutOpen",
    "win_waveOutPrepareHeader", "win_waveOutReset", "win_waveOutUnprepareHeader",
    "win_waveOutWrite", "win_OpenClipboard", "win_CloseClipboard", "win_EmptyClipboard", "win_SetClipboardData", "win_GetClipboardData",
    "win_GlobalAlloc", "win_GlobalLock", "win_GlobalUnlock", "win_SetFilePointerEx", "win_SHGetFolderPathW",
];

/// The 'on' that a body with pledges has besides its own.
const LAUNCHED: &str = "(launched)";

/// Marks an error caused only by an earlier one, which isn't worth reporting.
const ECHO: &str = "echo";

/// Check the compiler's own support code, which may use the raw functions.
pub fn check_runtime(items: &[Item]) -> Result<Program, Vec<Error>> {
    let mut c = Checker { raw: true, ..Checker::default() };
    c.declare(items).map_err(|e| vec![*e])?;
    c.program(items)
}

/// Check a program, and have it say which line each step is from.
pub fn check_lines(items: &[Item]) -> Result<Program, Vec<Error>> {
    let mut c = Checker { lines: true, ..Checker::default() };
    c.declare(items).map_err(|e| vec![*e])?;
    c.program(items)
}

/// Check a program. Mistakes are gathered so they can all be shown at once.
pub fn check(items: &[Item]) -> Result<Program, Vec<Error>> {
    let mut c = Checker::default();
    if let Err(e) = c.declare(items) {
        c.report(e);
        return Err(c.problems.into_inner());
    }
    c.program(items)
}

struct FnSig {
    params: Vec<Type>,
    ret: Type,
    /// Whether it has a 'fail' in it.
    fails: bool,
}

struct BodySig {
    name: String,
    fields: Vec<(String, Type)>,
    emits: Vec<(String, Vec<Type>)>,
    handlers: Vec<(String, Vec<Type>)>,
}

#[derive(Clone, PartialEq)]
enum Where {
    Start,
    Fn,
    Mission,
    Handler(usize),
}

#[derive(Clone)]
struct Var {
    slot: usize,
    ty: Type,
    fixed: bool,
}

struct Ctx {
    place: Where,
    ret: Type,
    scopes: Vec<HashMap<String, Var>>,
    slots: Vec<(String, Type)>,
    loops: u32,
    /// Names whose creation failed.
    broken: HashSet<String>,
    /// Steps that must come before the one being checked.
    before: Code,
    /// The function or 'on' this is.
    name: String,
    /// Whether a crew may begin here: only as the whole value of a step of its own.
    crew: bool,
    /// Whether this is a test, which may look inside bodies and pretend things.
    test: bool,
}

#[derive(Default)]
struct Checker {
    docks: Vec<String>,
    kinds: HashMap<String, Type>,
    shapes: Vec<core::Shape>,
    fn_ids: HashMap<String, usize>,
    fns: Vec<FnSig>,
    bodies: Vec<BodySig>,
    problems: RefCell<Vec<Error>>,
    raw: bool,
    lines: bool,
    /// Names for the whole program, and what they stand for.
    names: HashMap<String, (Ex, Type)>,
    /// Whether something needs the program to be compiled.
    native: Cell<bool>,
    uses: RefCell<std::collections::BTreeSet<&'static str>>,
    /// The functions that crews work on, and where.
    crews: RefCell<Vec<(usize, Pos)>>,
}

/// What a function or one that it calls does besides calculating, if anything.
fn busy(fns: &[Routine], f: usize, shapes: &[core::Shape]) -> Option<&'static str> {
    fn body(t: &Type, shapes: &[core::Shape], seen: &mut Vec<usize>) -> bool {
        match t {
            Type::Body(_) => true,
            Type::List(t) => body(t, shapes, seen),
            Type::Table(k, v) => body(k, shapes, seen) || body(v, shapes, seen),
            Type::Shape(n) if !seen.contains(n) => {
                seen.push(*n);
                shapes[*n].fields.iter().any(|f| body(&f.1, shapes, seen))
            }
            _ => false,
        }
    }
    fn look(e: &Ex, todo: &mut Vec<usize>, found: &mut Option<&'static str>) {
        match e {
            // Fields and the forge only calculate, too.
            Ex::Dock(Dock::Phone(name, _), ..) if name.starts_with("fd_") && !["fd_map", "fd_save", "fd_append"].contains(name) => {}
            Ex::Dock(..) => *found = Some("a dock"),
            Ex::Launch(..) | Ex::SelfBody => *found = Some("a body"),
            Ex::Call(f, ..) => todo.push(*f),
            _ => {}
        }
        e.parts(&mut |x| look(x, todo, found));
    }
    let (mut todo, mut done, mut found) = (vec![f], vec![], None);
    while let Some(f) = todo.pop() {
        if done.contains(&f) {
            continue;
        }
        done.push(f);
        if fns[f].slots.iter().any(|s| body(&s.1, shapes, &mut vec![])) || body(&fns[f].ret, shapes, &mut vec![]) {
            return Some("a body");
        }
        let mut code = fns[f].code.clone();
        if crate::inline::any_step(&code, &|s| matches!(s, St::Orbit(..) | St::Send(..) | St::Emit(..) | St::Link(..) | St::LinkDock(..))) {
            return Some("bodies or signals");
        }
        crate::inline::each_value(&mut code, &mut |e| look(e, &mut todo, &mut found));
        if found.is_some() {
            return found;
        }
    }
    None
}

/// One of these names that is nearly the same.
pub fn closest_name<'a>(name: &str, all: &[&'a str]) -> Option<&'a str> {
    let hint = closest(name, all.iter().copied())?;
    all.iter().copied().find(|n| hint == format!("did you mean '{n}'?"))
}

/// The docks, and what each has.
pub fn dock_names() -> impl Iterator<Item = (&'static str, &'static str)> {
    DOCKS.iter().copied()
}

fn plain(t: &Type) -> String {
    match t {
        Type::Whole => "whole".into(),
        Type::Real => "real".into(),
        Type::Text => "text".into(),
        Type::Truth => "truth".into(),
        Type::List(i) => format!("list of {}", plain(i)),
        Type::Table(k, v) => format!("table of {} to {}", plain(k), plain(v)),
        Type::Numbers(n) => format!("field of {}", n.name()),
        _ => "nothing".into(),
    }
}

/// What an action like "files.read" gives.
pub fn gives_named(name: &str) -> Option<String> {
    let (dock, action) = name.split_once('.')?;
    if let Some(p) = PHONE.iter().find(|p| p.1 == dock && p.2 == action) {
        return Some(plain(&phone_result(p.0)));
    }
    if dock == "files" {
        let f = FILES.iter().find(|f| f.0 == action)?;
        return Some(if action == "list" { "list of text".into() } else { plain(&f.3) });
    }
    match name {
        "clock.now" | "clock.local" | "dice.roll" => Some("whole".into()),
        "keyboard.ask" => Some("text".into()),
        "screen.show" | "screen.write" => Some("nothing".into()),
        _ => None,
    }
}

/// Whether 'else' works after it.
pub fn can_fail_named(name: &str) -> bool {
    let Some((dock, action)) = name.split_once('.') else {
        return ["to_whole", "to_real", "text_of", "read_json", "json_at", "json_text", "json_number", "json_whole", "json_truth", "json_list", "read_time", "log", "exp", "raise"].contains(&name);
    };
    if let Some(p) = PHONE.iter().find(|p| p.1 == dock && p.2 == action) {
        return GIVES_REASON.contains(&p.0) || NEEDS_FILE.contains(&p.0);
    }
    name == "keyboard.ask" || dock == "files" && action != "exists"
}

/// The closest known name, for "did you mean" hints.
fn closest<'a>(name: &str, all: impl Iterator<Item = &'a str>) -> Option<String> {
    let distance = |a: &str, b: &str| {
        let b: Vec<char> = b.chars().collect();
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, ca) in a.chars().enumerate() {
            let mut last = row[0];
            row[0] = i + 1;
            for (j, cb) in b.iter().enumerate() {
                let next = (last + (ca != *cb) as usize).min(row[j] + 1).min(row[j + 1] + 1);
                last = row[j + 1];
                row[j + 1] = next;
            }
        }
        row[b.len()]
    };
    let limit = (name.chars().count() + 2) / 3;
    all.map(|n| (distance(name, n), n))
        .filter(|(d, _)| *d <= limit)
        .min()
        .map(|(_, n)| format!("did you mean '{n}'?"))
}

fn with_hint<T>(what: &'static str, pos: Pos, message: String, hint: Option<String>) -> Res<T> {
    kind(
        what,
        match hint {
            Some(h) => err_hint(pos, message, h),
            None => err(pos, message),
        },
    )
}

/// True when every way through the code reaches a 'return'.
fn fails(block: &Block) -> bool {
    block.iter().any(|s| match &s.kind {
        StmtKind::Fail(_) => true,
        StmtKind::If(arms, last) => arms.iter().any(|a| fails(&a.1)) || last.as_ref().is_some_and(fails),
        StmtKind::Rescue(_, _, b)
        | StmtKind::While(_, b)
        | StmtKind::Orbit(b)
        | StmtKind::ForRange(_, _, _, b)
        | StmtKind::ForEach(_, _, b) => fails(b),
        _ => false,
    })
}

/// Put these steps wherever some code ends.
fn guard(code: &mut Code, checks: &Code) {
    fn before_returns(code: &mut Code, checks: &Code) {
        for mut s in std::mem::take(code) {
            match &mut s {
                St::Return(_) => code.extend(checks.iter().cloned()),
                St::Orbit(_, _, b) | St::Rescue(_, _, _, b) | St::While(_, b) | St::ForRange(_, _, _, b) | St::ForEach(_, _, b) => before_returns(b, checks),
                St::If(arms, last) => {
                    arms.iter_mut().for_each(|a| before_returns(&mut a.1, checks));
                    before_returns(last, checks);
                }
                _ => {}
            }
            code.push(s);
        }
    }
    before_returns(code, checks);
    if !always_leaves(code) {
        code.extend(checks.iter().cloned());
    }
}

/// Whether the steps after this never run.
fn always_leaves(code: &Code) -> bool {
    code.iter().any(|s| match s {
        St::Return(_) | St::Fail(..) | St::Stop | St::Skip => true,
        St::Orbit(_, _, code) => always_leaves(code),
        St::If(arms, last) => arms.iter().all(|a| always_leaves(&a.1)) && always_leaves(last),
        _ => false,
    })
}

/// Whether a loop with these steps can be left with 'stop'.
fn stops(code: &Code) -> bool {
    code.iter().any(|s| match s {
        St::Stop => true,
        St::Orbit(_, _, code) | St::Rescue(_, _, _, code) => stops(code),
        St::If(arms, last) => arms.iter().any(|a| stops(&a.1)) || stops(last),
        _ => false,
    })
}

fn always_returns(code: &Code) -> bool {
    code.iter().any(|s| match s {
        St::Return(_) | St::Fail(..) => true,
        St::While(Ex::Truth(true), code) => !stops(code),
        St::Orbit(_, _, code) => always_returns(code),
        St::If(arms, last) => arms.iter().all(|a| always_returns(&a.1)) && always_returns(last),
        _ => false,
    })
}

impl Checker {
    fn report(&self, e: Box<Error>) {
        if e.kind != ECHO {
            self.problems.borrow_mut().push(*e.or_kind("rule"));
        }
    }

    fn show(&self, t: &Type) -> String {
        match t {
            Type::Whole => "whole".into(),
            Type::Real => "real".into(),
            Type::Text => "text".into(),
            Type::Truth => "truth".into(),
            Type::Nothing => "nothing".into(),
            Type::List(i) => format!("list of {}", self.show(i)),
            Type::Table(k, v) => format!("table of {} to {}", self.show(k), self.show(v)),
            Type::Shape(i) => self.shapes[*i].name.clone(),
            Type::Body(i) => self.bodies[*i].name.clone(),
            Type::Numbers(n) => format!("field of {}", n.name()),
        }
    }

    fn num(&self, name: &str, pos: Pos) -> Res<Num> {
        match NUMS.iter().find(|n| n.0 == name) {
            Some(n) => Ok(n.1),
            None => err_hint(pos, format!("a field can't be made of '{name}'"), "it can have f32, f16, bf16, i8, u8, u16 or i32"),
        }
    }

    /// Something that fields.peri does.
    /// The JSON schema of a type, or nothing if JSON can't hold it.
    fn schema(&self, t: &Type, open: &mut Vec<usize>) -> Option<String> {
        Some(match t {
            Type::Whole => r#"{"type": "integer"}"#.into(),
            Type::Real => r#"{"type": "number"}"#.into(),
            Type::Text => r#"{"type": "string"}"#.into(),
            Type::Truth => r#"{"type": "boolean"}"#.into(),
            Type::List(i) => format!(r#"{{"type": "array", "items": {}}}"#, self.schema(i, open)?),
            Type::Table(k, v) if **k == Type::Text => format!(r#"{{"type": "object", "additionalProperties": {}}}"#, self.schema(v, open)?),
            Type::Shape(n) if !open.contains(n) => {
                open.push(*n);
                let (mut parts, mut names) = (vec![], vec![]);
                for (name, t) in &self.shapes[*n].fields {
                    parts.push(format!("\"{name}\": {}", self.schema(t, open)?));
                    names.push(format!("\"{name}\""));
                }
                open.pop();
                format!(r#"{{"type": "object", "properties": {{{}}}, "required": [{}], "additionalProperties": false}}"#, parts.join(", "), names.join(", "))
            }
            _ => return None,
        })
    }

    fn numbers(&self, function: &'static str, args: Vec<Ex>, pos: Pos) -> Ex {
        self.native.set(true);
        self.uses.borrow_mut().insert(function);
        Ex::Dock(Dock::Phone(function, false), args, pos)
    }

    fn key_type(&self, t: Type, pos: Pos) -> Res<Type> {
        if matches!(t, Type::Whole | Type::Text) {
            return Ok(t);
        }
        let message = format!("a table's keys must be text or whole, but this is {}", self.show(&t));
        kind("type", err(pos, message))
    }

    fn resolve(&self, t: &TypeName) -> Res<Type> {
        match &t.kind {
            TypeKind::List(inner) => Ok(Type::List(Box::new(self.resolve(inner)?))),
            TypeKind::Table(key, value) => {
                let k = self.key_type(self.resolve(key)?, key.pos)?;
                Ok(Type::Table(Box::new(k), Box::new(self.resolve(value)?)))
            }
            TypeKind::Numbers(n) => Ok(Type::Numbers(self.num(n, t.pos)?)),
            TypeKind::Named(n) => match n.as_str() {
                "whole" => Ok(Type::Whole),
                "real" => Ok(Type::Real),
                "text" => Ok(Type::Text),
                "truth" => Ok(Type::Truth),
                _ => match self.kinds.get(n) {
                    Some(t) => Ok(t.clone()),
                    None => {
                        let hint = match n.as_str() {
                            "int" | "long" | "integer" | "Int" | "Integer" => Some("whole numbers are 'whole'".into()),
                            "float" | "double" | "Double" | "Float" => Some("decimal numbers are 'real'".into()),
                            "string" | "String" | "str" => Some("text values are 'text'".into()),
                            "bool" | "boolean" => Some("true/false values are 'truth'".into()),
                            _ => closest(
                                n,
                                self.kinds.keys().map(|s| s.as_str()).chain(["whole", "real", "text", "truth"]),
                            ),
                        };
                        with_hint("name", t.pos, format!("there is no type called '{n}'"), hint)
                    }
                },
            },
        }
    }

    fn resolve_params(&self, ps: &[Param]) -> Res<Vec<Type>> {
        for (i, p) in ps.iter().enumerate() {
            if ps[..i].iter().any(|q| q.name == p.name) {
                return err(p.pos, format!("'{}' is listed twice", p.name));
            }
        }
        ps.iter().map(|p| self.resolve(&p.ty)).collect()
    }

    /// Learn every name first, so things can be used before they are written.
    fn declare(&mut self, items: &[Item]) -> Res<()> {
        for item in items {
            match &item.kind {
                ItemKind::Dock(names) => {
                    for (n, pos) in names {
                        if !DOCKS.iter().any(|d| d.0 == n) {
                            let known: Vec<&str> = DOCKS.iter().map(|d| d.0).collect();
                            return err_hint(
                                *pos,
                                format!("there is no dock called '{n}' yet"),
                                format!("this version has: {}", known.join(", ")),
                            );
                        }
                        if self.docks.contains(n) {
                            return err(*pos, format!("dock '{n}' is listed twice"));
                        }
                        self.docks.push(n.clone());
                    }
                }
                ItemKind::Shape(n, _) | ItemKind::Body(n, _) => {
                    let ty = if matches!(item.kind, ItemKind::Shape(..)) {
                        self.shapes.push(core::Shape { name: n.clone(), fields: vec![], secret: n == "Secret" && crate::error::built_in(item.pos) });
                        Type::Shape(self.shapes.len() - 1)
                    } else {
                        self.bodies.push(BodySig { name: n.clone(), fields: vec![], emits: vec![], handlers: vec![] });
                        Type::Body(self.bodies.len() - 1)
                    };
                    if self.kinds.insert(n.clone(), ty).is_some() {
                        return err(item.pos, format!("'{n}' is already defined"));
                    }
                }
                ItemKind::Fn(n, ..) => {
                    if BUILTINS.contains(&n.as_str()) {
                        return err_hint(item.pos, format!("'{n}' is already built in"), "pick a different name");
                    }
                    if self.fn_ids.insert(n.clone(), self.fn_ids.len()).is_some() {
                        return err(item.pos, format!("function '{n}' is already defined"));
                    }
                }
                _ => {}
            }
        }
        for item in items {
            let ItemKind::Name(n, e) = &item.kind else { continue };
            if self.docks.contains(n) {
                return err_hint(item.pos, format!("'{n}' is already a dock"), "pick a different name");
            }
            let mut ctx = self.ctx(Where::Start, Type::Nothing);
            let value = self.value(&mut ctx, e)?;
            if self.names.insert(n.clone(), value).is_some() {
                return err(item.pos, format!("'{n}' is already defined"));
            }
        }
        if let Some(item) = items.iter().find(|i| matches!(i.kind, ItemKind::Dock(_))) {
            if ["canvas", "keyboard"].iter().all(|d| self.docks.iter().any(|x| x == d)) {
                return err_hint(
                    item.pos,
                    "the canvas and keyboard docks can't be used together yet",
                    "leave one of them out",
                );
            }
        }
        let (mut shape, mut body) = (0, 0);
        for item in items {
            match &item.kind {
                ItemKind::Shape(_, ms) => {
                    let mut fields: Vec<(String, Type)> = vec![];
                    for m in ms {
                        if let MemberKind::Typed(p) = &m.kind {
                            if fields.iter().any(|f| f.0 == p.name) {
                                return err(m.pos, format!("'{}' is listed twice", p.name));
                            }
                            fields.push((p.name.clone(), self.resolve(&p.ty)?));
                        }
                    }
                    self.shapes[shape].fields = fields;
                    shape += 1;
                }
                ItemKind::Fn(_, ps, ret, block) => {
                    let ret = ret.as_ref().map(|r| self.resolve(r)).transpose()?.unwrap_or(Type::Nothing);
                    let params = self.resolve_params(ps)?;
                    self.fns.push(FnSig { params, ret, fails: fails(block) });
                }
                ItemKind::Body(_, ms) => {
                    for m in ms {
                        match &m.kind {
                            MemberKind::Emits(n, ps) => {
                                let ps = self.resolve_params(ps)?;
                                if self.bodies[body].emits.iter().any(|e| &e.0 == n) {
                                    return err(m.pos, format!("signal '{n}' is listed twice"));
                                }
                                self.bodies[body].emits.push((n.clone(), ps));
                            }
                            MemberKind::On(n, ps, _) => {
                                let ps = self.resolve_params(ps)?;
                                if self.bodies[body].handlers.iter().any(|h| &h.0 == n) {
                                    return err(m.pos, format!("'on {n}' is listed twice"));
                                }
                                self.bodies[body].handlers.push((n.clone(), ps));
                            }
                            _ => {}
                        }
                    }
                    if ms.iter().any(|m| matches!(m.kind, MemberKind::Pledge(_))) {
                        // Looks at the pledges once a body is there. No program can send it anything by this name.
                        self.bodies[body].handlers.push((LAUNCHED.into(), vec![]));
                    }
                    body += 1;
                }
                _ => {}
            }
        }
        // A shape that contains itself could never be finished.
        for i in 0..self.shapes.len() {
            let mut todo = vec![i];
            let mut seen = vec![];
            while let Some(s) = todo.pop() {
                for (_, t) in &self.shapes[s].fields {
                    if let Type::Shape(n) = t {
                        if *n == i {
                            let name = &self.shapes[i].name;
                            let pos = items
                                .iter()
                                .find(|it| matches!(&it.kind, ItemKind::Shape(x, _) if x == name))
                                .map(|it| it.pos)
                                .unwrap_or_default();
                            return err_hint(
                                pos,
                                format!("shape '{name}' contains itself, so it could never end"),
                                format!("use a list instead: list of {name}"),
                            );
                        }
                        if !seen.contains(n) {
                            seen.push(*n);
                            todo.push(*n);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn ctx(&self, place: Where, ret: Type) -> Ctx {
        Ctx { name: String::new(), place, ret, scopes: vec![HashMap::new()], slots: vec![], before: vec![], crew: false, test: false, loops: 0, broken: HashSet::new() }
    }

    fn program(mut self, items: &[Item]) -> Result<Program, Vec<Error>> {
        // Field types come from their starting values, so work those out first.
        let mut starts: Vec<Vec<Ex>> = vec![];
        for item in items {
            let ItemKind::Body(_, ms) = &item.kind else { continue };
            let id = starts.len();
            let mut list = vec![];
            for m in ms {
                if let MemberKind::Field(n, e) = &m.kind {
                    if self.names.contains_key(n) {
                        self.report(self.taken(m.pos, n));
                        continue;
                    }
                    if self.bodies[id].fields.iter().any(|f| &f.0 == n) {
                        self.report(err::<()>(m.pos, format!("field '{n}' is listed twice")).unwrap_err());
                        continue;
                    }
                    let mut ctx = self.ctx(Where::Start, Type::Nothing);
                    match self.value(&mut ctx, e) {
                        Ok((x, t)) => {
                            self.bodies[id].fields.push((n.clone(), t));
                            list.push(x);
                        }
                        Err(e) => self.report(e),
                    }
                }
            }
            starts.push(list);
        }
        // Without every field's type, checking further would only mislead.
        if !self.problems.borrow().is_empty() {
            return Err(self.problems.into_inner());
        }

        let mut fns = vec![];
        let mut bodies: Vec<core::Body> = vec![];
        let mut mission = None;
        let mut tests = vec![];
        let mut starts = starts.into_iter();
        for item in items {
            match &item.kind {
                ItemKind::Fn(name, ps, _, block) => {
                    let sig = &self.fns[fns.len()];
                    let (types, ret) = (sig.params.clone(), sig.ret.clone());
                    let before = self.problems.borrow().len();
                    let r = self.routine(name, Where::Fn, ps, types, ret.clone(), block);
                    let clean = self.problems.borrow().len() == before;
                    if clean && ret != Type::Nothing && !always_returns(&r.code) {
                        let e = err_hint::<()>(
                            item.pos,
                            format!("'{name}' promises a {} but can finish without returning one", self.show(&ret)),
                            "make sure every path ends with 'return'",
                        );
                        self.report(e.unwrap_err());
                    }
                    fns.push(r);
                }
                ItemKind::Body(name, ms) => {
                    let id = bodies.len();
                    let sig = &self.bodies[id];
                    let fields = sig
                        .fields
                        .iter()
                        .zip(starts.next().unwrap())
                        .map(|((n, t), start)| core::Field { name: n.clone(), ty: t.clone(), start })
                        .collect();
                    let emits = sig
                        .emits
                        .iter()
                        .map(|(n, ps)| Signal { name: n.clone(), params: ps.clone() })
                        .collect();
                    let mut handlers = vec![];
                    for m in ms {
                        if let MemberKind::On(n, ps, block) = &m.kind {
                            let types = self.bodies[id].handlers[handlers.len()].1.clone();
                            handlers.push(self.routine(n, Where::Handler(id), ps, types, Type::Nothing, block));
                        }
                    }
                    let pledges: Vec<&Expr> = ms.iter().filter_map(|m| if let MemberKind::Pledge(e) = &m.kind { Some(e) } else { None }).collect();
                    if !pledges.is_empty() {
                        for h in &mut handlers {
                            let who = format!("'on {}' of {name} broke", h.name);
                            guard(&mut h.code, &self.body_pledges(id, &pledges, &who, "the pledge"));
                        }
                        let code = self.body_pledges(id, &pledges, &format!("this {name} was launched in a way that breaks"), "its pledge");
                        handlers.push(Routine { name: LAUNCHED.into(), params: vec![], ret: Type::Nothing, slots: vec![], code });
                    }
                    bodies.push(core::Body { name: name.clone(), fields, emits, handlers });
                }
                ItemKind::Test(t) => match self.test(t, item.pos) {
                    Ok(t) => tests.push(t),
                    Err(e) => self.report(e),
                },
                ItemKind::Mission(block) => {
                    if mission.is_some() {
                        let e = err::<()>(item.pos, "a program has exactly one mission, and this is the second");
                        self.report(e.unwrap_err());
                    }
                    mission = Some(self.routine("mission", Where::Mission, &[], vec![], Type::Nothing, block));
                }
                _ => {}
            }
        }
        let Some(mission) = mission else {
            let e = err_hint::<()>(
                Pos { line: 1, col: 1, file: 0 },
                "this program has no mission, so there is nowhere to start",
                "add 'mission { ... }'",
            );
            self.report(e.unwrap_err());
            return Err(self.problems.into_inner());
        };
        let mut problems = self.problems.into_inner();
        if !problems.is_empty() {
            problems.sort_by_key(|e| (e.pos.file, e.pos.line, e.pos.col));
            return Err(problems);
        }
        for (f, pos) in self.crews.into_inner() {
            if let Some(what) = busy(&fns, f, &self.shapes) {
                let e = err_hint::<()>(
                    pos,
                    format!("a crew can't work on '{}', because it uses {what}", fns[f].name),
                    "a crew only calculates. Do the rest before or after it, and hand over what it needs as values",
                );
                return Err(vec![*e.unwrap_err()]);
            }
        }
        let phone: Vec<&str> = ["canvas", "sound", "music", "phone", "web", "tools", "portal", "photos", "near", "fx", "videos", "camera", "widget", "page", "cable", "harbor"]
            .into_iter()
            .filter(|p| self.docks.iter().any(|d| d == p))
            .collect();
        let uses = self.uses.into_inner();
        let native = self.native.get() || !phone.is_empty();
        Ok(Program { shapes: self.shapes, fns, bodies, mission, canvas: phone.contains(&"canvas"), phone, uses, native, docks: self.docks, tests })
    }

    fn routine(
        &self,
        name: &str,
        place: Where,
        ps: &[Param],
        types: Vec<Type>,
        ret: Type,
        block: &Block,
    ) -> Routine {
        let mut ctx = self.ctx(place, ret.clone());
        ctx.name = name.into();
        for (p, t) in ps.iter().zip(&types) {
            if let Err(e) = self.create(&mut ctx, p.pos, &p.name, t.clone(), false) {
                self.report(e);
                ctx.broken.insert(p.name.clone());
            }
        }
        let code = self.block(&mut ctx, block);
        Routine { name: name.into(), params: types, ret, slots: ctx.slots, code }
    }

    fn test(&self, t: &crate::ast::Test, pos: Pos) -> Res<core::Test> {
        let types = self.resolve_params(&t.any)?;
        for (p, ty) in t.any.iter().zip(&types) {
            if let Some(what) = self.not_made_up(ty, &mut vec![]) {
                return err_hint(p.pos, format!("a test can't make up {what}"), "ask for texts, numbers, truths, lists, tables and shapes of those, and make the rest from them");
            }
        }
        let mut ctx = self.ctx(Where::Mission, Type::Nothing);
        ctx.test = true;
        for (p, ty) in t.any.iter().zip(&types) {
            self.create(&mut ctx, p.pos, &p.name, ty.clone(), false)?;
        }
        let code = self.block(&mut ctx, &t.block);
        if t.orders && crate::inline::any_step(&code, &|s| matches!(s, St::Trial(t) if matches!(**t, Trial::Cut(..)))) {
            return err_hint(pos, "one test can't try every order and cut the power too", "make two tests of it");
        }
        let code = Routine { name: t.name.clone(), params: types, ret: Type::Nothing, slots: ctx.slots, code };
        Ok(core::Test { name: t.name.clone(), pos, orders: t.orders, from: t.from.clone(), code })
    }

    fn not_made_up(&self, t: &Type, seen: &mut Vec<usize>) -> Option<String> {
        match t {
            Type::Body(_) | Type::Numbers(_) => Some(self.show(t)),
            Type::List(i) => self.not_made_up(i, seen),
            Type::Table(k, v) => self.not_made_up(k, seen).or_else(|| self.not_made_up(v, seen)),
            Type::Shape(n) if !seen.contains(n) => {
                seen.push(*n);
                self.shapes[*n].fields.iter().find_map(|f| self.not_made_up(&f.1, seen))
            }
            _ => None,
        }
    }

    /// Stop the program if this isn't true, and say what it was.
    fn pledge(&self, ctx: &mut Ctx, e: &Expr, who: &str, whose: &str) -> Res<St> {
        let truth = self.need(ctx, e, &Type::Truth, "a pledge")?;
        let words = crate::format::expr(e, None);
        let tokens: Vec<Tok> = lex(&words, Pos::default()).unwrap_or_default().into_iter().map(|t| t.tok).collect();
        let mut say = vec![];
        let mut seen: Vec<&str> = vec![];
        for (i, t) in tokens.iter().enumerate() {
            let Tok::Name(n) = t else { continue };
            if i > 0 && tokens[i - 1] == Tok::Sym(".") || tokens.get(i + 1) == Some(&Tok::Sym("(")) || seen.contains(&n.as_str()) {
                continue;
            }
            let found = self.find(ctx, n).map(|v| (Ex::Local(v.slot), v.ty)).or_else(|| self.field(ctx, n).map(|(i, t)| (Ex::Field(i), t)));
            let Some((x, Type::Whole | Type::Real | Type::Truth)) = found else { continue };
            say.push(Ex::Text(format!("{}{n} is ", if seen.is_empty() { ": " } else { ", " }).into()));
            say.push(x);
            seen.push(n);
        }
        let mut all = vec![Ex::Text(format!("{who} {whose} '{words}'").into())];
        all.append(&mut say);
        Ok(St::If(vec![(Ex::Not(Box::new(truth)), vec![St::Fail(Ex::Join(all), e.pos, false)])], vec![]))
    }

    fn body_pledges(&self, id: usize, all: &[&Expr], who: &str, whose: &str) -> Code {
        let mut out = vec![];
        for e in all {
            let mut ctx = self.ctx(Where::Handler(id), Type::Nothing);
            match self.pledge(&mut ctx, e, who, whose) {
                Ok(s) => out.push(s),
                // Each 'on' finds the same mistake.
                Err(e) if !self.problems.borrow().iter().any(|p| p.pos == e.pos) => self.report(e),
                Err(_) => {}
            }
        }
        out
    }

    /// Have a body that was just launched look at its pledges.
    fn launched(&self, ctx: &mut Ctx, st: St, pos: Pos, out: &mut Code) {
        let id = match &st {
            St::Create(_, Ex::Launch(id, _)) | St::Set(_, Ex::Launch(id, _)) | St::Add(_, Ex::Launch(id, _)) | St::Do(Ex::Launch(id, _)) => *id,
            _ => return out.push(st),
        };
        let Some(h) = self.bodies[id].handlers.iter().position(|h| h.0 == LAUNCHED) else { return out.push(st) };
        let mut spare = |x: Ex, out: &mut Code| {
            ctx.slots.push(("_".into(), Type::Body(id)));
            out.push(St::Create(ctx.slots.len() - 1, x));
            ctx.slots.len() - 1
        };
        let slot = match st {
            St::Create(slot, _) => {
                out.push(st);
                slot
            }
            St::Set(p, x) => {
                let slot = spare(x, out);
                out.push(St::Set(p, Ex::Local(slot)));
                slot
            }
            St::Add(p, x) => {
                let slot = spare(x, out);
                out.push(St::Add(p, Ex::Local(slot)));
                slot
            }
            St::Do(x) => spare(x, out),
            _ => unreachable!("seen above"),
        };
        out.push(St::Send(Ex::Local(slot), h, vec![], pos));
    }

    /// An action, and what it gives. The program has to have its dock.
    fn action(&self, ctx: &Ctx, dock: &Expr, name: &str) -> Res<(core::Act, Type)> {
        let Some(d) = self.dock_name(ctx, dock)? else {
            return err_hint(dock.pos, "this isn't a dock", "only what docks do can be pretended");
        };
        let ret = |t: &Type| if (d, name) == ("files", "list") { Type::List(Box::new(Type::Text)) } else { t.clone() };
        let found = PHONE.iter().find(|p| p.1 == d && p.2 == name).map(|p| ((d, p.2), phone_result(p.0)));
        let found = found.or_else(|| FILES.iter().find(|f| d == "files" && f.0 == name).map(|f| ((d, f.0), ret(&f.3))));
        let found = found.or_else(|| {
            let few = [("screen", "show", Type::Nothing), ("screen", "write", Type::Nothing), ("keyboard", "ask", Type::Text)];
            let more = [("clock", "now", Type::Whole), ("clock", "local", Type::Whole), ("dice", "roll", Type::Whole)];
            few.into_iter().chain(more).find(|a| a.0 == d && a.1 == name).map(|a| ((d, a.1), a.2))
        });
        found.map_or_else(
            || {
                let can = DOCKS.iter().find(|x| x.0 == d).unwrap().1;
                err_hint(dock.pos, format!("the {d} dock has no '{name}'"), format!("it has: {can}"))
            },
            Ok,
        )
    }

    fn find(&self, ctx: &Ctx, name: &str) -> Option<Var> {
        ctx.scopes.iter().rev().find_map(|s| s.get(name).cloned())
    }

    fn field(&self, ctx: &Ctx, name: &str) -> Option<(usize, Type)> {
        let Where::Handler(id) = ctx.place else { return None };
        let i = self.bodies[id].fields.iter().position(|f| f.0 == name)?;
        Some((i, self.bodies[id].fields[i].1.clone()))
    }

    fn taken(&self, pos: Pos, name: &str) -> Box<Error> {
        let e = format!("'{name}' already stands for something in the whole program");
        err_hint::<()>(pos, e, "pick a different name, here or at the top").unwrap_err()
    }

    fn create(&self, ctx: &mut Ctx, pos: Pos, name: &str, ty: Type, fixed: bool) -> Res<usize> {
        if self.docks.iter().any(|d| d == name) {
            return err_hint(pos, format!("'{name}' is already a dock"), "pick a different name");
        }
        if self.names.contains_key(name) && !crate::error::built_in(pos) {
            return Err(self.taken(pos, name));
        }
        if self.find(ctx, name).is_some() || self.field(ctx, name).is_some() {
            return err_hint(
                pos,
                format!("'{name}' already exists"),
                format!("to change it, write: set {name} = ...  Otherwise pick a new name"),
            );
        }
        let slot = ctx.slots.len();
        ctx.slots.push((name.into(), ty.clone()));
        ctx.scopes.last_mut().unwrap().insert(name.into(), Var { slot, ty, fixed });
        Ok(slot)
    }

    /// Check every statement, carrying on after a mistake to find the rest.
    fn block(&self, ctx: &mut Ctx, block: &Block) -> Code {
        ctx.scopes.push(HashMap::new());
        let depth = ctx.scopes.len();
        let mut out = vec![];
        for s in block {
            match self.stmt(ctx, s) {
                Ok(Some(st)) => {
                    if self.lines {
                        out.push(St::Line(s.pos));
                    }
                    out.append(&mut ctx.before);
                    self.launched(ctx, st, s.pos, &mut out);
                }
                Ok(None) => {}
                Err(e) => {
                    self.report(e);
                    ctx.scopes.truncate(depth);
                    ctx.before.clear();
                    let made = if let StmtKind::Rescue(step, ..) = &s.kind { &**step } else { &s.kind };
                    if let StmtKind::Create(n, _) = made {
                        ctx.broken.insert(n.clone());
                    }
                }
            }
        }
        ctx.scopes.pop();
        out
    }

    /// Fail quietly if this name is only missing because creating it went wrong.
    fn not_broken(&self, ctx: &Ctx, name: &str) -> Res<()> {
        if ctx.broken.contains(name) { kind(ECHO, err(Pos::default(), "")) } else { Ok(()) }
    }

    fn need(&self, ctx: &mut Ctx, e: &Expr, want: &Type, what: &str) -> Res<Ex> {
        let (x, t) = self.value(ctx, e)?;
        if &t != want && !(*want == Type::Numbers(Num::Any) && matches!(t, Type::Numbers(_))) {
            return self.mismatch(e.pos, want, &t, what);
        }
        Ok(x)
    }

    fn mismatch<T>(&self, pos: Pos, want: &Type, got: &Type, what: &str) -> Res<T> {
        let hint = match (want, got) {
            (Type::Real, Type::Whole) => Some("write it with a decimal, like 5.0, or use to_real(...)".into()),
            (Type::Whole, Type::Real) => Some("use round(...) or to_whole(...)".into()),
            (Type::Whole, Type::Text) => Some("use to_whole(...)".into()),
            (Type::Real, Type::Text) => Some("use to_real(...)".into()),
            (Type::Text, _) => Some("put the value inside text, as in: \"{value}\"".into()),
            _ => None,
        };
        with_hint("type", pos, format!("{what} must be {}, but this is {}", self.show(want), self.show(got)), hint)
    }

    fn needs_bodies(&self, ctx: &Ctx, pos: Pos, what: &str) -> Res<()> {
        match ctx.place {
            Where::Mission | Where::Handler(_) => Ok(()),
            Where::Fn => err_hint(
                pos,
                format!("'{what}' can't be used in a function"),
                "do it in the mission or in an 'on' block; functions only work things out",
            ),
            Where::Start => err(pos, format!("'{what}' can't be used in a starting value")),
        }
    }

    fn stmt(&self, ctx: &mut Ctx, s: &Stmt) -> Res<Option<St>> {
        ctx.crew = match &s.kind {
            StmtKind::Create(_, e) | StmtKind::Set(_, e) | StmtKind::Add(e, _) | StmtKind::Return(Some(e)) => {
                matches!(e.kind, ExprKind::Crew(..))
            }
            _ => false,
        };
        Ok(Some(match &s.kind {
            StmtKind::Comment(_) => return Ok(None),
            StmtKind::Create(n, e) => {
                let (x, t) = self.value(ctx, e)?;
                St::Create(self.create(ctx, s.pos, n, t, false)?, x)
            }
            StmtKind::Set(p, e) => {
                let (place, t) = self.place(ctx, p)?;
                let x = self.need(ctx, e, &t, "the new value")?;
                St::Set(place, x)
            }
            StmtKind::Add(e, p) => {
                let (place, t) = self.place(ctx, p)?;
                let Type::List(inner) = t else {
                    return err_hint(
                        p.pos,
                        format!("'add' puts things in a list, but this is {}", self.show(&t)),
                        if matches!(t, Type::Table(..)) {
                            "to put something in a table, write: set scores[\"Ana\"] = 5"
                        } else {
                            "to change a number, use: set total = total + 1"
                        },
                    );
                };
                let x = self.need(ctx, e, &inner, "what you add to this list")?;
                St::Add(place, x)
            }
            StmtKind::Remove(p) => {
                let (place, _) = self.place(ctx, p)?;
                if let ExprKind::Index(x, _) = &p.kind {
                    if matches!(self.place(ctx, x)?.1, Type::Numbers(_)) {
                        return err_hint(p.pos, "a field always keeps its length", "make a shorter one with part(...)");
                    }
                }
                if !matches!(place.path.last(), Some(Step::Index(..))) {
                    return err_hint(
                        p.pos,
                        "'remove' takes one thing out of a list or table",
                        "write it like this: remove scores[\"Ana\"]",
                    );
                }
                St::Remove(place)
            }
            StmtKind::Fail(e) => {
                let e = self.need(ctx, e, &Type::Text, "the reason for failing")?;
                St::Fail(e, s.pos, ctx.place == Where::Fn)
            }
            StmtKind::Rescue(step, name, block) => self.rescue(ctx, s.pos, step, name, block)?,
            StmtKind::If(arms, last) => {
                let mut out = vec![];
                for (c, b) in arms {
                    let c = self.need(ctx, c, &Type::Truth, "an 'if' condition")?;
                    out.push((c, self.block(ctx, b)));
                }
                let last = last.as_ref().map(|b| self.block(ctx, b)).unwrap_or_default();
                St::If(out, last)
            }
            StmtKind::While(c, b) => {
                let c = self.need(ctx, c, &Type::Truth, "a 'while' condition")?;
                St::While(c, self.looped(ctx, b))
            }
            StmtKind::Orbit(b) => {
                let from = ctx.slots.len();
                let code = self.block(ctx, b);
                St::Orbit(from, ctx.slots.len(), code)
            }
            StmtKind::ForRange(n, a, z, b) => {
                let a = self.need(ctx, a, &Type::Whole, "the start of the count")?;
                let z = self.need(ctx, z, &Type::Whole, "the end of the count")?;
                ctx.scopes.push(HashMap::new());
                let slot = self.create(ctx, s.pos, n, Type::Whole, true)?;
                let code = self.looped(ctx, b);
                ctx.scopes.pop();
                St::ForRange(slot, a, z, code)
            }
            StmtKind::ForEach(n, e, b) => {
                let (x, t) = self.value(ctx, e)?;
                let Type::List(inner) = t else {
                    return err_hint(
                        e.pos,
                        format!("'for' goes through a list, but this is {}", self.show(&t)),
                        if matches!(t, Type::Table(..)) {
                            "go through its keys: for name in keys(...)"
                        } else {
                            "to count, write: for i in 1 to 10"
                        },
                    );
                };
                ctx.scopes.push(HashMap::new());
                let slot = self.create(ctx, s.pos, n, *inner, true)?;
                let code = self.looped(ctx, b);
                ctx.scopes.pop();
                St::ForEach(slot, x, code)
            }
            StmtKind::Return(e) => {
                let ret = ctx.ret.clone();
                match e {
                    None if ret != Type::Nothing => {
                        return err(s.pos, format!("this function must return a {}", self.show(&ret)))
                    }
                    None => St::Return(None),
                    Some(e) if ret == Type::Nothing => {
                        return if ctx.place == Where::Fn {
                            err_hint(e.pos, "this function doesn't say it returns anything", "add '-> type' after its brackets")
                        } else {
                            err_hint(e.pos, "there is nobody to return a value to here", "use 'return' alone, or emit a signal")
                        }
                    }
                    Some(e) => St::Return(Some(self.need(ctx, e, &ret, "the returned value")?)),
                }
            }
            StmtKind::Stop | StmtKind::Skip => {
                let (word, st) = if matches!(s.kind, StmtKind::Stop) { ("stop", St::Stop) } else { ("skip", St::Skip) };
                if ctx.loops == 0 {
                    return err(s.pos, format!("'{word}' only works inside a loop"));
                }
                st
            }
            StmtKind::Link(from, to) => {
                self.needs_bodies(ctx, s.pos, "link")?;
                self.link(ctx, from, to)?
            }
            StmtKind::Send(e) => {
                self.needs_bodies(ctx, s.pos, "send")?;
                let ExprKind::Method(target, name, args) = &e.kind else {
                    return err_hint(e.pos, "'send' needs a body and a signal", "write it like this: send probe.scan(\"Mars\")");
                };
                let (x, id) = self.body_value(ctx, target)?;
                let h = self.handler(id, name, e.pos)?;
                let types = &self.bodies[id].handlers[h].1;
                St::Send(x, h, self.args(ctx, e.pos, name, types, args)?, e.pos)
            }
            StmtKind::Emit(name, args) => {
                let Where::Handler(id) = ctx.place else {
                    return err_hint(s.pos, "only a body can emit", "to reach a body from here, use 'send'");
                };
                let Some(i) = self.bodies[id].emits.iter().position(|x| &x.0 == name) else {
                    let hint = closest(name, self.bodies[id].emits.iter().map(|x| x.0.as_str()))
                        .unwrap_or(format!("add a line to the body: emits {name}(...)"));
                    return kind("name", err_hint(s.pos, format!("{} doesn't say it emits '{name}'", self.bodies[id].name), hint));
                };
                St::Emit(i, self.args(ctx, s.pos, name, &self.bodies[id].emits[i].1, args)?)
            }
            StmtKind::Expr(e) => St::Do(self.expr(ctx, e)?.0),
            StmtKind::Pledge(e) => {
                let who = match &ctx.place {
                    Where::Fn => format!("'{}' was used in a way that breaks", ctx.name),
                    Where::Handler(id) => format!("'on {}' of {} broke", ctx.name, self.bodies[*id].name),
                    _ => "this broke".into(),
                };
                let whose = if ctx.place == Where::Fn { "its pledge" } else { "the pledge" };
                self.pledge(ctx, e, &who, whose)?
            }
            StmtKind::Expect(e) => {
                let x = self.need(ctx, e, &Type::Truth, "what you expect")?;
                St::Trial(Box::new(Trial::Expect(x, crate::format::expr(e, None), s.pos)))
            }
            StmtKind::Cut(b) => {
                let from = ctx.slots.len();
                let code = self.block(ctx, b);
                St::Trial(Box::new(Trial::Cut(from, ctx.slots.len(), code)))
            }
            StmtKind::Gives(dock, name, all) => {
                let (act, t) = self.action(ctx, dock, name)?;
                if t == Type::Nothing {
                    return err_hint(dock.pos, format!("{}.{name} doesn't give anything", act.0), "in a test it does nothing anyway; see whether it was used with: expect did ...");
                }
                let mut out = vec![];
                for e in all {
                    out.push(self.need(ctx, e, &t, &format!("what {}.{name} gives", act.0))?);
                }
                St::Trial(Box::new(Trial::Gives(act, out)))
            }
            StmtKind::Fails(dock, name, e) => {
                let (act, _) = self.action(ctx, dock, name)?;
                if !can_fail_named(&format!("{}.{name}", act.0)) {
                    return err(dock.pos, format!("{}.{name} never fails", act.0));
                }
                St::Trial(Box::new(Trial::Fails(act, self.need(ctx, e, &Type::Text, "the reason for failing")?)))
            }
            StmtKind::Comes(dock, name, args) => {
                let Some(d) = self.dock_name(ctx, dock)? else {
                    return err_hint(dock.pos, "this isn't a dock", "to send a body something, use: send lamp.dim(10)");
                };
                let Some(sig) = DOCK_SIGNALS.iter().position(|x| x.0 == d && x.1 == name) else {
                    let known: Vec<&str> = DOCK_SIGNALS.iter().filter(|x| x.0 == d).map(|x| x.1).collect();
                    let hint = if known.is_empty() { "it sends no signals".into() } else { format!("it sends: {}", known.join(", ")) };
                    return err_hint(dock.pos, format!("the {d} dock doesn't send '{name}'"), hint);
                };
                St::Trial(Box::new(Trial::Comes(sig, self.args(ctx, s.pos, name, &carries(sig), args)?, s.pos)))
            }
        }))
    }

    /// Make sure 'else' comes after something that can go wrong.
    fn fallible(&self, x: &Ex, pos: Pos) -> Res<()> {
        if x.can_fail() {
            return Ok(());
        }
        err_hint(
            pos,
            "this 'else' would never be used, because nothing right before it can fail",
            "it works after things like files.read(...), to_whole(...), scores[name] and your own functions that use 'fail'; put brackets around that part",
        )
    }

    fn rescue(&self, ctx: &mut Ctx, pos: Pos, step: &StmtKind, name: &Option<String>, block: &Block) -> Res<St> {
        let (StmtKind::Create(_, e) | StmtKind::Set(_, e) | StmtKind::Expr(e)) = step else { unreachable!("parsed so") };
        let (x, t) = self.expr(ctx, e)?;
        self.fallible(&x, e.pos)?;
        // The steps can't use what is being made, so check them first.
        ctx.scopes.push(HashMap::new());
        let problem = name.as_ref().map(|n| self.create(ctx, pos, n, Type::Text, false)).transpose()?;
        let code = self.block(ctx, block);
        ctx.scopes.pop();
        if !matches!(step, StmtKind::Expr(_)) && !always_leaves(&code) && self.problems.borrow().is_empty() {
            return err_hint(
                pos,
                "after this 'else' there would still be no value to use",
                "end it with return, stop or skip, or give a value instead: ... else 0",
            );
        }
        Ok(match step {
            StmtKind::Create(n, _) => {
                if t == Type::Nothing {
                    return err(e.pos, "this doesn't give back a value");
                }
                St::Rescue(Some(self.create(ctx, pos, n, t, false)?), x, problem, code)
            }
            StmtKind::Set(p, _) => {
                let (place, want) = self.place(ctx, p)?;
                if t != want {
                    return self.mismatch(e.pos, &want, &t, "the new value");
                }
                let slot = ctx.slots.len();
                ctx.slots.push(("_".into(), t));
                ctx.before.push(St::Rescue(Some(slot), x, problem, code));
                St::Set(place, Ex::Local(slot))
            }
            _ => St::Rescue(None, x, problem, code),
        })
    }

    fn looped(&self, ctx: &mut Ctx, b: &Block) -> Code {
        ctx.loops += 1;
        let code = self.block(ctx, b);
        ctx.loops -= 1;
        code
    }

    fn body_value(&self, ctx: &mut Ctx, e: &Expr) -> Res<(Ex, usize)> {
        match self.value(ctx, e)? {
            (x, Type::Body(id)) => Ok((x, id)),
            (_, t) => err(e.pos, format!("signals go between bodies, but this is {}", self.show(&t))),
        }
    }

    fn handler(&self, id: usize, name: &str, pos: Pos) -> Res<usize> {
        let body = &self.bodies[id];
        match body.handlers.iter().position(|h| h.0 == name) {
            Some(i) => Ok(i),
            None => {
                let hint = closest(name, body.handlers.iter().map(|h| h.0.as_str()));
                with_hint("name", pos, format!("{} has no 'on {name}'", body.name), hint)
            }
        }
    }

    fn link(&self, ctx: &mut Ctx, from: &Expr, to: &Expr) -> Res<St> {
        let shape = "write it like this: link probe.found -> screen.show";
        let ExprKind::Member(source, signal) = &from.kind else {
            return err_hint(from.pos, "a link starts at a body's signal", shape);
        };
        let ExprKind::Member(target, name) = &to.kind else {
            return err_hint(to.pos, "a link ends at another body's 'on' or a dock", shape);
        };
        if let Some(dock) = self.dock_name(ctx, source)? {
            return self.link_dock(ctx, dock, signal, from.pos, target, name, to.pos);
        }
        let (x, id) = self.body_value(ctx, source)?;
        let body = &self.bodies[id];
        let Some(sig) = body.emits.iter().position(|s| &s.0 == signal) else {
            let hint = closest(signal, body.emits.iter().map(|s| s.0.as_str()));
            return with_hint("name", from.pos, format!("{} doesn't emit '{signal}'", body.name), hint);
        };
        let sent = &body.emits[sig].1;
        if let Some(dock) = self.dock_name(ctx, target)? {
            let kind = match (dock, name.as_str()) {
                ("screen", "show") => Dock::ScreenShow,
                ("screen", "write") => Dock::ScreenWrite,
                _ => return err_hint(to.pos, format!("signals can't go to {dock}.{name}"), "link to screen.show or screen.write"),
            };
            if sent.len() != 1 {
                return err(
                    from.pos,
                    format!("the screen takes one value, but '{signal}' carries {}", sent.len()),
                );
            }
            return Ok(St::Link(x, sig, Target::Screen(kind), from.pos));
        }
        let (y, to_id) = self.body_value(ctx, target)?;
        let h = self.handler(to_id, name, to.pos)?;
        let takes = &self.bodies[to_id].handlers[h].1;
        if takes != sent {
            let show = |ts: &[Type]| ts.iter().map(|t| self.show(t)).collect::<Vec<_>>().join(", ");
            return err(
                to.pos,
                format!("these don't fit: '{signal}' sends ({}) but 'on {name}' takes ({})", show(sent), show(takes)),
            );
        }
        Ok(St::Link(x, sig, Target::Handler(y, h), from.pos))
    }

    /// Link one of a dock's own signals to a body.
    #[allow(clippy::too_many_arguments)]
    fn link_dock(
        &self,
        ctx: &mut Ctx,
        dock: &str,
        signal: &str,
        pos: Pos,
        target: &Expr,
        name: &str,
        to: Pos,
    ) -> Res<St> {
        let found = DOCK_SIGNALS.iter().position(|s| s.0 == dock && s.1 == signal);
        let Some(sig) = found else {
            let known: Vec<&str> = DOCK_SIGNALS.iter().filter(|s| s.0 == dock).map(|s| s.1).collect();
            let hint = (!known.is_empty()).then(|| format!("it sends: {}", known.join(", ")));
            return with_hint("name", pos, format!("the {dock} dock doesn't send '{signal}'"), hint);
        };
        if !["web", "clock", "tools", "portal", "near", "pins", "cable", "sensors", "wifi", "camera", "harbor"].contains(&dock) && !self.docks.iter().any(|d| d == "canvas") {
            return err_hint(
                pos,
                format!("'{dock}.{signal}' only works in a program that also uses the canvas dock"),
                "add this at the top: dock canvas",
            );
        }
        let (y, id) = self.body_value(ctx, target)?;
        let h = self.handler(id, name, to)?;
        let takes = &self.bodies[id].handlers[h].1;
        let sends = &carries(sig);
        if (dock, signal) == ("phone", "asked") {
            self.uses.borrow_mut().insert("phone.asked");
        }
        if (dock, signal) == ("music", "plugged") {
            self.uses.borrow_mut().insert("music.plugged");
        }
        if takes != sends {
            let show = |ts: &[Type]| ts.iter().map(|t| self.show(t)).collect::<Vec<_>>().join(", ");
            return err(
                to,
                format!(
                    "these don't fit: '{dock}.{signal}' sends ({}) but 'on {name}' takes ({})",
                    show(sends),
                    show(takes)
                ),
            );
        }
        Ok(St::LinkDock(sig, y, h, pos))
    }

    /// If this is a dock rather than a variable, give its name.
    fn dock_name(&self, ctx: &Ctx, e: &Expr) -> Res<Option<&'static str>> {
        let ExprKind::Name(n) = &e.kind else { return Ok(None) };
        if self.find(ctx, n).is_some() || self.field(ctx, n).is_some() {
            return Ok(None);
        }
        let Some(d) = DOCKS.iter().find(|d| d.0 == n) else { return Ok(None) };
        if !self.docks.contains(n) {
            return err_hint(e.pos, format!("this program hasn't asked for the {n} dock"), format!("add this at the top: dock {n}"));
        }
        Ok(Some(d.0))
    }

    fn place(&self, ctx: &mut Ctx, e: &Expr) -> Res<(Place, Type)> {
        match &e.kind {
            ExprKind::Name(n) => {
                if let Some(v) = self.find(ctx, n) {
                    if v.fixed {
                        return err_hint(e.pos, format!("'{n}' belongs to the loop and can't be changed"), "copy it to a new variable first");
                    }
                    return Ok((Place { root: Root::Local(v.slot), path: vec![] }, v.ty));
                }
                if let Some((i, t)) = self.field(ctx, n) {
                    return Ok((Place { root: Root::Field(i), path: vec![] }, t));
                }
                if self.names.contains_key(n) {
                    let hint = "make it a field of a body, or create it inside the mission, if it has to change";
                    return err_hint(e.pos, format!("'{n}' stands for the same in the whole program and never changes"), hint);
                }
                self.not_broken(ctx, n)?;
                let hint = self.suggest(ctx, n).unwrap_or(format!("create it first, without 'set': {n} = ..."));
                kind("name", err_hint(e.pos, format!("there is nothing called '{n}' to change"), hint))
            }
            ExprKind::Member(x, n) => {
                let (mut p, t) = self.place(ctx, x)?;
                let (i, t) = self.member(&t, n, e.pos)?;
                p.path.push(Step::Member(i));
                Ok((p, t))
            }
            ExprKind::Index(x, i) => {
                let (mut p, t) = self.place(ctx, x)?;
                let (i, inner) = self.position(ctx, &t, i, e.pos)?;
                p.path.push(Step::Index(i, e.pos));
                Ok((p, *inner))
            }
            _ => err(e.pos, "this can't be changed; only variables and their parts can"),
        }
    }

    fn member(&self, t: &Type, name: &str, pos: Pos) -> Res<(usize, Type)> {
        match t {
            Type::Shape(id) => {
                let s = &self.shapes[*id];
                if s.secret && !crate::error::built_in(pos) {
                    return err_hint(pos, "a secret keeps what is inside to itself", "take it out with reveal(...), only where it is needed");
                }
                match s.fields.iter().position(|f| f.0 == name) {
                    Some(i) => Ok((i, s.fields[i].1.clone())),
                    None => with_hint(
                        "name",
                        pos,
                        format!("{} has no '{name}'", s.name),
                        closest(name, s.fields.iter().map(|f| f.0.as_str())),
                    ),
                }
            }
            Type::Body(id) => err_hint(
                pos,
                format!("a {}'s insides are private", self.bodies[*id].name),
                "have it emit a signal with the value you need",
            ),
            _ => {
                let hint = (name == "length" || name == "size").then(|| "use length(...)".into());
                with_hint("type", pos, format!("{} has no parts, so '.{name}' doesn't work here", self.show(t)), hint)
            }
        }
    }

    /// Check a list position or a table's key. Also gives what is found there.
    fn position(&self, ctx: &mut Ctx, t: &Type, i: &Expr, pos: Pos) -> Res<(Ex, Box<Type>)> {
        match t {
            Type::List(inner) => Ok((self.need(ctx, i, &Type::Whole, "a list position")?, inner.clone())),
            Type::Numbers(n) => Ok((self.need(ctx, i, &Type::Whole, "a place in a field")?, Box::new(n.one()))),
            Type::Table(key, inner) => Ok((self.need(ctx, i, key, "a key of this table")?, inner.clone())),
            _ => {
                let hint = (*t == Type::Text).then(|| "letters(...) gives a list of single letters".into());
                let message = format!("only lists, tables and fields have items in them, but this is {}", self.show(t));
                with_hint("type", pos, message, hint)
            }
        }
    }

    fn suggest(&self, ctx: &Ctx, name: &str) -> Option<String> {
        let mut all: Vec<&str> = ctx.scopes.iter().flat_map(|s| s.keys().map(|k| k.as_str())).collect();
        if let Where::Handler(id) = ctx.place {
            all.extend(self.bodies[id].fields.iter().map(|f| f.0.as_str()));
        }
        all.extend(self.names.keys().map(|k| k.as_str()));
        closest(name, all.into_iter())
    }

    fn args(&self, ctx: &mut Ctx, pos: Pos, name: &str, types: &[Type], args: &[Expr]) -> Res<Vec<Ex>> {
        if types.len() != args.len() {
            let s = if types.len() == 1 { "" } else { "s" };
            return err(pos, format!("'{name}' takes {} value{s}, but got {}", types.len(), args.len()));
        }
        types
            .iter()
            .zip(args)
            .enumerate()
            .map(|(i, (t, a))| self.need(ctx, a, t, &format!("value {} of '{name}'", i + 1)))
            .collect()
    }

    /// An expression that must produce something.
    fn value(&self, ctx: &mut Ctx, e: &Expr) -> Res<(Ex, Type)> {
        let (x, t) = self.expr(ctx, e)?;
        if t == Type::Nothing {
            return err(e.pos, "this doesn't give back a value");
        }
        Ok((x, t))
    }

    fn inits(
        &self,
        ctx: &mut Ctx,
        name: &str,
        fields: &[(String, Type)],
        fs: &[FieldInit],
    ) -> Res<Vec<(usize, Ex)>> {
        let mut out: Vec<(usize, Ex)> = vec![];
        for f in fs {
            let Some(i) = fields.iter().position(|x| x.0 == f.name) else {
                let hint = closest(&f.name, fields.iter().map(|x| x.0.as_str()));
                return with_hint("name", f.pos, format!("{name} has no '{}'", f.name), hint);
            };
            if out.iter().any(|o| o.0 == i) {
                return err(f.pos, format!("'{}' is given twice", f.name));
            }
            let x = self.need(ctx, &f.value, &fields[i].1, &format!("'{}'", f.name))?;
            out.push((i, x));
        }
        Ok(out)
    }

    fn expr(&self, ctx: &mut Ctx, e: &Expr) -> Res<(Ex, Type)> {
        let pos = e.pos;
        Ok(match &e.kind {
            ExprKind::Whole(n) => (Ex::Whole(*n), Type::Whole),
            ExprKind::Real(n) => (Ex::Real(*n), Type::Real),
            ExprKind::Truth(b) => (Ex::Truth(*b), Type::Truth),
            ExprKind::Text(parts) => {
                if let [TextPart::Lit(s)] = &parts[..] {
                    return Ok((Ex::Text(s.as_str().into()), Type::Text));
                }
                let mut out = vec![];
                for p in parts {
                    out.push(match p {
                        TextPart::Lit(s) => Ex::Text(s.as_str().into()),
                        TextPart::Code(e) => self.value(ctx, e)?.0,
                    });
                }
                (Ex::Join(out), Type::Text)
            }
            ExprKind::Name(n) => {
                if let Some(v) = self.find(ctx, n) {
                    return Ok((Ex::Local(v.slot), v.ty));
                }
                if let Some((i, t)) = self.field(ctx, n) {
                    return Ok((Ex::Field(i), t));
                }
                if let Some(known) = self.names.get(n) {
                    return Ok(known.clone());
                }
                if self.dock_name(ctx, e)?.is_some() {
                    return err_hint(pos, format!("'{n}' is a dock, not a value"), "use one of its actions, like screen.show(...)");
                }
                self.not_broken(ctx, n)?;
                if ctx.place == Where::Start {
                    return err(pos, format!("a starting value can't use '{n}'"));
                }
                return with_hint("name", pos, format!("there is nothing called '{n}' here"), self.suggest(ctx, n));
            }
            ExprKind::SelfBody => match ctx.place {
                Where::Handler(id) => (Ex::SelfBody, Type::Body(id)),
                _ => return err(pos, "'self' only works inside a body's 'on' block"),
            },
            ExprKind::EmptyList(t) => {
                let t = self.resolve(t)?;
                (Ex::List(t.clone(), vec![]), Type::List(Box::new(t)))
            },
            ExprKind::List(es) => {
                let (first, t) = self.value(ctx, &es[0])?;
                let mut out = vec![first];
                for e in &es[1..] {
                    out.push(self.need(ctx, e, &t, "every item in this list")?);
                }
                (Ex::List(t.clone(), out), Type::List(Box::new(t)))
            }
            ExprKind::EmptyTable(k, v) => {
                let k = self.key_type(self.resolve(k)?, k.pos)?;
                let v = self.resolve(v)?;
                (Ex::Table(k.clone(), v.clone(), vec![]), Type::Table(Box::new(k), Box::new(v)))
            }
            ExprKind::Table(all) => {
                let (first, k) = self.value(ctx, &all[0].0)?;
                let k = self.key_type(k, all[0].0.pos)?;
                let (value, v) = self.value(ctx, &all[0].1)?;
                let mut out = vec![(first, value)];
                for (a, b) in &all[1..] {
                    let a = self.need(ctx, a, &k, "every key in this table")?;
                    out.push((a, self.need(ctx, b, &v, "every value in this table")?));
                }
                (Ex::Table(k.clone(), v.clone(), out), Type::Table(Box::new(k), Box::new(v)))
            }
            ExprKind::Read(ty, x) => {
                let t = self.resolve(ty)?;
                let x = self.need(ctx, x, &Type::Text, "what is read from")?;
                let function = format!("lib_read_{}", self.show(&t).replace(' ', "_"));
                let Some(&id) = self.fn_ids.get(&function) else {
                    return err_hint(
                        ty.pos,
                        format!("I can't read {} from JSON", self.show(&t)),
                        "put it in a shape of text, numbers, truths, lists, tables and shapes",
                    );
                };
                (Ex::Call(id, vec![x], pos, true), t)
            }
            ExprKind::Numbers(kind, new, x) => {
                let kind = self.num(kind, pos)?;
                let code = Ex::Whole(NUMS.iter().position(|n| n.1 == kind).unwrap() as i64);
                let all = Type::Numbers(kind);
                if *new {
                    let n = self.need(ctx, x, &Type::Whole, "how many numbers this field has")?;
                    return Ok((self.numbers("fd_new", vec![code, n], pos), all));
                }
                let (y, t) = self.value(ctx, x)?;
                let function = match &t {
                    Type::Numbers(_) => "fd_as",
                    Type::Text if kind == Num::U8 => "fd_bytes",
                    Type::Text => return err_hint(x.pos, "a text is made of bytes, and those are u8", "write it like this: field of u8 from name"),
                    Type::List(i) if **i == Type::Whole => "fd_wholes",
                    Type::List(i) if **i == Type::Real => "fd_reals",
                    _ => {
                        let message = format!("a field can't be made from {}", self.show(&t));
                        return err_hint(x.pos, message, "it can be made from a list of numbers, another field or a text, or empty: field of f32 with 100");
                    }
                };
                (self.numbers(function, vec![code, y], pos), all)
            }
            ExprKind::Crew(call, name, a, z) => return self.crew(ctx, pos, call, name, a, z),
            ExprKind::Else(a, b) => {
                let (x, t) = self.value(ctx, a)?;
                self.fallible(&x, pos)?;
                let y = self.need(ctx, b, &t, "the value after 'else'")?;
                (Ex::Else(Box::new(x), Box::new(y)), t)
            }
            ExprKind::Shape(n, fs) => {
                let id = match self.kinds.get(n) {
                    Some(Type::Shape(id)) => *id,
                    Some(_) => return err_hint(pos, format!("'{n}' is a body"), format!("start one with 'launch {n}'")),
                    None => {
                        let hint = closest(n, self.shapes.iter().map(|s| s.name.as_str()));
                        return with_hint("name", pos, format!("there is no shape called '{n}'"), hint);
                    }
                };
                let fields = &self.shapes[id].fields;
                let out = self.inits(ctx, n, fields, fs)?;
                if let Some((_, f)) = fields.iter().enumerate().find(|(i, _)| !out.iter().any(|o| o.0 == *i)) {
                    return err(pos, format!("this {n} is missing '{}'", f.0));
                }
                (Ex::Shape(id, out), Type::Shape(id))
            }
            ExprKind::Launch(n, fs) => {
                self.needs_bodies(ctx, pos, "launch")?;
                let id = match self.kinds.get(n) {
                    Some(Type::Body(id)) => *id,
                    Some(_) => return err_hint(pos, format!("'{n}' is a shape"), format!("make one with '{n} {{ ... }}'")),
                    None => {
                        let hint = closest(n, self.bodies.iter().map(|s| s.name.as_str()));
                        return with_hint("name", pos, format!("there is no body called '{n}'"), hint);
                    }
                };
                (Ex::Launch(id, self.inits(ctx, n, &self.bodies[id].fields, fs)?), Type::Body(id))
            }
            ExprKind::Neg(x) => match self.value(ctx, x)? {
                (x, Type::Whole) => (Ex::NegWhole(Box::new(x), pos), Type::Whole),
                (x, Type::Real) => (Ex::NegReal(Box::new(x)), Type::Real),
                (_, t) => return err(pos, format!("'-' needs a number, but this is {}", self.show(&t))),
            },
            ExprKind::Not(x) => (Ex::Not(Box::new(self.need(ctx, x, &Type::Truth, "'not' needs a truth; it")?)), Type::Truth),
            ExprKind::Binary(op, a, b) => return self.binary(ctx, pos, *op, a, b),
            ExprKind::Call(n, args) => return self.call(ctx, pos, n, args),
            ExprKind::Method(x, n, args) => {
                if let Some(dock) = self.dock_name(ctx, x)? {
                    return self.dock_call(ctx, pos, dock, n, args);
                }
                let (_, t) = self.value(ctx, x)?;
                return match t {
                    Type::Body(_) => err_hint(pos, "bodies can't be called directly", format!("send it a signal: send ....{n}(...)")),
                    _ => err_hint(pos, format!("{} has no actions of its own", self.show(&t)), format!("functions go in front: {n}(...)")),
                };
            }
            ExprKind::Did(dock, name, args) => {
                let (act, _) = self.action(ctx, dock, name)?;
                let Some(args) = args else { return Ok((Ex::Did(act, None), Type::Truth)) };
                let Ex::Dock(_, args, _) = self.dock_call(ctx, pos, act.0, name, args)?.0 else { unreachable!("an action") };
                (Ex::Did(act, Some(args)), Type::Truth)
            }
            ExprKind::Member(x, n) => {
                if let Some(dock) = self.dock_name(ctx, x)? {
                    return err_hint(pos, format!("{dock}.{n} needs brackets"), format!("write it like this: {dock}.{n}(...)"));
                }
                let (x, t) = self.value(ctx, x)?;
                if let (true, Type::Body(id)) = (ctx.test, &t) {
                    // A test sees everything.
                    let fields = &self.bodies[*id].fields;
                    return match fields.iter().position(|f| f.0 == *n) {
                        Some(i) => Ok((Ex::Member(Box::new(x), i), fields[i].1.clone())),
                        None => with_hint("name", pos, format!("{} has no '{n}'", self.show(&t)), closest(n, fields.iter().map(|f| f.0.as_str()))),
                    };
                }
                let (i, t) = self.member(&t, n, pos)?;
                (Ex::Member(Box::new(x), i), t)
            }
            ExprKind::Index(x, i) => {
                let (x, t) = self.value(ctx, x)?;
                let (i, inner) = self.position(ctx, &t, i, pos)?;
                (Ex::Index(Box::new(x), Box::new(i), pos), *inner)
            }
        })
    }

    /// A function for each number in a range. The values for it are worked out first, one after the other.
    fn crew(&self, ctx: &mut Ctx, pos: Pos, call: &Expr, name: &str, a: &Expr, z: &Expr) -> Res<(Ex, Type)> {
        if !std::mem::take(&mut ctx.crew) || ctx.place == Where::Start {
            return err_hint(pos, "a crew needs a line of its own", "write it like this: parts = crew of paint(k) for k in 0 to 7");
        }
        let ExprKind::Call(n, args) = &call.kind else { unreachable!("parsed so") };
        let Some(&function) = self.fn_ids.get(n) else {
            return err_hint(call.pos, format!("'{n}' isn't a function of this program"), "a crew works on a function that you wrote yourself");
        };
        let sig = &self.fns[function];
        let ret = sig.ret.clone();
        if ret == Type::Nothing {
            return err_hint(call.pos, format!("'{n}' doesn't give back anything"), "each of a crew works by itself, so what it made has to come back with 'return'");
        }
        if sig.fails {
            return err_hint(call.pos, format!("'{n}' can fail"), "a crew's function has to deal with that inside, with 'else'");
        }
        self.crews.borrow_mut().push((function, call.pos));
        let first = self.need(ctx, a, &Type::Whole, "the first number")?;
        let last = self.need(ctx, z, &Type::Whole, "the last number")?;
        let slot = |ctx: &mut Ctx, t: Type| {
            ctx.slots.push(("_".into(), t));
            ctx.slots.len() - 1
        };
        let all = Type::List(Box::new(ret.clone()));
        let (from, to, out) = (slot(ctx, Type::Whole), slot(ctx, Type::Whole), slot(ctx, all.clone()));
        ctx.scopes.push(HashMap::new());
        let made = self.create(ctx, pos, name, Type::Whole, true).and_then(|k| Ok((k, self.args(ctx, pos, n, &sig.params, args)?)));
        ctx.scopes.pop();
        let (k, args) = made?;
        let local = |n: usize| Place { root: Root::Local(n), path: vec![] };
        let (mut prepare, mut fill, mut tidy, mut lists) = (vec![], vec![], vec![], vec![]);
        for (t, x) in sig.params.iter().zip(&args) {
            let list = slot(ctx, Type::List(Box::new(t.clone())));
            prepare.push(St::Create(list, Ex::List(t.clone(), vec![])));
            fill.push(St::Add(local(list), x.clone()));
            tidy.push(St::Set(local(list), Ex::List(t.clone(), vec![])));
            lists.push(list);
        }
        prepare.push(St::ForRange(k, Ex::Local(from), Ex::Local(to), fill));
        let one = St::Add(local(out), Ex::Call(function, args, call.pos, false));
        let alone = vec![
            St::Create(out, Ex::List(ret, vec![])),
            St::ForRange(k, Ex::Local(from), Ex::Local(to), vec![one]),
        ];
        ctx.before.push(St::Create(from, first));
        ctx.before.push(St::Create(to, last));
        ctx.before.push(St::Crew(Box::new(core::Crew { out, from, to, function, prepare, lists, tidy, alone })));
        Ok((Ex::Local(out), all))
    }

    fn binary(&self, ctx: &mut Ctx, pos: Pos, op: BinOp, a: &Expr, b: &Expr) -> Res<(Ex, Type)> {
        use BinOp::*;
        if matches!(op, And | Or) {
            let what = format!("each side of '{}'", op.word());
            let x = Box::new(self.need(ctx, a, &Type::Truth, &what)?);
            let y = Box::new(self.need(ctx, b, &Type::Truth, &what)?);
            return Ok((if op == And { Ex::And(x, y) } else { Ex::Or(x, y) }, Type::Truth));
        }
        let (x, t) = self.value(ctx, a)?;
        let (y, u) = self.value(ctx, b)?;
        let (x, y) = (Box::new(x), Box::new(y));
        if op == Add && (t == Type::Text || u == Type::Text) {
            return err_hint(pos, "'+' is only for numbers", "join text like this: \"{first}{second}\"");
        }
        if t != u {
            let hint = match (&t, &u) {
                (Type::Whole, Type::Real) | (Type::Real, Type::Whole) => {
                    Some("write whole numbers with a decimal, like 5.0, or use to_real(...)".into())
                }
                _ => None,
            };
            return with_hint("type", pos, format!("'{}' can't mix {} and {}", op.word(), self.show(&t), self.show(&u)), hint);
        }
        let compare = matches!(op, Eq | Ne | Lt | Le | Gt | Ge);
        Ok(match t {
            Type::Whole if compare => (Ex::WholeCmp(op, x, y), Type::Truth),
            Type::Real if compare => (Ex::RealCmp(op, x, y), Type::Truth),
            Type::Whole => (Ex::WholeOp(op, x, y, pos), Type::Whole),
            Type::Real => (Ex::RealOp(op, x, y, pos), Type::Real),
            _ if matches!(op, Eq | Ne) => (Ex::Same(op == Eq, x, y), Type::Truth),
            _ => return err(pos, format!("'{}' needs numbers, but this is {}", op.word(), self.show(&t))),
        })
    }

    fn call(&self, ctx: &mut Ctx, pos: Pos, name: &str, args: &[Expr]) -> Res<(Ex, Type)> {
        if let Some(&id) = self.fn_ids.get(name) {
            let args = self.args(ctx, pos, name, &self.fns[id].params, args)?;
            return Ok((Ex::Call(id, args, pos, self.fns[id].fails), self.fns[id].ret.clone()));
        }
        if let Some(r) = RAW.iter().find(|r| self.raw && r.0 == name) {
            let args = self.args(ctx, pos, name, &vec![r.1.clone(); r.2], args)?;
            return Ok((Ex::Builtin(Builtin::Raw(r.0), args, pos), r.3.clone()));
        }
        if let Some(w) = SYSTEM.iter().find(|w| self.raw && **w == name) {
            let args = self.args(ctx, pos, name, &vec![Type::Whole; args.len()], args)?;
            return Ok((Ex::Builtin(Builtin::Raw(w), args, pos), Type::Whole));
        }
        if !BUILTINS.contains(&name) {
            let known = self.fn_ids.keys().map(|k| k.as_str()).chain(BUILTINS.iter().copied());
            let known = known.chain(crate::load::LIBRARY_NAMES.iter().copied()).filter(|k| !k.starts_with("lib_"));
            let hint = if name.starts_with("print") {
                Some("to print, add 'dock screen' at the top and use screen.show(...)".into())
            } else {
                closest(name, known)
            };
            return with_hint("name", pos, format!("there is no function called '{name}'"), hint);
        }
        if let ("schema_of", [one]) = (name, args) {
            let found = if let ExprKind::Name(n) = &one.kind { self.shapes.iter().position(|s| s.name == *n) } else { None };
            let Some(n) = found else {
                return err_hint(one.pos, "'schema_of' wants the name of a shape", "schema_of(State), where State is a shape of this program");
            };
            let Some(words) = self.schema(&Type::Shape(n), &mut vec![]) else {
                return err_hint(one.pos, "JSON can't hold everything in this shape", "use text, numbers, truths, lists, tables by text, and shapes of those");
            };
            return Ok((Ex::Text(words.as_str().into()), Type::Text));
        }
        if matches!(name, "to_list" | "part" | "text_of") && !args.is_empty() {
            let depth = ctx.slots.len();
            let (x, t) = self.value(ctx, &args[0])?;
            if let Type::Numbers(kind) = t {
                let more = self.args(ctx, pos, name, if name == "part" { &[Type::Whole, Type::Whole] } else { &[] }, &args[1..])?;
                return Ok(match name {
                    "part" => (self.numbers("fd_part", [vec![x], more].concat(), pos), t),
                    "to_list" if kind.one() == Type::Real => (self.numbers("fd_list", vec![x], pos), Type::List(Box::new(Type::Real))),
                    "to_list" => (self.numbers("fd_list_whole", vec![x], pos), Type::List(Box::new(Type::Whole))),
                    _ if kind == Num::U8 => (self.numbers("fd_text", vec![x], pos), Type::Text),
                    _ => return err(args[0].pos, format!("a text is made from a field of u8, but this is {}", self.show(&t))),
                });
            }
            ctx.slots.truncate(depth);
            if name != "part" {
                return err(args[0].pos, format!("'{name}' works on a field, but this is {}", self.show(&t)));
            }
        }
        let texts = Type::List(Box::new(Type::Text));
        let fixed: Option<(Builtin, Vec<Type>, Type)> = match name {
            "letters" => Some((Builtin::Letters, vec![Type::Text], texts)),
            "split" => Some((Builtin::Split, vec![Type::Text, Type::Text], texts)),
            "join" => Some((Builtin::Join, vec![texts, Type::Text], Type::Text)),
            "code" => Some((Builtin::Code, vec![Type::Text], Type::Whole)),
            "letter" => Some((Builtin::Letter, vec![Type::Whole], Type::Text)),
            "find" => Some((Builtin::Find, vec![Type::Text, Type::Text], Type::Whole)),
            "trim" => Some((Builtin::Trim, vec![Type::Text], Type::Text)),
            "starts" => Some((Builtin::Starts, vec![Type::Text, Type::Text], Type::Truth)),
            "ends" => Some((Builtin::Ends, vec![Type::Text, Type::Text], Type::Truth)),
            "part" => Some((Builtin::Part, vec![Type::Text, Type::Whole, Type::Whole], Type::Text)),
            "lib_byte" => Some((Builtin::ByteAt, vec![Type::Text, Type::Whole], Type::Whole)),
            "lib_cut" => Some((Builtin::Cut, vec![Type::Text, Type::Whole, Type::Whole], Type::Text)),
            "lib_stop" => Some((Builtin::Stop, vec![Type::Text, Type::Whole], Type::Whole)),
            "is_whole" => Some((Builtin::IsWhole, vec![Type::Text], Type::Truth)),
            "is_number" => Some((Builtin::IsNumber, vec![Type::Text], Type::Truth)),
            "round" => Some((Builtin::Round, vec![Type::Real], Type::Whole)),
            "sqrt" => Some((Builtin::Sqrt, vec![Type::Real], Type::Real)),
            "sin" => Some((Builtin::Sin, vec![Type::Real], Type::Real)),
            "cos" => Some((Builtin::Cos, vec![Type::Real], Type::Real)),
            _ => None,
        };
        if let Some((b, types, ret)) = fixed {
            return Ok((Ex::Builtin(b, self.args(ctx, pos, name, &types, args)?, pos), ret));
        }
        let count = if matches!(name, "min" | "max" | "has") { 2 } else { 1 };
        if args.len() != count {
            let s = if count == 1 { "" } else { "s" };
            return err(pos, format!("'{name}' takes {count} value{s}, but got {}", args.len()));
        }
        let (x, t) = self.value(ctx, &args[0])?;
        let mut xs = vec![x];
        if name == "has" && t == Type::Text {
            xs.push(self.need(ctx, &args[1], &t, "what to look for in this text")?);
            let found = Ex::Builtin(Builtin::Find, xs, pos);
            return Ok((Ex::WholeCmp(BinOp::Ge, Box::new(found), Box::new(Ex::Whole(0))), Type::Truth));
        }
        if name == "sort" || name == "to_json" {
            let kind = self.show(&t).replace(' ', "_");
            let function = match (name, &t) {
                ("sort", Type::List(inner)) => format!("lib_sort_{}", self.show(inner)),
                ("sort", _) => String::new(),
                _ => format!("lib_to_json_{kind}"),
            };
            let Some(&id) = self.fn_ids.get(&function) else {
                return if name == "sort" {
                    let message = format!("'sort' works on lists of text, whole and real, but this is {}", self.show(&t));
                    err(args[0].pos, message)
                } else {
                    let message = format!("'to_json' can't write out {}", self.show(&t));
                    err_hint(args[0].pos, message, "put it in a shape of text, numbers, truths, lists, tables and shapes")
                };
            };
            return Ok((Ex::Call(id, xs, pos, false), self.fns[id].ret.clone()));
        }
        if name == "has" {
            let (key, what) = match &t {
                Type::List(inner) => (&**inner, "what to look for in this list"),
                Type::Table(key, _) => (&**key, "a key of this table"),
                _ => return err(args[0].pos, format!("'has' looks in a text, list or table, but this is {}", self.show(&t))),
            };
            xs.push(self.need(ctx, &args[1], key, what)?);
            return Ok((Ex::Builtin(Builtin::Has, xs, pos), Type::Truth));
        }
        if let ("keys", Type::Table(key, _)) = (name, &t) {
            return Ok((Ex::Builtin(Builtin::Keys, xs, pos), Type::List(key.clone())));
        }
        if count == 2 {
            xs.push(self.need(ctx, &args[1], &t, &format!("value 2 of '{name}'"))?);
        }
        let (b, ret) = match (name, &t) {
            ("length", Type::Text | Type::List(_) | Type::Table(..) | Type::Numbers(_)) => (Builtin::Length, Type::Whole),
            ("to_whole", Type::Text) => (Builtin::TextToWhole, Type::Whole),
            ("to_whole", Type::Real) => (Builtin::RealToWhole, Type::Whole),
            ("to_real", Type::Text) => (Builtin::TextToReal, Type::Real),
            ("to_real", Type::Whole) => (Builtin::WholeToReal, Type::Real),
            ("abs", Type::Whole) => (Builtin::AbsWhole, Type::Whole),
            ("abs", Type::Real) => (Builtin::AbsReal, Type::Real),
            ("min", Type::Whole) => (Builtin::MinWhole, Type::Whole),
            ("min", Type::Real) => (Builtin::MinReal, Type::Real),
            ("max", Type::Whole) => (Builtin::MaxWhole, Type::Whole),
            ("max", Type::Real) => (Builtin::MaxReal, Type::Real),
            _ => return err(args[0].pos, format!("'{name}' doesn't work on {}", self.show(&t))),
        };
        Ok((Ex::Builtin(b, xs, pos), ret))
    }

    fn dock_call(&self, ctx: &mut Ctx, pos: Pos, dock: &str, name: &str, args: &[Expr]) -> Res<(Ex, Type)> {
        match (dock, name) {
            ("screen", "show" | "write") => {
                if args.len() != 1 {
                    return err_hint(
                        pos,
                        format!("screen.{name} takes 1 value, but got {}", args.len()),
                        "put several values in one text: \"{a} and {b}\"",
                    );
                }
                let x = self.value(ctx, &args[0])?.0;
                let kind = if name == "show" { Dock::ScreenShow } else { Dock::ScreenWrite };
                Ok((Ex::Dock(kind, vec![x], pos), Type::Nothing))
            }
            ("keyboard", "ask") => {
                let args = self.args(ctx, pos, "keyboard.ask", &[Type::Text], args)?;
                Ok((Ex::Dock(Dock::KeyboardAsk, args, pos), Type::Text))
            }
            ("clock", "now") => {
                let args = self.args(ctx, pos, "clock.now", &[], args)?;
                Ok((Ex::Dock(Dock::ClockNow, args, pos), Type::Whole))
            }
            ("clock", "local") => {
                self.native.set(true);
                self.uses.borrow_mut().insert("clock.local");
                let args = self.args(ctx, pos, "clock.local", &[], args)?;
                Ok((Ex::Dock(Dock::ClockLocal, args, pos), Type::Whole))
            }
            ("dice", "roll") => {
                let args = self.args(ctx, pos, "dice.roll", &[Type::Whole, Type::Whole], args)?;
                Ok((Ex::Dock(Dock::DiceRoll, args, pos), Type::Whole))
            }
            _ if PHONE.iter().any(|p| p.1 == dock && p.2 == name) => {
                let (function, _, _, takes, _) = PHONE.iter().find(|p| p.1 == dock && p.2 == name).unwrap();
                let mut takes = takes.to_vec();
                for (n, t) in takes.iter_mut().enumerate().filter(|(_, t)| **t == Type::Nothing) {
                    *t = if ["wg_buttons", "mu_remove_all"].contains(function) {
                        Type::List(Box::new(Type::Whole))
                    } else if *function == "ph_tell" && n == 3 {
                        words(Type::Whole)
                    } else if ["tools", "portal", "music"].contains(&dock) {
                        Type::List(Box::new(Type::Text))
                    } else if dock == "forge" {
                        Type::List(Box::new(Type::Numbers(Num::F32)))
                    } else if dock == "canvas" {
                        Type::List(Box::new(Type::Whole))
                    } else {
                        words(Type::Text)
                    };
                }
                let args = self.args(ctx, pos, &format!("{dock}.{name}"), &takes, args)?;
                // Waiting needs nothing special, and pins mean another kind of program.
                if !["tm_wait", "tm_ticks"].contains(function) && dock != "dice" && dock != "pins" && dock != "sensors" && dock != "motors" && dock != "lights" && dock != "display" && dock != "wifi" && *function != "fl_card" && *function != "fl_format" {
                    self.native.set(true);
                }
                self.uses.borrow_mut().insert(*function);
                Ok((Ex::Dock(Dock::Phone(function, NEEDS_FILE.contains(function)), args, pos), phone_result(function)))
            }
            ("files", _) if FILES.iter().any(|f| f.0 == name) => {
                let (_, kind, count, ret) = FILES.iter().find(|f| f.0 == name).unwrap();
                self.uses.borrow_mut().insert("files");
                if *kind == Dock::FilesMove {
                    self.uses.borrow_mut().insert("files.move");
                }
                let args = self.args(ctx, pos, &format!("files.{name}"), &vec![Type::Text; *count], args)?;
                let ret = if *kind == Dock::FilesList { Type::List(Box::new(Type::Text)) } else { ret.clone() };
                Ok((Ex::Dock(*kind, args, pos), ret))
            }
            _ => {
                let can = DOCKS.iter().find(|d| d.0 == dock).unwrap().1;
                err_hint(pos, format!("the {dock} dock has no '{name}'"), format!("it has: {can}"))
            }
        }
    }
}

/// Editors show this list, so nothing may be missing or left over.
#[test]
fn list_of_actions() {
    let (actions, signals) = include_str!("actions.txt").split_once("\n\n").unwrap();
    let names = |part: &str| -> Vec<String> {
        let mut names: Vec<String> = part.lines().map(|l| l.split('(').next().unwrap().into()).collect();
        assert!(names.is_sorted());
        names.retain(|n| n.contains('.'));
        names
    };
    let mut have: Vec<String> = PHONE.iter().map(|p| format!("{}.{}", p.1, p.2)).collect();
    have.extend(FILES.iter().map(|f| format!("files.{}", f.0)));
    have.extend(["clock.local", "clock.now", "dice.roll", "keyboard.ask", "screen.show", "screen.write"].map(String::from));
    have.sort();
    assert_eq!(names(actions), have);
    let mut have: Vec<String> = DOCK_SIGNALS.iter().map(|s| format!("{}.{}", s.0, s.1)).collect();
    have.sort();
    assert_eq!(names(signals), have);
}
