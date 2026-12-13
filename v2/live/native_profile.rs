//! Optional native frame pacing probe. The recording harness can override
//! simulation time, so measure elapsed wall time between application frames.
use bevy::prelude::*;
use std::time::Instant;

#[derive(Default)]
pub(super) struct WindowStats {
    previous: Option<Instant>,
    samples: Vec<f64>,
    elapsed: f64,
}

pub(super) fn frame_times(mut stats: Local<WindowStats>, exit: MessageReader<AppExit>) {
    let now = Instant::now();
    let Some(previous) = stats.previous.replace(now) else {
        return;
    };
    let ms = now.duration_since(previous).as_secs_f64() * 1000.;
    stats.samples.push(ms);
    stats.elapsed += ms;
    if stats.elapsed < 5000. && exit.is_empty() {
        return;
    }
    stats.samples.sort_unstable_by(f64::total_cmp);
    let count = stats.samples.len();
    let fps = 1000. * count as f64 / stats.elapsed;
    let p95 = stats.samples[(95 * count).div_ceil(100) - 1];
    let max = stats.samples[count - 1];
    let stalls = stats.samples.iter().filter(|&&ms| ms > 100.).count();
    eprintln!(
        "Native frames {count} | {fps:.1} FPS | p95 {p95:.1} ms | max {max:.1} ms | {stalls} over 100 ms"
    );
    stats.samples.clear();
    stats.elapsed = 0.;
}
