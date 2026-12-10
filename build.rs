// Links gdiplus and dwmapi. The rustup GNU toolchain ships no libgdiplus.a / libdwmapi.a,
// but GNU ld accepts a DLL as a link input, so on gnu we link the System32 DLLs by absolute
// path. That is acceptable because the app is Windows-only. On msvc the normal import libs exist.
// CARGO_CFG_TARGET_ENV is used because cfg!() in a build script describes the host.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let libs = ["gdiplus", "dwmapi"];
    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("gnu") => {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            for lib in libs {
                println!("cargo:rustc-link-arg={root}/System32/{lib}.dll");
            }
        }
        _ => {
            for lib in libs {
                println!("cargo:rustc-link-lib={lib}");
            }
        }
    }
}
