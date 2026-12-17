use std::{path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=../native");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let input = out.join("Input.o");
    let status = Command::new("xcrun")
        .args([
            "clang++",
            "-std=c++20",
            "-O3",
            "-fobjc-arc",
            "-target",
            "arm64-apple-macosx14.0",
            "-c",
            "../native/Input.mm",
            "-o",
        ])
        .arg(&input)
        .status()
        .expect("Compile audio callback");
    assert!(status.success(), "Audio callback compilation failed");
    println!("cargo:rustc-link-arg={}", input.display());
    println!("cargo:rustc-link-lib=c++");
    let swift = Command::new("xcrun")
        .args(["--find", "swiftc"])
        .output()
        .expect("Xcode command line tools");
    let compiler = PathBuf::from(String::from_utf8(swift.stdout).unwrap().trim());
    let libs = compiler.parent().unwrap().join("../lib/swift/macosx");
    let status = Command::new(&compiler)
        .args([
            "-swift-version",
            "5",
            "-import-objc-header",
            "../native/Callbacks.h",
            "-parse-as-library",
            "-O",
            "-emit-library",
            "-static",
            "-module-name",
            "FlashMac",
            "-target",
            "arm64-apple-macosx14.0",
            "../native/Cursor.swift",
            "../native/Display.swift",
            "../native/Glass.swift",
            "../native/FloatView.swift",
            "../native/Hands.swift",
            "../native/ScreenChanges.swift",
            "../native/Picture.swift",
            "../native/Press.swift",
            "../native/Chrome.swift",
            "../native/Sketch.swift",
            "../native/Bridge.swift",
            "../native/Audio.swift",
            "../native/Room.swift",
            "../native/Permissions.swift",
            "../native/Shapes.swift",
            "-o",
        ])
        .arg(out.join("libFlashMac.a"))
        .status()
        .expect("Compile Swift");
    assert!(status.success(), "Swift compilation failed");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-search=native={}", libs.display());
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    println!("cargo:rustc-link-lib=static=FlashMac");
    for f in [
        "AppKit",
        "AVFoundation",
        "CoreAudio",
        "CoreGraphics",
        "ApplicationServices",
        "QuartzCore",
        "Foundation",
        "ScreenCaptureKit",
        "CoreMedia",
        "CoreVideo",
        "CryptoKit",
        "ImageIO",
        "Vision",
        "UniformTypeIdentifiers",
        "EventKit",
        "Contacts",
        "Photos",
        "IOKit",
    ] {
        println!("cargo:rustc-link-lib=framework={f}")
    }
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
    if let Ok(sdk) = std::env::var("FLASH_SDK") {
        if std::env::var("PROFILE").unwrap() == "debug" {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{sdk}/lib")
        }
    }
    tauri_build::build()
}
