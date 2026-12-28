mod pixelshift_build;

fn main() {
    println!("cargo:rerun-if-changed=icons");
    pixelshift_build::build();
    tauri_build::build()
}
