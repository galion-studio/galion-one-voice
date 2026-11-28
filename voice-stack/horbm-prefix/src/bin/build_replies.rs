//! Offline builder: English dialogues -> reply FST and reply pack.
//!
//! Writes `replies.fst`, `replies.pack`, and `replies.meta.json` under the
//! destination directory. Those files contain third-party dialogue text.
//! Do not commit them.

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use horbm_prefix::extract::extract_english;
use horbm_prefix::replies::ReplyBuilder;
use horbm_prefix::{DEFAULT_INDEX_DIR, DEFAULT_RAW_DIR};

fn main() -> ExitCode {
    let raw = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_RAW_DIR));
    let dest = env::args()
        .nth(2)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_INDEX_DIR));
    eprintln!("extracting English dialogues from {}", raw.display());
    let t0 = Instant::now();
    let (dialogues, extract) = match extract_english(&raw) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("extract failed: {e}");
            return ExitCode::from(1);
        }
    };
    eprintln!(
        "extracted dialogues={} turns={} empty_skipped={} personachat_deduped={} in {:.3}s",
        extract.dialogues,
        extract.turns,
        extract.skipped_empty,
        extract.deduped_personachat,
        t0.elapsed().as_secs_f64()
    );
    eprintln!("building reply index at {}", dest.display());
    match ReplyBuilder::build_from_dialogues(&dialogues, &dest) {
        Ok(stats) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&stats).unwrap_or_default()
            );
            eprintln!(
                "wrote {} utterances to {}",
                stats.utterances,
                dest.display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("build-replies failed: {e}");
            ExitCode::from(1)
        }
    }
}
