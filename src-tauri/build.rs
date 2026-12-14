fn main() {
    println!("cargo:rerun-if-env-changed=HUNIT_PROXY_URL");
    tauri_build::build()
}
