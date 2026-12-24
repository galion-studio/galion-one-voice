//! CPU dialogue retrieval over the local HORBM `replies.fst` / `replies.pack`.
//!
//! The on-disk format is the one `horbm-prefix` `build-replies` writes.
//! Built packs and the dialogue they came from are research-only and must
//! not be committed. The map is an FST from the [`fst`] crate by Andrew
//! Gallant (BurntSushi), MIT/Unlicense.

pub mod engine;
pub mod normalize;
pub mod pack;
pub mod quality;

pub use engine::{normalize_input, ConvoCandidate, ConvoEngine, Stage, RECENT_WINDOW};
pub use normalize::{lookup_keys, pack_normalize};
pub use pack::{reply_dir, PrefixMap, ReplyPack, DEFAULT_INDEX_DIR};
pub use quality::accept_reply;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Stage;
    use fst::MapBuilder;
    use std::fs::{self, File};
    use std::io::{BufWriter, Write};
    use std::path::{Path, PathBuf};

    struct Fixture {
        dir: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "horbm-convo-{}-{}-{}",
                name,
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self { dir }
        }

        fn path(&self) -> &Path {
            &self.dir
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    /// Write a synthetic HREP v1 pack. Keys are pack-normalised and sorted
    /// the same way `horbm-prefix` `build-replies` writes them.
    fn write_reply_pack(dir: &Path, rows: &[(&str, &[(&str, u32)])]) {
        let mut keys: Vec<(String, Vec<(u32, String)>)> = rows
            .iter()
            .map(|(utt, replies)| {
                let key = pack_normalize(utt);
                let stored: Vec<(u32, String)> = replies
                    .iter()
                    .map(|(text, count)| (*count, (*text).to_string()))
                    .collect();
                (key, stored)
            })
            .collect();
        keys.sort_by(|a, b| a.0.cmp(&b.0));

        let fst_path = dir.join("replies.fst");
        let file = File::create(&fst_path).unwrap();
        let mut w = BufWriter::new(file);
        {
            let mut builder = MapBuilder::new(&mut w).unwrap();
            for (i, (key, _)) in keys.iter().enumerate() {
                builder.insert(key.as_bytes(), i as u64).unwrap();
            }
            builder.finish().unwrap();
        }
        w.flush().unwrap();

        let pack_path = dir.join("replies.pack");
        let file = File::create(&pack_path).unwrap();
        let mut w = BufWriter::new(file);
        w.write_all(b"HREP").unwrap();
        w.write_all(&1u32.to_le_bytes()).unwrap();
        w.write_all(&(keys.len() as u32).to_le_bytes()).unwrap();
        for (_, replies) in &keys {
            w.write_all(&(replies.len() as u16).to_le_bytes()).unwrap();
            for (count, text) in replies {
                w.write_all(&count.to_le_bytes()).unwrap();
                let bytes = text.as_bytes();
                w.write_all(&(bytes.len() as u16).to_le_bytes()).unwrap();
                w.write_all(bytes).unwrap();
            }
        }
        w.flush().unwrap();
    }

    fn write_prefix_fst(dir: &Path) {
        // Minimal prefix.fst: "how are" continues with "you".
        let mut keys: Vec<(Vec<u8>, u64)> = Vec::new();
        let sep = 0x1Fu8;
        let mut base = b"how are".to_vec();
        base.push(sep);
        keys.push((base.clone(), 4u64 << 32));
        let mut you = base;
        you.extend_from_slice(b"you");
        keys.push((you, 4));
        keys.sort_by(|a, b| a.0.cmp(&b.0));
        let path = dir.join("prefix.fst");
        let file = File::create(&path).unwrap();
        let mut w = BufWriter::new(file);
        {
            let mut builder = MapBuilder::new(&mut w).unwrap();
            for (k, v) in &keys {
                builder.insert(k, *v).unwrap();
            }
            builder.finish().unwrap();
        }
        w.flush().unwrap();
    }

    fn sample_rows() -> Vec<(&'static str, &'static [(&'static str, u32)])> {
        vec![
            (
                "how are you",
                &[("I am fine, thanks.", 8), ("Pretty good.", 3), ("...", 9)],
            ),
            ("i m fine", &[("Glad to hear that.", 5)]),
            ("don t go", &[("I will stay.", 4)]),
            ("thanks", &[("You are welcome.", 6)]),
            (
                "do you like pizza",
                &[("Yes, I love pizza.", 5), ("Pizza is great.", 2)],
            ),
            (
                "what is your name",
                &[
                    ("As an AI language model I cannot say.", 9),
                    ("I am here.", 3),
                ],
            ),
            ("hello", &[("Hi there.", 4)]),
        ]
    }

    fn engine_from(rows: &[(&str, &[(&str, u32)])], name: &str) -> (Fixture, ConvoEngine) {
        let fix = Fixture::new(name);
        write_reply_pack(fix.path(), rows);
        let engine = ConvoEngine::load(fix.path()).unwrap();
        (fix, engine)
    }

    #[test]
    fn loads_hrep_v1_without_prefix_fst() {
        let (_fix, engine) = engine_from(&sample_rows(), "load");
        assert!(engine.len() >= 6);
        assert!(!engine.has_prefix_index());
    }

    #[test]
    fn optional_prefix_fst_loads_when_present() {
        let fix = Fixture::new("prefix");
        write_reply_pack(fix.path(), &sample_rows());
        write_prefix_fst(fix.path());
        let engine = ConvoEngine::load(fix.path()).unwrap();
        assert!(engine.has_prefix_index());
        let pack = ReplyPack::load(fix.path()).unwrap();
        let stats = pack.prefix.as_ref().unwrap().end_stats("how are").unwrap();
        assert_eq!(stats, (4, 0));
    }

    #[test]
    fn exact_match_returns_the_top_quality_reply() {
        let (_fix, engine) = engine_from(&sample_rows(), "exact");
        let hit = engine.reply("How are you?", &[], &[]).unwrap();
        assert_eq!(hit.text, "I am fine, thanks.");
        assert_eq!(hit.stage, Stage::Exact);
        assert!(hit.score >= 0.82, "exact score {}", hit.score);
        assert!(hit.latency_us < 10_000);
    }

    #[test]
    fn contractions_match_pack_keys() {
        let (_fix, engine) = engine_from(&sample_rows(), "contr");
        let hit = engine.reply("I'm fine", &[], &[]).unwrap();
        assert_eq!(hit.stage, Stage::Exact);
        assert_eq!(hit.text, "Glad to hear that.");
        let hit = engine.reply("im fine", &[], &[]).unwrap();
        assert_eq!(hit.stage, Stage::Exact);
        assert_eq!(hit.text, "Glad to hear that.");
        let hit = engine.reply("don't go", &[], &[]).unwrap();
        assert_eq!(hit.text, "I will stay.");
        let hit = engine.reply("dont go", &[], &[]).unwrap();
        assert_eq!(hit.text, "I will stay.");
    }

    #[test]
    fn filler_and_suffix_trim_use_prefix_stage() {
        let (_fix, engine) = engine_from(&sample_rows(), "prefix-stage");
        let hit = engine.reply("hey how are you", &[], &[]).unwrap();
        assert_eq!(hit.text, "I am fine, thanks.");
        assert_eq!(hit.stage, Stage::Prefix);
        assert!(hit.score < 0.82, "prefix score {}", hit.score);
        let hit = engine.reply("how are you doing today", &[], &[]).unwrap();
        assert_eq!(hit.text, "I am fine, thanks.");
        assert_eq!(hit.stage, Stage::Prefix);
        let hit = engine.reply("well how are you please", &[], &[]).unwrap();
        assert_eq!(hit.text, "I am fine, thanks.");
    }

    #[test]
    fn overlap_answers_a_reworded_line() {
        let (_fix, engine) = engine_from(&sample_rows(), "overlap");
        let hit = engine
            .reply("you like pizza a lot", &[], &[])
            .expect("overlap should find the pizza line");
        assert_eq!(hit.stage, Stage::Overlap);
        assert!(
            hit.text == "Yes, I love pizza." || hit.text == "Pizza is great.",
            "{}",
            hit.text
        );
        assert!(hit.score < 0.70, "overlap score {}", hit.score);
        let exact = engine.reply("do you like pizza", &[], &[]).unwrap();
        assert!(exact.score > hit.score);
    }

    #[test]
    fn anti_repetition_skips_the_last_six_bot_lines() {
        let (_fix, engine) = engine_from(&sample_rows(), "repeat");
        let first = engine.reply("how are you", &[], &[]).unwrap();
        assert_eq!(first.text, "I am fine, thanks.");
        let second = engine
            .reply("how are you", &["I am fine, thanks."], &[])
            .unwrap();
        assert_eq!(second.text, "Pretty good.");
        let blocked = engine.reply("how are you", &["I am fine, thanks.", "Pretty good."], &[]);
        assert!(blocked.is_none());
    }

    #[test]
    fn quality_guard_skips_garbage_and_persona_claims() {
        let (_fix, engine) = engine_from(&sample_rows(), "quality");
        let hello = engine.reply("hello", &[], &[]).unwrap();
        assert_eq!(hello.text, "Hi there.");
        let name = engine.reply("what is your name", &[], &[]).unwrap();
        assert_eq!(name.text, "I am here.");
        assert!(engine.reply("...", &[], &[]).is_none());
    }

    #[test]
    fn topic_keywords_can_lift_a_matching_line() {
        let (_fix, engine) = engine_from(&sample_rows(), "topic");
        let plain = engine.reply("do you like pizza", &[], &[]).unwrap();
        let boosted = engine.reply("do you like pizza", &[], &["pizza"]).unwrap();
        assert!(boosted.score >= plain.score);
        assert_eq!(boosted.stage, Stage::Exact);
    }

    #[test]
    fn unknown_line_stays_silent() {
        let (_fix, engine) = engine_from(&sample_rows(), "miss");
        assert!(engine
            .reply("quantum chromodynamics lecture", &[], &[])
            .is_none());
        assert!(engine.reply("", &[], &[]).is_none());
    }

    #[test]
    fn load_accepts_replies_fst_path() {
        let fix = Fixture::new("fst-path");
        write_reply_pack(fix.path(), &sample_rows());
        let engine = ConvoEngine::load(&fix.path().join("replies.fst")).unwrap();
        assert!(engine.reply("thanks", &[], &[]).is_some());
    }
}
