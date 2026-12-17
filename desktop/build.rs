// Platform build hooks:
// - Windows: embeds the app icon in the executable.
// - macOS: compiles `src/macos_auth.m` and links `LocalAuthentication.framework`
//   for native in-process Touch ID / Apple Watch authentication.
fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        embed_resource::compile("packaging/windows/mark.rc", embed_resource::NONE).manifest_optional().ok();
    } else if target_os == "macos" {
        println!("cargo:rerun-if-changed=src/macos_auth.m");
        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR is set by Cargo");
        let obj = format!("{out_dir}/macos_auth.o");
        let lib = format!("{out_dir}/libmacos_auth.a");

        let status = std::process::Command::new("/usr/bin/clang")
            .args(["-c", "-fobjc-arc", "-O2", "src/macos_auth.m", "-o", &obj])
            .status()
            .expect("failed to run clang for macos_auth.m");
        assert!(status.success(), "clang failed compiling src/macos_auth.m");

        let status = std::process::Command::new("/usr/bin/ar")
            .args(["rcs", &lib, &obj])
            .status()
            .expect("failed to run ar for libmacos_auth.a");
        assert!(status.success(), "ar failed archiving libmacos_auth.a");

        println!("cargo:rustc-link-search=native={out_dir}");
        println!("cargo:rustc-link-lib=static=macos_auth");
        println!("cargo:rustc-link-lib=framework=LocalAuthentication");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }
}
