//! Listening nod while the user still holds the floor.
//!
//! Timing and the four sounds are `horbm/crates/horbm-voice/src/backchannel.rs`:
//! mm-hm, yeah, right, breath-laugh (spoken "mm"). The nod is the quiet
//! frame 80 ms after a clause-final fall, then not again for 4 800 ms.
//! A listed backchannel from the user (`galion-conductor` `lexicon.rs`)
//! does not cancel the mouth.

use crate::{FRAME_MS, FRAME_SAMPLES};

/// Minimum gap between nods. The middle of the 4–6 s band, on the 80 ms grid.
pub const BACKCHANNEL_GAP_MS: u32 = 4_800;
/// Highest sample a generated nod may use. Under ordinary stub speech.
pub const BACKCHANNEL_PEAK_MAX: i16 = 110;

const PHRASES: &[&str] = &[
    "uh-huh", "uh huh", "mm", "mmm", "mm-hm", "mm hm", "mhm", "hm", "hmm", "yeah", "yea", "yep",
    "okay", "ok", "right", "da", "aha", "oh", "uh", "huh", "quite",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackchannelKind {
    MmHm,
    Yeah,
    Right,
    BreathLaugh,
}

impl BackchannelKind {
    pub const fn text(self) -> &'static str {
        match self {
            Self::MmHm => "mm-hm",
            Self::Yeah => "yeah",
            Self::Right => "right",
            Self::BreathLaugh => "mm",
        }
    }

    pub fn from_text(text: &str) -> Self {
        match normalize(text).as_str() {
            "yeah" | "yea" | "yep" => Self::Yeah,
            "right" => Self::Right,
            "mm" => Self::BreathLaugh,
            _ => Self::MmHm,
        }
    }
}

/// Valence −1..=1, arousal 0..=1. Copied from the voice crate's `choose`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affect {
    pub valence: f32,
    pub arousal: f32,
}

impl Affect {
    pub const fn resting() -> Self {
        Self {
            valence: 0.25,
            arousal: 0.3,
        }
    }
}

pub fn choose(affect: Affect) -> (BackchannelKind, f32) {
    let affect = Affect {
        valence: if affect.valence.is_finite() {
            affect.valence.clamp(-1.0, 1.0)
        } else {
            0.25
        },
        arousal: if affect.arousal.is_finite() {
            affect.arousal.clamp(0.0, 1.0)
        } else {
            0.3
        },
    };
    let kind = if affect.valence >= 0.55 && (0.40..0.72).contains(&affect.arousal) {
        BackchannelKind::BreathLaugh
    } else if affect.arousal >= 0.60 && affect.valence >= 0.10 {
        BackchannelKind::Yeah
    } else if affect.arousal >= 0.45 && affect.valence >= 0.05 {
        BackchannelKind::Right
    } else {
        BackchannelKind::MmHm
    };
    let mut energy = 0.30 + 0.22 * affect.arousal;
    if affect.valence < 0.0 {
        energy *= 0.85;
    }
    if kind == BackchannelKind::BreathLaugh {
        energy *= 0.80;
    }
    (kind, energy.clamp(0.22, 0.55))
}

/// Two words or fewer, every word on the list, or the whole phrase on the list.
pub fn is_listed_backchannel(text: &str) -> bool {
    let norm = normalize(text);
    if norm.is_empty() {
        return false;
    }
    let words: Vec<&str> = norm.split(' ').filter(|word| !word.is_empty()).collect();
    if words.is_empty() || words.len() > 2 {
        return false;
    }
    if PHRASES.contains(&norm.as_str()) {
        return true;
    }
    words.iter().all(|word| PHRASES.contains(word))
}

fn normalize(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() && !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

#[derive(Clone, Debug)]
pub struct ListenPolicy {
    last_voiced_ms: Option<u64>,
    last_played_ms: Option<u64>,
}

impl Default for ListenPolicy {
    fn default() -> Self {
        Self::new()
    }
}

impl ListenPolicy {
    pub fn new() -> Self {
        Self {
            last_voiced_ms: None,
            last_played_ms: None,
        }
    }

    pub fn note_voiced(&mut self, t_ms: u64) {
        self.last_voiced_ms = Some(t_ms);
    }

    /// `holding` is the ear still on Hold, with a clause-fall cue.
    /// `affect` picks mm-hm, yeah, right, or a breath-laugh. Resting is mm-hm.
    pub fn consider(
        &mut self,
        t_ms: u64,
        quiet: bool,
        holding: bool,
        affect: Affect,
    ) -> Option<&'static str> {
        if !quiet || !holding {
            return None;
        }
        let voiced_at = self.last_voiced_ms?;
        if t_ms.saturating_sub(voiced_at) != u64::from(FRAME_MS) {
            return None;
        }
        if let Some(prev) = self.last_played_ms {
            if t_ms.saturating_sub(prev) < u64::from(BACKCHANNEL_GAP_MS) {
                return None;
            }
        }
        let (kind, _) = choose(affect);
        self.last_played_ms = Some(t_ms);
        Some(kind.text())
    }
}

/// One nod frame. Same shape as `horbm_voice::backchannel::render`.
pub fn render_nod(text: &str, samples: usize, rate: u32) -> [i16; FRAME_SAMPLES] {
    let kind = BackchannelKind::from_text(text);
    let (_, energy) = choose(Affect::resting());
    let peak = ((energy * 200.0).round() as i16).clamp(1, BACKCHANNEL_PEAK_MAX);
    let hz = match kind {
        BackchannelKind::MmHm => 190.0,
        BackchannelKind::Yeah => 220.0,
        BackchannelKind::Right => 210.0,
        BackchannelKind::BreathLaugh => 140.0,
    };
    let rate = rate.max(1) as f32;
    let mut out = [0i16; FRAME_SAMPLES];
    let n = samples.min(FRAME_SAMPLES);
    for (index, slot) in out.iter_mut().take(n).enumerate() {
        let t = index as f32 / n.max(1) as f32;
        let window = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * t).cos();
        let phase = 2.0 * std::f32::consts::PI * hz * (index as f32) / rate;
        let shaped = match kind {
            BackchannelKind::BreathLaugh => 0.35 * phase.sin() + 0.15 * (index as f32 * 0.37).sin(),
            _ => phase.sin(),
        };
        let sample = (f32::from(peak) * window * shaped).round();
        *slot = sample.clamp(-f32::from(peak), f32::from(peak)) as i16;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resting_is_mm_hm_and_the_other_three_moods_still_exist() {
        assert_eq!(choose(Affect::resting()).0, BackchannelKind::MmHm);
        assert_eq!(
            choose(Affect {
                valence: 0.70,
                arousal: 0.55
            })
            .0,
            BackchannelKind::BreathLaugh
        );
        assert_eq!(
            choose(Affect {
                valence: 0.40,
                arousal: 0.75
            })
            .0,
            BackchannelKind::Yeah
        );
        assert_eq!(
            choose(Affect {
                valence: 0.30,
                arousal: 0.50
            })
            .0,
            BackchannelKind::Right
        );
    }

    #[test]
    fn a_listed_nod_is_not_an_interruption() {
        assert!(is_listed_backchannel("Yeah."));
        assert!(is_listed_backchannel("mm-hm"));
        assert!(!is_listed_backchannel("wait stop"));
    }

    #[test]
    fn the_policy_nods_once_per_gap() {
        let mut policy = ListenPolicy::new();
        policy.note_voiced(0);
        let first = policy.consider(u64::from(FRAME_MS), true, true, Affect::resting());
        assert_eq!(first, Some("mm-hm"));
        policy.note_voiced(1_000);
        assert!(policy
            .consider(
                1_000 + u64::from(FRAME_MS),
                true,
                true,
                Affect::resting()
            )
            .is_none());
    }

    #[test]
    fn a_bright_listener_nods_with_a_breath_laugh() {
        let mut policy = ListenPolicy::new();
        policy.note_voiced(0);
        let text = policy.consider(
            u64::from(FRAME_MS),
            true,
            true,
            Affect {
                valence: 0.70,
                arousal: 0.55,
            },
        );
        assert_eq!(text, Some("mm"));
    }

    fn a_nod_frame_is_the_clock_size() {
        let pcm = render_nod("mm-hm", FRAME_SAMPLES, crate::SAMPLE_RATE);
        assert_eq!(pcm.len(), FRAME_SAMPLES);
        let peak = pcm.iter().map(|s| s.saturating_abs()).max().unwrap_or(0);
        assert!(peak > 0 && peak <= BACKCHANNEL_PEAK_MAX);
    }
}
