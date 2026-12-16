use flash_engine::{planner::Stream, speech::Detector};
use std::{hint::black_box, time::Instant};
fn bench(name: &str, mut work: impl FnMut()) {
    for _ in 0..25 {
        work();
    }
    let mut timings = vec![];
    for _ in 0..1000 {
        let t = Instant::now();
        work();
        timings.push(t.elapsed().as_nanos() as u64)
    }
    timings.sort_unstable();
    println!(
        "{}",
        serde_json::json!({"case":name,"n":1000,"unit":"ns","p50":timings[499],"p95":timings[949],"p99":timings[989],"samples":timings})
    );
}
fn main() {
    bench("stop-parse", || {
        black_box(flash_engine::commands::parse(
            black_box("Hey Flash, stop everything!"),
            false,
            false,
        ));
    });
    bench("five-goal-parse", || {
        for t in flash_engine::commands::split(black_box("spawn five Claude Code agents to rebuild Mars new task open YouTube new task open Gmail new task open X new task open Terminal")){black_box(flash_engine::commands::parse(t,false,false));}
    });
    for len in [1024, 8192, 32768] {
        let text = format!("S {}\nA {{\"op\":\"finish\"}}", "x".repeat(len));
        bench(&format!("parser-{len}-8byte"), || {
            let mut parser = Stream::default();
            for chunk in text.as_bytes().chunks(8) {
                parser
                    .feed(black_box(std::str::from_utf8(chunk).unwrap()), &mut |s| {
                        black_box(s);
                    })
                    .unwrap()
            }
            black_box(parser.finish(&mut |_| {}).unwrap());
        });
    }
    let x = (0..512)
        .map(|i| (i as f32 * 0.015).sin() * 0.001)
        .collect::<Vec<_>>();
    let mut d = Detector::default();
    bench("vad-512", || {
        black_box(d.feed(black_box(&x), 16000, 0.7));
    });
}
