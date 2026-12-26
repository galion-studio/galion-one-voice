// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Integration checks the laptop runs. Cloud agents do not execute this file.

use horbm_persona::{
    bridge, detect_mode, empathy_at, respond, CompanionMode, EmotionVector, LiveSignal, TextPacing,
    EMPATHY_OKLCH, FRAME_MS, NEUTRAL_OKLCH,
};

#[test]
fn command_and_chat_switch_modes() {
    assert_eq!(detect_mode("open notepad"), CompanionMode::Jarvis);
    assert_eq!(detect_mode("What should we cook tonight?"), CompanionMode::Samantha);

    let cmd = respond("pause the music", LiveSignal::Absent);
    let chat = respond("I liked that song", LiveSignal::Absent);
    assert_eq!(cmd.max_sentences, 1);
    assert_eq!(chat.max_sentences, 2);
    assert!(cmd.directness > chat.directness);
}

#[test]
fn live_emotion_bounds_and_oklch_are_stable() {
    assert_eq!(FRAME_MS, 80);
    let tired = LiveSignal::Emotion(EmotionVector::new(-0.6, 0.2, 0.4));
    let p = bridge(CompanionMode::Samantha, tired);
    assert_eq!(p.pause_ms, 250);
    assert_eq!(p.ui_accent_oklch, EMPATHY_OKLCH);
    assert_eq!(empathy_at(0.0), NEUTRAL_OKLCH);
    assert_eq!(empathy_at(1.0), EMPATHY_OKLCH);
    assert_eq!(empathy_at(0.5), empathy_at(0.5));

    let oor = LiveSignal::Emotion(EmotionVector {
        valence: -8.0,
        arousal: 8.0,
        dominance: 8.0,
        confidence: 8.0,
    });
    let q = bridge(CompanionMode::Jarvis, oor);
    assert!(q.pause_ms <= 400);
    assert!((0.0..=1.0).contains(&q.directness));
    assert!((1..=4).contains(&q.max_sentences));
}

#[test]
fn text_pacing_does_not_paint_empathy() {
    let text = LiveSignal::Text(TextPacing { turn_ms: 2_000, chars: 40, gap_ms: 100 });
    let p = bridge(CompanionMode::Samantha, text);
    assert_eq!(p.ui_accent_oklch, NEUTRAL_OKLCH);
}
