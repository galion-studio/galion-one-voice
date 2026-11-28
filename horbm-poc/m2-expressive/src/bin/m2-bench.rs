//! VM hint bench. The owner's laptop is the gate. Exit 0 when every compared
//! figure is inside the HORBM bar. Exit 2 when the bench ran and a compared
//! figure missed. Missing weights fail the build, before this binary starts.

use std::time::Instant;

use m2_expressive::{
    nonverbal, resample_16_to_24, resample_24_to_16, stand_in_voiced_frame, Fargan, Kind, Mood,
    CHUNK_SAMPLES, FRAMES_PER_CHUNK, SAMPLE_RATE_HZ,
};

const NONVERBAL_N: usize = 80;
const FARGAN_N: usize = 80;
const WARMUP: usize = 8;

struct Stat {
    p50_ms: f64,
    p95_ms: f64,
}

fn percentile(mut xs: Vec<f64>, p: f64) -> f64 {
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let rank = (xs.len() as f64 * p).ceil() as usize;
    xs[rank.saturating_sub(1).min(xs.len() - 1)]
}

fn stat(samples_ms: Vec<f64>) -> Stat {
    Stat {
        p50_ms: percentile(samples_ms.clone(), 0.50),
        p95_ms: percentile(samples_ms, 0.95),
    }
}

fn cpu_model() -> String {
    let text = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    text.lines()
        .find_map(|line| line.strip_prefix("model name"))
        .and_then(|rest| rest.split(':').nth(1))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

fn main() {
    println!("machine: {}", cpu_model());
    println!("threads: 1 (this process does not spawn workers)");
    println!("sample_rate_hz: {SAMPLE_RATE_HZ}");
    println!("chunk_samples: {CHUNK_SAMPLES}");

    let mut missed = false;

    for kind in [Kind::Breath, Kind::Laugh, Kind::Sigh, Kind::MmHm] {
        let mood = Mood::new(0.5);
        for _ in 0..WARMUP {
            let _ = nonverbal(kind, mood);
        }
        let mut render_ms = Vec::with_capacity(NONVERBAL_N);
        let mut audio_samples = 0usize;
        let mut first_ms = None;
        for i in 0..NONVERBAL_N {
            let t0 = Instant::now();
            let g = nonverbal(kind, mood);
            let ms = t0.elapsed().as_secs_f64() * 1_000.0;
            if i == 0 {
                first_ms = Some(ms);
                audio_samples = g.duration_samples();
            }
            render_ms.push(ms);
        }
        let s = stat(render_ms);
        let audio_ms = audio_samples as f64 * 1_000.0 / f64::from(SAMPLE_RATE_HZ);
        let rtf = (s.p50_ms / 1_000.0) / (audio_ms / 1_000.0);
        let first = first_ms.unwrap_or(s.p50_ms);
        let rtf_ok = rtf < 1.0;
        let p95_ok = s.p95_ms < 80.0;
        let first_ok = first < 200.0;
        if !rtf_ok || !p95_ok || !first_ok {
            missed = true;
        }
        println!(
            "nonverbal {kind:?} audio_ms={audio_ms:.1} render_p50_ms={:.4} render_p95_ms={:.4} rtf_p50={rtf:.6} first_audio_ms={first:.4} rtf_lt_1={rtf_ok} p95_lt_80ms={p95_ok} first_lt_200ms={first_ok}",
            s.p50_ms, s.p95_ms
        );
    }

    let t_init = Instant::now();
    let mut fargan = Fargan::new().expect("fargan init");
    let init_ms = t_init.elapsed().as_secs_f64() * 1_000.0;
    let frame = stand_in_voiced_frame(80.0, 0.85);
    fargan
        .start(&[0.0; 320], &[frame; 5])
        .expect("fargan start");
    println!("fargan_init_ms={init_ms:.3} (load, not the first-audio bar)");

    for _ in 0..WARMUP {
        let _ = fargan.chunk80(&[frame; FRAMES_PER_CHUNK]).unwrap();
    }
    let t_first = Instant::now();
    let first_chunk = fargan.chunk80(&[frame; FRAMES_PER_CHUNK]).unwrap();
    let first_ms = t_first.elapsed().as_secs_f64() * 1_000.0;
    let sum: f32 = first_chunk.iter().map(|s| s * s).sum();
    let rms = (sum / first_chunk.len() as f32).sqrt();

    let mut chunk_ms = Vec::with_capacity(FARGAN_N);
    for _ in 0..FARGAN_N {
        let t0 = Instant::now();
        let _ = fargan.chunk80(&[frame; FRAMES_PER_CHUNK]).unwrap();
        chunk_ms.push(t0.elapsed().as_secs_f64() * 1_000.0);
    }
    let s = stat(chunk_ms);
    let rtf = s.p50_ms / 80.0;
    let rtf_ok = rtf < 1.0;
    let p95_ok = s.p95_ms < 80.0;
    let first_ok = first_ms < 200.0;
    if !rtf_ok || !p95_ok || !first_ok {
        missed = true;
    }
    println!(
        "fargan chunk80_p50_ms={:.4} chunk80_p95_ms={:.4} rtf_p50={rtf:.6} warm_first_chunk_ms={first_ms:.4} stand_in_rms={rms:.5} rtf_lt_1={rtf_ok} p95_lt_80ms={p95_ok} first_lt_200ms={first_ok}",
        s.p50_ms, s.p95_ms
    );
    println!(
        "fargan_note: features are stand_in_voiced_frame, not LPCNet analysis of CHIMERA or Piper"
    );

    let chunk: Vec<f32> = (0..CHUNK_SAMPLES)
        .map(|i| (i as f32 * 0.01).sin() * 0.2)
        .collect();
    let mut up_ms = Vec::new();
    let mut down_ms = Vec::new();
    for _ in 0..20 {
        let t0 = Instant::now();
        let up = resample_16_to_24(&chunk).unwrap();
        up_ms.push(t0.elapsed().as_secs_f64() * 1_000.0);
        let t1 = Instant::now();
        let _ = resample_24_to_16(&up).unwrap();
        down_ms.push(t1.elapsed().as_secs_f64() * 1_000.0);
    }
    let up = stat(up_ms);
    let down = stat(down_ms);
    println!(
        "resample_16_to_24_p50_ms={:.4} p95_ms={:.4} resample_24_to_16_p50_ms={:.4} p95_ms={:.4}",
        up.p50_ms, up.p95_ms, down.p50_ms, down.p95_ms
    );
    println!("gap_p50_ms: not measured");
    println!("barge_in_ms: not measured");

    if missed {
        std::process::exit(2);
    }
}
