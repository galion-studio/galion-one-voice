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
    use crate::score::gesture_score;
    use s1_chimera::map_frame;

    #[test]
    fn an_inhale_is_ingressive_and_unvoiced() {
        let frame = gesture_score(Kind::Breath, Mood::new(0.5))[0];
        let mapped = map_frame(&to_body_frame(frame));
        assert!(mapped.pressure_cm_h2o < 0.0);
        assert!(!mapped.voiced);
        assert!(mapped.gate > 0.5);
        assert!(mapped.breathiness > 0.8);
        assert!(mapped.source.f0.is_none());
    }

    #[test]
    fn a_hum_closes_the_lips_and_opens_the_velum() {
        let hum = map_frame(&to_body_frame(gesture_score(Kind::MmHm, Mood::new(0.5))[0]));
        let open = map_frame(&to_body_frame(gesture_score(Kind::Laugh, Mood::new(0.5))[0]));
        assert!(hum.voiced && open.voiced);
        assert!(hum.velum > open.velum);
        assert!(hum.lip_ap < open.lip_ap, "hum {} open {}", hum.lip_ap, open.lip_ap);
    }

    #[test]
    fn a_laugh_burst_is_voiced_and_breathy() {
        let frame = gesture_score(Kind::Laugh, Mood::new(0.6))[0];
        let mapped = map_frame(&to_body_frame(frame));
        assert!(mapped.voiced);
        assert!(mapped.pressure_cm_h2o > 4.0);
        assert!(mapped.breathiness > 0.5);
        assert!(mapped.source.f0.is_none());
    }
}
