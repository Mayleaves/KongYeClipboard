fn main() {
    // Rebuild the Windows resources even when only the icon artwork changes.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/winpaste.png");
    tauri_build::build()
}
