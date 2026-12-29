fn main() {
    println!("cargo:rustc-env=STD_SUITE_BUILD_TARGET={}", std::env::var("TARGET").unwrap_or_default());
    println!("cargo:rustc-env=STD_SUITE_BUILD_MARKER=sylixos-m2-ok");
}
