//! English early-guess prefix index for HORBM.
//!
//! Training text comes from research-only dialogue downloads. The built
//! index must not be committed. The map itself is an FST from the [`fst`]
//! crate by Andrew Gallant (BurntSushi), MIT/Unlicense.
//!
//! The duplex server loads a built prefix index from `GALION_PREFIX_INDEX`
//! when that path is set. `GALION_CONVO_REPLIES` optionally loads the reply
//! table built by `build-replies`. Those files and the dialogue they were
//! trained on are not part of this crate and must not be committed.

pub mod builder;
pub mod covering;
pub mod extract;
pub mod index;
pub mod normalize;
pub mod replies;

pub use builder::{BuildStats, PrefixBuilder, MIN_COUNT};
pub use covering::{CardHit, CoveringIndex};
pub use extract::{Dialogue, ExtractStats};
pub use index::{Completion, PrefixIndex, PrefixLookup};
pub use normalize::{normalize, normalize_words, words};
pub use replies::{PrefixReplies, ReplyBuilder, ReplyHit, ReplyStats};

/// Default on-laptop raw dialogue root (WSL path to `G:\galion\research-data\dialogue`).
pub const DEFAULT_RAW_DIR: &str = "/mnt/g/galion/research-data/dialogue";
/// Default output directory for the built index.
pub const DEFAULT_INDEX_DIR: &str = "/mnt/g/galion/work/horbm-prefix/index";
/// Live truth pack, read only.
pub const DEFAULT_KNOWLEDGE_DIR: &str = "/mnt/g/galion/horbm/knowledge";

/// Fixed hold-out: a dialogue is held out when this is true (5%).
pub fn is_holdout(dataset: &str, dialogue_id: &str) -> bool {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in dataset
        .as_bytes()
        .iter()
        .copied()
        .chain([0xff])
        .chain(dialogue_id.as_bytes().iter().copied())
    {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h % 100 < 5
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holdout_is_stable_and_near_five_percent() {
        assert_eq!(
            is_holdout("daily-dialog", "train.0"),
            is_holdout("daily-dialog", "train.0")
        );
        let n = 10_000u32;
        let held = (0..n)
            .filter(|i| is_holdout("daily-dialog", &format!("train.{i}")))
            .count();
        let rate = held as f64 / f64::from(n);
        assert!(
            (0.04..0.06).contains(&rate),
            "holdout rate {rate} is not near 5%"
        );
    }
}
