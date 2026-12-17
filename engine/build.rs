fn main() {
    println!("cargo:rerun-if-env-changed=FLASH_SDK");
    if std::env::var_os("CARGO_FEATURE_NATIVE").is_none() {
        return;
    }
    let root =
        std::path::PathBuf::from(std::env::var_os("FLASH_SDK").expect("Run scripts/mac.sh sdk"));
    println!("cargo:rerun-if-changed=../native/decoder.hpp");
    println!("cargo:rerun-if-changed=../native/nemotron.cpp");
    println!(
        "cargo:rerun-if-changed={}",
        root.join("include/nemo_speech/asr.h").display()
    );
    let helper = root.join("FlashASR");
    let output = helper.with_extension(std::process::id().to_string());
    let status = std::process::Command::new("clang++")
        .args([
            "-std=c++20",
            "-O3",
            "-DNDEBUG",
            "-fvisibility=hidden",
            "-mmacosx-version-min=14.0",
            "../native/nemotron.cpp",
            "-I",
        ])
        .arg(root.join("include"))
        .arg("-L")
        .arg(root.join("lib"))
        .arg("-lnemo_speech_asr_c")
        // The bundle carries the dylibs. Workspace runs find them in the SDK.
        .arg("-Wl,-rpath,@executable_path/../Frameworks")
        .arg(format!("-Wl,-rpath,{}", root.join("lib").display()))
        .arg("-o")
        .arg(&output)
        .status()
        .expect("Compile Nemotron worker");
    assert!(status.success(), "Nemotron worker compilation failed");
    std::fs::rename(output, helper).expect("Install decoder worker");
}
