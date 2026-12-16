//! Synthetic speech only. No provider, microphone, speaker or desktop access.
#[cfg(feature = "native")]
fn main() {
    use flash_engine::{
        commands,
        voice::{Ear, Voice},
    };
    use std::time::Instant;
    let root = std::path::PathBuf::from(std::env::var_os("FLASH_MODELS").unwrap());
    let expected="Research solar panels in Chrome, open Wikipedia, inspect the project document, play music, and arrange the resulting windows.";
    let mut voice = Voice::open(&root.join("speak")).unwrap();
    let mut ear = Ear::open(&root.join("listen")).unwrap();
    ear.push(&[0.; 5120], 16000, true).unwrap();
    let mut audio = vec![0.; 5120];
    voice
        .run(expected, false, &mut |x| {
            audio.extend_from_slice(x);
            true
        })
        .unwrap();
    let t = Instant::now();
    let mut first = None;
    for (i, chunk) in audio.chunks(320).enumerate() {
        if ear.push(chunk, 16000, false).unwrap().is_some() {
            first.get_or_insert((i + 1) * 20);
        }
    }
    let end = Instant::now();
    let actual = ear
        .push(&[0.; 3200], 16000, true)
        .unwrap()
        .unwrap_or_default();
    let route = commands::parse(&actual, false, false);
    println!(
        "{}",
        serde_json::json!({"expected":expected,"actual":actual,"audio_ms":audio.len()/16-320,"decode_ms":t.elapsed().as_secs_f64()*1000.0,"flush_ms":end.elapsed().as_secs_f64()*1000.0,"partial_input_ms":first,"dispatch":format!("{route:?}"),"desktop_access":false})
    );
    assert!(matches!(route, commands::Command::Free(_)));
}
#[cfg(not(feature = "native"))]
fn main() {
    panic!("Enable native to run the five-goal speech benchmark");
}
