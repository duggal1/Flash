fn main() {
    println!("cargo:rerun-if-env-changed=FLASH_SDK");
    if std::env::var_os("CARGO_FEATURE_NATIVE").is_none() {
        return;
    }
    let root =
        std::path::PathBuf::from(std::env::var_os("FLASH_SDK").expect("Run scripts/mac.sh sdk"));
    let sdk = root.join("moonshine-voice-macos-arm64");
    let library = sdk.join("lib/libmoonshine.a");
    println!("cargo:rerun-if-changed=../native/decoder.hpp");
    println!("cargo:rerun-if-changed=../native/moonshine.cpp");
    println!("cargo:rerun-if-changed={}", library.display());
    println!(
        "cargo:rerun-if-changed={}",
        sdk.join("include/moonshine-c-api.h").display()
    );
    let helper = root.join("FlashASR");
    let output = helper.with_extension(std::process::id().to_string());
    let status = std::process::Command::new("clang++")
        .args([
            "-std=c++20",
            "-O3",
            "-DNDEBUG",
            "-mmacosx-version-min=14.0",
            "-I",
        ])
        .arg(sdk.join("include"))
        .arg("../native/moonshine.cpp")
        .arg(library)
        .args([
            "-framework",
            "Accelerate",
            "-framework",
            "Foundation",
            "-framework",
            "CoreML",
            "-framework",
            "CoreAudio",
            "-framework",
            "AudioToolbox",
            "-lz",
            "-Wl,-dead_strip",
            "-o",
        ])
        .arg(&output)
        .status()
        .expect("Compile Moonshine worker");
    assert!(status.success(), "Moonshine worker compilation failed");
    std::fs::rename(output, helper).expect("Install decoder worker");
}
