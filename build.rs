use std::{env, fs, path::PathBuf, process::Command};

fn windows_version() {
    println!("cargo:rerun-if-env-changed=F1TEXT_RC");
    let compiler = env::var_os("F1TEXT_RC").unwrap_or_else(|| "rc.exe".into());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version
        .split('.')
        .map(|part| part.parse::<u16>().expect("numeric Windows version"))
        .collect::<Vec<_>>();
    assert_eq!(numbers.len(), 3, "expected major.minor.patch");
    let script = include_str!("native/version.rc")
        .replace("@NUMBERS@", &version.replace('.', ","))
        .replace("@VERSION@", version);
    fs::write(out.join("version.rc"), script).unwrap();
    let status = Command::new(compiler)
        .current_dir(&out)
        .args(["/nologo", "/fo", "version.res", "version.rc"])
        .status()
        .expect("install the Windows SDK and put rc.exe on PATH or set F1TEXT_RC");
    assert!(status.success(), "Windows resource compiler failed");
    println!(
        "cargo:rustc-link-arg-bin=f1t-rust={}/version.res",
        out.display()
    );
}

fn main() {
    println!("cargo:rerun-if-changed=native");
    windows_version();
    let imgui = std::path::PathBuf::from(std::env::var_os("DEP_IMGUI_THIRD_PARTY").unwrap());
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .define("IMGUI_USE_WCHAR32", None)
        .include(imgui.join("imgui"))
        .file("native/dx11.cpp")
        .file("native/imgui/imgui_impl_dx11.cpp")
        .compile("f1t_dx11");
    println!("cargo:rustc-link-lib=d3d11");
    println!("cargo:rustc-link-lib=dxgi");
}
