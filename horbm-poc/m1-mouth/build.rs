fn main() {
    // sherpa-onnx copies libsherpa-onnx-c-api.so next to the binary.
    // Its own build script cannot set rpath on a downstream bin, so do it here.
    // libsherpa-onnx-c-api.so already has RPATH $ORIGIN for libonnxruntime.so.
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    match os.as_str() {
        "linux" => println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN"),
        "macos" => println!("cargo:rustc-link-arg=-Wl,-rpath,@loader_path"),
        _ => {}
    }
}
