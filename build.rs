fn main() {
    // Windows defaults to a 1 MiB main stack. The nested clap command builders
    // exceed that in unoptimized builds; reserve 4 MiB (committed on demand).
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bin=ecdlp=/STACK:4194304");
    }
    println!("cargo:rerun-if-changed=src/cuda_kernel.cu");
    println!("cargo:rerun-if-changed=src/cuda_host_test.cpp");
    println!("cargo:rerun-if-changed=src/cuda/shared_kernel_helpers.cu");
    println!("cargo:rerun-if-changed=src/cuda/bsgs_kernel.cu");
    println!("cargo:rerun-if-changed=src/cuda/l2_kernel.cu");
    println!("cargo:rerun-if-changed=src/cuda/precomp_kernel.cu");
    println!("cargo:rerun-if-env-changed=ECDLP_TEST_P96_SPECIAL");
    // The diagnostic cluster worker also uses the exact kernel on CPU.
    // CUDA compilation itself happens at runtime through NVRTC.
    let mut host = cc::Build::new();
    host.cpp(true)
        .file("src/cuda_host_test.cpp")
        .flag_if_supported("-std=c++14");
    if std::env::var("ECDLP_TEST_P96_SPECIAL").as_deref() == Ok("1") {
        host.define("ECDLP96_SPECIAL", "1");
    }
    host.compile("cuda_host_test");

    if std::env::var_os("CARGO_FEATURE_CHAR3_QPA").is_some() {
        println!("cargo:rerun-if-changed=src/char3_qpa_bridge.cpp");
        println!("cargo:rerun-if-changed=src/char3_qpa_prepare97.cpp");
        println!("cargo:rerun-if-changed=src/char3_qpa_prepare163.cpp");
        println!("cargo:rerun-if-changed=third_party/gevermann/char3");
        let mut qpa = cc::Build::new();
        qpa.cpp(true)
            .include("third_party/gevermann/char3")
            .file("src/char3_qpa_bridge.cpp")
            .file("src/char3_qpa_prepare97.cpp")
            .file("src/char3_qpa_prepare163.cpp")
            .flag_if_supported("-std=c++20")
            .flag_if_supported("/std:c++20");
        let compiler = qpa.get_compiler();
        if compiler.is_like_msvc() && !compiler.is_like_clang_cl() {
            panic!("char3-qpa requires Clang C++20 on Windows; set CXX to clang++.exe");
        }
        // GitHub's current Windows image pairs Clang 20 with a newer MSVC STL
        // that demands Clang 22. The imported code uses ordinary C++20 library
        // features; keep this compatibility override scoped to this optional
        // static library and let the Windows build and tests validate it.
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            qpa.define("_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH", None);
        }
        qpa.compile("char3_qpa_bridge");
    }
}
