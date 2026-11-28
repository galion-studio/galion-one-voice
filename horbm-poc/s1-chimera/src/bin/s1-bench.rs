//! One-thread release bench of `ChimeraMouth`.
//!
//! Prints measured chunk times, real-time factor, and steady-state allocation count.
//! Does not write a WAV.

use s1_chimera::{
    scenes, BodyFrame, ChimeraMouth, CHIMERA_REV, FRAME_MS, FRAME_SAMPLES, SAMPLE_RATE,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

struct CountAlloc;

static COUNT: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNT.load(Ordering::Relaxed) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
}

#[global_allocator]
static GLOBAL: CountAlloc = CountAlloc;

fn main() {
    if cfg!(debug_assertions) {
        eprintln!("s1-bench: this is a debug build. Run cargo run --release --bin s1-bench");
        std::process::exit(2);
    }

    let affinity = pin_cpu0();
    let scenes = scenes();
    let frames: Vec<BodyFrame> = scenes
        .iter()
        .flat_map(|s| s.frames.iter().copied())
        .collect();
    let passes = 2u32;
    let timed = frames.len() * passes as usize;

    let mut mouth = ChimeraMouth::new();
    // Three passes so the timed chunks are the tract already in motion,
    // not the first approach from the neutral posture.
    for _ in 0..3 {
        for frame in &frames {
            let chunk = mouth.render_frame(frame);
            std::hint::black_box(chunk);
        }
    }

    let mut samples = Vec::with_capacity(timed);
    ALLOCS.store(0, Ordering::Relaxed);
    COUNT.store(true, Ordering::Relaxed);
    for _ in 0..passes {
        for frame in &frames {
            let start = Instant::now();
            let chunk = mouth.render_frame(frame);
            let ns = elapsed_ns(start);
            std::hint::black_box(chunk);
            samples.push(ns);
        }
    }
    COUNT.store(false, Ordering::Relaxed);
    let allocs = ALLOCS.load(Ordering::Relaxed);

    let levels = scene_levels();
    let mut finite = true;
    for level in &levels {
        if !level.finite {
            finite = false;
        }
    }

    samples.sort_unstable();
    let n = samples.len() as u128;
    let sum: u128 = samples.iter().map(|ns| u128::from(*ns)).sum();
    let audio_ns = u128::from(FRAME_MS) * 1_000_000;
    let mean_ns = sum / n.max(1);
    let p50 = nearest(&samples, 0.50);
    let p95 = nearest(&samples, 0.95);
    let min = samples.first().copied().unwrap_or(0);
    let max = samples.last().copied().unwrap_or(0);
    let mean_rtf = mean_ns as f64 / audio_ns as f64;
    let p50_rtf = p50 as f64 / audio_ns as f64;
    let p95_rtf = p95 as f64 / audio_ns as f64;
    let pass = finite && allocs == 0 && u128::from(p95) < audio_ns && mean_rtf < 1.0;

    println!("cpu_model: {}", cpu_model());
    println!("cpus_online: {}", cpus_online());
    println!("rustc: {}", env!("S1_RUSTC"));
    println!("chimera_rev: {CHIMERA_REV}");
    println!("threads: 1");
    println!("affinity_cpu0: {affinity}");
    println!("sample_rate_hz: {SAMPLE_RATE}");
    println!("frame_ms: {FRAME_MS}");
    println!("frame_samples: {FRAME_SAMPLES}");
    println!("oversample: {}", mouth.oversample());
    println!(
        "internal_hz: {}",
        SAMPLE_RATE as u64 * mouth.oversample() as u64
    );
    println!("warmup: three passes over the script, not timed");
    println!("timed_chunks: {timed}");
    println!("passes: {passes}");
    println!("min_ms: {}", ms(min));
    println!("p50_ms: {}", ms(p50));
    println!("p95_ms: {}", ms(p95));
    println!("max_ms: {}", ms(max));
    println!("mean_ms: {}", ms(mean_ns as u64));
    println!("rtf_mean: {mean_rtf:.6}");
    println!("rtf_p50: {p50_rtf:.6}");
    println!("rtf_p95: {p95_rtf:.6}");
    println!("steady_allocs: {allocs}");
    println!("mapped: volume=output_gain f0=VoiceSource.f0");
    println!("rms_pass: after the timed loop, a fresh voice, not included in rtf");
    for level in &levels {
        println!(
            "scene {} frames={} rms={:.8} rms_last4={:.8} peak={:.8} finite={}",
            level.name, level.frames, level.rms, level.rms_last4, level.peak, level.finite
        );
    }
    println!("verdict: {}", if pass { "PASS" } else { "FAIL" });
    if !pass {
        std::process::exit(1);
    }
}

struct Level {
    name: &'static str,
    frames: usize,
    rms: f64,
    rms_last4: f64,
    peak: f64,
    finite: bool,
}

fn scene_levels() -> Vec<Level> {
    let mut mouth = ChimeraMouth::new();
    scenes()
        .into_iter()
        .map(|scene| {
            let mut sum = 0.0f64;
            let mut n = 0usize;
            let mut peak = 0.0f64;
            let mut finite = true;
            let mut tail: std::collections::VecDeque<f64> = std::collections::VecDeque::new();
            for frame in &scene.frames {
                let chunk = mouth.render_frame(frame);
                let mut frame_sum = 0.0f64;
                for sample in chunk {
                    if !sample.is_finite() {
                        finite = false;
                    }
                    let x = f64::from(sample);
                    frame_sum += x * x;
                    peak = peak.max(x.abs());
                }
                sum += frame_sum;
                n += chunk.len();
                tail.push_back(frame_sum);
                if tail.len() > 4 {
                    tail.pop_front();
                }
            }
            let rms = if n == 0 { 0.0 } else { (sum / n as f64).sqrt() };
            let tail_n = tail.len() * FRAME_SAMPLES;
            let tail_sum: f64 = tail.iter().sum();
            let rms_last4 = if tail_n == 0 {
                0.0
            } else {
                (tail_sum / tail_n as f64).sqrt()
            };
            Level {
                name: scene.name,
                frames: scene.frames.len(),
                rms,
                rms_last4,
                peak,
                finite,
            }
        })
        .collect()
}

fn nearest(sorted: &[u64], quantile: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let n = sorted.len();
    let rank = (quantile * n as f64).ceil() as usize;
    sorted[rank.clamp(1, n) - 1]
}

fn elapsed_ns(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn ms(ns: u64) -> f64 {
    ns as f64 / 1_000_000.0
}

fn cpu_model() -> String {
    cpuinfo_value("model name")
}

fn cpus_online() -> usize {
    let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") else {
        return 0;
    };
    text.lines()
        .filter(|line| line.starts_with("processor"))
        .count()
}

fn cpuinfo_value(key: &str) -> String {
    let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") else {
        return "not readable".to_string();
    };
    for line in text.lines() {
        let Some(rest) = line.strip_prefix(key) else {
            continue;
        };
        let Some((_, value)) = rest.split_once(':') else {
            continue;
        };
        let name = value.trim();
        if !name.is_empty() {
            return name.to_string();
        }
    }
    "not readable".to_string()
}

fn pin_cpu0() -> &'static str {
    #[cfg(target_arch = "x86_64")]
    const NR: i64 = 203;
    #[cfg(target_arch = "aarch64")]
    const NR: i64 = 122;
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        return "unsupported-arch";
    }
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    {
        extern "C" {
            fn syscall(num: i64, ...) -> i64;
        }
        let mut mask = [0u8; 128];
        mask[0] = 1;
        let rc = unsafe { syscall(NR, 0i32, mask.len(), mask.as_ptr()) };
        if rc == 0 {
            "ok"
        } else {
            "failed"
        }
    }
}
