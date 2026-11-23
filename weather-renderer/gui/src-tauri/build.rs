#[cfg(feature = "gui-tauri")]
fn main() {
    tauri_build::build()
}

#[cfg(not(feature = "gui-tauri"))]
fn main() {}
