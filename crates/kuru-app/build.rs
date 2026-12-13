use std::path::Path;

fn main() {
    if std::env::var("TARGET").is_ok_and(|t| t.contains("windows")) {
        let manifest_path = "../../assets/windows/app.manifest";
        let icon_path = "../../assets/windows/app.ico";

        // Declare deterministic Cargo rebuild triggers
        println!("cargo:rerun-if-changed={}", manifest_path);
        println!("cargo:rerun-if-changed={}", icon_path);
        println!("cargo:rerun-if-changed=build.rs");

        // Verify assets exist prior to compiler invocation
        assert!(
            Path::new(manifest_path).exists(),
            "Missing required Windows manifest: {}",
            manifest_path
        );
        assert!(
            Path::new(icon_path).exists(),
            "Missing required Windows icon: {}",
            icon_path
        );

        let mut res = winresource::WindowsResource::new();
        res.set_manifest_file(manifest_path);
        res.set_icon(icon_path);
        res.set("ProductName", "Kuru Browser");
        res.set("FileDescription", "Kuru Browser");
        res.set("LegalCopyright", "Copyright (c) 2026 Kuru Browser Contributors");

        if let Err(e) = res.compile() {
            eprintln!("Failed to compile Windows resources: {}", e);
            std::process::exit(1);
        }
    }
}
