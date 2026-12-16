fn main() {
    println!("cargo:rerun-if-env-changed=FLASH_SDK");
    println!("cargo:rerun-if-changed=../native/decoder.hpp");
    println!("cargo:rerun-if-changed=../native/listen.cpp");
    println!("cargo:rerun-if-changed=../native/nemotron.cpp");
    println!("cargo:rerun-if-changed=../native/speak.cpp");
    println!("cargo:rerun-if-changed=../native/voice_worker.cpp");
    if std::env::var_os("CARGO_FEATURE_NATIVE").is_none() {
        return;
    }
    if let Some(dir) = std::env::var_os("FLASH_SDK") {
        let root = std::path::PathBuf::from(dir);
        for (binary, src, lib) in [
            ("FlashASR", "../native/nemotron.cpp", "-lnemo_speech_asr_c"),
            (
                "FlashVoice",
                "../native/voice_worker.cpp",
                "-lsherpa-onnx-c-api",
            ),
            ("FlashInput", "../native/listen.cpp", "-lsherpa-onnx-c-api"),
        ] {
            let helper = root.join(binary);
            let output = helper.with_extension(std::process::id().to_string());
            let status = std::process::Command::new("clang++")
                .args([
                    "-std=c++20",
                    "-O3",
                    "-DNDEBUG",
                    "-fvisibility=hidden",
                    src,
                    "-I",
                ])
                .arg(root.join("include"))
                .arg("-L")
                .arg(root.join("lib"))
                .args([lib, "-Wl,-rpath,@executable_path/../Frameworks", "-o"])
                .arg(&output)
                .status()
                .expect("Compile Metal worker");
            assert!(status.success(), "Decoder worker compilation failed");
            std::fs::rename(output, helper).expect("Install decoder worker");
        }
    } else {
        panic!("Set FLASH_SDK with scripts/mac.sh");
    }
}
