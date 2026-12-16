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
    // The diagnostic cluster worker also uses the exact kernel on CPU.
    // CUDA compilation itself happens at runtime through NVRTC.
    cc::Build::new()
        .cpp(true)
        .file("src/cuda_host_test.cpp")
        .flag_if_supported("-std=c++14")
        .compile("cuda_host_test");
}
