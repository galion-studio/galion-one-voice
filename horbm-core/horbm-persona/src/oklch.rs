// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Deterministic OKLCH accent from the live empathy weight.
//!
//! Anchors and the OKLab lerp match `galion-emotion` `Oklch`. Hue is a
//! design choice on those two anchors. Spectrum does not set hue.

/// Neutral mark `#F5F5F7` in OKLCH. The locked circle stays this colour.
pub const NEUTRAL_OKLCH: Oklch = Oklch { l: 0.971, c: 0.003, h: 286.0 };
/// Empathy anchor at `e = 1`. Heather. Same design choice as `galion-emotion`.
pub const EMPATHY_OKLCH: Oklch = Oklch { l: 0.72, c: 0.09, h: 310.0 };

/// OKLCH (L 0..=1, C chroma, h degrees).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    /// Lightness, 0..=1.
    pub l: f32,
    /// Chroma, ≥ 0.
    pub c: f32,
    /// Hue in degrees, 0..360.
    pub h: f32,
}

impl Oklch {
    /// Clamp into a finite, legal OKLCH. NaN becomes the neutral mark.
    pub fn clamped(self) -> Self {
        if !self.l.is_finite() || !self.c.is_finite() || !self.h.is_finite() {
            return NEUTRAL_OKLCH;
        }
        let mut h = self.h % 360.0;
        if h < 0.0 {
            h += 360.0;
        }
        Self { l: self.l.clamp(0.0, 1.0), c: self.c.max(0.0), h }
    }

    fn to_lab(self) -> [f32; 3] {
        let h = self.h.to_radians();
        [self.l, self.c * h.cos(), self.c * h.sin()]
    }

    fn from_lab(lab: [f32; 3]) -> Self {
        let c = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
        let mut h = lab[2].atan2(lab[1]).to_degrees();
        if h < 0.0 {
            h += 360.0;
        }
        Self { l: lab[0], c, h }
    }

    /// Linear interpolation in OKLab. `t` outside 0..=1 is clamped. NaN is 0.
    pub fn lerp_lab(self, other: Self, t: f32) -> Self {
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
        if t == 0.0 {
            return self;
        }
        if t == 1.0 {
            return other;
        }
        let a = self.to_lab();
        let b = other.to_lab();
        Self::from_lab([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t])
    }
}

/// Decision colour at empathy weight `e`. `0` is [`NEUTRAL_OKLCH`]. `1` is [`EMPATHY_OKLCH`].
pub fn empathy_at(e: f32) -> Oklch {
    let e = if e.is_finite() { e.clamp(0.0, 1.0) } else { 0.0 };
    NEUTRAL_OKLCH.lerp_lab(EMPATHY_OKLCH, e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_and_full_match_the_named_anchors() {
        let rest = empathy_at(0.0);
        assert!((rest.l - NEUTRAL_OKLCH.l).abs() < 1e-6);
        assert!((rest.c - NEUTRAL_OKLCH.c).abs() < 1e-6);
        assert!((rest.h - NEUTRAL_OKLCH.h).abs() < 1e-4);

        let full = empathy_at(1.0);
        assert!((full.l - EMPATHY_OKLCH.l).abs() < 1e-6);
        assert!((full.c - EMPATHY_OKLCH.c).abs() < 1e-6);
        assert!((full.h - EMPATHY_OKLCH.h).abs() < 1e-4);
    }

    #[test]
    fn mid_weight_sits_between_the_anchors() {
        let rest = empathy_at(0.0);
        let mid = empathy_at(0.5);
        let full = empathy_at(1.0);
        assert!(mid.l < rest.l && mid.l > full.l);
        assert!(mid.c > rest.c && mid.c < full.c);
    }

    #[test]
    fn nan_and_out_of_range_are_deterministic() {
        assert_eq!(empathy_at(f32::NAN), empathy_at(0.0));
        assert_eq!(empathy_at(-4.0), empathy_at(0.0));
        assert_eq!(empathy_at(9.0), empathy_at(1.0));
        assert_eq!(empathy_at(0.25), empathy_at(0.25));
    }

    #[test]
    fn same_weight_same_accent() {
        let a = empathy_at(0.37);
        let b = empathy_at(0.37);
        assert_eq!(a, b);
        assert!(a.l.is_finite() && a.c.is_finite() && a.h.is_finite());
        assert!((0.0..=1.0).contains(&a.l));
        assert!(a.c >= 0.0);
        assert!((0.0..360.0).contains(&a.h) || (a.h - 360.0).abs() < 1e-4);
    }
}
