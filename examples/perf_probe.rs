//! Offline Rune frame probe. Includes layout, text and scene generation. No GPU submission.
use rune::{Env, Runtime};
use std::time::Instant;
use wren::{
    app::App,
    backend::Waker,
    desktop_ui::{State, spec, view},
    paths::AppDirs,
    settings::Settings,
};

fn main() {
    let count: usize = std::env::args()
        .nth(1)
        .map(|s| s.parse().expect("message count"))
        .unwrap_or(10000);
    let mut app = App::new(
        AppDirs::under(&std::env::temp_dir()),
        Settings::default(),
        Waker::default(),
        true,
    );
    let id = app.open.clone().unwrap();
    let messages = &mut app.conversations.get_mut(&id).unwrap().messages;
    let sample = messages.clone();
    *messages = (0..count)
        .map(|i| {
            let mut m = sample[i % sample.len()].clone();
            m.id = format!("sample-{i}");
            m.created = 1_700_000_000_000 + i as i64 * 120_000;
            m
        })
        .collect();
    let size = (1240., 800.);
    let mut rt = Runtime::new(
        State::new(app),
        view,
        size,
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.poll = spec(size).poll;
    rt.frame(0.);
    let mut frames = Vec::new();
    let mut moved = 0;
    for n in 0..640 {
        let old = rt.scroll_offset_f64("history");
        let start = Instant::now();
        rt.wheel(650., 384., if (n / 160) % 2 == 0 { 28. } else { -28. });
        rt.frame(1. / 60.);
        if n >= 40 {
            frames.push(start.elapsed().as_secs_f64() * 1000.);
            if old != rt.scroll_offset_f64("history") {
                moved += 1;
            }
        }
    }
    frames.sort_by(f64::total_cmp);
    println!(
        "{count} messages, {moved}/600 frames moved, CPU p50 {:.3} ms p95 {:.3} ms p99 {:.3} ms",
        frames[300], frames[570], frames[594]
    );
    assert!(moved > 450, "scroll did not move reliably");
}
