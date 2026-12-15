// include_dir! does not tell Cargo to rebuild when the embedded files change,
// so do it here: editing anything under content/ rebuilds the catalog.
fn main() {
    println!("cargo:rerun-if-changed=../../content");
}
