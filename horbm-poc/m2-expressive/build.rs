use std::env;
use std::path::PathBuf;

fn builder(vendor: &PathBuf, weights: &PathBuf) -> cc::Build {
    let mut build = cc::Build::new();
    build
        .include(vendor.join("dnn"))
        .include(vendor.join("celt"))
        .include(vendor.join("include"))
        .include(vendor)
        .include(weights)
        .flag("-std=c99")
        .warnings(false);
    build
}

fn main() {
    println!("cargo::rustc-check-cfg=cfg(fargan_weights)");
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let vendor = manifest.join("vendor/opus");
    let weights = manifest.join("../data/fargan");
    let data_c = weights.join("fargan_data.c");
    let data_h = weights.join("fargan_data.h");

    println!("cargo:rerun-if-changed=src/fargan_glue.c");
    println!("cargo:rerun-if-changed=vendor/opus");
    println!("cargo:rerun-if-changed={}", data_c.display());
    println!("cargo:rerun-if-changed={}", data_h.display());

    if !data_c.is_file() || !data_h.is_file() {
        println!(
            "cargo:warning=FARGAN tables missing at {}. Vocoder stage stays off. Run horbm-poc/scripts/fetch-all-optional.sh",
            weights.display()
        );
        return;
    }
    println!("cargo:rustc-cfg=fargan_weights");

    builder(&vendor, &weights)
        .flag("-O3")
        .flag("-mavx2")
        .flag("-mfma")
        .file(vendor.join("dnn/fargan.c"))
        .file(vendor.join("dnn/nnet.c"))
        .file(vendor.join("dnn/nnet_default.c"))
        .file(vendor.join("dnn/parse_lpcnet_weights.c"))
        .file(manifest.join("src/fargan_glue.c"))
        .compile("m2_fargan_code");

    // Weight tables. -O1 keeps the compile smaller; the math is in the other lib.
    builder(&vendor, &weights)
        .flag("-O1")
        .file(&data_c)
        .compile("m2_fargan_weights");

    println!("cargo:rustc-link-lib=m");
}
