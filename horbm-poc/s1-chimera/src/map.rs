//! Map one HORBM breath frame onto CHIMERA controls.
//!
//! Field meanings follow `horbm_breath::Frame` (`horbm/crates/horbm-breath/src/lib.rs`):
//! relative volume, phase, flow (+ inhale, − exhale), relative pressure (not cm H₂O),
//! Fant open quotient, breathiness, nasal coupling, mouth openness.
//!
//! CHIMERA's lungs are a pressure boundary in cm H₂O (`VoiceSource::pressure`), not a
//! volume. Relative volume scales `HumanVoice::output_gain` (1 is the body's default
//! gain). It is not a litre. F0 is `VoiceSource::f0`. A non-positive or non-finite
//! `f0_hz` keeps the male default, 110 Hz.

use chimera::anatomy::human::{ArticKey, ArticPatch, BodyMix, NEUTRAL};
use chimera::control::articulators::artic_spec;
use chimera::phonetics::inventory::phoneme;
use chimera::phonetics::planner::vowel_artic;
use chimera::voice::human_voice::SourcePatch;

/// CHIMERA `DEFAULT_SOURCE.pressure`, the cm H₂O it uses for a vowel.
/// Our relative pressure multiplies this. Not a cm H₂O calibration.
pub const VOWEL_PRESSURE_CM: f64 = 7.2;
/// Scale on [`VOWEL_PRESSURE_CM`] for an inhale. A knob.
pub const INHALE_SCALE: f64 = 0.50;
/// Scale on [`VOWEL_PRESSURE_CM`] for an unvoiced exhale. A knob.
pub const EXHALE_SCALE: f64 = 0.55;
/// Minimum |flow| used for inhale and exhale, so a zero-flow air frame still moves.
/// A knob. Not a measured flow.
pub const AIR_FLOW_FLOOR: f64 = 0.35;
/// Nasal-consonant velum port, cm², from CHIMERA `phonetics/planner.rs` (the `/m/` gesture).
pub const NASAL_PORT_CM2: f64 = 0.45;

const SPEECH_CM_MIN: f64 = 0.4;
const SPEECH_CM_MAX: f64 = 18.0;
const AIR_CM_MAX: f64 = 12.0;

/// Jaw at mouth openness 0 and 1, cm, inside CHIMERA's jaw range (−0.1..2.6). Knobs.
const JAW_CLOSED_CM: f64 = 0.15;
const JAW_OPEN_CM: f64 = 1.9;
/// Lip aperture at mouth openness 0 and 1, cm. Knobs. Range is −0.4..2.4.
const LIP_CLOSED_CM: f64 = 0.02;
const LIP_OPEN_CM: f64 = 1.5;
/// Tongue-body height at mouth openness 0 (high) and 1 (low), cm. Knobs. Range is 4.8..9.2.
const TONGUE_CLOSED_CM: f64 = 8.1;
const TONGUE_OPEN_CM: f64 = 6.1;
/// How far jaw, lip aperture, and tongue height move across mouth openness 0..1
/// when a CHIMERA vowel posture is the base. Zero at openness 0.5. Knobs.
const VOWEL_JAW_SPAN_CM: f64 = 1.2;
const VOWEL_LIP_SPAN_CM: f64 = 0.96;
const VOWEL_TONGUE_SPAN_CM: f64 = 0.54;

/// Same names as `galion_emotion_core::BreathPhase`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Rest,
    Inhale,
    Hold,
    Exhale,
    Speech,
}

/// Which CHIMERA posture the tongue, lips, and jaw start from.
///
/// The breath frame has one mouth openness. It does not name /i/ versus /ɑ/.
/// A vowel or a hum selects CHIMERA's own calibrated target
/// (`vowel_artic`, or the `/m/` entry in the phoneme inventory).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Posture {
    /// Jaw, lip aperture, and tongue-body height follow [`BodyFrame::mouth_openness`].
    Openness,
    Vowel(Vowel),
    /// Bilabial nasal. Lips come from CHIMERA's `/m/`. Mouth openness is not applied.
    Hum,
}

/// Three vowels the bench holds. IPA is CHIMERA's table key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vowel {
    /// ɑ, "hod" in CHIMERA's vowel table.
    OpenA,
    /// i, "heed".
    CloseI,
    /// u, "who'd".
    CloseU,
}

impl Vowel {
    #[must_use]
    pub fn ipa(self) -> &'static str {
        match self {
            Self::OpenA => "ɑ",
            Self::CloseI => "i",
            Self::CloseU => "u",
        }
    }
}

/// One 80 ms body frame. Fields match `horbm_breath::Frame` plus [`Posture`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyFrame {
    pub phase: Phase,
    /// Relative volume, 0..1. Not a litre. Scales output gain. 1 is the body's default.
    pub volume: f32,
    /// Fundamental frequency in Hz. `0` or non-finite keeps the male default (110 Hz).
    pub f0_hz: f32,
    /// +1 inhale through −1 exhale, as in `horbm_breath::Frame`.
    pub flow: f32,
    /// Relative subglottal pressure. Used on [`Phase::Speech`] only.
    pub pressure: f32,
    /// Fant open quotient. Mapped through CHIMERA's tension line.
    pub open_quotient: f32,
    /// 0..1, passed through to CHIMERA's breathiness.
    pub breathiness: f32,
    /// 0 oral, 1 nasal.
    pub nasal_coupling: f32,
    /// 0 closed, 1 open.
    pub mouth_openness: f32,
    /// When set, the gate is 0 for this chunk.
    pub pause: bool,
    pub posture: Posture,
}

/// What [`map_frame`] asked CHIMERA to do. The engine ramps toward it inside the chunk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapped {
    pub source: SourcePatch,
    pub artic: ArticPatch,
    pub gate: f64,
    pub tip_free: bool,
    pub pressure_cm_h2o: f64,
    pub breathiness: f64,
    pub tension: f64,
    pub voiced: bool,
    pub jaw: f64,
    pub lip_ap: f64,
    pub tb_x: f64,
    pub tb_y: f64,
    pub velum: f64,
    /// Hz written to `VoiceSource::f0`.
    pub f0_hz: f64,
    /// Multiplier on the body's default `output_gain`. 1 at volume 1.
    pub gain: f64,
}

/// Inverse of CHIMERA's line `open_quotient = 0.78 - 0.36 * tension + open_phase`
/// (`HumanVoice::apply_source`). Clamped to 0..1. `open_phase` is the body's, 0 for
/// [`chimera::anatomy::human::BODY_MALE`].
#[must_use]
pub fn tension_from_open_quotient(open_quotient: f32, open_phase: f64) -> f64 {
    let oq = if open_quotient.is_finite() {
        f64::from(open_quotient).clamp(0.0, 1.5)
    } else {
        0.65
    };
    let phase = if open_phase.is_finite() {
        open_phase
    } else {
        0.0
    };
    ((0.78 + phase - oq) / 0.36).clamp(0.0, 1.0)
}

#[must_use]
pub fn map_frame(frame: &BodyFrame) -> Mapped {
    let open_phase = chimera::anatomy::human::BODY_MALE.open_phase;
    let breathiness = unit(frame.breathiness);
    let tension = tension_from_open_quotient(frame.open_quotient, open_phase);
    let (pressure_cm_h2o, voiced, gate) = lungs(frame);
    let (artic, tip_free, jaw, lip_ap, tb_x, tb_y, velum) = articulators(frame);
    let f0_hz = f0_hz(frame.f0_hz);
    let gain = gain(frame.volume);
    let mut source = SourcePatch::default();
    source.pressure = Some(pressure_cm_h2o);
    source.breathiness = Some(breathiness);
    source.tension = Some(tension);
    source.voiced = Some(voiced);
    source.f0 = Some(f0_hz);
    Mapped {
        source,
        artic,
        gate,
        tip_free,
        pressure_cm_h2o,
        breathiness,
        tension,
        voiced,
        jaw,
        lip_ap,
        tb_x,
        tb_y,
        velum,
        f0_hz,
        gain,
    }
}

/// Male `DEFAULT_SOURCE.f0` when the frame does not name a pitch.
fn f0_hz(hz: f32) -> f64 {
    let hz = f64::from(hz);
    if hz.is_finite() && hz > 0.0 {
        hz.clamp(40.0, 800.0)
    } else {
        chimera::voice::human_voice::DEFAULT_SOURCE.f0
    }
}

/// Linear gain. CHIMERA has no lung-volume parameter, so relative volume is this knob.
fn gain(volume: f32) -> f64 {
    if volume.is_finite() {
        f64::from(volume).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn lungs(frame: &BodyFrame) -> (f64, bool, f64) {
    let (cm, voiced, gate) = match frame.phase {
        Phase::Speech => (speech_cm(frame.pressure), true, 1.0),
        Phase::Inhale => (-air_cm(INHALE_SCALE, frame.flow), false, 1.0),
        Phase::Exhale => (air_cm(EXHALE_SCALE, frame.flow), false, 1.0),
        Phase::Hold | Phase::Rest => (0.0, false, 0.0),
    };
    if frame.pause {
        (cm, false, 0.0)
    } else {
        (cm, voiced, gate)
    }
}

fn speech_cm(pressure: f32) -> f64 {
    let rel = if pressure.is_finite() {
        f64::from(pressure).clamp(0.0, 3.0)
    } else {
        1.0
    };
    (VOWEL_PRESSURE_CM * rel).clamp(SPEECH_CM_MIN, SPEECH_CM_MAX)
}

fn air_cm(scale: f64, flow: f32) -> f64 {
    let mag = if flow.is_finite() {
        f64::from(flow).abs().clamp(0.0, 1.0)
    } else {
        0.0
    };
    (VOWEL_PRESSURE_CM * scale * mag.max(AIR_FLOW_FLOOR)).clamp(SPEECH_CM_MIN, AIR_CM_MAX)
}

fn articulators(frame: &BodyFrame) -> (ArticPatch, bool, f64, f64, f64, f64, f64) {
    let mut artic = ArticPatch::default();
    match frame.posture {
        Posture::Openness => {
            let o = unit(frame.mouth_openness);
            set(
                &mut artic,
                ArticKey::Jaw,
                lerp(JAW_CLOSED_CM, JAW_OPEN_CM, o),
            );
            set(
                &mut artic,
                ArticKey::LipAp,
                lerp(LIP_CLOSED_CM, LIP_OPEN_CM, o),
            );
            set(
                &mut artic,
                ArticKey::TbY,
                lerp(TONGUE_CLOSED_CM, TONGUE_OPEN_CM, o),
            );
            set(&mut artic, ArticKey::TbX, NEUTRAL.tb_x);
            set(&mut artic, ArticKey::LipProt, NEUTRAL.lip_prot);
            set(&mut artic, ArticKey::LipWidth, NEUTRAL.lip_width);
        }
        Posture::Vowel(vowel) => {
            if let Some(v) = vowel_artic(vowel.ipa(), BodyMix::MALE) {
                artic = v;
            }
            let o = unit(frame.mouth_openness);
            let along = o - 0.5;
            nudge(
                &mut artic,
                ArticKey::Jaw,
                NEUTRAL.jaw,
                along * VOWEL_JAW_SPAN_CM,
            );
            nudge(
                &mut artic,
                ArticKey::LipAp,
                NEUTRAL.lip_ap,
                along * VOWEL_LIP_SPAN_CM,
            );
            nudge(
                &mut artic,
                ArticKey::TbY,
                NEUTRAL.tb_y,
                -along * VOWEL_TONGUE_SPAN_CM,
            );
            fill(&mut artic, ArticKey::TbX, NEUTRAL.tb_x);
            fill(&mut artic, ArticKey::LipProt, NEUTRAL.lip_prot);
            fill(&mut artic, ArticKey::LipWidth, NEUTRAL.lip_width);
        }
        Posture::Hum => {
            if let Some(def) = phoneme("m", BodyMix::MALE) {
                artic = def.targets;
            } else {
                set(&mut artic, ArticKey::LipAp, -0.25);
            }
            fill(&mut artic, ArticKey::Jaw, NEUTRAL.jaw);
            fill(&mut artic, ArticKey::TbX, NEUTRAL.tb_x);
            fill(&mut artic, ArticKey::TbY, NEUTRAL.tb_y);
            fill(&mut artic, ArticKey::LipProt, NEUTRAL.lip_prot);
            fill(&mut artic, ArticKey::LipWidth, NEUTRAL.lip_width);
        }
    }
    let velum = velum_cm(frame.nasal_coupling);
    set(&mut artic, ArticKey::Velum, velum);
    let curl = artic.get(ArticKey::TtCurl).unwrap_or(0.0);
    let tip_free = curl <= 0.05;
    let jaw = key(&artic, ArticKey::Jaw);
    let lip_ap = key(&artic, ArticKey::LipAp);
    let tb_x = key(&artic, ArticKey::TbX);
    let tb_y = key(&artic, ArticKey::TbY);
    (artic, tip_free, jaw, lip_ap, tb_x, tb_y, velum)
}

fn velum_cm(nasal: f32) -> f64 {
    let n = unit(nasal);
    let shut = NEUTRAL.velum;
    clamp_key(ArticKey::Velum, shut + (NASAL_PORT_CM2 - shut) * n)
}

fn nudge(artic: &mut ArticPatch, key_id: ArticKey, fallback: f64, delta: f64) {
    let base = artic.get(key_id).unwrap_or(fallback);
    set(artic, key_id, base + delta);
}

fn fill(artic: &mut ArticPatch, key_id: ArticKey, fallback: f64) {
    if artic.get(key_id).is_none() {
        set(artic, key_id, fallback);
    }
}

fn set(artic: &mut ArticPatch, key_id: ArticKey, value: f64) {
    artic.set(key_id, clamp_key(key_id, value));
}

fn key(artic: &ArticPatch, key_id: ArticKey) -> f64 {
    artic.get(key_id).unwrap_or(f64::NAN)
}

fn clamp_key(key_id: ArticKey, value: f64) -> f64 {
    let spec = artic_spec(key_id);
    if value.is_finite() {
        value.clamp(spec.min, spec.max)
    } else {
        spec.min
    }
}

fn unit(x: f32) -> f64 {
    if x.is_finite() {
        f64::from(x).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speech() -> BodyFrame {
        BodyFrame {
            phase: Phase::Speech,
            volume: 0.55,
            flow: -0.5,
            pressure: 1.0,
            open_quotient: 0.65,
            breathiness: 0.2,
            nasal_coupling: 0.0,
            mouth_openness: 0.5,
            f0_hz: 0.0,
            pause: false,
            posture: Posture::Openness,
        }
    }

    #[test]
    fn volume_scales_gain_and_does_not_move_pressure() {
        let mut low = speech();
        low.volume = 0.25;
        low.f0_hz = 180.0;
        let mut high = speech();
        high.volume = 1.0;
        high.f0_hz = 180.0;
        let a = map_frame(&low);
        let b = map_frame(&high);
        assert!((a.gain - 0.25).abs() < 1e-12);
        assert!((b.gain - 1.0).abs() < 1e-12);
        assert_eq!(a.pressure_cm_h2o.to_bits(), b.pressure_cm_h2o.to_bits());
        assert_eq!(a.jaw.to_bits(), b.jaw.to_bits());
        assert_eq!(a.velum.to_bits(), b.velum.to_bits());
        assert_eq!(a.tension.to_bits(), b.tension.to_bits());
        assert_eq!(a.gate.to_bits(), b.gate.to_bits());
        assert_eq!(a.voiced, b.voiced);
        assert!((a.f0_hz - 180.0).abs() < 1e-12);
        assert_eq!(a.source.f0, Some(180.0));
        assert_eq!(b.source.f0, Some(180.0));
    }

    #[test]
    fn a_missing_f0_keeps_the_male_default() {
        let mut frame = speech();
        frame.f0_hz = 0.0;
        let mapped = map_frame(&frame);
        assert!((mapped.f0_hz - 110.0).abs() < 1e-12);
        assert_eq!(mapped.source.f0, Some(110.0));
        frame.f0_hz = f32::NAN;
        assert!((map_frame(&frame).f0_hz - 110.0).abs() < 1e-12);
        frame.f0_hz = 2_000.0;
        assert!((map_frame(&frame).f0_hz - 800.0).abs() < 1e-12);
        frame.volume = 1.7;
        assert!((map_frame(&frame).gain - 1.0).abs() < 1e-12);
    }

    #[test]
    fn speech_pressure_scales_chimera_vowel_default_and_ignores_flow() {
        let mut quiet = speech();
        quiet.pressure = 0.5;
        quiet.flow = -1.0;
        let mut loud = speech();
        loud.pressure = 1.0;
        loud.flow = 0.0;
        let q = map_frame(&quiet);
        let l = map_frame(&loud);
        assert!((l.pressure_cm_h2o - 7.2).abs() < 1e-12);
        assert!((q.pressure_cm_h2o - 3.6).abs() < 1e-12);
        assert!(q.voiced && l.voiced);
        assert!((q.gate - 1.0).abs() < 1e-12);
    }

    #[test]
    fn a_higher_open_quotient_is_less_tension() {
        let mut modal = speech();
        modal.open_quotient = 0.65;
        let mut open = speech();
        open.open_quotient = 0.78;
        let mut pressed = speech();
        pressed.open_quotient = 0.50;
        let modal_t = map_frame(&modal).tension;
        let expect = tension_from_open_quotient(0.65, 0.0);
        assert!((modal_t - expect).abs() < 1e-12, "{modal_t} vs {expect}");
        assert!(map_frame(&open).tension < modal_t);
        assert!(map_frame(&pressed).tension > modal_t);
        assert!(map_frame(&open).tension < 1e-6);
    }

    #[test]
    fn breathiness_passes_through_clamped() {
        let mut frame = speech();
        frame.breathiness = 0.4;
        assert!((map_frame(&frame).breathiness - f64::from(0.4f32)).abs() < 1e-12);
        frame.breathiness = 1.7;
        assert!((map_frame(&frame).breathiness - 1.0).abs() < 1e-12);
        frame.breathiness = f32::NAN;
        assert!((map_frame(&frame).breathiness).abs() < 1e-12);
    }

    #[test]
    fn nasal_coupling_spans_the_shut_velum_and_the_consonant_port() {
        let mut shut = speech();
        shut.nasal_coupling = 0.0;
        let mut open = speech();
        open.nasal_coupling = 1.0;
        assert!((map_frame(&shut).velum - NEUTRAL.velum).abs() < 1e-12);
        assert!((map_frame(&open).velum - NASAL_PORT_CM2).abs() < 1e-12);
        assert!(NEUTRAL.velum < 0.0);
        assert!(NASAL_PORT_CM2 > NEUTRAL.velum);
    }

    #[test]
    fn inhale_is_ingressive_and_does_not_read_pressure() {
        let mut frame = speech();
        frame.phase = Phase::Inhale;
        frame.flow = 1.0;
        frame.pressure = 0.05;
        let cm = map_frame(&frame).pressure_cm_h2o;
        assert!((cm + VOWEL_PRESSURE_CM * INHALE_SCALE).abs() < 1e-12);
        assert!(!map_frame(&frame).voiced);
        assert!((map_frame(&frame).gate - 1.0).abs() < 1e-12);
        frame.pressure = 2.5;
        assert_eq!(map_frame(&frame).pressure_cm_h2o.to_bits(), cm.to_bits());
    }

    #[test]
    fn exhale_is_unvoiced_outward_air() {
        let mut frame = speech();
        frame.phase = Phase::Exhale;
        frame.flow = -1.0;
        frame.pressure = 0.05;
        let cm = map_frame(&frame).pressure_cm_h2o;
        assert!((cm - VOWEL_PRESSURE_CM * EXHALE_SCALE).abs() < 1e-12);
        assert!(cm > 0.0);
        assert!(!map_frame(&frame).voiced);
        frame.flow = 0.0;
        let floored = map_frame(&frame).pressure_cm_h2o;
        assert!((floored - VOWEL_PRESSURE_CM * EXHALE_SCALE * AIR_FLOW_FLOOR).abs() < 1e-12);
    }

    #[test]
    fn hold_rest_and_pause_close_the_gate() {
        for phase in [Phase::Hold, Phase::Rest] {
            let mut frame = speech();
            frame.phase = phase;
            let mapped = map_frame(&frame);
            assert_eq!(mapped.gate, 0.0);
            assert!(!mapped.voiced);
            assert_eq!(mapped.pressure_cm_h2o, 0.0);
        }
        let mut paused = speech();
        paused.pause = true;
        let mapped = map_frame(&paused);
        assert_eq!(mapped.gate, 0.0);
        assert!(!mapped.voiced);
    }

    #[test]
    fn openness_opens_the_jaw_and_lips_and_lowers_the_tongue() {
        let mut closed = speech();
        closed.mouth_openness = 0.0;
        let mut open = speech();
        open.mouth_openness = 1.0;
        let c = map_frame(&closed);
        let o = map_frame(&open);
        assert!(o.jaw > c.jaw);
        assert!(o.lip_ap > c.lip_ap);
        assert!(o.tb_y < c.tb_y);
    }

    #[test]
    fn a_vowel_at_rest_openness_is_chimera_s_posture() {
        let mut frame = speech();
        frame.posture = Posture::Vowel(Vowel::CloseI);
        frame.mouth_openness = 0.5;
        let mapped = map_frame(&frame);
        let vowel = vowel_artic("i", BodyMix::MALE).expect("CHIMERA /i/");
        assert_eq!(
            mapped.jaw.to_bits(),
            vowel.get(ArticKey::Jaw).unwrap().to_bits()
        );
        assert_eq!(
            mapped.tb_x.to_bits(),
            vowel.get(ArticKey::TbX).unwrap().to_bits()
        );
        assert_eq!(
            mapped.tb_y.to_bits(),
            vowel.get(ArticKey::TbY).unwrap().to_bits()
        );
        assert_eq!(
            mapped.lip_ap.to_bits(),
            vowel.get(ArticKey::LipAp).unwrap().to_bits()
        );
    }

    #[test]
    fn i_and_a_are_different_chimera_postures() {
        let mut close_i = speech();
        close_i.posture = Posture::Vowel(Vowel::CloseI);
        let mut open_a = speech();
        open_a.posture = Posture::Vowel(Vowel::OpenA);
        let i = map_frame(&close_i);
        let a = map_frame(&open_a);
        assert_ne!(i.tb_x.to_bits(), a.tb_x.to_bits());
        assert_ne!(i.jaw.to_bits(), a.jaw.to_bits());
    }

    #[test]
    fn a_hum_uses_the_m_lips_and_ignores_mouth_openness() {
        let consonant = phoneme("m", BodyMix::MALE).expect("CHIMERA /m/");
        let lip = consonant.targets.get(ArticKey::LipAp).expect("lip");
        let mut narrow = speech();
        narrow.posture = Posture::Hum;
        narrow.mouth_openness = 0.1;
        narrow.nasal_coupling = 1.0;
        let mut wide = narrow;
        wide.mouth_openness = 0.9;
        let a = map_frame(&narrow);
        let b = map_frame(&wide);
        assert_eq!(a.lip_ap.to_bits(), lip.to_bits());
        assert_eq!(a.lip_ap.to_bits(), b.lip_ap.to_bits());
        assert_eq!(a.jaw.to_bits(), b.jaw.to_bits());
        assert!((a.velum - NASAL_PORT_CM2).abs() < 1e-12);
    }

    #[test]
    fn non_finite_inputs_stay_finite() {
        let mut frame = speech();
        frame.volume = f32::NAN;
        frame.flow = f32::INFINITY;
        frame.pressure = f32::NAN;
        frame.open_quotient = f32::NAN;
        frame.breathiness = f32::NEG_INFINITY;
        frame.nasal_coupling = f32::NAN;
        frame.mouth_openness = f32::NAN;
        frame.f0_hz = f32::NAN;
        let mapped = map_frame(&frame);
        assert!(mapped.pressure_cm_h2o.is_finite());
        assert!(mapped.tension.is_finite());
        assert!(mapped.jaw.is_finite());
        assert!(mapped.lip_ap.is_finite());
        assert!(mapped.tb_y.is_finite());
        assert!(mapped.velum.is_finite());
        assert!(mapped.gate.is_finite());
        assert!(mapped.f0_hz.is_finite());
        assert!(mapped.gain.is_finite());
        assert_eq!(mapped.gain, 0.0);
    }
}
