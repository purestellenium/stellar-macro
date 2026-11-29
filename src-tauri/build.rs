fn main() {
    // The icon is compiled into the exe; rebuild when it changes.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
