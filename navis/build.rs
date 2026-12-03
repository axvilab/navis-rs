// Rebuild when a view, an asset or a translation changes: they are embedded in the crate.
fn main() {
    println!("cargo::rerun-if-changed=resources/views");
    println!("cargo::rerun-if-changed=public");
    println!("cargo::rerun-if-changed=lang");
}
