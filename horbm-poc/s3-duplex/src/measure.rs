//! Scripted two-sided measurement. Synthetic tones, not a committed WAV.
//! The transcript is the script. Pitch and energy are estimated from the
//! samples. The loop clock is the 80 ms frame.

use std::time::Instant;

use crate::duplex::{gap_ms, Duplex, Event};
use crate::mouth::Mouth;
use crate::partials::ScriptedPartials;
use crate::prefix::PrefixIndex;
use crate::prosody::fill_tone;
use crate::{open_mouth, MouthKind, FRAME_MS, FRAME_SAMPLES, MISS, SAMPLE_RATE};

#[derive(Clone, Debug)]
pub struct Report {
    pub cpu_model: String,
    pub logical_cpus: usize,
    /// The tick runs on this thread. Vosk, when used, is capped separately.
    pub loop_threads: u32,
    pub omp_cap: u32,
    pub audio_ms: u64,
    pub tick_ms: f64,
    pub rtf: f64,
    /// p50 / p95 / max of ticks that called the mouth. Milliseconds.
    pub mouth_p50_ms: f64,
    pub mouth_p95_ms: f64,
    pub mouth_max_ms: f64,
    pub mouth_ticks: usize,
    pub response_n: usize,
    pub response_gap_p50_ms: u64,
    pub response_gap_p95_ms: u64,
    pub first_mouth_p50_ms: u64,
    pub first_mouth_p95_ms: u64,
    pub content_gaps_ms: Vec<u64>,
    pub barge_stop_ms: Vec<u64>,
    pub backchannel_after_voiced_ms: Vec<u64>,
    pub flat_hold_gap_ms: u64,
    pub pass: bool,
}

impl Report {
    pub fn text(&self) -> String {
        format!(
            "cpu_model={}\nlogical_cpus={}\nloop_threads={}\nomp_cap={}\naudio_ms={}\ntick_ms={:.3}\nrtf={:.4}\nmouth_ticks={}\nmouth_p50_ms={:.3}\nmouth_p95_ms={:.3}\nmouth_max_ms={:.3}\nresponse_n={}\nresponse_gap_p50_ms={}\nresponse_gap_p95_ms={}\nfirst_mouth_p50_ms={}\nfirst_mouth_p95_ms={}\ncontent_gaps_ms={:?}\nbarge_stop_ms={:?}\nbackchannel_after_voiced_ms={:?}\nflat_hold_gap_ms={}\npass={}\n",
            self.cpu_model,
            self.logical_cpus,
            self.loop_threads,
            self.omp_cap,
            self.audio_ms,
            self.tick_ms,
            self.rtf,
            self.mouth_ticks,
            self.mouth_p50_ms,
            self.mouth_p95_ms,
            self.mouth_max_ms,
            self.response_n,
            self.response_gap_p50_ms,
            self.response_gap_p95_ms,
            self.first_mouth_p50_ms,
            self.first_mouth_p95_ms,
            self.content_gaps_ms,
            self.barge_stop_ms,
            self.backchannel_after_voiced_ms,
            self.flat_hold_gap_ms,
            self.pass
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Strong,
    Mild,
    Rise,
    Flat,
}

struct Trial {
    words: &'static [&'static str],
    shape: Shape,
    guess: bool,
}

/// Nearest rank. `p` is 0.50 or 0.95. `sorted` is ascending.
pub fn percentile(sorted: &[u64], p: f64) -> u64 {
    let n = sorted.len();
    let rank = ((p * n as f64).ceil() as usize).clamp(1, n);
    sorted[rank - 1]
}

pub fn measure() -> Report {
    measure_with(MouthKind::Chimera).unwrap_or_else(|err| panic!("chimera mouth: {err}"))
}

pub fn measure_with(kind: MouthKind) -> Result<Report, String> {
    crate::cap_blas_threads();
    // Fail here when the voice files are missing. The trials open the mouth again.
    drop(open_mouth(kind, None)?);
    Ok(measure_kind(kind))
}

fn expected_reply(kind: MouthKind, words: &[&str]) -> String {
    let (gist, atomic) = match words {
        ["are", "you", "here"] => ("Right here.", true),
        ["where", "is", "the", "kettle"] => ("The kettle is on the hob.", false),
        _ => (MISS, true),
    };
    match kind.cut() {
        crate::SpeechCut::Words2 => crate::prefix::first_clause(gist, atomic).0,
        crate::SpeechCut::Clause => {
            if atomic {
                gist.to_string()
            } else {
                m1_mouth::clause_cut(gist).0
            }
        }
    }
}

fn measure_kind(kind: MouthKind) -> Report {
    let trials = [
        Trial {
            words: &["where", "is", "the", "kettle"],
            shape: Shape::Strong,
            guess: true,
        },
        Trial {
            words: &["are", "you", "here"],
            shape: Shape::Strong,
            guess: true,
        },
        Trial {
            words: &["who", "won", "the", "match"],
            shape: Shape::Strong,
            guess: false,
        },
        Trial {
            words: &["where", "is", "the", "kettle"],
            shape: Shape::Strong,
            guess: true,
        },
        Trial {
            words: &["where", "is", "the", "kettle"],
            shape: Shape::Mild,
            guess: true,
        },
        Trial {
            words: &["are", "you", "here"],
            shape: Shape::Mild,
            guess: true,
        },
        Trial {
            words: &["who", "won", "the", "match"],
            shape: Shape::Mild,
            guess: false,
        },
        Trial {
            words: &["are", "you", "here"],
            shape: Shape::Mild,
            guess: true,
        },
        Trial {
            words: &["are", "you", "here"],
            shape: Shape::Rise,
            guess: true,
        },
        Trial {
            words: &["where", "is", "the", "kettle"],
            shape: Shape::Rise,
            guess: true,
        },
    ];

    let mut content_gaps = Vec::new();
    let mut first_mouth = Vec::new();
    let mut nods = Vec::new();
    let mut mouth_us = Vec::new();
    let mut audio_samples = 0usize;
    let mut tick = std::time::Duration::ZERO;

    for trial in trials {
        let (frames, cues) = script(&trial.words, trial.shape, silence_frames(trial.shape));
        audio_samples += frames.len() * FRAME_SAMPLES;
        let (duplex, outs, elapsed) = run(kind, &frames, cues, &mut mouth_us);
        tick += elapsed;
        let speak = duplex.events().iter().find_map(|event| match event {
            Event::SpeakStart {
                text, gap_ms, t_ms, ..
            } => Some((text.as_str(), *gap_ms, *t_ms)),
            _ => None,
        });
        let (text, gap, speak_at) = speak.unwrap_or(("missing", 0, 0));
        let expect = expected_reply(kind, trial.words);
        let expect_gap = match trial.shape {
            Shape::Mild => 160,
            Shape::Strong | Shape::Rise => 80,
            Shape::Flat => 720,
        };
        assert_eq!(
            text,
            expect,
            "words {:?} json {}",
            trial.words,
            duplex.jsonl()
        );
        assert_eq!(
            gap,
            expect_gap,
            "words {:?} json {}",
            trial.words,
            duplex.jsonl()
        );
        content_gaps.push(gap);
        if trial.guess {
            let guess_at = duplex
                .events()
                .iter()
                .find_map(|event| match event {
                    Event::Guess { t_ms, .. } => Some(*t_ms),
                    _ => None,
                })
                .expect("prefix guess");
            assert!(guess_at < speak_at, "guess {guess_at} speak {speak_at}");
        } else {
            assert!(!duplex
                .events()
                .iter()
                .any(|event| matches!(event, Event::Guess { .. })));
        }
        let mouth = first_audible_gap(&frames, &outs);
        first_mouth.push(mouth);
        for event in duplex.events() {
            if let Event::Backchannel {
                after_voiced_ms,
                text,
                ..
            } = event
            {
                assert_eq!(text, "mm-hm");
                nods.push(*after_voiced_ms);
            }
        }
        let _ = outs;
    }

    let flat = Trial {
        words: &["where", "is", "the", "kettle"],
        shape: Shape::Flat,
        guess: true,
    };
    let (frames, cues) = script(flat.words, Shape::Flat, 9);
    audio_samples += frames.len() * FRAME_SAMPLES;
    let (duplex, _, elapsed) = run(kind, &frames, cues, &mut mouth_us);
    tick += elapsed;
    let flat_gap = duplex
        .events()
        .iter()
        .find_map(|event| match event {
            Event::SpeakStart { gap_ms, .. } => Some(*gap_ms),
            _ => None,
        })
        .expect("flat contour still yields at the hold pause");
    assert_eq!(flat_gap, 720, "flat hold is eot.toml hold_pause_ms");

    let (barge_stops, barge_audio, barge_tick) = barge_case(kind, &mut mouth_us);
    audio_samples += barge_audio;
    tick += barge_tick;

    let (yeah_audio, yeah_tick) = yeah_does_not_barge(kind, &mut mouth_us);
    audio_samples += yeah_audio;
    tick += yeah_tick;

    let (nod_audio, nod_tick, resume_nods) = nod_then_resume(kind, &mut mouth_us);
    audio_samples += nod_audio;
    tick += nod_tick;
    nods.extend(resume_nods);

    let stress_frames = 8 * SAMPLE_RATE as usize / FRAME_SAMPLES;
    let mut phase = 0.2f32;
    let mut stress = Vec::with_capacity(stress_frames);
    for _ in 0..stress_frames {
        let mut frame = [0i16; FRAME_SAMPLES];
        fill_tone(&mut frame, 200.0, 5_000, &mut phase);
        stress.push(frame);
    }
    audio_samples += stress.len() * FRAME_SAMPLES;
    let (_, _, elapsed) = run(kind, &stress, Vec::new(), &mut mouth_us);
    tick += elapsed;

    content_gaps.sort_unstable();
    let mut first_sorted = first_mouth.clone();
    first_sorted.sort_unstable();
    let response_gap_p50_ms = percentile(&content_gaps, 0.50);
    let response_gap_p95_ms = percentile(&content_gaps, 0.95);
    let first_mouth_p50_ms = percentile(&first_sorted, 0.50);
    let first_mouth_p95_ms = percentile(&first_sorted, 0.95);
    let audio_ms = (audio_samples as u64) * 1000 / u64::from(SAMPLE_RATE);
    let tick_ms = tick.as_secs_f64() * 1000.0;
    let rtf = tick.as_secs_f64() / (audio_ms as f64 / 1000.0);
    mouth_us.sort_unstable();
    let mouth_p50_ms = if mouth_us.is_empty() {
        0.0
    } else {
        percentile(&mouth_us, 0.50) as f64 / 1000.0
    };
    let mouth_p95_ms = if mouth_us.is_empty() {
        0.0
    } else {
        percentile(&mouth_us, 0.95) as f64 / 1000.0
    };
    let mouth_max_ms = mouth_us.last().copied().unwrap_or(0) as f64 / 1000.0;
    let barge_ok = !barge_stops.is_empty() && barge_stops.iter().all(|ms| *ms <= 160);
    let nod_ok = !nods.is_empty() && nods.iter().all(|ms| *ms == 80);
    let first_ok = !first_sorted.is_empty() && first_sorted.iter().all(|ms| *ms < 200);
    let mouth_ok = !mouth_us.is_empty() && mouth_p95_ms < 80.0;
    let pass = rtf < 1.0
        && response_gap_p50_ms < 300
        && first_mouth_p50_ms < 200
        && first_ok
        && mouth_ok
        && barge_ok
        && nod_ok;

    Report {
        cpu_model: cpu_model(),
        logical_cpus: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(0),
        loop_threads: 1,
        omp_cap: 2,
        audio_ms,
        tick_ms,
        rtf,
        mouth_p50_ms,
        mouth_p95_ms,
        mouth_max_ms,
        mouth_ticks: mouth_us.len(),
        response_n: content_gaps.len(),
        response_gap_p50_ms,
        response_gap_p95_ms,
        first_mouth_p50_ms,
        first_mouth_p95_ms,
        content_gaps_ms: content_gaps,
        barge_stop_ms: barge_stops,
        backchannel_after_voiced_ms: nods,
        flat_hold_gap_ms: flat_gap,
        pass,
    }
}

fn silence_frames(shape: Shape) -> usize {
    match shape {
        Shape::Strong | Shape::Rise => 2,
        Shape::Mild => 3,
        Shape::Flat => 9,
    }
}

fn contour(shape: Shape) -> [(f32, i16); 8] {
    match shape {
        Shape::Strong | Shape::Flat => [
            (240.0, 8_000),
            (236.0, 8_000),
            (232.0, 8_000),
            (228.0, 8_000),
            (230.0, 8_000),
            (200.0, 7_000),
            (175.0, 4_000),
            (155.0, 2_000),
        ],
        Shape::Mild => [
            (220.0, 8_000),
            (218.0, 8_000),
            (216.0, 8_000),
            (214.0, 8_000),
            (220.0, 8_000),
            (210.0, 7_500),
            (200.0, 6_000),
            (190.0, 3_500),
        ],
        Shape::Rise => [
            (170.0, 7_000),
            (172.0, 7_000),
            (174.0, 7_000),
            (176.0, 7_000),
            (170.0, 7_000),
            (185.0, 7_000),
            (198.0, 7_000),
            (210.0, 7_000),
        ],
    }
}

fn script(
    words: &[&str],
    shape: Shape,
    silence: usize,
) -> (Vec<[i16; FRAME_SAMPLES]>, Vec<(u64, String)>) {
    let tones = contour(shape);
    let mut frames = Vec::new();
    let mut cues = Vec::new();
    let mut phase = 0.0f32;
    for (index, (hz, amp)) in tones.iter().enumerate() {
        let t = index as u64 * u64::from(FRAME_MS);
        if shape == Shape::Flat {
            // Flat pitch, steady energy. The strong table is not used.
        }
        let shown = ((index / 2) + 1).min(words.len());
        cues.push((t, words[..shown].join(" ")));
        let mut frame = [0i16; FRAME_SAMPLES];
        let (hz, amp) = if shape == Shape::Flat {
            (200.0, 8_000)
        } else {
            (*hz, *amp)
        };
        fill_tone(&mut frame, hz, amp, &mut phase);
        frames.push(frame);
    }
    for _ in 0..silence {
        frames.push([0i16; FRAME_SAMPLES]);
    }
    (frames, cues)
}

fn run(
    kind: MouthKind,
    frames: &[[i16; FRAME_SAMPLES]],
    cues: Vec<(u64, String)>,
    mouth_us: &mut Vec<u64>,
) -> (
    Duplex<Box<dyn Mouth>, ScriptedPartials>,
    Vec<crate::duplex::FrameOut>,
    std::time::Duration,
) {
    let mouth = open_mouth(kind, None).expect("mouth");
    crate::barge::tones_only();
    let mut duplex = Duplex::new(mouth, ScriptedPartials::new(cues), PrefixIndex::fixture());
    duplex.set_cut(kind.cut());
    let started = Instant::now();
    let mut outs = Vec::with_capacity(frames.len());
    for frame in frames {
        let before = duplex.mouth().renders();
        let tick_at = Instant::now();
        outs.push(duplex.tick(frame).expect("frame length"));
        if duplex.mouth().renders() != before {
            mouth_us.push(tick_at.elapsed().as_micros() as u64);
        }
    }
    (duplex, outs, started.elapsed())
}

fn first_audible_gap(frames: &[[i16; FRAME_SAMPLES]], outs: &[crate::duplex::FrameOut]) -> u64 {
    let mut last_voiced = 0u64;
    let mut ear = crate::prosody::Ear::new();
    for (index, frame) in frames.iter().enumerate() {
        let cue = ear.hear(frame);
        if cue.voiced {
            last_voiced = index as u64 * u64::from(FRAME_MS);
        }
    }
    let speak = outs
        .iter()
        .find(|frame| frame.audible() && frame.t_ms > last_voiced);
    match speak {
        Some(frame) => gap_ms(frame.t_ms, last_voiced),
        None => u64::MAX,
    }
}

fn barge_case(kind: MouthKind, mouth_us: &mut Vec<u64>) -> (Vec<u64>, usize, std::time::Duration) {
    let (mut frames, mut cues) = script(&["where", "is", "the", "kettle"], Shape::Strong, 1);
    let start = frames.len();
    let mut phase = 1.0f32;
    for step in 0..4 {
        let t = (start + step) as u64 * u64::from(FRAME_MS);
        cues.push((t, "wait stop".into()));
        let mut frame = [0i16; FRAME_SAMPLES];
        fill_tone(&mut frame, 210.0, 7_000, &mut phase);
        frames.push(frame);
    }
    let samples = frames.len() * FRAME_SAMPLES;
    let (duplex, outs, elapsed) = run(kind, &frames, cues, mouth_us);
    let stops: Vec<u64> = duplex
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::BargeIn { stop_ms, t_ms } => {
                let frame = outs.iter().find(|out| out.t_ms == *t_ms).unwrap();
                assert!(!frame.audible(), "mouth still playing at the stop frame");
                Some(*stop_ms)
            }
            _ => None,
        })
        .collect();
    assert_eq!(stops, vec![160], "events {}", duplex.jsonl());
    (stops, samples, elapsed)
}

fn yeah_does_not_barge(kind: MouthKind, mouth_us: &mut Vec<u64>) -> (usize, std::time::Duration) {
    let (mut frames, mut cues) = script(&["where", "is", "the", "kettle"], Shape::Strong, 1);
    let start = frames.len();
    let mut phase = 0.4f32;
    for step in 0..4 {
        let t = (start + step) as u64 * u64::from(FRAME_MS);
        cues.push((t, "yeah".into()));
        let mut frame = [0i16; FRAME_SAMPLES];
        fill_tone(&mut frame, 190.0, 6_000, &mut phase);
        frames.push(frame);
    }
    let samples = frames.len() * FRAME_SAMPLES;
    let (duplex, outs, elapsed) = run(kind, &frames, cues, mouth_us);
    assert!(
        !duplex
            .events()
            .iter()
            .any(|event| matches!(event, Event::BargeIn { .. })),
        "a listed backchannel cancelled the mouth:\n{}",
        duplex.jsonl()
    );
    assert!(
        outs.iter()
            .any(|frame| frame.audible() && frame.t_ms >= start as u64 * u64::from(FRAME_MS)),
        "the mouth went silent on yeah"
    );
    (samples, elapsed)
}

fn nod_then_resume(
    kind: MouthKind,
    mouth_us: &mut Vec<u64>,
) -> (usize, std::time::Duration, Vec<u64>) {
    let tones = contour(Shape::Mild);
    let mut frames = Vec::new();
    let mut cues = Vec::new();
    let mut phase = 0.0f32;
    let words = ["where", "is", "the", "kettle"];
    for (index, (hz, amp)) in tones.iter().enumerate() {
        let t = index as u64 * u64::from(FRAME_MS);
        let shown = ((index / 2) + 1).min(words.len());
        cues.push((t, words[..shown].join(" ")));
        let mut frame = [0i16; FRAME_SAMPLES];
        fill_tone(&mut frame, *hz, *amp, &mut phase);
        frames.push(frame);
    }
    frames.push([0i16; FRAME_SAMPLES]);
    // User keeps the floor. A second clause-fall inside 4.8 s must not nod.
    for step in 0..6 {
        let index = frames.len();
        let t = index as u64 * u64::from(FRAME_MS);
        cues.push((t, "where is the kettle".into()));
        let mut frame = [0i16; FRAME_SAMPLES];
        let hz = if step < 4 { 200.0 } else { 170.0 };
        let amp = if step < 4 { 7_000 } else { 3_000 };
        fill_tone(&mut frame, hz, amp, &mut phase);
        frames.push(frame);
    }
    frames.push([0i16; FRAME_SAMPLES]);
    frames.push([0i16; FRAME_SAMPLES]);
    let samples = frames.len() * FRAME_SAMPLES;
    let (duplex, _, elapsed) = run(kind, &frames, cues, mouth_us);
    let nods: Vec<u64> = duplex
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::Backchannel {
                after_voiced_ms, ..
            } => Some(*after_voiced_ms),
            _ => None,
        })
        .collect();
    assert_eq!(nods, vec![80], "nod log {}", duplex.jsonl());
    assert!(
        duplex
            .events()
            .iter()
            .any(|event| matches!(event, Event::SpeakStart { .. })),
        "the resumed turn never answered"
    );
    (samples, elapsed, nods)
}

fn cpu_model() -> String {
    let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") else {
        return "not measured".into();
    };
    text.lines()
        .find(|line| line.starts_with("model name"))
        .and_then(|line| line.split_once(':'))
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "not measured".into())
}
