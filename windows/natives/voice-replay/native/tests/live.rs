//! Plays a tone, records it and measures the file. Needs a sound server, so it runs only when asked:
//! cargo test --test live -- --ignored
#![cfg(target_os = "linux")]
use std::{f64::consts::TAU, process::Command, thread::sleep, time::Duration};
use voice_replay::{forget, ring, set};

fn level(samples: &[f64], hz: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, s) in samples.iter().enumerate() {
        let a = TAU * hz * i as f64 / 48_000.0;
        re += s * a.cos();
        im += s * a.sin();
    }
    2.0 * re.hypot(im) / samples.len() as f64
}

/// The left side of what a save wrote.
fn saved(answer: &str) -> Vec<f64> {
    let (_, path) = answer.split_once('\n').unwrap_or_else(|| panic!("{answer}"));
    let bytes = std::fs::read(path).unwrap();
    std::fs::remove_file(path).unwrap();
    bytes[44..].chunks_exact(4).map(|b| f64::from(i16::from_le_bytes([b[0], b[1]]))).collect()
}

#[test]
#[ignore = "needs a sound server"]
fn records_what_plays() {
    let tone: Vec<i16> = (0..48_000 * 12).flat_map(|i| [((TAU * 440.0 * f64::from(i) / 48_000.0).sin() * 5000.0) as i16; 2]).collect();
    let file = std::env::temp_dir().join("voice-replay-tone.wav");
    std::fs::write(&file, ring::wav(&tone)).unwrap();
    assert_eq!(set("1 5 0 0 0"), "ok");
    sleep(Duration::from_millis(700));
    let mut player = Command::new("paplay").arg(&file).spawn().unwrap();
    sleep(Duration::from_secs(7));
    let heard = saved(&set("1 5 0 0 1"));
    assert_eq!(heard.len(), 5 * 48_000, "only the last seconds");
    let middle = &heard[24_000..4 * 48_000];
    let (tone, other) = (level(middle, 440.0), level(middle, 700.0));
    let jump = middle.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
    println!("440 Hz {tone:.0}, 700 Hz {other:.0}, biggest step {jump}");
    assert!(tone > 4500.0 && other < 50.0, "{tone} {other}");
    assert!(jump < 330.0, "a click: {jump}");
    assert_eq!(set("1 5 0 0 1"), "ok", "the same press saves once");
    // Left the channel: nothing more is recorded, and it can still be saved
    assert_eq!(set("0 5 0 0 1"), "ok");
    sleep(Duration::from_millis(1500));
    let after = saved(&set("0 5 0 0 2"));
    assert!(level(&after[after.len() - 24_000..], 440.0) > 4500.0);
    let _ = player.kill();
    let _ = player.wait();
    let _ = std::fs::remove_file(file);
    forget();
    assert!(set("0 5 0 0 3").starts_with("ok"));
    assert!(set("0 5 0 0 4").starts_with("error"));
}
