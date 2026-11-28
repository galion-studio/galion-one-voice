//! Who is speaking, after her own voice is taken out of the microphone.
//!
//! One duplex tick is 80 ms. Inside it, this ear works in 20 ms slices.
//! The reference is the PCM this process already sent. A delay search of a
//! few hundred milliseconds lines that reference up with the mic, because a
//! laptop speaker is late. SpeexDSP (BSD-3-Clause, dlopen, no weights) then
//! cancels the aligned reference. Silero VAD, through the sherpa-onnx CPU
//! runtime already linked for the mouth, scores the residual. The weights
//! are the MIT Silero file. They are not compiled in.
//!
//! When the library or the file is missing, the decision is the adaptive
//! energy gate in `horbm/crates/horbm-voice/src/energy.rs`: floor −60 dB,
//! +12 dB, clamp −48 dB, and the floor follows unvoiced frames. A correlated
//! copy is still subtracted, so a missing library does not treat her voice
//! as the user. RMS 200 is not this decision.
//!
//! The raw Silero probability stays inside sherpa-onnx. `detected()` is that
//! probability after the 0.5 threshold. Two of the four slices make the tick
//! "the user", so one quiet 20 ms slice does not drop it. The 160 ms arm and
//! the one-frame hangover live in the duplex tick, on the 80 ms clock.

use std::cell::Cell;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};

use crate::{FRAME_SAMPLES, SAMPLE_RATE};

/// 20 ms. Four of these are one duplex tick.
const SLICE_SAMPLES: usize = 320;
/// How far back the reference may sit. A few hundred milliseconds.
const SEARCH_MS: usize = 400;
/// Coarse step for the delay search. 10 ms.
const LAG_STEP: usize = 160;
/// Speex tail after the bulk delay is removed. The Speex manual warns that a
/// longer tail adapts more slowly, so the search carries the delay.
const TAIL_MS: usize = 160;
/// Playback history kept for the search, plus a little spare.
const HISTORY_MS: usize = 800;
/// A copy this correlated, and at least this loud relative to the reference,
/// is her voice. Same two cuts as `horbm-voice` `cancel_echo`.
const ECHO_CORR: f32 = 0.75;
const ECHO_GAIN: f32 = 0.25;
/// Energy gate. `horbm/crates/horbm-voice/src/energy.rs`.
const ON_DB: f64 = 12.0;
const FLOOR_DB: f64 = -60.0;
const CLAMP_DB: f64 = -48.0;
/// Silero's own cut. A slice at or above this is speech.
const SILERO_THRESHOLD: f32 = 0.5;
/// Slices in one tick that count as the user. One quiet slice stays under this.
const SLICES_FOR_TICK: u32 = 2;

const _: () = assert!(FRAME_SAMPLES == SLICE_SAMPLES * 4);
const _: () = assert!(SAMPLE_RATE as usize * SEARCH_MS / 1000 == 6400);
const _: () = assert!(TAIL_MS * SAMPLE_RATE as usize / 1000 == 2560);

thread_local! {
    /// The tone measure is not speech. Set on that thread before `Duplex::new`.
    static TONES: Cell<bool> = const { Cell::new(false) };
}

/// The tone gate for this thread. Synthetic sines must not load Silero.
pub(crate) fn tones_only() {
    TONES.with(|flag| flag.set(true));
}

fn tones_requested() -> bool {
    TONES.with(|flag| flag.get())
}

/// What `/health` prints. `echo` and `vad` are the live pieces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectorStatus {
    pub echo: &'static str,
    pub vad: &'static str,
    pub reason: String,
}

static STATUS: Mutex<Option<DetectorStatus>> = Mutex::new(None);

/// The detector a duplex tick will use, and why.
///
/// Before the first duplex ear opens, this is the file and library probe.
/// After an ear opens, it is what that ear actually loaded.
pub fn detector_status() -> DetectorStatus {
    if let Some(status) = STATUS.lock().unwrap_or_else(|err| err.into_inner()).clone() {
        return status;
    }
    probe()
}

fn publish(status: DetectorStatus) {
    *STATUS.lock().unwrap_or_else(|err| err.into_inner()) = Some(status);
}

fn probe() -> DetectorStatus {
    let (echo, echo_why) = echo_probe();
    let (vad, vad_why) = vad_probe();
    status_line(echo, &echo_why, vad, &vad_why)
}

fn status_line(
    echo: &'static str,
    echo_why: &str,
    vad: &'static str,
    vad_why: &str,
) -> DetectorStatus {
    DetectorStatus {
        echo,
        vad,
        reason: format!(
            "{echo} + {vad}. {echo_why} {vad_why} Delay search {SEARCH_MS} ms, then 20 ms slices on the residual. One quiet 80 ms frame does not clear a barge."
        ),
    }
}

/// One ear for one duplex thread. Not shared.
pub struct BargeEar {
    speex: Option<Speex>,
    silero: Option<VoiceActivityDetector>,
    energy: EnergyFloor,
    sent: Vec<i16>,
    lag: Option<usize>,
    status: DetectorStatus,
}

struct EnergyFloor {
    floor_db: f64,
}

impl EnergyFloor {
    fn new() -> Self {
        Self { floor_db: FLOOR_DB }
    }

    /// The `observe` bit from `horbm-voice` `EnergyGate`. One slice, no hang.
    fn voiced(&mut self, pcm: &[i16]) -> bool {
        let db = rms_db(pcm);
        let voiced = db > (self.floor_db + ON_DB).max(CLAMP_DB);
        if !voiced {
            self.floor_db = 0.95 * self.floor_db + 0.05 * db.max(-90.0);
        }
        voiced
    }
}

/// What one 80 ms mic frame became.
pub struct Heard {
    /// At least two 20 ms slices were the user.
    pub user_voiced: bool,
    /// Mic with her voice attenuated, for the recognizer and the contour.
    pub residual: [i16; FRAME_SAMPLES],
}

impl BargeEar {
    /// Live ear. Speex when the library loads, Silero when the file loads.
    pub fn open() -> Self {
        if tones_requested() {
            return Self::energy("synthetic tones are not speech");
        }
        if cfg!(test) && std::env::var("GALION_BARGE_DETECTOR").ok().as_deref() != Some("live") {
            return Self::energy("cargo test uses tones, not Silero");
        }
        if std::env::var("GALION_BARGE_DETECTOR").ok().as_deref() == Some("energy") {
            let ear = Self::energy("GALION_BARGE_DETECTOR=energy");
            publish(ear.status.clone());
            return ear;
        }
        let ear = Self::from_env();
        publish(ear.status.clone());
        ear
    }

    /// Energy gate only. No Speex session and no Silero session.
    pub fn energy(why: &str) -> Self {
        let (echo, echo_why) = ("align", why.to_string());
        let status = status_line(echo, &echo_why, "energy", "Adaptive energy gate.");
        Self {
            speex: None,
            silero: None,
            energy: EnergyFloor::new(),
            sent: Vec::new(),
            lag: None,
            status,
        }
    }

    fn from_env() -> Self {
        let (echo_name, echo_why, speex) = match Speex::open() {
            Ok(speex) => (
                "speex",
                format!("libspeexdsp loaded ({})", speex.name),
                Some(speex),
            ),
            Err(err) => (
                "align",
                format!("libspeexdsp not loaded ({err}). A correlated copy is still subtracted."),
                None,
            ),
        };
        let (vad_name, vad_why, silero) = match find_silero() {
            Ok(path) => match load_silero(&path) {
                Ok(vad) => (
                    "silero",
                    format!("Silero file {} loaded on the CPU.", path.display()),
                    Some(vad),
                ),
                Err(err) => (
                    "energy",
                    format!("{err} Adaptive energy gate is live."),
                    None,
                ),
            },
            Err(err) => (
                "energy",
                format!("{err} Adaptive energy gate is live."),
                None,
            ),
        };
        Self {
            speex,
            silero,
            energy: EnergyFloor::new(),
            sent: Vec::new(),
            lag: None,
            status: status_line(echo_name, &echo_why, vad_name, &vad_why),
        }
    }

    /// Drop playback history. A new take must not cancel against the last reply.
    pub fn reset_take(&mut self) {
        self.sent.clear();
        self.lag = None;
        if let Some(speex) = &self.speex {
            speex.reset();
        }
        if let Some(silero) = &self.silero {
            silero.reset();
        }
        self.energy.floor_db = FLOOR_DB;
    }

    /// PCM that was just handed to the speaker.
    pub fn note_sent(&mut self, pcm: &[i16]) {
        let cap = SAMPLE_RATE as usize * HISTORY_MS / 1000;
        self.sent.extend_from_slice(pcm);
        if self.sent.len() > cap {
            let drop_n = self.sent.len() - cap;
            self.sent.drain(..drop_n);
        }
    }

    /// Cancel echo, then decide whether this tick is the user.
    pub fn hear(&mut self, mic: &[i16]) -> Heard {
        let mut residual = [0i16; FRAME_SAMPLES];
        if mic.len() != FRAME_SAMPLES {
            return Heard {
                user_voiced: false,
                residual,
            };
        }
        residual.copy_from_slice(mic);
        let playing = playback_rms(&self.sent) >= crate::prosody::VOICE_RMS;
        let (lag, corr) = if playing {
            self.delay(mic)
        } else {
            self.lag = None;
            (0, 0.0)
        };
        let mut slices = 0u32;
        for index in 0..4 {
            let off = index * SLICE_SAMPLES;
            let slice = &mic[off..off + SLICE_SAMPLES];
            let reference = aligned(&self.sent, FRAME_SAMPLES, lag, off, SLICE_SAMPLES);
            let cleaned = self.clean(slice, &reference, playing, corr);
            let speech = self.slice_is_user(&cleaned);
            if speech {
                slices += 1;
            }
            residual[off..off + SLICE_SAMPLES].copy_from_slice(&cleaned);
        }
        Heard {
            user_voiced: slices >= SLICES_FOR_TICK,
            residual,
        }
    }

    fn delay(&mut self, mic: &[i16]) -> (usize, f32) {
        let max_lag = (SAMPLE_RATE as usize * SEARCH_MS / 1000)
            .min(self.sent.len().saturating_sub(mic.len()));
        let mut best_lag = 0usize;
        let mut best = corr_at(mic, &self.sent, 0);
        let mut best_energy = window_energy(&self.sent, mic.len(), 0);
        let mut lag = LAG_STEP;
        while lag <= max_lag {
            let score = corr_at(mic, &self.sent, lag);
            let energy = window_energy(&self.sent, mic.len(), lag);
            // A pure sine matches itself at many lags. Prefer the copy that
            // actually contains the energy, not an earlier sliver of it.
            let better =
                score > best + 0.02 || ((score - best).abs() <= 0.02 && energy > best_energy);
            if better {
                best = score;
                best_lag = lag;
                best_energy = energy;
            }
            lag += LAG_STEP;
        }
        if let Some(prev) = self.lag {
            if prev <= max_lag {
                let held = corr_at(mic, &self.sent, prev);
                if held + 0.05 >= best {
                    best = held;
                    best_lag = prev;
                }
            }
        }
        self.lag = Some(best_lag);
        (best_lag, best)
    }

    fn clean(&mut self, slice: &[i16], reference: &[i16], playing: bool, corr: f32) -> Vec<i16> {
        if !playing {
            return slice.to_vec();
        }
        // Speex keeps adapting on mixed speech. A pure copy is removed by the
        // subtract, which does not wait for the filter to learn the room.
        let speex_out = if let Some(speex) = &mut self.speex {
            speex.cancel(slice, reference);
            Some(speex.last.clone())
        } else {
            None
        };
        if corr >= ECHO_CORR {
            return subtract(slice, reference);
        }
        speex_out.unwrap_or_else(|| slice.to_vec())
    }

    fn slice_is_user(&mut self, pcm: &[i16]) -> bool {
        if let Some(silero) = &mut self.silero {
            let samples: Vec<f32> = pcm.iter().map(|sample| *sample as f32 / 32768.0).collect();
            silero.accept_waveform(&samples);
            let speech = silero.detected();
            while !silero.is_empty() {
                silero.pop();
            }
            return speech;
        }
        self.energy.voiced(pcm)
    }
}

fn echo_probe() -> (&'static str, String) {
    match SpeexLib::get() {
        Ok(lib) => ("speex", format!("libspeexdsp loaded ({}).", lib.name)),
        Err(err) => (
            "align",
            format!("libspeexdsp not loaded ({err}). A correlated copy is still subtracted."),
        ),
    }
}

fn vad_probe() -> (&'static str, String) {
    match find_silero() {
        Ok(path) => (
            "silero",
            format!(
                "Silero file {} is on disk. The duplex tick loads it.",
                path.display()
            ),
        ),
        Err(err) => (
            "energy",
            format!("{err} Adaptive energy gate is the fallback."),
        ),
    }
}

fn find_silero() -> Result<PathBuf, String> {
    if let Ok(explicit) = std::env::var("GALION_SILERO_VAD") {
        if !explicit.is_empty() {
            let path = PathBuf::from(&explicit);
            if path.is_file() {
                return Ok(path);
            }
            return Err(format!("GALION_SILERO_VAD={explicit} is not a file."));
        }
    }
    let mut tried = Vec::new();
    for path in silero_candidates() {
        tried.push(path.display().to_string());
        if path.is_file() {
            return Ok(path);
        }
    }
    Err(format!(
        "Silero model not found (looked in {}).",
        tried.join(", ")
    ))
}

fn silero_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(data) = std::env::var("HORBM_DATA") {
        if !data.is_empty() {
            paths.push(PathBuf::from(data).join("vad/silero_vad.onnx"));
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    paths.push(manifest.join("../data/vad/silero_vad.onnx"));
    paths.push(manifest.join("../../voice-stack/vad/models/silero_vad.onnx"));
    paths
}

fn load_silero(path: &Path) -> Result<VoiceActivityDetector, String> {
    let mut silero = SileroVadModelConfig::default();
    silero.model = Some(path.display().to_string());
    silero.threshold = SILERO_THRESHOLD;
    // Two slices can open. One quiet slice can close. The barge hangover is ours.
    silero.min_silence_duration = 0.02;
    silero.min_speech_duration = 0.04;
    silero.window_size = 512;
    silero.max_speech_duration = 30.0;
    let config = VadModelConfig {
        silero_vad: silero,
        ten_vad: Default::default(),
        sample_rate: SAMPLE_RATE as i32,
        num_threads: 1,
        provider: Some("cpu".to_string()),
        debug: false,
    };
    VoiceActivityDetector::create(&config, 8.0).ok_or_else(|| {
        format!(
            "Silero file {} did not load in sherpa-onnx (CPU).",
            path.display()
        )
    })
}

fn aligned(sent: &[i16], mic_len: usize, lag: usize, off: usize, n: usize) -> Vec<i16> {
    let mut out = vec![0i16; n];
    if sent.is_empty() || mic_len == 0 {
        return out;
    }
    let base = sent.len() as isize - mic_len as isize - lag as isize + off as isize;
    for (index, slot) in out.iter_mut().enumerate() {
        let at = base + index as isize;
        if at >= 0 && (at as usize) < sent.len() {
            *slot = sent[at as usize];
        }
    }
    out
}

fn window_energy(sent: &[i16], mic_len: usize, lag: usize) -> f64 {
    if mic_len == 0 || sent.len() < mic_len + lag {
        return 0.0;
    }
    let start = sent.len() - mic_len - lag;
    sent[start..start + mic_len]
        .iter()
        .map(|sample| {
            let value = f64::from(*sample);
            value * value
        })
        .sum()
}

fn corr_at(mic: &[i16], sent: &[i16], lag: usize) -> f32 {
    let n = mic.len();
    if n == 0 || sent.len() < n + lag {
        return 0.0;
    }
    let start = sent.len() - n - lag;
    let mut dot = 0.0f64;
    let mut aa = 0.0f64;
    let mut bb = 0.0f64;
    let mut index = 0;
    while index < n {
        let left = f64::from(mic[index]);
        let right = f64::from(sent[start + index]);
        dot += left * right;
        aa += left * left;
        bb += right * right;
        index += 8;
    }
    if aa < 1.0 || bb < 1.0 {
        return 0.0;
    }
    (dot / (aa.sqrt() * bb.sqrt())) as f32
}

/// Remove a scaled copy. A weak match is returned unchanged, same as
/// `horbm-voice` `cancel_echo`.
fn subtract(mic: &[i16], reference: &[i16]) -> Vec<i16> {
    let n = mic.len().min(reference.len());
    if n == 0 {
        return mic.to_vec();
    }
    let mut dot_mr = 0.0f64;
    let mut dot_rr = 0.0f64;
    for index in 0..n {
        let sample = f64::from(mic[index]);
        let played = f64::from(reference[index]);
        dot_mr += sample * played;
        dot_rr += played * played;
    }
    if dot_rr < 1.0 {
        return mic.to_vec();
    }
    let gain = dot_mr / dot_rr;
    if gain < f64::from(ECHO_GAIN) {
        return mic.to_vec();
    }
    let mut residual = mic.to_vec();
    for index in 0..n {
        let cleaned = f64::from(mic[index]) - gain * f64::from(reference[index]);
        residual[index] = cleaned.round().clamp(-32768.0, 32767.0) as i16;
    }
    residual
}

fn playback_rms(sent: &[i16]) -> f32 {
    if sent.is_empty() {
        return 0.0;
    }
    let window = SAMPLE_RATE as usize * SEARCH_MS / 1000;
    let n = sent.len().min(window);
    rms(&sent[sent.len() - n..])
}

fn rms(pcm: &[i16]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for sample in pcm {
        let value = f64::from(*sample);
        sum += value * value;
    }
    (sum / pcm.len() as f64).sqrt() as f32
}

fn rms_db(frame: &[i16]) -> f64 {
    if frame.is_empty() {
        return -120.0;
    }
    let energy = frame
        .iter()
        .map(|&sample| (sample as f64 / 32768.0).powi(2))
        .sum::<f64>()
        / frame.len() as f64;
    10.0 * energy.max(1e-12).log10()
}

struct Speex {
    name: String,
    state: *mut c_void,
    last: Vec<i16>,
    lib: &'static SpeexLib,
}

impl Speex {
    fn open() -> Result<Self, String> {
        let lib = SpeexLib::get()?;
        let frame = SLICE_SAMPLES as c_int;
        let tail = (SAMPLE_RATE as usize * TAIL_MS / 1000) as c_int;
        // SAFETY: frame and tail are the sizes the header asks for. The pointer
        // is owned by this struct and freed in Drop.
        let state = unsafe { (lib.init)(frame, tail) };
        if state.is_null() {
            return Err("speex_echo_state_init returned null".into());
        }
        let mut rate: c_int = SAMPLE_RATE as c_int;
        // SAFETY: `rate` is a live int. Request 24 is SPEEX_ECHO_SET_SAMPLING_RATE.
        unsafe { (lib.ctl)(state, 24, &mut rate as *mut c_int as *mut c_void) };
        Ok(Self {
            name: lib.name.clone(),
            state,
            last: vec![0; SLICE_SAMPLES],
            lib,
        })
    }

    fn reset(&self) {
        // SAFETY: `state` came from init and is still live.
        unsafe { (self.lib.reset)(self.state) }
    }

    fn cancel(&mut self, mic: &[i16], play: &[i16]) {
        debug_assert_eq!(mic.len(), SLICE_SAMPLES);
        debug_assert_eq!(play.len(), SLICE_SAMPLES);
        // SAFETY: both buffers are `frame_size` samples. `out` is the same length.
        unsafe {
            (self.lib.cancel)(
                self.state,
                mic.as_ptr(),
                play.as_ptr(),
                self.last.as_mut_ptr(),
            );
        }
    }
}

impl Drop for Speex {
    fn drop(&mut self) {
        if !self.state.is_null() {
            // SAFETY: `state` came from init in this process.
            unsafe { (self.lib.destroy)(self.state) }
            self.state = std::ptr::null_mut();
        }
    }
}

struct SpeexLib {
    name: String,
    init: InitFn,
    destroy: DestroyFn,
    cancel: CancelFn,
    ctl: CtlFn,
    reset: ResetFn,
    _handle: *mut c_void,
}

// The handle is process-wide and immutable after dlopen. Echo state is per ear.
unsafe impl Send for SpeexLib {}
unsafe impl Sync for SpeexLib {}

type InitFn = unsafe extern "C" fn(c_int, c_int) -> *mut c_void;
type DestroyFn = unsafe extern "C" fn(*mut c_void);
type CancelFn = unsafe extern "C" fn(*mut c_void, *const i16, *const i16, *mut i16);
type CtlFn = unsafe extern "C" fn(*mut c_void, c_int, *mut c_void) -> c_int;
type ResetFn = unsafe extern "C" fn(*mut c_void);

impl SpeexLib {
    fn get() -> Result<&'static Self, String> {
        static LIB: std::sync::OnceLock<Result<SpeexLib, String>> = std::sync::OnceLock::new();
        match LIB.get_or_init(Self::load) {
            Ok(lib) => Ok(lib),
            Err(err) => Err(err.clone()),
        }
    }

    fn load() -> Result<Self, String> {
        let mut names = Vec::new();
        if let Ok(path) = std::env::var("GALION_SPEEXDSP_LIB") {
            if !path.is_empty() {
                names.push(path);
            }
        }
        names.push("libspeexdsp.so.1".into());
        names.push("libspeexdsp.so".into());
        let mut errors = Vec::new();
        for name in &names {
            match dlopen_one(name) {
                Ok(handle) => return Self::bind(handle, name),
                Err(err) => errors.push(format!("{name}: {err}")),
            }
        }
        Err(errors.join("; "))
    }

    fn bind(handle: *mut c_void, name: &str) -> Result<Self, String> {
        // SAFETY: the signatures match include/speex/speex_echo.h. The handle stays mapped.
        unsafe {
            Ok(Self {
                name: name.to_string(),
                init: std::mem::transmute::<*mut c_void, InitFn>(sym(
                    handle,
                    "speex_echo_state_init",
                )?),
                destroy: std::mem::transmute::<*mut c_void, DestroyFn>(sym(
                    handle,
                    "speex_echo_state_destroy",
                )?),
                cancel: std::mem::transmute::<*mut c_void, CancelFn>(sym(
                    handle,
                    "speex_echo_cancellation",
                )?),
                ctl: std::mem::transmute::<*mut c_void, CtlFn>(sym(handle, "speex_echo_ctl")?),
                reset: std::mem::transmute::<*mut c_void, ResetFn>(sym(
                    handle,
                    "speex_echo_state_reset",
                )?),
                _handle: handle,
            })
        }
    }
}

const RTLD_NOW: c_int = 2;

fn dlopen_one(name: &str) -> Result<*mut c_void, String> {
    let c = CString::new(name).map_err(|_| "library path contains a nul".to_string())?;
    // SAFETY: `c` is a valid C string for the call.
    let handle = unsafe { dlopen(c.as_ptr(), RTLD_NOW) };
    if handle.is_null() {
        Err(last_dl_error())
    } else {
        Ok(handle)
    }
}

fn sym(handle: *mut c_void, name: &str) -> Result<*mut c_void, String> {
    let c = CString::new(name).map_err(|_| format!("bad symbol {name}"))?;
    // SAFETY: `handle` came from dlopen. `dlerror` is cleared first.
    unsafe {
        dlerror();
        let ptr = dlsym(handle, c.as_ptr());
        if ptr.is_null() {
            Err(format!("symbol {name}: {}", last_dl_error()))
        } else {
            Ok(ptr)
        }
    }
}

fn last_dl_error() -> String {
    // SAFETY: dlerror returns null or a thread-local C string.
    unsafe {
        let ptr = dlerror();
        if ptr.is_null() {
            "unknown dlopen error".into()
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }
}

extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *mut c_char;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prosody::fill_tone;

    fn tone(hz: f32, amp: i16) -> [i16; FRAME_SAMPLES] {
        let mut frame = [0i16; FRAME_SAMPLES];
        let mut phase = 0.0f32;
        fill_tone(&mut frame, hz, amp, &mut phase);
        frame
    }

    #[test]
    fn silence_is_not_the_user_and_a_tone_is() {
        let mut ear = BargeEar::energy("test");
        let quiet = [0i16; FRAME_SAMPLES];
        assert!(!ear.hear(&quiet).user_voiced);
        let loud = tone(200.0, 8_000);
        assert!(ear.hear(&loud).user_voiced);
    }

    #[test]
    fn a_copy_delayed_by_160_ms_is_not_the_user() {
        let mut ear = BargeEar::energy("test");
        let played = tone(180.0, 8_000);
        let quiet = [0i16; FRAME_SAMPLES];
        ear.note_sent(&played);
        ear.note_sent(&quiet);
        ear.note_sent(&quiet);
        let heard = ear.hear(&played);
        assert!(!heard.user_voiced);
        let peak = heard
            .residual
            .iter()
            .map(|sample| sample.unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(peak < 800, "residual peak {peak}");
    }

    #[test]
    fn a_different_tone_over_playback_is_the_user() {
        let mut ear = BargeEar::energy("test");
        let hers = tone(180.0, 8_000);
        ear.note_sent(&hers);
        ear.note_sent(&hers);
        let mine = tone(310.0, 8_000);
        assert!(ear.hear(&mine).user_voiced);
    }

    #[test]
    fn quiet_noise_stays_under_the_clamp() {
        let mut ear = BargeEar::energy("test");
        let noise = tone(200.0, 40);
        assert!(!ear.hear(&noise).user_voiced);
    }
}
