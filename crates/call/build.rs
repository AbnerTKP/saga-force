//! No Linux, a libwebrtc pergunta ao sistema o que transmitir por estas três, e não as liga sozinha.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|sistema| sistema == "linux") {
        for biblioteca in ["gio-2.0", "gobject-2.0", "glib-2.0"] {
            println!("cargo:rustc-link-lib=dylib={biblioteca}");
        }
    }
}
