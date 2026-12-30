fn main() {
    println!("cargo:rerun-if-changed=csrc/atomic_regex.c");
    cc::Build::new()
        .file("csrc/atomic_regex.c")
        .flag_if_supported("-std=c11")
        .flag("-Werror")
        .flag("-Wconversion")
        .compile("regression_atomic_regex");
}
