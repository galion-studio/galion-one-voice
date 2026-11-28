//! Offline builder: English raw dialogues -> FST prefix index.

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use horbm_prefix::extract::extract_english;
use horbm_prefix::builder::PrefixBuilder;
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
    eprintln!("building FST index at {}", dest.display());
    match PrefixBuilder::build_from_dialogues(dialogues, extract, &dest) {
        Ok((stats, holdout)) => {
            println!("{}", serde_json::to_string_pretty(&stats).unwrap());
            eprintln!(
                "wrote {} and holdout {} dialogues",
                dest.join("prefix.fst").display(),
                holdout.len()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("build failed: {e}");
            ExitCode::from(1)
        }
    }
}
