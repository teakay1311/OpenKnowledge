use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=native/macos_pdf_vision.m");
        let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
        let obj_path = out_dir.join("macos_pdf_vision.o");
        let lib_path = out_dir.join("libmacos_pdf_vision.a");

        let status = Command::new("clang")
            .args([
                "-fobjc-arc",
                "-O2",
                "-c",
                "native/macos_pdf_vision.m",
                "-o",
                obj_path.to_str().unwrap(),
            ])
            .status()
            .expect("failed to execute clang for macos_pdf_vision.m");
        assert!(status.success(), "clang compilation of macos_pdf_vision.m failed");

        let ar_status = Command::new("ar")
            .args([
                "rcs",
                lib_path.to_str().unwrap(),
                obj_path.to_str().unwrap(),
            ])
            .status()
            .expect("failed to execute ar");
        assert!(ar_status.success(), "ar archiving of libmacos_pdf_vision.a failed");

        println!("cargo:rustc-link-search=native={}", out_dir.display());
        println!("cargo:rustc-link-lib=static=macos_pdf_vision");
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=framework=PDFKit");
        println!("cargo:rustc-link-lib=framework=Vision");
        println!("cargo:rustc-link-lib=framework=CoreGraphics");
        println!("cargo:rustc-link-lib=framework=ImageIO");
        println!("cargo:rustc-link-lib=framework=UniformTypeIdentifiers");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }

    tauri_build::build()
}
