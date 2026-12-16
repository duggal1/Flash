#![cfg(feature = "native")]
use flash_engine::voice::{Ear, Voice};
#[test]
#[ignore = "requires the two pinned speech groups in FLASH_MODELS"]
fn warm_both() {
    let root = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let cp = if root.join("listen").is_dir() {
        root.join("listen")
    } else {
        root.clone()
    };
    let voice = if root.join("speak").is_dir() {
        root.join("speak")
    } else {
        root
    };
    let a = std::thread::spawn(move || {
        let mut ear = Ear::open(&cp).unwrap();
        let _ = ear.push(&[0.; 512], 16000, true).unwrap();
    });
    let mut voice = Voice::open(&voice).unwrap();
    for male in [false, true] {
        let mut chunks = 0;
        let mut energy = 0.;
        voice
            .run("Ready to listen.", male, &mut |pcm| {
                if !pcm.is_empty() {
                    chunks += 1;
                }
                energy += pcm.iter().map(|x| x * x).sum::<f32>();
                true
            })
            .unwrap();
        assert!(chunks > 1 && energy.is_finite() && energy > 0.);
    }
    let mut delivered = 0;
    voice
        .run("Please cancel this.", false, &mut |pcm| {
            if !pcm.is_empty() {
                delivered += 1;
            }
            delivered == 0
        })
        .unwrap();
    assert_eq!(delivered, 1);
    a.join().unwrap();
}
