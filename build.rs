fn main() {
    println!("cargo:rerun-if-changed=src/cuda_kernel.cu");
    println!("cargo:rerun-if-changed=src/cuda_host_test.cpp");
    // The diagnostic cluster worker also uses the exact kernel on CPU.
    // CUDA compilation itself happens at runtime through NVRTC.
    cc::Build::new()
        .cpp(true)
        .file("src/cuda_host_test.cpp")
        .flag_if_supported("-std=c++14")
        .compile("cuda_host_test");
}
