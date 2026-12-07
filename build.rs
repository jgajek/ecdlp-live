fn main() {
    println!("cargo:rerun-if-changed=src/cuda_kernel.cu");
    println!("cargo:rerun-if-changed=src/cuda_host_test.cpp");
    if std::env::var_os("CARGO_FEATURE_CUDA").is_some() {
        // Compile the exact device arithmetic for CPU differential tests.
        // CUDA compilation itself happens at runtime through NVRTC.
        cc::Build::new()
            .cpp(true)
            .file("src/cuda_host_test.cpp")
            .flag_if_supported("-std=c++14")
            .compile("cuda_host_test");
    }
}
