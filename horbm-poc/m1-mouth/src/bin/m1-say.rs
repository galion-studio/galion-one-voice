//! Bench and one-shot speak for the Piper mouth.
//!
//! `m1-say --bench` writes `bench.json` and 16 kHz WAVs. Exit 0 means every
//! sentence had RTF under 1, first audio under 200 ms, and the pooled
//! full-chunk p95 under 80 ms. Exit 1 means that run missed a gate. Exit 2
//! means the voice was missing or the arguments were wrong, so nothing
//! was measured.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use m1_mouth::{
    first_clause, gates_pass, nearest_rank, voice_files, ChunkKind, Engine, Mouth, PiperMouth,
    SpeakChunk, BENCH_SENTENCES, FRAME_SAMPLES, SAMPLE_RATE,
};

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("{err}");
            ExitCode::from(2)
        }
    }
}

fn run(args: Vec<String>) -> Result<u8, String> {
    if args.is_empty() || args.iter().any(|arg| arg == "--help" || arg == "-h") {
        eprintln!(
            "m1-say \"text\" [--engine piper|matcha] [--wav PATH]\n\
             m1-say --bench [--whole] [--engine piper|matcha] [--out-dir DIR]\n\
             \n\
             Default engine is piper. One intra-op thread. Nothing listens.\n\
             --bench exit 0: RTF < 1, first audio < 200 ms, full-chunk p95 < 80 ms.\n\
             exit 1: a measured sentence missed that gate.\n\
             exit 2: missing voice or a bad argument. Not measured."
        );
        if args.is_empty() {
            return Err("missing text or --bench".to_string());
        }
        return Ok(0);
    }
    let mut engine = Engine::Piper;
    let mut bench = false;
    let mut whole = false;
    let mut out_dir = PathBuf::from("/tmp/m1-mouth-bench");
    let mut wav: Option<PathBuf> = None;
    let mut text: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--engine" => {
                i += 1;
                let name = args
                    .get(i)
                    .ok_or_else(|| "--engine needs piper or matcha".to_string())?;
                engine = Engine::parse(name).ok_or_else(|| format!("unknown engine {name}"))?;
            }
            "--bench" => bench = true,
            "--whole" => whole = true,
            "--out-dir" => {
                i += 1;
                out_dir = PathBuf::from(
                    args.get(i)
                        .ok_or_else(|| "--out-dir needs a path".to_string())?,
                );
            }
            "--wav" => {
                i += 1;
                wav = Some(PathBuf::from(
                    args.get(i)
                        .ok_or_else(|| "--wav needs a path".to_string())?,
                ));
            }
            other if other.starts_with("--") => return Err(format!("unknown argument {other}")),
            other => text.push(other.to_string()),
        }
        i += 1;
    }
    let files = voice_files(engine);
    if !files.ready() {
        let missing: Vec<_> = files
            .missing()
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        return Err(format!("voice files missing: {}", missing.join(", ")));
    }
    if bench {
        return bench_main(&files, whole, &out_dir);
    }
    let line = text.join(" ");
    if line.trim().is_empty() {
        return Err("missing text".to_string());
    }
    say_once(&files, &line, wav.as_deref())
}

struct SentenceOut {
    id: String,
    text: String,
    wav: String,
    first_audio_us: u64,
    rtf: f64,
    audio_s: f64,
    samples: usize,
    full_chunks: Vec<u64>,
    synth_us: u64,
    callback_calls: u32,
    first_callback_us: Option<u64>,
    peak: f32,
}

fn bench_main(files: &m1_mouth::VoiceFiles, whole: bool, out_dir: &Path) -> Result<u8, String> {
    fs::create_dir_all(out_dir).map_err(|err| format!("out dir: {err}"))?;
    let load_started = Instant::now();
    let mut mouth = PiperMouth::open(files)?;
    let load_us = load_started.elapsed().as_micros() as u64;
    let warm_started = Instant::now();
    let _ = mouth.speak_chunk(SpeakChunk {
        text: "Hello.",
        index: 0,
        kind: ChunkKind::Speech,
    });
    if let Some(err) = mouth.last_error() {
        return Err(format!("warmup failed: {err}"));
    }
    let warm_us = warm_started.elapsed().as_micros() as u64;
    mouth.cancel();

    let mut sentences = Vec::new();
    let mut pooled = Vec::new();
    for (index, text) in BENCH_SENTENCES.iter().enumerate() {
        eprint!("sentence {}/{} ", index + 1, BENCH_SENTENCES.len());
        let _ = std::io::stderr().flush();
        let sentence = speak_sentence(&mut mouth, text, whole)?;
        eprintln!(
            "first {:.2} ms  rtf {:.3}  audio {:.3} s",
            sentence.report.first_audio_us as f64 / 1000.0,
            sentence.report.rtf,
            sentence.report.audio_s
        );
        let wav_name = format!("s{index}.wav");
        write_wav(&out_dir.join(&wav_name), sentence.samples_pcm.as_slice())?;
        pooled.extend_from_slice(&sentence.report.full_chunks);
        sentences.push(SentenceOut {
            id: format!("s{index}"),
            text: (*text).to_string(),
            wav: wav_name,
            first_audio_us: sentence.report.first_audio_us,
            rtf: sentence.report.rtf,
            audio_s: sentence.report.audio_s,
            samples: sentence.report.samples,
            full_chunks: sentence.report.full_chunks,
            synth_us: sentence.report.synth_us,
            callback_calls: sentence.report.callback_calls,
            first_callback_us: sentence.report.first_callback_us,
            peak: sentence.report.peak,
        });
    }

    let mut pooled_sorted = pooled.clone();
    pooled_sorted.sort_unstable();
    let p50 = nearest_rank(&pooled_sorted, 0.50);
    let p95 = nearest_rank(&pooled_sorted, 0.95);
    let chunk_max = pooled_sorted.last().copied();
    let mut pass = true;
    let mut rows = Vec::new();
    for sentence in &sentences {
        let mut times = sentence.full_chunks.clone();
        times.sort_unstable();
        let sentence_p95 = nearest_rank(&times, 0.95);
        let sentence_pass = gates_pass(sentence.rtf, sentence.first_audio_us, sentence_p95);
        if !sentence_pass {
            pass = false;
        }
        rows.push(serde_json::json!({
            "id": sentence.id,
            "text": sentence.text,
            "wav": sentence.wav,
            "first_audio_us": sentence.first_audio_us,
            "first_audio_ms": sentence.first_audio_us as f64 / 1000.0,
            "rtf": sentence.rtf,
            "audio_s": sentence.audio_s,
            "samples": sentence.samples,
            "full_chunk_n": sentence.full_chunks.len(),
            "full_chunk_p50_us": nearest_rank(&times, 0.50),
            "full_chunk_p95_us": sentence_p95,
            "full_chunk_max_us": times.last().copied(),
            "synth_us": sentence.synth_us,
            "callback_calls": sentence.callback_calls,
            "first_callback_us": sentence.first_callback_us,
            "peak": sentence.peak,
            "pass": sentence_pass,
        }));
    }
    if !p95.is_some_and(|us| us < 80_000) {
        pass = false;
    }
    let summary = serde_json::json!({
        "engine": files.engine.name(),
        "voice": files.model.display().to_string(),
        "lexicon": files.lexicon.display().to_string(),
        "model_hz": mouth.model_hz(),
        "out_hz": SAMPLE_RATE,
        "frame_samples": FRAME_SAMPLES,
        "threads": 1,
        "provider": "cpu",
        "whole": whole,
        "load_us": load_us,
        "warm_us": warm_us,
        "warm_in_measurements": false,
        "rustc": rustc_version(),
        "cpu": cpu_info(),
        "pooled_full_chunk_n": pooled.len(),
        "pooled_p50_us": p50,
        "pooled_p95_us": p95,
        "pooled_max_us": chunk_max,
        "percentile": "round((n-1)*p) on the sorted full chunks",
        "pass": pass,
        "sentences": rows,
    });
    let json = serde_json::to_string_pretty(&summary).map_err(|err| err.to_string())?;
    fs::write(out_dir.join("bench.json"), json.as_bytes())
        .map_err(|err| format!("bench.json: {err}"))?;
    println!("{json}");
    Ok(if pass { 0 } else { 1 })
}

struct Rendered {
    report: SentenceOut,
    samples_pcm: Vec<i16>,
}

fn speak_sentence(mouth: &mut PiperMouth, text: &str, whole: bool) -> Result<Rendered, String> {
    mouth.cancel();
    let (first, rest) = if whole {
        (text.to_string(), String::new())
    } else {
        first_clause(text)
    };
    let mut index = 0u32;
    let mut total_us = 0u64;
    let mut first_audio_us = 0u64;
    let mut full_chunks = Vec::new();
    let mut synth_us = 0u64;
    let mut callback_calls = 0u32;
    let mut first_callback_us = None;
    let mut saw_audio = false;
    loop {
        // Index 0 is the first clause. Later ticks pass the remainder, which
        // is what s3-duplex does. The remainder is synthesized on the first
        // of those ticks and appended behind audio already buffered.
        let text_now = if index == 0 || rest.is_empty() {
            first.as_str()
        } else {
            rest.as_str()
        };
        let started = Instant::now();
        let chunk = mouth.speak_chunk(SpeakChunk {
            text: text_now,
            index,
            kind: ChunkKind::Speech,
        });
        let us = started.elapsed().as_micros() as u64;
        if let Some(err) = mouth.last_error() {
            return Err(format!("{text:?}: {err}"));
        }
        if index == 0 {
            first_audio_us = us;
            callback_calls = mouth.last_callback_calls();
            first_callback_us = mouth.last_first_callback_us();
        }
        synth_us += mouth.last_synth_us();
        let taken = mouth.last_take();
        total_us += us;
        if taken == FRAME_SAMPLES {
            full_chunks.push(us);
        }
        if chunk.audible() || taken > 0 {
            saw_audio = true;
        }
        if mouth.pending() == 0 {
            if index == 0 && !rest.is_empty() {
                index = 1;
                continue;
            }
            break;
        }
        index = index.saturating_add(1);
        if index > 10_000 {
            return Err("stopped after 10000 chunks".to_string());
        }
    }
    if !saw_audio {
        return Err(format!("{text:?} produced no audio"));
    }
    let samples = mouth.samples();
    if samples.iter().any(|sample| !sample.is_finite()) {
        return Err("non-finite sample in the utterance".to_string());
    }
    let peak = samples
        .iter()
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    let pcm: Vec<i16> = samples.iter().copied().map(f32_to_i16_pub).collect();
    let audio_s = samples.len() as f64 / f64::from(SAMPLE_RATE);
    if audio_s == 0.0 {
        return Err("audio duration is 0".to_string());
    }
    let rtf = (total_us as f64 / 1_000_000.0) / audio_s;
    Ok(Rendered {
        samples_pcm: pcm,
        report: SentenceOut {
            id: String::new(),
            text: text.to_string(),
            wav: String::new(),
            first_audio_us,
            rtf,
            audio_s,
            samples: samples.len(),
            full_chunks,
            synth_us,
            callback_calls,
            first_callback_us,
            peak,
        },
    })
}

fn f32_to_i16_pub(sample: f32) -> i16 {
    if !sample.is_finite() {
        return 0;
    }
    (sample * 32767.0).round().clamp(-32768.0, 32767.0) as i16
}

fn say_once(files: &m1_mouth::VoiceFiles, text: &str, wav: Option<&Path>) -> Result<u8, String> {
    let mut mouth = PiperMouth::open(files)?;
    let rendered = speak_sentence(&mut mouth, text, true)?;
    if let Some(path) = wav {
        write_wav(path, &rendered.samples_pcm)?;
        eprintln!("wrote {}", path.display());
    }
    println!(
        "{{\"first_audio_us\":{},\"rtf\":{},\"audio_s\":{},\"samples\":{}}}",
        rendered.report.first_audio_us,
        rendered.report.rtf,
        rendered.report.audio_s,
        rendered.report.samples
    );
    Ok(0)
}

fn write_wav(path: &Path, pcm: &[i16]) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(44 + pcm.len() * 2);
    let data_len = (pcm.len() * 2) as u32;
    let riff_len = 36 + data_len;
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&riff_len.to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    let byte_rate = SAMPLE_RATE * 2;
    bytes.extend_from_slice(&byte_rate.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for sample in pcm {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|err| format!("wav dir: {err}"))?;
        }
    }
    fs::write(path, bytes).map_err(|err| format!("wav {}: {err}", path.display()))
}

fn rustc_version() -> String {
    std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "not measured".to_string())
}

fn cpu_info() -> serde_json::Value {
    let text = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    serde_json::json!({
        "model_name": cpu_field(&text, "model name"),
        "vendor_id": cpu_field(&text, "vendor_id"),
        "cpu_mhz": cpu_field(&text, "cpu MHz"),
        "logical_cpus": text.lines().filter(|line| line.starts_with("processor")).count(),
        "cpus_allowed_list": status_field(&status, "Cpus_allowed_list"),
    })
}

fn cpu_field(text: &str, key: &str) -> String {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(key) {
            if let Some((_, value)) = rest.split_once(':') {
                let value = value.trim();
                if !value.is_empty() {
                    return value.to_string();
                }
            }
        }
    }
    "not measured".to_string()
}

fn status_field(text: &str, key: &str) -> String {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(key) {
            if let Some((_, value)) = rest.split_once(':') {
                let value = value.trim();
                if !value.is_empty() {
                    return value.to_string();
                }
            }
        }
    }
    "not measured".to_string()
}
