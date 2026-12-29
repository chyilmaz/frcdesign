use std::path::PathBuf;

/// `OCCT_SHARED` is an OCCT 8 installation with shared libraries. Windows has no search path in a program: the DLLs must be
/// beside it or in `PATH`.
fn main() {
    let root = PathBuf::from(std::env::var("OCCT_SHARED").expect("set OCCT_SHARED to the OCCT installation"));
    let windows = std::env::var("CARGO_CFG_WINDOWS").is_ok();
    let mut bridge = cxx_build::bridge("src/kernel.rs");
    if windows {
        bridge.define("_USE_MATH_DEFINES", None).define("NOMINMAX", None);
    }
    bridge
        .file("src/bridge.cpp")
        .std("c++17")
        .include("src")
        .include(root.join("include/opencascade"))
        .flag_if_supported("-Wno-deprecated-declarations")
        .compile("frc-occt-bridge");
    println!("cargo:rustc-link-search=native={}", root.join("lib").display());
    if !windows {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", root.join("lib").display());
    }
    let libs = "TKernel TKMath TKG2d TKG3d TKGeomBase TKBRep TKGeomAlgo TKTopAlgo TKPrim TKBO TKShHealing TKFillet TKMesh TKHLR \
                TKCDF TKLCAF TKXCAF TKXSBase TKDESTEP";
    for lib in libs.split_whitespace() {
        println!("cargo:rustc-link-lib=dylib={lib}");
    }
    for file in ["src/kernel.rs", "src/bridge.h", "src/bridge.cpp"] {
        println!("cargo:rerun-if-changed={file}");
    }
    println!("cargo:rerun-if-env-changed=OCCT_SHARED");
}
