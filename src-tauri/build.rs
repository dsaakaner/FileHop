fn main() {
    tauri_build::build();

    // Test binaries link the Tauri runtime, which uses TaskDialogIndirect.
    // Without a Common-Controls v6 manifest Windows loads comctl32 v5 and the
    // test process fails with STATUS_ENTRYPOINT_NOT_FOUND before running.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("test.manifest");
        println!("cargo:rustc-link-arg-tests=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-tests=/MANIFESTINPUT:{}",
            manifest.display()
        );
    }
}
