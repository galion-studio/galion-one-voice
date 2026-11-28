//! Map a gesture score onto `s1_chimera::BodyFrame` and render it.
//! s1-chimera is not modified.

use s1_chimera::{BodyFrame, ChimeraMouth, Phase, Posture, Vowel};

use crate::score::{gesture_score, AirPhase, Kind, Mood, ScoreFrame};

pub fn prepare(kind: Kind, mood: Mood) -> (ChimeraMouth, Vec<BodyFrame>) {
    let frames = gesture_score(kind, mood)
        .iter()
        .copied()
        .map(to_body_frame)
        .collect();
    (ChimeraMouth::new(), frames)
}

pub fn to_body_frame(frame: ScoreFrame) -> BodyFrame {
    let adduction = frame.glottal_adduction.clamp(0.0, 1.0);
    // Lax end of CHIMERA's tension line is open quotient 0.95. Pressed is 0.45.
    let open_quotient = 0.95 - 0.50 * adduction;
    let drive = frame.lung_pressure.clamp(0.0, 1.5);
    let (phase, flow, pressure, posture) = match frame.phase {
        AirPhase::Inhale => (Phase::Inhale, drive, 0.0, openness_posture(frame)),
        AirPhase::Exhale => (Phase::Exhale, -drive, 0.0, openness_posture(frame)),
        AirPhase::Speech => (Phase::Speech, -0.4, drive, openness_posture(frame)),
        AirPhase::Rest => (Phase::Rest, 0.0, 0.0, openness_posture(frame)),
    };
    BodyFrame {
        phase,
        volume: 0.5,
        f0_hz: frame.f0_hz,
        flow,
        pressure,
        open_quotient,
        breathiness: frame.aspiration.clamp(0.0, 1.0),
        nasal_coupling: frame.velum_open.clamp(0.0, 1.0),
        mouth_openness: frame.openness.clamp(0.0, 1.0),
        pause: false,
        posture,
    }
}

fn openness_posture(frame: ScoreFrame) -> Posture {
    if frame.lip_closed {
        Posture::Hum
    } else if frame.openness > 0.65 {
        Posture::Vowel(Vowel::OpenA)
    } else {
        Posture::Openness
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::{gesture_score, AirPhase};
    use s1_chimera::map_frame;

    #[test]
    fn an_inhale_is_ingressive_and_unvoiced() {
        let frame = gesture_score(Kind::Breath, Mood::new(0.5))[0];
        let mapped = map_frame(&to_body_frame(frame));
        assert!(mapped.pressure_cm_h2o < 0.0);
        assert!(!mapped.voiced);
        assert!(mapped.gate > 0.5);
        assert!(mapped.breathiness > 0.8);
        // The breath score has no pitch. Zero keeps the male default.
        assert_eq!(mapped.source.f0, Some(110.0));
    }

    #[test]
    fn a_hum_closes_the_lips_and_opens_the_velum() {
        let hum = map_frame(&to_body_frame(gesture_score(Kind::MmHm, Mood::new(0.5))[0]));
        let open = map_frame(&to_body_frame(
            gesture_score(Kind::Laugh, Mood::new(0.5))[0],
        ));
        assert!(hum.voiced && open.voiced);
        assert!(hum.velum > open.velum);
        assert!(
            hum.lip_ap < open.lip_ap,
            "hum {} open {}",
            hum.lip_ap,
            open.lip_ap
        );
    }

    #[test]
    fn a_laugh_burst_is_voiced_and_breathy() {
        let frame = gesture_score(Kind::Laugh, Mood::new(0.6))[0];
        let mapped = map_frame(&to_body_frame(frame));
        assert!(mapped.voiced);
        assert!(mapped.pressure_cm_h2o > 4.0);
        assert!(mapped.breathiness > 0.5);
        assert_eq!(mapped.source.f0, Some(mapped.f0_hz));
        assert!((mapped.f0_hz - f64::from(frame.f0_hz)).abs() < 1e-3);
    }

    #[test]
    fn a_sigh_falls_and_mm_hm_rises_on_voice_source_f0() {
        let sigh = gesture_score(Kind::Sigh, Mood::new(0.4).with_valence(-0.2));
        let speech: Vec<_> = sigh
            .iter()
            .copied()
            .filter(|frame| frame.phase == AirPhase::Speech)
            .collect();
        let first = map_frame(&to_body_frame(speech[0]));
        let last = map_frame(&to_body_frame(*speech.last().unwrap()));
        assert!(
            last.f0_hz < first.f0_hz,
            "{} then {}",
            first.f0_hz,
            last.f0_hz
        );
        assert_eq!(first.source.f0, Some(first.f0_hz));
        assert_eq!(last.source.f0, Some(last.f0_hz));

        let mm = gesture_score(Kind::MmHm, Mood::new(0.5).with_valence(0.4));
        let low = map_frame(&to_body_frame(mm[0]));
        let high = map_frame(&to_body_frame(mm[1]));
        assert!(high.f0_hz > low.f0_hz, "{} then {}", low.f0_hz, high.f0_hz);
        assert_eq!(low.source.f0, Some(low.f0_hz));
        assert_eq!(high.source.f0, Some(high.f0_hz));
    }
}
