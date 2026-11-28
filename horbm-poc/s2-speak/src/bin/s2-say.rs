// SPDX-License-Identifier: MIT
//! `s2-say "text" --rate --pitch-st --mood`
//!
//! Stdout is JSON lines. The WAV, when asked for, is peak-scaled so a listener
//! and an ASR can hear the physical model. The engine samples themselves stay
//! unscaled in the `--pcm` file.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use chimera::anatomy::human::BodyName;
use s2_speak::{
    artic_names, decode_dict, resolve, ChunkMeta, Speaker, BENCH_SENTENCES, CHUNK_MS,
    SAMPLE_RATE,
};

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("s2-say: {err}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let args = Args::parse(env::args().skip(1))?;
    if args.help {
        println!("{}", usage());
        return Ok(ExitCode::SUCCESS);
    }
    let dict = load_dict(args.dict.as_deref())?;
    let warm_at = Instant::now();
    let mut speaker = Speaker::warmup(dict.as_deref(), args.body)?;
    let warm_us = warm_at.elapsed().as_micros() as u64;
    if args.bench {
        return bench(&mut speaker, &args, warm_us);
    }
    let text = args.text.as_deref().ok_or("missing text; see --help")?;
    let prosody = resolve(&args.mood, args.rate, args.pitch_st)?;
    let mut pcm: Vec<f32> = Vec::new();
    let report = speaker.say(text, prosody, !args.whole, |chunk, meta| {
        write_chunk_line(meta);
        let _ = io::stdout().flush();
        pcm.extend_from_slice(chunk);
    })?;
    write_done(&report);
    if let Some(path) = &args.pcm {
        write_pcm(path, &pcm)?;
    }
    if let Some(path) = &args.wav {
        let scale = write_wav(path, &pcm, SAMPLE_RATE as u32)?;
        eprintln!("wav {} peak-scale {scale:.6}", path.display());
    }
    eprintln!(
        "ttfa_ms {:.2}  rtf {:.3}  audio_s {:.3}  dict {}  cpu {}",
        report.ttfa.as_secs_f64() * 1.0e3,
        report.rtf(),
        report.audio_s(),
        speaker.dict_loaded,
        cpu_model(),
    );
    Ok(ExitCode::SUCCESS)
}

fn bench(speaker: &mut Speaker, args: &Args, warm_us: u64) -> Result<ExitCode, String> {
    let dir = args
        .out_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from("/tmp/s2-speak-bench"));
    fs::create_dir_all(&dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let prosody = resolve(&args.mood, args.rate, args.pitch_st)?;
    let mut sentences = Vec::new();
    let mut pass = true;
    for (i, text) in BENCH_SENTENCES.iter().enumerate() {
        let mut pcm = Vec::new();
        let report = speaker.say(text, prosody, !args.whole, |chunk, _meta| pcm.extend_from_slice(chunk))?;
        let wav = dir.join(format!("s{i}.wav"));
        let scale = write_wav(&wav, &pcm, SAMPLE_RATE as u32)?;
        let full = report.full_chunk_us();
        let (p50, p95) = percentiles(&full);
        let ttfa_ms = report.ttfa.as_secs_f64() * 1.0e3;
        let rtf = report.rtf();
        let row_pass = rtf < 1.0 && ttfa_ms < 200.0 && report.nonfinite == 0;
        if !row_pass {
            pass = false;
        }
        eprintln!(
            "s{i}  ttfa_ms {ttfa_ms:.2}  rtf {rtf:.3}  chunk_us p50 {p50} p95 {p95}  {}",
            if row_pass { "PASS" } else { "FAIL" }
        );
        sentences.push(serde_json::json!({
            "id": format!("s{i}"),
            "text": text,
            "wav": wav.file_name().and_then(|s| s.to_str()),
            "first_clause": report.first_clause,
            "rest": report.rest,
            "ipa_first": report.ipa_first,
            "ipa_rest": report.ipa_rest,
            "ttfa_ms": ttfa_ms,
            "rtf": rtf,
            "audio_s": report.audio_s(),
            "compute_us": report.compute_us(),
            "plan_first_us": report.plan_first_us,
            "plan_rest_us": report.plan_rest_us,
            "samples": report.samples,
            "nonfinite": report.nonfinite,
            "full_chunks": full.len(),
            "chunk_us_p50": p50,
            "chunk_us_p95": p95,
            "chunk_us": full,
            "wav_peak_scale": scale,
            "pass": row_pass,
        }));
    }
    let summary = serde_json::json!({
        "event": "bench",
        "incremental": !args.whole,
        "pass": pass,
        "gate": "rtf < 1 and ttfa_ms < 200 on each sentence, full 80 ms chunks, 1 process",
        "chunk_ms": CHUNK_MS,
        "sample_rate": SAMPLE_RATE,
        "warm_us": warm_us,
        "dict_loaded": speaker.dict_loaded,
        "mood": prosody.mood,
        "rate": prosody.rate,
        "pitch_st": prosody.pitch_st,
        "energy": prosody.energy,
        "pre_pause_ms": prosody.pre_pause_ms,
        "body": speaker.body().as_str(),
        "cpu": cpu_model(),
        "cpus_allowed": cpus_allowed(),
        "artic_names": artic_names(),
        "sentences": sentences,
    });
    let path = dir.join("bench.json");
    fs::write(&path, serde_json::to_vec_pretty(&summary).map_err(|e| e.to_string())?)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    println!("{summary}");
    eprintln!(
        "{}  wrote {}  cpu {}  cpus {}",
        if pass { "PASS" } else { "FAIL" },
        path.display(),
        cpu_model(),
        cpus_allowed(),
    );
    Ok(if pass { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

fn write_chunk_line(meta: &ChunkMeta) {
    let line = serde_json::json!({
        "event": "chunk",
        "i": meta.index,
        "when": meta.when.as_str(),
        "t0_s": meta.t0_s,
        "samples": meta.samples,
        "compute_us": meta.compute_us,
        "rms": meta.rms,
        "f0_hz": meta.f0_hz,
        "velum": meta.velum,
        "gate": meta.gate,
        "clock_s": meta.clock_s,
        "artic": meta.artic,
    });
    println!("{line}");
}

fn write_done(report: &s2_speak::SayReport) {
    let full = report.full_chunk_us();
    let (p50, p95) = percentiles(&full);
    let line = serde_json::json!({
        "event": "done",
        "first_clause": report.first_clause,
        "rest": report.rest,
        "ipa_first": report.ipa_first,
        "ipa_rest": report.ipa_rest,
        "ttfa_ms": report.ttfa.as_secs_f64() * 1.0e3,
        "rtf": report.rtf(),
        "audio_s": report.audio_s(),
        "compute_us": report.compute_us(),
        "plan_first_us": report.plan_first_us,
        "plan_rest_us": report.plan_rest_us,
        "chunk_us_p50": p50,
        "chunk_us_p95": p95,
        "nonfinite": report.nonfinite,
        "dict": report.dict_loaded,
        "f0_hz": report.f0_hz,
        "artic_names": artic_names(),
    });
    println!("{line}");
}

/// Nearest index on the sorted sample: rank = round((n-1) * p).
fn percentiles(values: &[u64]) -> (u64, u64) {
    if values.is_empty() {
        return (0, 0);
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let at = |p: f64| {
        let rank = ((sorted.len() - 1) as f64 * p).round() as usize;
        sorted[rank.min(sorted.len() - 1)]
    };
    (at(0.50), at(0.95))
}

fn write_pcm(path: &Path, pcm: &[f32]) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(pcm.len() * 4);
    for sample in pcm {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(path, bytes).map_err(|err| format!("{}: {err}", path.display()))
}

/// 16-bit mono WAV, peak scaled to 0.89. Returns the scale (0.89 / peak), or 0 if silent.
fn write_wav(path: &Path, pcm: &[f32], sample_rate: u32) -> Result<f64, String> {
    let peak = pcm.iter().map(|s| s.abs() as f64).fold(0.0_f64, f64::max);
    let scale = if peak > 0.0 { 0.89 / peak } else { 0.0 };
    let mut body = Vec::with_capacity(pcm.len() * 2);
    for sample in pcm {
        let y = ((*sample as f64) * scale).clamp(-1.0, 1.0);
        let n = (y * 32767.0).round() as i16;
        body.extend_from_slice(&n.to_le_bytes());
    }
    let data_len = body.len() as u32;
    let mut wav = Vec::with_capacity(44 + body.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&body);
    fs::write(path, wav).map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(scale)
}

fn load_dict(flag: Option<&Path>) -> Result<Option<String>, String> {
    let path = if let Some(path) = flag {
        path.to_path_buf()
    } else if let Some(env_path) = env::var_os("S2_CMUDICT") {
        PathBuf::from(env_path)
    } else {
        let baked = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/data/cmudict.txt.gz"));
        if baked.is_file() {
            baked
        } else if Path::new("s2-speak/data/cmudict.txt.gz").is_file() {
            PathBuf::from("s2-speak/data/cmudict.txt.gz")
        } else if Path::new("data/cmudict.txt.gz").is_file() {
            PathBuf::from("data/cmudict.txt.gz")
        } else {
            eprintln!("s2-say: no CMUdict; letter-to-sound only. Run s2-speak/scripts/fetch-dict.sh");
            return Ok(None);
        }
    };
    let bytes = fs::read(&path).map_err(|err| format!("{}: {err}", path.display()))?;
    let text = decode_dict(&bytes)?;
    eprintln!("s2-say: dict {} ({} bytes text)", path.display(), text.len());
    Ok(Some(text))
}

fn cpu_model() -> String {
    fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("model name"))
                .map(|rest| rest.trim_start_matches([':', ' ', '\t']).to_string())
        })
        .unwrap_or_else(|| "not measured".into())
}

fn cpus_allowed() -> String {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("Cpus_allowed_list:"))
                .map(|rest| rest.trim().to_string())
        })
        .unwrap_or_else(|| "not measured".into())
}

struct Args {
    help: bool,
    bench: bool,
    whole: bool,
    text: Option<String>,
    mood: String,
    rate: Option<f64>,
    pitch_st: Option<f64>,
    body: BodyName,
    dict: Option<PathBuf>,
    wav: Option<PathBuf>,
    pcm: Option<PathBuf>,
    out_dir: Option<PathBuf>,
}

impl Args {
    fn parse(raw: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut args = Args {
            help: false,
            bench: false,
            whole: false,
            text: None,
            mood: "neutral".into(),
            rate: None,
            pitch_st: None,
            body: BodyName::Male,
            dict: None,
            wav: None,
            pcm: None,
            out_dir: None,
        };
        let mut it = raw.peekable();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "-h" | "--help" => args.help = true,
                "--bench" => args.bench = true,
                "--whole" => args.whole = true,
                "--rate" => args.rate = Some(number("--rate", &mut it)?),
                "--pitch-st" => args.pitch_st = Some(number("--pitch-st", &mut it)?),
                "--mood" => args.mood = need("--mood", &mut it)?,
                "--body" => args.body = BodyName::parse(&need("--body", &mut it)?),
                "--dict" => args.dict = Some(PathBuf::from(need("--dict", &mut it)?)),
                "--wav" => args.wav = Some(PathBuf::from(need("--wav", &mut it)?)),
                "--pcm" => args.pcm = Some(PathBuf::from(need("--pcm", &mut it)?)),
                "--out-dir" => args.out_dir = Some(PathBuf::from(need("--out-dir", &mut it)?)),
                other if other.starts_with('-') => return Err(format!("unknown flag {other}")),
                other => {
                    if args.text.is_some() {
                        return Err("one text argument".into());
                    }
                    args.text = Some(other.to_string());
                }
            }
        }
        Ok(args)
    }
}

fn need(flag: &str, it: &mut std::iter::Peekable<impl Iterator<Item = String>>) -> Result<String, String> {
    it.next().ok_or_else(|| format!("{flag} needs a value"))
}

fn number(flag: &str, it: &mut std::iter::Peekable<impl Iterator<Item = String>>) -> Result<f64, String> {
    let text = need(flag, it)?;
    text.parse::<f64>()
        .map_err(|_| format!("{flag} is not a number: {text}"))
        .and_then(|n| {
            if n.is_finite() {
                Ok(n)
            } else {
                Err(format!("{flag} is not finite"))
            }
        })
}

fn usage() -> &'static str {
    "s2-say \"text\" [--rate N] [--pitch-st N] [--mood NAME] [--body male|female|child]\n\
     [--dict PATH] [--wav PATH] [--pcm PATH]\n\
     s2-say --bench [--whole] [--out-dir DIR] [--mood NAME] [--rate N] [--pitch-st N]\n\
     \n\
     Stdout is one JSON object per line. --bench writes WAV files and bench.json.\n\
     CMUdict: s2-speak/scripts/fetch-dict.sh  (gitignored). Without it, letter-to-sound."
}
