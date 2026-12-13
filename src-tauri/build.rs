fn main() {
    // The reports webhook (src/report.rs) comes only from the build scripts' environment, never
    // from a file in the repository: a change of it rebuilds the crate.
    println!("cargo:rerun-if-env-changed=SHIELDSIX_FLUXER_WEBHOOK");
    tauri_build::build()
}
