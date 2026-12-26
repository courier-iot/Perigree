//! What Perigree brings along for the programs it makes: support code, letters, and the parts for Wi-Fi.
//! build.rs made it smaller; it gets its size back when it is needed.

use crate::deflate::inflate;
use std::collections::HashMap;
use std::sync::Mutex;

include!(concat!(env!("OUT_DIR"), "/kept.rs"));

static OPEN: Mutex<Option<HashMap<String, &'static [u8]>>> = Mutex::new(None);

/// Some of them behind each other, separated by spaces.
pub fn bytes(names: &str) -> &'static [u8] {
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    open.get_or_insert_with(HashMap::new).entry(names.to_string()).or_insert_with(|| {
        let one = |name: &str| {
            let (_, size, small) = ALL.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("there is no {name}"));
            inflate(small, *size).expect("it was right when it was made")
        };
        // They stay for as long as we run.
        names.split(' ').flat_map(one).collect::<Vec<u8>>().leak()
    })
}

pub fn text(names: &str) -> &'static str {
    std::str::from_utf8(bytes(names)).expect("a text")
}
