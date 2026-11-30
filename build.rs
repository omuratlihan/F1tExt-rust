fn main() {
    println!("cargo:rerun-if-changed=native");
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
