#[cfg(target_os = "dragonfly")]
fn main() {
    println!("cargo:rustc-check-cfg=cfg(target_os, values(\"sylixos\"))");
    cc::Build::new()
        .file("src/os/unix/errno-dragonfly.c")
        .compile("errno-dragonfly");
}

#[cfg(not(target_os = "dragonfly"))]
fn main() {
    println!("cargo:rustc-check-cfg=cfg(target_os, values(\"sylixos\"))");
}
