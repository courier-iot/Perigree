//! Makes Android app files (APKs): a zip with the compiled program and a
//! description of the app, signed so that phones will install it.

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{DerSignature, SigningKey};
use sha2::{Digest, Sha256};
use std::path::Path;

const LIBRARY: &str = "lib/arm64-v8a/libmain.so";

pub struct App<'a> {
    /// What people see under the icon.
    pub name: &'a str,
    /// What the phone knows it by, like 'com.example.game'.
    pub id: &'a str,
    /// Large, medium and small parts of the version.
    pub version: (u32, u32, u32),
    /// A PNG picture.
    pub icon: &'a [u8],
    /// What it must be allowed to do.
    pub needs: &'a [Need],
    /// Names and contents of files to pack in.
    pub files: &'a [(String, Vec<u8>)],
    /// Programs that this one runs.
    pub tools: &'a [(String, Vec<u8>)],
}

/// Something an app may only do if its description says so.
#[derive(Clone, Copy, PartialEq)]
pub enum Need {
    Music,
    Buzz,
    Web,
    /// Hears what goes to everyone on the Wi-Fi.
    Near,
    Photos,
    Videos,
    Camera,
    Fx,
    /// Shows videos.
    Theater,
    /// Music that goes on out of sight.
    MusicGoesOn,
    WorkGoesOn,
    Notify,
    Install,
    /// Shows other apps on top of itself.
    Look,
    /// What it saves goes into the phone's backup.
    Backup,
    /// The classes from dex.rs.
    Classes,
}

pub const PLAIN_ICON: &[u8] = include_bytes!("icon.png");

/// Say what's wrong with a picture for an icon, if anything.
pub fn icon_problem(png: &[u8]) -> Option<&'static str> {
    let side = |at: usize| png.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
    let (Some(wide), Some(high)) = (side(16), side(20)) else { return Some("isn't a PNG picture") };
    if !png.starts_with(b"\x89PNG\r\n\x1A\n") || &png[12..16] != b"IHDR" {
        Some("isn't a PNG picture")
    } else if wide != high {
        Some("isn't square")
    } else if !(48..=1024).contains(&wide) {
        Some("must be 48 to 1024 dots wide")
    } else if png.len() > 4 << 20 {
        Some("is larger than 4 MB")
    } else {
        None
    }
}

/// Put an app together.
pub fn make(app: &App, library: &[u8], key: &Key) -> Vec<u8> {
    let mut zip = Zip::default();
    zip.add("AndroidManifest.xml", &manifest(app), 4);
    zip.add(LIBRARY, library, 16384);
    for (name, program) in app.tools {
        // Android only lets an app run what looks like a library.
        zip.add(&format!("lib/arm64-v8a/lib{name}.so"), program, 16384);
    }
    if app.needs.contains(&Need::Classes) {
        zip.add("classes.dex", &crate::dex::file(), 4);
    }
    zip.add("res/icon.xml", &round_icon(), 4);
    zip.add("res/icon.png", app.icon, 4);
    zip.add("resources.arsc", &resources(), 4);
    zip.add("assets/font-license.txt", include_bytes!("../font/OFL.txt"), 4);
    for (name, data) in app.files {
        zip.add(&format!("assets/files/{name}"), data, 4);
    }
    let start = zip.out.len();
    let end = Zip::ending(zip.count, zip.list.len(), start);
    let block = signature(&[&zip.out, &zip.list, &end], key);
    let mut out = zip.out;
    out.extend(&block);
    let moved = Zip::ending(zip.count, zip.list.len(), out.len());
    out.extend(&zip.list);
    out.extend(moved);
    out
}

/// The program inside an app that make() put together.
pub fn library_in(apk: &[u8]) -> Option<&[u8]> {
    let two = |at: usize| Some(u16::from_le_bytes(apk.get(at..at + 2)?.try_into().ok()?) as usize);
    let four = |at: usize| Some(u32::from_le_bytes(apk.get(at..at + 4)?.try_into().ok()?) as usize);
    let mut at = 0;
    while apk.get(at..at + 4)? == b"PK\x03\x04" {
        let (size, name, extra) = (four(at + 18)?, two(at + 26)?, two(at + 28)?);
        let start = at + 30 + name + extra;
        let end = start.checked_add(size)?;
        if apk.get(at + 30..at + 30 + name)? == LIBRARY.as_bytes() {
            return apk.get(start..end);
        }
        at = end;
    }
    None
}

// ---- the zip file; nothing in it is compressed ----

#[derive(Default)]
struct Zip {
    out: Vec<u8>,
    /// The list of contents that goes at the end.
    list: Vec<u8>,
    count: usize,
}

fn checksum(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        *t = (0..8).fold(i as u32, |c, _| c >> 1 ^ if c & 1 == 1 { 0xEDB88320 } else { 0 });
    }
    !data.iter().fold(!0, |c, b| c >> 8 ^ table[(c as u8 ^ b) as usize])
}

impl Zip {
    /// Add a file, with its contents starting at a multiple of 'align'.
    fn add(&mut self, name: &str, data: &[u8], align: usize) {
        let at = self.out.len();
        let padding = (at + 30 + name.len()).wrapping_neg() % align;
        let mut about: Vec<u8> = vec![];
        // Version needed, flags, no compression, then the first moment zips know: 1 January 1980.
        let letters = if name.is_ascii() { 0 } else { 0x800 }; // the name is UTF-8
        for n in [10u16, letters, 0, 0, 0x21] {
            about.extend(n.to_le_bytes());
        }
        for n in [checksum(data), data.len() as u32, data.len() as u32] {
            about.extend(n.to_le_bytes());
        }
        about.extend((name.len() as u16).to_le_bytes());

        self.out.extend(b"PK\x03\x04");
        self.out.extend(&about);
        self.out.extend((padding as u16).to_le_bytes());
        self.out.extend(name.as_bytes());
        self.out.resize(self.out.len() + padding, 0);
        self.out.extend(data);

        self.list.extend(b"PK\x01\x02\x0A\x00");
        self.list.extend(&about);
        self.list.extend([0; 12]);
        self.list.extend(b"");
        self.list.extend((at as u32).to_le_bytes());
        self.list.extend(name.as_bytes());
        self.count += 1;
    }

    fn ending(count: usize, list_size: usize, list_at: usize) -> Vec<u8> {
        let mut out = b"PK\x05\x06\0\0\0\0".to_vec();
        out.extend((count as u16).to_le_bytes());
        out.extend((count as u16).to_le_bytes());
        out.extend((list_size as u32).to_le_bytes());
        out.extend((list_at as u32).to_le_bytes());
        out.extend([0, 0]);
        out
    }
}

// ---- the description, in Android's own packed kind of XML ----

enum Is<'a> {
    Text(&'a str),
    Number(u32),
    Bits(u32),
    Truth(bool),
    /// Something from Android itself.
    Built(u32),
}

/// Attributes and the numbers Android knows them by, in the order they must have.
const ATTRIBUTES: &[(&str, u32)] = &[
    ("theme", 0x01010000),
    ("label", 0x01010001),
    ("icon", 0x01010002),
    ("name", 0x01010003),
    ("hasCode", 0x0101000C),
    ("exported", 0x01010010),
    ("process", 0x01010011),
    ("launchMode", 0x0101001D),
    ("screenOrientation", 0x0101001E),
    ("configChanges", 0x0101001F),
    ("value", 0x01010024),
    ("drawable", 0x01010199),
    ("minSdkVersion", 0x0101020C),
    ("versionCode", 0x0101021B),
    ("versionName", 0x0101021C),
    ("targetSdkVersion", 0x01010270),
    ("maxSdkVersion", 0x01010271),
    ("allowBackup", 0x01010280),
    ("required", 0x0101028E),
    ("stopWithTask", 0x0101036A),
    ("extractNativeLibs", 0x010104EA),
    ("usesCleartextTraffic", 0x010104EC),
    ("foregroundServiceType", 0x01010599),
];

struct Xml {
    texts: Vec<String>,
    out: Vec<u8>,
}

const NONE: u32 = u32::MAX;

impl Xml {
    fn text(&mut self, s: &str) -> u32 {
        // Attribute names come first and stay apart from other texts.
        let after = ATTRIBUTES.len();
        if let Some(i) = self.texts[after..].iter().position(|t| t == s) {
            return (after + i) as u32;
        }
        self.texts.push(s.into());
        self.texts.len() as u32 - 1
    }

    fn piece(&mut self, kind: u16, header: u16, body: &[u32]) {
        self.out.extend(kind.to_le_bytes());
        self.out.extend(header.to_le_bytes());
        self.out.extend((8 + body.len() as u32 * 4).to_le_bytes());
        for n in body {
            self.out.extend(n.to_le_bytes());
        }
    }

    fn open(&mut self, tag: &str, attributes: &[(&str, Is)]) {
        let space = self.text("http://schemas.android.com/apk/res/android");
        let tag = self.text(tag);
        let mut body = vec![1, NONE, NONE, tag, 20 << 16 | 20, attributes.len() as u32, 0];
        for (name, is) in attributes {
            let known = ATTRIBUTES.iter().position(|a| a.0 == *name);
            // 'package' is the only one that isn't Android's.
            body.push(if known.is_some() { space } else { NONE });
            body.push(known.map_or_else(|| self.text(name), |k| k as u32));
            let (kind, data) = match is {
                Is::Text(s) => (3, self.text(s)),
                Is::Number(n) => (0x10, *n),
                Is::Bits(n) => (0x11, *n),
                Is::Truth(b) => (0x12, if *b { NONE } else { 0 }),
                Is::Built(n) => (1, *n),
            };
            body.extend([if kind == 3 { data } else { NONE }, kind << 24 | 8, data]);
        }
        self.piece(0x0102, 16, &body);
    }

    fn close(&mut self, tag: &str) {
        let tag = self.text(tag);
        self.piece(0x0103, 16, &[1, NONE, NONE, tag]);
    }

    fn begin() -> Xml {
        let mut x = Xml { texts: ATTRIBUTES.iter().map(|a| a.0.into()).collect(), out: vec![] };
        x.edge(0x0100);
        x
    }

    /// The start or end of everything that uses Android's names.
    fn edge(&mut self, kind: u16) {
        let prefix = self.text("android");
        let space = self.text("http://schemas.android.com/apk/res/android");
        self.piece(kind, 16, &[1, NONE, prefix, space]);
    }

    fn finish(mut self) -> Vec<u8> {
        self.edge(0x0101);
        let mut body = text_pool(&self.texts);
        for n in [0x00080180, 8 + ATTRIBUTES.len() as u32 * 4] {
            body.extend(n.to_le_bytes());
        }
        for a in ATTRIBUTES {
            body.extend(a.1.to_le_bytes());
        }
        body.extend(&self.out);
        let mut out = 0x00080003u32.to_le_bytes().to_vec();
        out.extend((8 + body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }
}

fn manifest(app: &App) -> Vec<u8> {
    let (large, medium, small) = app.version;
    let code = large * 1_000_000 + medium * 1000 + small;
    let mut x = Xml::begin();
    x.open(
        "manifest",
        &[
            ("versionCode", Is::Number(code)),
            ("versionName", Is::Text(&format!("{large}.{medium}.{small}"))),
            ("package", Is::Text(app.id)),
        ],
    );
    // Works from Android 7 on.
    x.open("uses-sdk", &[("minSdkVersion", Is::Number(24)), ("targetSdkVersion", Is::Number(34))]);
    x.close("uses-sdk");
    let mut permission = |name: &str, until: Option<u32>| {
        let name = format!("android.permission.{name}");
        let mut about = vec![("name", Is::Text(&name))];
        about.extend(until.map(|n| ("maxSdkVersion", Is::Number(n))));
        x.open("uses-permission", &about);
        x.close("uses-permission");
    };
    if app.needs.contains(&Need::Music) {
        permission("READ_MEDIA_AUDIO", None);
    }
    if app.needs.contains(&Need::Photos) {
        permission("READ_MEDIA_IMAGES", None);
    }
    if app.needs.contains(&Need::Videos) {
        permission("READ_MEDIA_VIDEO", None);
    }
    if app.needs.contains(&Need::Camera) {
        permission("CAMERA", None);
    }
    if app.needs.contains(&Need::Fx) {
        permission("MODIFY_AUDIO_SETTINGS", None);
    }
    if [Need::Music, Need::Photos, Need::Videos].iter().any(|n| app.needs.contains(n)) {
        permission("READ_EXTERNAL_STORAGE", Some(32));
    }
    // What an app shows on top of itself may want to talk to others too.
    if app.needs.contains(&Need::Near) || app.needs.contains(&Need::Look) {
        permission("CHANGE_WIFI_MULTICAST_STATE", None);
    }
    if app.needs.contains(&Need::Buzz) {
        permission("VIBRATE", None);
    }
    if app.needs.contains(&Need::Web) {
        permission("INTERNET", None);
    }
    let has = |n: Need| app.needs.contains(&n);
    let goes_on = has(Need::MusicGoesOn) || has(Need::WorkGoesOn);
    if goes_on {
        permission("FOREGROUND_SERVICE", None);
        permission("WAKE_LOCK", None);
    }
    if has(Need::MusicGoesOn) {
        permission("FOREGROUND_SERVICE_MEDIA_PLAYBACK", None);
    }
    if has(Need::WorkGoesOn) {
        permission("FOREGROUND_SERVICE_DATA_SYNC", None);
    }
    if goes_on || has(Need::Notify) {
        permission("POST_NOTIFICATIONS", None);
    }
    if has(Need::Install) {
        permission("REQUEST_INSTALL_PACKAGES", None);
    }
    if has(Need::Camera) {
        // Phones without one may still have the app.
        for name in ["android.hardware.camera", "android.hardware.camera.autofocus"] {
            x.open("uses-feature", &[("name", Is::Text(name)), ("required", Is::Truth(false))]);
            x.close("uses-feature");
        }
    }
    let classes = has(Need::Classes);
    x.open(
        "application",
        &[
            ("label", Is::Text(app.name)),
            ("icon", Is::Built(ICON)),
            ("hasCode", Is::Truth(classes)),
            // Otherwise, phones copy what an app saves to Google.
            ("allowBackup", Is::Truth(app.needs.contains(&Need::Backup))),
            ("extractNativeLibs", Is::Truth(true)),
            // Programs may also talk to things at home, which rarely have certificates.
            ("usesCleartextTraffic", Is::Truth(app.needs.contains(&Need::Web))),
        ],
    );
    x.open(
        "activity",
        &[
            ("theme", Is::Built(0x01030129)), // Theme.DeviceDefault.NoActionBar
            ("label", Is::Text(app.name)),
            ("name", Is::Text(if classes { "app.perigree.Main" } else { "android.app.NativeActivity" })),
            ("exported", Is::Truth(true)),
            // There is only ever one, also when a notification opens it.
            ("launchMode", Is::Number(2)),
            // Turning the phone and the like only redraws the app, never restarts it.
            ("configChanges", Is::Bits(0x5000FFFF)),
        ],
    );
    x.open("meta-data", &[("name", Is::Text("android.app.lib_name")), ("value", Is::Text("main"))]);
    x.close("meta-data");
    x.open("intent-filter", &[]);
    x.open("action", &[("name", Is::Text("android.intent.action.MAIN"))]);
    x.close("action");
    x.open("category", &[("name", Is::Text("android.intent.category.LAUNCHER"))]);
    x.close("category");
    x.close("intent-filter");
    x.close("activity");
    if has(Need::Look) {
        x.open(
            "activity",
            &[
                ("theme", Is::Built(0x01030129)),
                ("label", Is::Text(app.name)),
                ("name", Is::Text("app.perigree.Look")),
                ("exported", Is::Truth(false)),
                // Apart from the app itself, so that neither can harm the other.
                ("process", Is::Text(":look")),
                ("configChanges", Is::Bits(0x5000FFFF)),
            ],
        );
        x.open("meta-data", &[("name", Is::Text("android.app.lib_name")), ("value", Is::Text("main"))]);
        x.close("meta-data");
        x.close("activity");
    }
    if has(Need::Theater) {
        x.open(
            "activity",
            &[
                ("theme", Is::Built(0x0103000A)), // Theme.Black.NoTitleBar.Fullscreen
                ("label", Is::Text(app.name)),
                ("name", Is::Text("app.perigree.Theater")),
                ("exported", Is::Truth(false)),
                ("screenOrientation", Is::Number(4)), // as the phone is held
                ("configChanges", Is::Bits(0x5000FFFF)),
            ],
        );
        x.close("activity");
    }
    if goes_on {
        let kinds = 2 * has(Need::MusicGoesOn) as u32 + has(Need::WorkGoesOn) as u32;
        x.open(
            "service",
            &[
                ("name", Is::Text("app.perigree.Keeper")),
                ("exported", Is::Truth(false)),
                // Swiping the app away ends it.
                ("stopWithTask", Is::Truth(true)),
                ("foregroundServiceType", Is::Bits(kinds)),
            ],
        );
        x.close("service");
    }
    if has(Need::Notify) {
        x.open("receiver", &[("name", Is::Text("app.perigree.Bell")), ("exported", Is::Truth(false))]);
        x.close("receiver");
    }
    if has(Need::Install) {
        x.open("receiver", &[("name", Is::Text("app.perigree.Answer")), ("exported", Is::Truth(false))]);
        x.close("receiver");
    }
    x.close("application");
    x.close("manifest");
    x.finish()
}

// ---- the icon ----

/// How the app refers to its icon, and the icon to its picture.
const ICON: u32 = 0x7F010000;
const PICTURE: u32 = 0x7F010001;

/// Since Android 8, phones cut icons to a shape of their own. This lets the
/// picture fill that shape.
fn round_icon() -> Vec<u8> {
    let mut x = Xml::begin();
    x.open("adaptive-icon", &[]);
    x.open("background", &[("drawable", Is::Built(PICTURE))]);
    x.close("background");
    x.open("foreground", &[("drawable", Is::Built(0x0106000D))]); // nothing at all
    x.close("foreground");
    x.close("adaptive-icon");
    x.finish()
}

/// The table that says which files the icon and picture are.
fn resources() -> Vec<u8> {
    let four = |n: usize| (n as u32).to_le_bytes();
    let chunk = |kind: u16, header: u16, body: &[u8]| {
        [&kind.to_le_bytes()[..], &header.to_le_bytes(), &four(body.len() + 8), body].concat()
    };
    let files = text_pool(&["res/icon.png".into(), "res/icon.xml".into()]);
    let kinds = text_pool(&["mipmap".into()]);
    let names = text_pool(&["icon".into(), "picture".into()]);

    // Which file each has, for screens of some density and Android versions from some version.
    let version = |density: u16, from: u16, files: [Option<usize>; 2]| {
        let mut about = vec![0u8; 64];
        about[0] = 64;
        about[14..16].copy_from_slice(&density.to_le_bytes());
        about[24..26].copy_from_slice(&from.to_le_bytes());
        let mut places = vec![];
        let mut entries: Vec<u8> = vec![];
        for (name, file) in files.iter().enumerate() {
            let Some(file) = file else {
                places.extend(four(NONE as usize));
                continue;
            };
            places.extend(four(entries.len()));
            entries.extend([8, 0, 0, 0]);
            entries.extend(four(name));
            entries.extend([8, 0, 0, 3]);
            entries.extend(four(*file));
        }
        let start = 84 + places.len();
        chunk(0x0201, 84, &[&[1, 0, 0, 0][..], &four(2), &four(start), &about, &places, &entries].concat())
    };
    let mut package = four(0x7F).to_vec();
    package.resize(4 + 256, 0);
    for (i, c) in "app".encode_utf16().enumerate() {
        package[4 + i * 2..6 + i * 2].copy_from_slice(&c.to_le_bytes());
    }
    for n in [288, 1, 288 + kinds.len(), 2, 0] {
        package.extend(four(n));
    }
    package.extend(&kinds);
    package.extend(&names);
    package.extend(chunk(0x0202, 16, &[&[1, 0, 0, 0][..], &four(2), &four(0x500), &four(0)].concat()));
    package.extend(version(640, 0, [Some(0), Some(0)]));
    package.extend(version(0xFFFE, 26, [Some(1), None]));
    chunk(2, 12, &[&four(1)[..], &files, &chunk(0x0200, 288, &package)].concat())
}

/// A list of texts, as both kinds of file above store them.
fn text_pool(texts: &[String]) -> Vec<u8> {
    let mut pool: Vec<u8> = vec![];
    let mut places = vec![];
    for t in texts {
        places.push(pool.len() as u32);
        let units: Vec<u16> = t.encode_utf16().collect();
        for u in [units.len() as u16].iter().chain(&units).chain(&[0]) {
            pool.extend(u.to_le_bytes());
        }
    }
    pool.resize(pool.len().next_multiple_of(4), 0);
    let count = texts.len() as u32;
    let texts_at = 28 + count * 4;
    let mut out: Vec<u8> = vec![];
    for n in [0x001C0001, texts_at + pool.len() as u32, count, 0, 0, texts_at, 0].iter().chain(&places) {
        out.extend(n.to_le_bytes());
    }
    out.extend(&pool);
    out
}

// ---- the signing key ----

/// Proves that updates to an app come from the same person.
pub struct Key {
    key: SigningKey,
    /// Whether it was only just made.
    pub new: bool,
}

const KEY_START: &str = "perigree android key 1\n";

impl Key {
    /// Read the key from its file, or make one if there is no file yet.
    pub fn at(path: &Path) -> Result<Key, String> {
        let show = path.display();
        match std::fs::read_to_string(path) {
            Ok(s) => Key::read(&s)
                .map(|key| Key { key, new: false })
                .ok_or(format!("{show} isn't a Perigree signing key, or it is damaged")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let key = Key::fresh()?;
                Key::save(path, &key).map_err(|e| format!("I can't write the signing key {show}: {e}"))?;
                Ok(Key { key, new: true })
            }
            Err(e) => Err(format!("I can't read the signing key {show}: {e}")),
        }
    }

    fn read(s: &str) -> Option<SigningKey> {
        let hex = s.replace("\r\n", "\n").replacen("perigee", "perigree", 1).strip_prefix(KEY_START)?.trim().to_string();
        if hex.len() != 64 || !hex.is_ascii() {
            return None;
        }
        let bytes: Option<Vec<u8>> =
            (0..32).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()).collect();
        SigningKey::from_slice(&bytes?).ok()
    }

    fn fresh() -> Result<SigningKey, String> {
        loop {
            let mut bytes = [0u8; 32];
            getrandom::getrandom(&mut bytes).map_err(|e| format!("this computer gave no random numbers: {e}"))?;
            // Almost every number works; the few that don't are refused here.
            if let Ok(key) = SigningKey::from_slice(&bytes) {
                return Ok(key);
            }
        }
    }

    fn save(path: &Path, key: &SigningKey) -> std::io::Result<()> {
        use std::io::Write;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut how = std::fs::OpenOptions::new();
        how.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
        let hex: String = key.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
        how.open(path)?.write_all(format!("{KEY_START}{hex}\n").as_bytes())
    }

    fn sign(&self, data: &[u8]) -> Vec<u8> {
        let s: DerSignature = self.key.sign(data);
        s.as_bytes().to_vec()
    }

    /// The public half, in the form certificates use.
    fn public(&self) -> Vec<u8> {
        let point = self.key.verifying_key().to_encoded_point(false);
        let kind = der(0x30, &[&[6, 7, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 2, 1], &[6, 8, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 3, 1, 7]]);
        der(0x30, &[&kind, &der(3, &[&[0], point.as_bytes()])])
    }

    /// A certificate that this key signs for itself, which is what Android expects.
    fn certificate(&self) -> Vec<u8> {
        let method = der(0x30, &[&[6, 8, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 4, 3, 2]]);
        let label = der(0x30, &[&[6, 3, 0x55, 4, 3], &der(12, &[b"Perigree app"])]);
        let who = der(0x30, &[&der(0x31, &[&label])]);
        let when = der(0x30, &[&der(0x17, &[b"200101000000Z"]), &der(0x18, &[b"21200101000000Z"])]);
        let facts = der(
            0x30,
            &[&der(0xA0, &[&[2, 1, 2]]), &[2, 1, 1], &method, &who, &when, &who, &self.public()],
        );
        let signature = self.sign(&facts);
        der(0x30, &[&facts, &method, &der(3, &[&[0], &signature])])
    }
}

/// One item in the format of certificates: its kind, its length, its contents.
fn der(kind: u8, parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    let mut out = vec![kind];
    match body.len() {
        n if n < 128 => out.push(n as u8),
        n if n < 256 => out.extend([0x81, n as u8]),
        n => out.extend([0x82, (n >> 8) as u8, n as u8]),
    }
    out.extend(body);
    out
}

// ---- signing, by Android's 'APK Signature Scheme v2' ----

/// Some bytes with their length in front.
fn sized(parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    [&(body.len() as u32).to_le_bytes()[..], &body].concat()
}

fn signature(parts: &[&[u8]], key: &Key) -> Vec<u8> {
    const METHOD: [u8; 4] = 0x0201u32.to_le_bytes(); // ECDSA with SHA-256
    let mut prints = vec![];
    for chunk in parts.iter().flat_map(|p| p.chunks(1 << 20)) {
        let mut h = Sha256::new();
        h.update([0xA5]);
        h.update((chunk.len() as u32).to_le_bytes());
        h.update(chunk);
        prints.push(h.finalize());
    }
    let mut h = Sha256::new();
    h.update([0x5A]);
    h.update((prints.len() as u32).to_le_bytes());
    prints.iter().for_each(|p| h.update(p));
    let print = h.finalize();

    let signed = [
        sized(&[&sized(&[&METHOD, &sized(&[&print])])]),
        sized(&[&sized(&[&key.certificate()])]),
        sized(&[]),
    ]
    .concat();
    let signature = key.sign(&signed);
    let signer = [
        sized(&[&signed]),
        sized(&[&sized(&[&METHOD, &sized(&[&signature])])]),
        sized(&[&key.public()]),
    ]
    .concat();
    let value = sized(&[&sized(&[&signer])]);

    let mut pair = (value.len() as u64 + 4).to_le_bytes().to_vec();
    pair.extend(0x7109871Au32.to_le_bytes());
    pair.extend(value);
    let size = (pair.len() as u64 + 24).to_le_bytes();
    [&size[..], &pair, &size, b"APK Sig Block 42"].concat()
}
