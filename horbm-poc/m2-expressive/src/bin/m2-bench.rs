//! Laptop bench. One thread. Exit 0 when every compared figure is inside the
//! HORBM bar. Exit 2 when the bench ran and a compared figure missed.
//! WAVs go to /tmp and are not part of the timed section.

use std::time::Instant;

use m2_expressive::{
    nonverbal, resample_16_to_24, resample_24_to_16, Kind, Mood, CHUNK_SAMPLES, SAMPLE_RATE_HZ,
};
#[cfg(fargan_weights)]
use m2_expressive::{stand_in_voiced_frame, Fargan, FRAMES_PER_CHUNK};

const NONVERBAL_N: usize = 80;
#[cfg_attr(not(fargan_weights), allow(dead_code))]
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
    println!("affinity_cpu0: {}", pin_cpu0());
    println!("threads: 1 (this process does not spawn workers)");
    println!("sample_rate_hz: {SAMPLE_RATE_HZ}");
    println!("chunk_samples: {CHUNK_SAMPLES}");
    println!("f0_sent_to_chimera: yes (ScoreFrame.f0_hz is copied onto BodyFrame.f0_hz)");
    println!("f0_note: a breath score uses 0 Hz, and s1 maps that to the male default 110 Hz. A laugh score sets its own f0.");

    let mut missed = false;
    let mood = Mood::new(0.5);

    for kind in [Kind::Breath, Kind::Laugh, Kind::Sigh, Kind::MmHm] {
        let (first_audio_ms, _cold_chunks, audio) = render_timed(kind, mood);
        let wav = format!("/tmp/m2-{}.wav", kind_name(kind));
        write_wav(&wav, &audio).unwrap_or_else(|err| eprintln!("wav {wav}: {err}"));
        println!("wav: {wav}");

        for _ in 0..WARMUP {
            let _ = render_timed(kind, mood);
        }
        let mut chunk_ms = Vec::new();
        for _ in 0..NONVERBAL_N {
            let (_first, chunks, _audio) = render_timed(kind, mood);
            chunk_ms.extend(chunks);
        }
        let s = stat(chunk_ms);
        let rtf = s.p50_ms / 80.0;
        let rtf_ok = rtf < 1.0;
        let p95_ok = s.p95_ms < 80.0;
        let first_ok = first_audio_ms < 200.0;
        if !rtf_ok || !p95_ok || !first_ok {
            missed = true;
        }
        println!(
            "nonverbal {kind:?} chunk_p50_ms={:.4} chunk_p95_ms={:.4} rtf_p50={rtf:.6} first_audio_ms={first_audio_ms:.4} rtf_lt_1={rtf_ok} p95_lt_80ms={p95_ok} first_lt_200ms={first_ok}",
            s.p50_ms, s.p95_ms
        );
    }

    bench_fargan(&mut missed);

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

fn bench_fargan(missed: &mut bool) {
    #[cfg(not(fargan_weights))]
    {
        let _ = missed;
        println!(
            "fargan: off (tables missing at build; run horbm-poc/scripts/fetch-all-optional.sh)"
        );
        println!("fargan_note: not measured");
    }
    #[cfg(fargan_weights)]
    {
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
            *missed = true;
        }
        println!(
            "fargan chunk80_p50_ms={:.4} chunk80_p95_ms={:.4} rtf_p50={rtf:.6} warm_first_chunk_ms={first_ms:.4} stand_in_rms={rms:.5} rtf_lt_1={rtf_ok} p95_lt_80ms={p95_ok} first_lt_200ms={first_ok}",
            s.p50_ms, s.p95_ms
        );
        println!(
            "fargan_note: features are stand_in_voiced_frame, not LPCNet analysis of CHIMERA or Piper"
        );
    }
}

/// `nonverbal` plus every `next_chunk`. The first returned time is from the
/// start of `nonverbal` through the first chunk. Later times are one 80 ms
/// `render_frame` each.
fn render_timed(kind: Kind, mood: Mood) -> (f64, Vec<f64>, Vec<f32>) {
    let started = Instant::now();
    let mut gesture = nonverbal(kind, mood);
    let mut first_audio_ms = None;
    let mut chunk_ms = Vec::new();
    let mut audio = Vec::new();
    loop {
        let tick = Instant::now();
        let Some(chunk) = gesture.next_chunk() else {
            break;
        };
        chunk_ms.push(tick.elapsed().as_secs_f64() * 1_000.0);
        if first_audio_ms.is_none() {
            first_audio_ms = Some(started.elapsed().as_secs_f64() * 1_000.0);
        }
        audio.extend_from_slice(&chunk);
    }
    (first_audio_ms.unwrap_or(0.0), chunk_ms, audio)
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Breath => "breath",
        Kind::Laugh => "laugh",
        Kind::Sigh => "sigh",
        Kind::MmHm => "mm-hm",
    }
}

fn pin_cpu0() -> &'static str {
    let mask: u64 = 1;
    let rc: i64;
    unsafe {
        std::arch::asm!(
            "syscall",
            in("rax") 203i64,
            in("rdi") 0i64,
            in("rsi") 8i64,
            in("rdx") &mask,
            lateout("rax") rc,
            out("rcx") _,
            out("r11") _,
            options(nostack),
        );
    }
    if rc == 0 {
        "ok"
    } else {
        "failed"
    }
}

fn write_wav(path: &str, samples: &[f32]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    let data_bytes = (samples.len() * 2) as u32;
    let mut header = Vec::with_capacity(44);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    header.extend_from_slice(&16u32.to_le_bytes());
    header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&SAMPLE_RATE_HZ.to_le_bytes());
    header.extend_from_slice(&(SAMPLE_RATE_HZ * 2).to_le_bytes());
    header.extend_from_slice(&2u16.to_le_bytes());
    header.extend_from_slice(&16u16.to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&data_bytes.to_le_bytes());
    file.write_all(&header)?;
    for sample in samples {
        let pcm = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        file.write_all(&pcm.to_le_bytes())?;
    }
    Ok(())
}
