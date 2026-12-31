//! Script de compilación condicional para `xm6-transport`.
//!
//! En **macOS** compila el puente nativo Objective-C `native/macos_rfcomm.m` con ARC y enlaza
//! los frameworks `Foundation` e `IOBluetooth`. En Linux, Windows y Android no compila código C/ObjC.

fn main() {
    println!("cargo:rerun-if-changed=native/macos_rfcomm.m");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "macos" {
        cc::Build::new()
            .file("native/macos_rfcomm.m")
            .flag("-fobjc-arc")
            .compile("xm6_macos_rfcomm");

        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=framework=IOBluetooth");
    }
}
