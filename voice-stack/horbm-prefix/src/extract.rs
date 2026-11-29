//! Read official English raw dialogue archives. LCCC is not read.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tar::Archive;
use zip::ZipArchive;

use crate::normalize::{normalize, normalize_words};

/// One dialogue, already split into raw turn strings (not yet normalised).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dialogue {
    pub dataset: String,
    pub id: String,
    pub turns: Vec<String>,
}

/// How many dialogues and turns were kept, skipped, or deduplicated.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ExtractStats {
    pub dialogues: u64,
    pub turns: u64,
    pub skipped_empty: u64,
    pub deduped_personachat: u64,
}

/// Extract every English dataset under `raw_root/dialogue/<name>/raw`.
pub fn extract_english(raw_root: &Path) -> Result<(Vec<Dialogue>, ExtractStats), String> {
    let mut all = Vec::new();
    let mut stats = ExtractStats::default();
    // ConvAI2 first so PersonaChat can drop exact-turn duplicates against it.
    all.extend(load_convai2(raw_root)?);
    all.extend(load_personachat(raw_root)?);
    all.extend(load_daily_dialog(raw_root)?);
    all.extend(load_empathetic(raw_root)?);
    all.extend(load_blended(raw_root)?);
    all.extend(load_opensubtitles(raw_root)?);
    stats.deduped_personachat = dedup_personachat(&mut all);

    let mut kept = Vec::with_capacity(all.len());
    for mut dialogue in all {
        dialogue.turns.retain(|t| !normalize(t).is_empty());
        if dialogue.turns.is_empty() {
            stats.skipped_empty += 1;
            continue;
        }
        stats.dialogues += 1;
        stats.turns += dialogue.turns.len() as u64;
        kept.push(dialogue);
    }
    Ok((kept, stats))
}

fn load_daily_dialog(root: &Path) -> Result<Vec<Dialogue>, String> {
    let path = root.join("daily-dialog/raw/ijcnlp_dailydialog.zip");
    let file = File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut outer = ZipArchive::new(file).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    let names: Vec<String> = (0..outer.len())
        .map(|i| outer.by_index(i).map(|f| f.name().to_string()))
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut done = false;
    for split in ["train", "validation", "test"] {
        let Some(inner_name) = names.iter().find(|n| n.ends_with(&format!("{split}.zip"))) else {
            continue;
        };
        let mut inner_bytes = Vec::new();
        outer
            .by_name(inner_name)
            .map_err(|e| format!("{inner_name}: {e}"))?
            .read_to_end(&mut inner_bytes)
            .map_err(|e| format!("{inner_name}: {e}"))?;
        let mut inner =
            ZipArchive::new(std::io::Cursor::new(inner_bytes)).map_err(|e| format!("{inner_name}: {e}"))?;
        let inames: Vec<String> = (0..inner.len())
            .map(|i| inner.by_index(i).map(|f| f.name().to_string()))
            .collect::<Result<_, _>>()
            .map_err(|e| format!("{inner_name}: {e}"))?;
        let Some(dn) = inames.iter().find(|n| n.ends_with(&format!("dialogues_{split}.txt"))) else {
            continue;
        };
        let mut text = String::new();
        inner
            .by_name(dn)
            .map_err(|e| format!("{dn}: {e}"))?
            .read_to_string(&mut text)
            .map_err(|e| format!("{dn}: {e}"))?;
        for (i, line) in text.lines().enumerate() {
            let turns: Vec<String> = line
                .split("__eou__")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            if !turns.is_empty() {
                out.push(Dialogue {
                    dataset: "daily-dialog".into(),
                    id: format!("{split}.{i}"),
                    turns,
                });
            }
        }
        done = true;
    }
    if !done {
        let Some(tn) = names.iter().find(|n| n.ends_with("dialogues_text.txt")) else {
            return Err(format!("{}: no dialogue text", path.display()));
        };
        let mut text = String::new();
        outer
            .by_name(tn)
            .map_err(|e| format!("{tn}: {e}"))?
            .read_to_string(&mut text)
            .map_err(|e| format!("{tn}: {e}"))?;
        for (i, line) in text.lines().enumerate() {
            let turns: Vec<String> = line
                .split("__eou__")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            if !turns.is_empty() {
                out.push(Dialogue {
                    dataset: "daily-dialog".into(),
                    id: format!("all.{i}"),
                    turns,
                });
            }
        }
    }
    Ok(out)
}

fn load_empathetic(root: &Path) -> Result<Vec<Dialogue>, String> {
    let path = root.join("empathetic-dialogues/raw/empatheticdialogues.tar.gz");
    let file = File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut archive = Archive::new(GzDecoder::new(file));
    let mut out = Vec::new();
    for entry in archive.entries().map_err(|e| format!("{}: {e}", path.display()))? {
        let mut entry = entry.map_err(|e| format!("{}: {e}", path.display()))?;
        let name = entry.path().map_err(|e| format!("{e}"))?.to_string_lossy().into_owned();
        let Some(split) = ["train", "valid", "test"]
            .into_iter()
            .find(|s| name.ends_with(&format!("empatheticdialogues/{s}.csv")))
        else {
            continue;
        };
        let mut text = String::new();
        entry
            .read_to_string(&mut text)
            .map_err(|e| format!("{name}: {e}"))?;
        let mut convs: std::collections::BTreeMap<String, Vec<(i32, String)>> =
            std::collections::BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        for line in text.lines().skip(1) {
            let parts: Vec<&str> = line.split(',').collect();
            if parts.len() < 8 {
                continue;
            }
            let conv_id = parts[0].to_string();
            let idx: i32 = parts[1].parse().unwrap_or(0);
            let utt = parts[5].replace("_comma_", ",");
            if !convs.contains_key(&conv_id) {
                order.push(conv_id.clone());
                convs.insert(conv_id.clone(), Vec::new());
            }
            if let Some(turns) = convs.get_mut(&conv_id) {
                turns.push((idx, utt));
            }
        }
        for cid in order {
            if let Some(mut turns) = convs.remove(&cid) {
                turns.sort_by_key(|(i, _)| *i);
                out.push(Dialogue {
                    dataset: "empathetic-dialogues".into(),
                    id: format!("{split}.{cid}"),
                    turns: turns.into_iter().map(|(_, u)| u).collect(),
                });
            }
        }
    }
    Ok(out)
}

fn load_blended(root: &Path) -> Result<Vec<Dialogue>, String> {
    let path = root.join("blended-skill-talk/raw/blended_skill_talk.tar.gz");
    let file = File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut archive = Archive::new(GzDecoder::new(file));
    let mut out = Vec::new();
    for entry in archive.entries().map_err(|e| format!("{}: {e}", path.display()))? {
        let mut entry = entry.map_err(|e| format!("{}: {e}", path.display()))?;
        let name = entry.path().map_err(|e| format!("{e}"))?.to_string_lossy().into_owned();
        if !name.ends_with(".json") || name.contains("topicifier") {
            continue;
        }
        let split = if name.ends_with("train.json") {
            "train"
        } else if name.ends_with("valid.json") {
            "valid"
        } else if name.ends_with("test.json") {
            "test"
        } else {
            continue;
        };
        let data: Value =
            serde_json::from_reader(&mut entry).map_err(|e| format!("{name}: {e}"))?;
        let Some(arr) = data.as_array() else {
            continue;
        };
        for (i, conv) in arr.iter().enumerate() {
            let mut turns = Vec::new();
            push_str(conv.get("free_turker_utterance"), &mut turns);
            push_str(conv.get("guided_turker_utterance"), &mut turns);
            if let Some(dialog) = conv.get("dialog").and_then(Value::as_array) {
                for item in dialog {
                    if let Some(pair) = item.as_array() {
                        if let Some(utt) = pair.get(1).and_then(Value::as_str) {
                            if !utt.is_empty() {
                                turns.push(utt.to_string());
                            }
                        }
                    }
                }
            }
            if !turns.is_empty() {
                out.push(Dialogue {
                    dataset: "blended-skill-talk".into(),
                    id: format!("{split}.{i}"),
                    turns,
                });
            }
        }
    }
    Ok(out)
}

fn push_str(value: Option<&Value>, turns: &mut Vec<String>) {
    if let Some(s) = value.and_then(Value::as_str) {
        if !s.is_empty() {
            turns.push(s.to_string());
        }
    }
}

fn load_convai2(root: &Path) -> Result<Vec<Dialogue>, String> {
    load_parlai(
        &root.join("personachat-convai2/raw/convai2_fix_723.tgz"),
        "personachat-convai2",
        &["train_none_original_no_cands.txt", "valid_none_original_no_cands.txt"],
        &["train_none_original.txt", "valid_none_original.txt"],
    )
}

fn load_personachat(root: &Path) -> Result<Vec<Dialogue>, String> {
    load_parlai(
        &root.join("personachat-convai2/raw/personachat.tgz"),
        "personachat",
        &[
            "train_self_original.txt",
            "valid_self_original.txt",
            "test_self_original.txt",
        ],
        &[],
    )
}

/// Drop PersonaChat dialogues whose normalised turn sequence already appeared in ConvAI2.
pub fn dedup_personachat(dialogues: &mut Vec<Dialogue>) -> u64 {
    let mut seen: HashSet<String> = HashSet::new();
    for d in dialogues.iter().filter(|d| d.dataset == "personachat-convai2") {
        seen.insert(signature(d));
    }
    let mut dropped = 0u64;
    dialogues.retain(|d| {
        if d.dataset != "personachat" {
            return true;
        }
        if seen.contains(&signature(d)) {
            dropped += 1;
            false
        } else {
            seen.insert(signature(d));
            true
        }
    });
    dropped
}

fn signature(d: &Dialogue) -> String {
    d.turns
        .iter()
        .map(|t| normalize(t))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn load_parlai(
    path: &Path,
    dataset: &str,
    prefer: &[&str],
    fallback: &[&str],
) -> Result<Vec<Dialogue>, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut archive = Archive::new(GzDecoder::new(file));
    let mut out = Vec::new();
    for entry in archive.entries().map_err(|e| format!("{}: {e}", path.display()))? {
        let mut entry = entry.map_err(|e| format!("{}: {e}", path.display()))?;
        let name = entry
            .path()
            .map_err(|e| format!("{e}"))?
            .to_string_lossy()
            .into_owned();
        let file_name = PathBuf::from(&name)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if file_name.contains("no_cands") && dataset == "personachat" && !prefer.iter().any(|p| file_name.ends_with(p))
        {
            // PersonaChat prefers self_original without no_cands.
        }
        if dataset == "personachat" && file_name.contains("no_cands") {
            continue;
        }
        let is_prefer = prefer.iter().any(|p| file_name.ends_with(p));
        // Fallback names (ConvAI2 without no_cands) are only used if no preferred
        // file was present. These archives include the preferred names, so skip them.
        if !is_prefer {
            let _ = fallback;
            continue;
        }
        let split = if file_name.starts_with("train") {
            "train"
        } else if file_name.starts_with("valid") {
            "valid"
        } else if file_name.starts_with("test") {
            "test"
        } else {
            continue;
        };
        let reader = BufReader::new(&mut entry);
        let episodes = parse_fb(reader).map_err(|e| format!("{name}: {e}"))?;
        for (i, turns) in episodes.into_iter().enumerate() {
            if !turns.is_empty() {
                out.push(Dialogue {
                    dataset: dataset.into(),
                    id: format!("{split}.{i}"),
                    turns,
                });
            }
        }
    }
    Ok(out)
}

fn parse_fb<R: Read>(reader: R) -> Result<Vec<Vec<String>>, String> {
    let mut episodes = Vec::new();
    let mut ep = Vec::new();
    for line in BufReader::new(reader).lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.is_empty() {
            continue;
        }
        let Some(sp) = line.find(' ') else {
            continue;
        };
        let (num, rest) = line.split_at(sp);
        let rest = rest.trim_start();
        if num == "1" && !ep.is_empty() {
            episodes.push(std::mem::take(&mut ep));
        }
        if rest.starts_with("your persona:") || rest.starts_with("partner's persona:") {
            continue;
        }
        let mut parts = rest.split('\t');
        let a = parts.next().unwrap_or("");
        let b = parts.next().unwrap_or("");
        if !a.is_empty() && a != "__SILENCE__" {
            ep.push(a.to_string());
        }
        if !b.is_empty() {
            ep.push(b.to_string());
        }
    }
    if !ep.is_empty() {
        episodes.push(ep);
    }
    Ok(episodes)
}

fn load_opensubtitles(root: &Path) -> Result<Vec<Dialogue>, String> {
    let path = root.join("opensubtitles-en/raw/en.cap-1000000-lines.txt");
    let file = File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let reader = BufReader::new(file);
    let mut out = Vec::new();
    let mut buf: Vec<String> = Vec::new();
    let mut start = 0usize;
    for (n, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| format!("{}: {e}", path.display()))?;
        let t = normalize_words(&line);
        if t.is_empty() {
            continue;
        }
        // Keep original line text; normalisation happens later. Skip empty after a light check.
        let raw = line.trim();
        if raw.is_empty() {
            continue;
        }
        if buf.is_empty() {
            start = n;
        }
        buf.push(raw.to_string());
        if buf.len() >= 8 {
            out.push(Dialogue {
                dataset: "opensubtitles-en".into(),
                id: format!("lines.{start}"),
                turns: std::mem::take(&mut buf),
            });
        }
    }
    if !buf.is_empty() {
        out.push(Dialogue {
            dataset: "opensubtitles-en".into(),
            id: format!("lines.{start}"),
            turns: buf,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fb_parser_skips_persona_and_splits_pairs() {
        let text = "\
1 your persona: i like tea\n\
1 hello there\thow are you\n\
2 i am well\tgreat to hear\n\
1 your persona: i run\n\
1 hi\thello\n";
        let episodes = parse_fb(text.as_bytes()).unwrap();
        assert_eq!(
            episodes,
            vec![
                vec![
                    String::from("hello there"),
                    String::from("how are you"),
                    String::from("i am well"),
                    String::from("great to hear"),
                ],
                vec![String::from("hi"), String::from("hello")],
            ]
        );
    }

    #[test]
    fn personachat_duplicate_sequence_is_dropped() {
        let mut dialogues = vec![
            Dialogue {
                dataset: "personachat-convai2".into(),
                id: "train.0".into(),
                turns: vec!["Hi!".into(), "Hello.".into()],
            },
            Dialogue {
                dataset: "personachat".into(),
                id: "train.0".into(),
                turns: vec!["Hi!".into(), "Hello.".into()],
            },
            Dialogue {
                dataset: "personachat".into(),
                id: "train.1".into(),
                turns: vec!["Different line.".into()],
            },
        ];
        let dropped = dedup_personachat(&mut dialogues);
        assert_eq!(dropped, 1);
        assert_eq!(dialogues.len(), 2);
        assert_eq!(dialogues[1].id, "train.1");
    }
}
