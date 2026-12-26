// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Deterministic `.horbm` writer.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::Instant;

use sha2::{Digest, Sha256};

use crate::error::Error;
use crate::format::{
    align8, put_u16, put_u32, put_u64, CHECKSUM_OFF, HEADER_LEN, KIND_CARD, KIND_DIALOGUE, MAGIC,
    PREFIX_LEN, RECORD_LEN, SOURCE_LEN, TOKEN_LEN, VERSION,
};
use crate::ingest::{load_inputs, RawRecord};
use crate::token::index_tokens;

/// Real numbers from one compile. Printed by the CLI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileStats {
    pub records: usize,
    pub cards: usize,
    pub dialogues: usize,
    pub bytes: usize,
    pub elapsed_ms: u128,
}

impl CompileStats {
    pub fn log_line(&self, out: &Path) -> String {
        format!(
            "horbm-compile: records={} cards={} dialogues={} bytes={} elapsed_ms={} out={}",
            self.records,
            self.cards,
            self.dialogues,
            self.bytes,
            self.elapsed_ms,
            out.display()
        )
    }
}

/// Compile directories into pack bytes. Does not write a file.
pub fn compile_dirs(
    cards: Option<&Path>,
    tsv: Option<&Path>,
) -> Result<(Vec<u8>, CompileStats), Error> {
    let started = Instant::now();
    let records = load_inputs(cards, tsv)?;
    let bytes = encode_records(&records)?;
    let stats = stats_for(&records, bytes.len(), started);
    Ok((bytes, stats))
}

/// Compile directories and write `out`. Writes `out.tmp`, then renames.
pub fn compile_to_path(
    cards: Option<&Path>,
    tsv: Option<&Path>,
    out: &Path,
) -> Result<CompileStats, Error> {
    let started = Instant::now();
    let records = load_inputs(cards, tsv)?;
    let bytes = encode_records(&records)?;
    write_atomic(out, &bytes)?;
    Ok(stats_for(&records, bytes.len(), started))
}

/// Encode already-parsed records. Same input yields the same bytes.
pub fn encode_records(records: &[RawRecord]) -> Result<Vec<u8>, Error> {
    if records.len() > u32::MAX as usize {
        return Err(Error::Invalid("too many records".to_string()));
    }
    let mut ordered = records.to_vec();
    ordered.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.id.cmp(&b.id)));

    let mut unique = BTreeSet::<String>::new();
    unique.insert(String::new());
    for record in &ordered {
        unique.insert(record.id.clone());
        unique.insert(record.key.clone());
        unique.insert(record.text.clone());
        unique.insert(record.extra.clone());
        unique.insert(record.source_path.clone());
        for token in index_tokens(&record.haystack) {
            unique.insert(token);
        }
    }
    let strings: Vec<String> = unique.into_iter().collect();
    if strings.len() > u32::MAX as usize {
        return Err(Error::Invalid("too many strings".to_string()));
    }
    let mut ids = BTreeMap::<&str, u32>::new();
    for (i, s) in strings.iter().enumerate() {
        ids.insert(s.as_str(), i as u32);
    }
    let intern = |s: &str| -> u32 { *ids.get(s).expect("interned") };

    let mut blob = Vec::new();
    let mut str_offs = Vec::with_capacity(strings.len() + 1);
    for s in &strings {
        str_offs.push(blob.len() as u32);
        blob.extend_from_slice(s.as_bytes());
    }
    str_offs.push(blob.len() as u32);

    let mut prefix: Vec<(String, u32, u32)> = Vec::with_capacity(ordered.len());
    let mut postings_map: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for (index, record) in ordered.iter().enumerate() {
        prefix.push((record.key.clone(), intern(&record.key), index as u32));
        let mut seen = BTreeSet::new();
        for token in index_tokens(&record.haystack) {
            if seen.insert(token.clone()) {
                postings_map.entry(token).or_default().push(index as u32);
            }
        }
    }
    prefix.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()).then(a.2.cmp(&b.2)));

    let mut token_dir: Vec<(u32, u32, u32)> = Vec::with_capacity(postings_map.len());
    let mut posting_words: Vec<u32> = Vec::new();
    for (token, mut list) in postings_map {
        list.sort_unstable();
        list.dedup();
        let start = posting_words.len() as u32;
        let len = list.len() as u32;
        posting_words.extend(list);
        token_dir.push((intern(&token), start, len));
    }

    let record_count = ordered.len();
    let string_count = strings.len();
    let prefix_count = prefix.len();
    let token_count = token_dir.len();
    let posting_len = posting_words.len();
    let source_count = ordered.len();

    let str_tab_off = HEADER_LEN;
    let str_tab_len = (string_count + 1) * 4;
    let str_blob_off = align8(str_tab_off + str_tab_len);
    let records_off = align8(str_blob_off + blob.len());
    let prefix_off = align8(records_off + record_count * RECORD_LEN);
    let tokens_off = align8(prefix_off + prefix_count * PREFIX_LEN);
    let postings_off = align8(tokens_off + token_count * TOKEN_LEN);
    let sources_off = align8(postings_off + posting_len * 4);
    let file_len = align8(sources_off + source_count * SOURCE_LEN);

    let mut buf = vec![0u8; file_len];
    buf[0..6].copy_from_slice(&MAGIC);
    put_u16(&mut buf, 6, VERSION);
    put_u32(&mut buf, 8, 0);
    put_u32(&mut buf, 12, HEADER_LEN as u32);
    put_u32(&mut buf, 16, record_count as u32);
    put_u32(&mut buf, 20, string_count as u32);
    put_u32(&mut buf, 24, prefix_count as u32);
    put_u32(&mut buf, 28, token_count as u32);
    put_u32(&mut buf, 32, posting_len as u32);
    put_u32(&mut buf, 36, source_count as u32);
    put_u64(&mut buf, 40, file_len as u64);
    put_u64(&mut buf, 48, str_tab_off as u64);
    put_u64(&mut buf, 56, str_blob_off as u64);
    put_u64(&mut buf, 64, blob.len() as u64);
    put_u64(&mut buf, 72, records_off as u64);
    put_u64(&mut buf, 80, prefix_off as u64);
    put_u64(&mut buf, 88, tokens_off as u64);
    put_u64(&mut buf, 96, postings_off as u64);
    put_u64(&mut buf, 104, sources_off as u64);

    for (i, off) in str_offs.iter().enumerate() {
        put_u32(&mut buf, str_tab_off + i * 4, *off);
    }
    buf[str_blob_off..str_blob_off + blob.len()].copy_from_slice(&blob);

    for (i, record) in ordered.iter().enumerate() {
        let off = records_off + i * RECORD_LEN;
        put_u32(&mut buf, off, intern(&record.id));
        put_u32(&mut buf, off + 4, intern(&record.key));
        put_u32(&mut buf, off + 8, intern(&record.text));
        put_u32(&mut buf, off + 12, intern(&record.extra));
        put_u32(&mut buf, off + 16, i as u32);
        put_u32(&mut buf, off + 20, record.kind | record.flags);
        put_u32(&mut buf, off + 24, 0);
        put_u32(&mut buf, off + 28, 0);
    }

    for (i, (_, key_str, record_index)) in prefix.iter().enumerate() {
        let off = prefix_off + i * PREFIX_LEN;
        put_u32(&mut buf, off, *key_str);
        put_u32(&mut buf, off + 4, *record_index);
    }

    for (i, (token_str, start, len)) in token_dir.iter().enumerate() {
        let off = tokens_off + i * TOKEN_LEN;
        put_u32(&mut buf, off, *token_str);
        put_u32(&mut buf, off + 4, *start);
        put_u32(&mut buf, off + 8, *len);
        put_u32(&mut buf, off + 12, 0);
    }

    for (i, word) in posting_words.iter().enumerate() {
        put_u32(&mut buf, postings_off + i * 4, *word);
    }

    for (i, record) in ordered.iter().enumerate() {
        let off = sources_off + i * SOURCE_LEN;
        put_u32(&mut buf, off, intern(&record.source_path));
        put_u32(&mut buf, off + 4, record.source_line);
        put_u64(&mut buf, off + 8, record.source_off);
        put_u32(&mut buf, off + 16, record.source_len);
        put_u32(&mut buf, off + 20, record.kind);
    }

    let digest = Sha256::digest(&buf[HEADER_LEN..]);
    buf[CHECKSUM_OFF..CHECKSUM_OFF + 32].copy_from_slice(&digest);
    Ok(buf)
}

fn stats_for(records: &[RawRecord], bytes: usize, started: Instant) -> CompileStats {
    CompileStats {
        records: records.len(),
        cards: records.iter().filter(|r| r.kind == KIND_CARD).count(),
        dialogues: records.iter().filter(|r| r.kind == KIND_DIALOGUE).count(),
        bytes,
        elapsed_ms: started.elapsed().as_millis(),
    }
}

fn write_atomic(out: &Path, bytes: &[u8]) -> Result<(), Error> {
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
        }
    }
    let tmp = out.with_extension("horbm.tmp");
    {
        let mut file = File::create(&tmp).map_err(|err| Error::io(&tmp, err))?;
        file.write_all(bytes).map_err(|err| Error::io(&tmp, err))?;
        file.sync_all().map_err(|err| Error::io(&tmp, err))?;
    }
    fs::rename(&tmp, out).map_err(|err| Error::io(out, err))?;
    Ok(())
}
