//! Makes the texts and files that Perigree brings along smaller, before they go into it. kept.rs has them.

#[path = "src/deflate.rs"]
#[allow(dead_code)]
mod deflate;

use std::path::Path;

fn main() {
    let to = std::env::var("OUT_DIR").unwrap();
    let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let mut files: Vec<String> = std::fs::read_dir("src").unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    files.retain(|name| name.ends_with(".peri") || name.ends_with(".bin"));
    files.sort();
    let mut paths: Vec<String> = files.iter().map(|name| format!("src/{name}")).collect();
    paths.extend(["SPEC.md", "font/OFL.txt", "licenses/libopus.txt"].map(String::from));
    let mut list = String::from("static ALL: &[(&str, usize, &[u8])] = &[\n");
    for (n, path) in paths.iter().enumerate() {
        println!("cargo::rerun-if-changed={path}");
        let data = std::fs::read(Path::new(&here).join(path)).unwrap();
        let small = deflate::deflate(&data);
        assert!(deflate::inflate(&small, data.len()).as_ref() == Some(&data), "{path}");
        std::fs::write(Path::new(&to).join(format!("{n}.small")), small).unwrap();
        list += &format!("    ({:?}, {}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{n}.small\"))),\n", path.trim_start_matches("src/"), data.len());
    }
    std::fs::write(Path::new(&to).join("kept.rs"), list + "];\n").unwrap();
    println!("cargo::rerun-if-changed=src");
    println!("cargo::rerun-if-changed=build.rs");
}
