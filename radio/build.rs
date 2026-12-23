//! Leaves the end of the memory to the program written in Perigree.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
}
