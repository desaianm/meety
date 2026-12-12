fn main() {
    println!("cargo:rerun-if-changed=src/dictation/mac.m");
    println!("cargo:rerun-if-changed=src/capture.m");
    cc::Build::new()
        .file("src/dictation/mac.m")
        .file("src/capture.m")
        .flag("-fobjc-arc")
        .compile("dictation");
    for framework in [
        "AppKit",
        "ApplicationServices",
        "AVFoundation",
        "CoreAudio",
        "AVFAudio",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
