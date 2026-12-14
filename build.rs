fn main() {
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:app.manifest");
    println!("cargo:rerun-if-changed=app.manifest");
}
