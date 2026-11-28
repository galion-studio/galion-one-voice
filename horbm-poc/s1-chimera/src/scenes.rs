//! Scripted frames for the bench. No audio is stored here.

use crate::map::{BodyFrame, Phase, Posture, Vowel};

pub struct Scene {
    pub name: &'static str,
    pub frames: Vec<BodyFrame>,
}

/// Vowels, a nasal hum, a breath-in, a sigh-like exhale, a laugh-like burst.
#[must_use]
pub fn scenes() -> Vec<Scene> {
    vec![
        scene("vowel-ɑ", 8, held_vowel(Vowel::OpenA)),
        scene("vowel-i", 8, held_vowel(Vowel::CloseI)),
        scene("vowel-u", 8, held_vowel(Vowel::CloseU)),
        scene("nasal-hum", 8, hum()),
        scene("breath-in", 6, breath_in()),
        Scene {
            name: "sigh-like",
            frames: sigh(),
        },
        Scene {
            name: "laugh-like",
            frames: laugh(),
        },
    ]
}

#[must_use]
pub fn held_vowel(vowel: Vowel) -> BodyFrame {
    BodyFrame {
        phase: Phase::Speech,
        volume: 0.55,
        flow: -0.5,
        pressure: 1.0,
        // Fant & Kruckenberg table row that horbm-breath checks: Rd 1.0, open quotient 65%.
        open_quotient: 0.65,
        // horbm-breath `breathiness` at Rd 1.0: 0.05 + 0.65 * ((1-0.5)/2.2).
        breathiness: 0.05 + 0.65 * ((1.0 - 0.5) / 2.2),
        // horbm-breath `nasal_mix` rest leak.
        nasal_coupling: 0.02,
        // Mouth target `Lungs` starts from, and `MouthControls::from_breath_frame` treats as rest.
        mouth_openness: 0.5,
        f0_hz: 0.0,
        pause: false,
        posture: Posture::Vowel(vowel),
    }
}

fn hum() -> BodyFrame {
    let mut frame = held_vowel(Vowel::OpenA);
    frame.posture = Posture::Hum;
    frame.nasal_coupling = 1.0;
    frame.mouth_openness = 0.15;
    frame
}

fn breath_in() -> BodyFrame {
    BodyFrame {
        phase: Phase::Inhale,
        volume: 0.40,
        flow: 0.8,
        // `OPEN_PRESSURE` on a non-speech frame. The mapper does not read it.
        pressure: 0.05,
        // `abducted(Inhale)` in horbm-breath.
        open_quotient: 1.0,
        breathiness: 1.0,
        nasal_coupling: 0.02,
        mouth_openness: 0.35,
        f0_hz: 0.0,
        pause: false,
        posture: Posture::Openness,
    }
}

fn sigh() -> Vec<BodyFrame> {
    // Eight frames, 0.64 s, flow from -0.9 to -0.2. Acoustics of a sigh are not
    // specified (docs/galion-voice-v2/symphony/LUNGS.md). This is an unvoiced exhale.
    (0..8)
        .map(|i| {
            let t = i as f32 / 7.0;
            let mut frame = breath_in();
            frame.phase = Phase::Exhale;
            frame.flow = -0.9 + t * 0.7;
            frame.open_quotient = 0.95;
            frame.mouth_openness = 0.4;
            frame.nasal_coupling = 0.05;
            frame
        })
        .collect()
}

fn laugh() -> Vec<BodyFrame> {
    // Bachorowski, Smoski & Owren 2001, JASA 110(3), Table I: call duration 0.17 s.
    // Two 80 ms frames are 0.16 s. Four calls: the nose note's rounding of the men's
    // 3.61 calls/bout, not a new count. The gap is one clock tick. That gap is not
    // in Table I.
    let mut frames = Vec::with_capacity(4 * 3);
    for _ in 0..4 {
        for _ in 0..2 {
            let mut burst = held_vowel(Vowel::OpenA);
            burst.posture = Posture::Openness;
            burst.pressure = 1.3;
            burst.open_quotient = 0.55;
            burst.breathiness = 0.30;
            burst.mouth_openness = 0.85;
            burst.flow = -0.8;
            burst.nasal_coupling = 0.05;
            frames.push(burst);
        }
        let mut gap = breath_in();
        gap.phase = Phase::Rest;
        gap.flow = 0.0;
        gap.mouth_openness = 0.35;
        frames.push(gap);
    }
    frames
}

fn scene(name: &'static str, n: usize, frame: BodyFrame) -> Scene {
    Scene {
        name,
        frames: vec![frame; n],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_covers_vowels_hum_breath_sigh_and_laugh() {
        let scenes = scenes();
        let names: Vec<_> = scenes.iter().map(|s| s.name).collect();
        assert!(names.contains(&"vowel-ɑ"));
        assert!(names.contains(&"vowel-i"));
        assert!(names.contains(&"vowel-u"));
        assert!(names.contains(&"nasal-hum"));
        assert!(names.contains(&"breath-in"));
        assert!(names.contains(&"sigh-like"));
        assert!(names.contains(&"laugh-like"));

        let breath = scenes.iter().find(|s| s.name == "breath-in").unwrap();
        assert!(breath.frames.iter().all(|f| f.phase == Phase::Inhale));
        assert!(breath.frames.iter().all(|f| f.flow > 0.0));

        let hum = scenes.iter().find(|s| s.name == "nasal-hum").unwrap();
        assert!(hum.frames.iter().all(|f| f.posture == Posture::Hum));
        assert!(hum.frames.iter().all(|f| f.nasal_coupling == 1.0));
        assert!(hum.frames.iter().all(|f| f.phase == Phase::Speech));

        let sigh = scenes.iter().find(|s| s.name == "sigh-like").unwrap();
        assert!(sigh.frames.iter().all(|f| f.phase == Phase::Exhale));
        assert!(sigh.frames.iter().all(|f| f.flow < 0.0));
        assert!(sigh.frames.first().unwrap().flow < sigh.frames.last().unwrap().flow);

        let laugh = scenes.iter().find(|s| s.name == "laugh-like").unwrap();
        assert_eq!(laugh.frames.len(), 12);
        assert_eq!(
            laugh
                .frames
                .iter()
                .filter(|f| f.phase == Phase::Speech)
                .count(),
            8
        );
        assert_eq!(
            laugh
                .frames
                .iter()
                .filter(|f| f.phase == Phase::Rest)
                .count(),
            4
        );
    }
}
