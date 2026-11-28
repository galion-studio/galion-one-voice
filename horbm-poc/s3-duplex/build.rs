fn main() {
    // The sherpa shared library is loaded from beside the duplex binary.
    // m1-mouth sets the same rpath for m1-say. A dependency build script
    // does not pass it through to this package.
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    match os.as_str() {
        "linux" => println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN"),
        "macos" => println!("cargo:rustc-link-arg=-Wl,-rpath,@loader_path"),
        _ => {}
    }
}
