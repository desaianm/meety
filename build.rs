fn main() {
    println!("cargo:rerun-if-changed=src/dictation/mac.m");
    cc::Build::new()
        .file("src/dictation/mac.m")
        .flag("-fobjc-arc")
        .compile("dictation");
    for framework in ["AppKit", "ApplicationServices"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
