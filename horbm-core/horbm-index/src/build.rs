// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Build an HIX1 buffer from in-memory documents.
//!
//! The builder allocates. The query path does not.

use std::collections::{BTreeMap, BTreeSet};

use crate::bytes::{put_u16, put_u32};
use crate::format::{
    avg_milli, pad8, patch_file_len, write_header, Header, DOC_LEN, FIELD_ALIAS, FIELD_TITLE,
    HEADER_LEN, PHRASE_LEN, POSTING_LEN, TERM_LEN,
};
use crate::normalize::{for_each_token, is_stopword, normalize_into, NORM_CAP};
use crate::IndexError;

/// One document the builder indexes. `id` must be unique and non-empty.
#[derive(Clone, Copy, Debug)]
pub struct Doc<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub aliases: &'a [&'a str],
    pub body: &'a str,
}

#[derive(Clone, Debug)]
struct OwnedDoc {
    id: String,
    title: String,
    aliases: Vec<String>,
    body: String,
}

#[derive(Clone, Debug, Default)]
struct FieldTf {
    title: u16,
    alias: u16,
    body: u16,
}

/// Collects documents, then writes one HIX1 buffer.
#[derive(Clone, Debug, Default)]
pub struct IndexBuilder {
    docs: Vec<OwnedDoc>,
}

impl IndexBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn add(&mut self, doc: Doc<'_>) -> Result<(), IndexError> {
        if doc.id.is_empty() {
            return Err(IndexError::EmptyId);
        }
        if self.docs.iter().any(|have| have.id == doc.id) {
            return Err(IndexError::DuplicateId);
        }
        if self.docs.len() >= u32::MAX as usize {
            return Err(IndexError::TooManyDocs);
        }
        self.docs.push(OwnedDoc {
            id: doc.id.to_string(),
            title: doc.title.to_string(),
            aliases: doc
                .aliases
                .iter()
                .map(|alias| (*alias).to_string())
                .collect(),
            body: doc.body.to_string(),
        });
        Ok(())
    }

    /// Serialise the collected documents to an HIX1 buffer.
    pub fn encode(&self) -> Result<Vec<u8>, IndexError> {
        let n_docs = u32::try_from(self.docs.len()).map_err(|_| IndexError::TooManyDocs)?;
        let mut strings = Vec::new();
        let mut interned: BTreeMap<String, (u32, u16)> = BTreeMap::new();

        let mut doc_recs = Vec::with_capacity(self.docs.len());
        let mut phrases: Vec<(String, u8, u32)> = Vec::new();
        let mut postings_map: BTreeMap<String, BTreeMap<u32, FieldTf>> = BTreeMap::new();

        let mut title_toks_total = 0u64;
        let mut alias_toks_total = 0u64;
        let mut body_toks_total = 0u64;

        for (i, doc) in self.docs.iter().enumerate() {
            let doc_id = i as u32;
            let id_span = intern(&mut strings, &mut interned, &doc.id)?;
            let title_span = intern(&mut strings, &mut interned, &doc.title)?;
            let body_span = intern(&mut strings, &mut interned, &doc.body)?;

            let title_norm = normalize_owned(&doc.title)?;
            let body_norm = normalize_owned(&doc.body)?;
            if !title_norm.is_empty() {
                intern(&mut strings, &mut interned, &title_norm)?;
                phrases.push((title_norm.clone(), FIELD_TITLE, doc_id));
            }

            let title_toks = index_field(&title_norm, doc_id, Field::Title, &mut postings_map)?;
            let mut alias_toks = 0u16;
            let mut seen_alias = BTreeSet::new();
            for alias in &doc.aliases {
                let alias_norm = normalize_owned(alias)?;
                if alias_norm.is_empty() || !seen_alias.insert(alias_norm.clone()) {
                    continue;
                }
                intern(&mut strings, &mut interned, alias)?;
                intern(&mut strings, &mut interned, &alias_norm)?;
                phrases.push((alias_norm.clone(), FIELD_ALIAS, doc_id));
                alias_toks = alias_toks.saturating_add(index_field(
                    &alias_norm,
                    doc_id,
                    Field::Alias,
                    &mut postings_map,
                )?);
            }
            let body_toks = index_field(&body_norm, doc_id, Field::Body, &mut postings_map)?;

            title_toks_total += u64::from(title_toks);
            alias_toks_total += u64::from(alias_toks);
            body_toks_total += u64::from(body_toks);

            doc_recs.push((
                id_span, title_span, title_toks, body_span, body_toks, alias_toks,
            ));
        }

        phrases.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)).then(a.1.cmp(&b.1)));
        phrases.dedup();

        let mut phrase_recs = Vec::with_capacity(phrases.len());
        for (phrase, field, doc_id) in &phrases {
            let span = intern(&mut strings, &mut interned, phrase)?;
            phrase_recs.push((span, *field, *doc_id));
        }

        let mut terms: Vec<String> = postings_map.keys().cloned().collect();
        terms.sort();
        let mut term_recs = Vec::with_capacity(terms.len());
        let mut posting_recs: Vec<(u32, FieldTf)> = Vec::new();
        for term in &terms {
            let span = intern(&mut strings, &mut interned, term)?;
            let start = u32::try_from(posting_recs.len()).map_err(|_| IndexError::TooManyDocs)?;
            let map = postings_map.get(term).expect("term");
            for (doc_id, tf) in map {
                posting_recs.push((*doc_id, tf.clone()));
            }
            let count = u32::try_from(map.len()).map_err(|_| IndexError::TooManyDocs)?;
            term_recs.push((span, start, count));
        }

        let n_phrases = u32::try_from(phrase_recs.len()).map_err(|_| IndexError::TooManyDocs)?;
        let n_terms = u32::try_from(term_recs.len()).map_err(|_| IndexError::TooManyDocs)?;
        let n_postings = u32::try_from(posting_recs.len()).map_err(|_| IndexError::TooManyDocs)?;

        let strings_off = HEADER_LEN;
        let strings_len = strings.len();
        let docs_off = crate::format::next_aligned(strings_off + strings_len);
        let phrases_off = crate::format::next_aligned(docs_off + doc_recs.len() * DOC_LEN);
        let terms_off = crate::format::next_aligned(phrases_off + phrase_recs.len() * PHRASE_LEN);
        let postings_off = crate::format::next_aligned(terms_off + term_recs.len() * TERM_LEN);
        let file_len = crate::format::next_aligned(postings_off + posting_recs.len() * POSTING_LEN);

        let header = Header {
            n_docs,
            n_phrases,
            n_terms,
            n_postings,
            avg_title_milli: avg_milli(title_toks_total, n_docs),
            avg_alias_milli: avg_milli(alias_toks_total, n_docs),
            avg_body_milli: avg_milli(body_toks_total, n_docs),
            strings_off: strings_off as u32,
            strings_len: strings_len as u32,
            docs_off: docs_off as u32,
            phrases_off: phrases_off as u32,
            terms_off: terms_off as u32,
            postings_off: postings_off as u32,
            file_len: file_len as u32,
        };

        let mut buf = Vec::with_capacity(file_len);
        write_header(&mut buf, &header);
        buf.extend_from_slice(&strings);
        pad_to(&mut buf, docs_off);
        for (id_span, title_span, title_toks, body_span, body_toks, alias_toks) in &doc_recs {
            put_u32(&mut buf, id_span.0);
            put_u16(&mut buf, id_span.1);
            put_u16(&mut buf, 0);
            put_u32(&mut buf, title_span.0);
            put_u16(&mut buf, title_span.1);
            put_u16(&mut buf, *title_toks);
            put_u32(&mut buf, body_span.0);
            put_u16(&mut buf, body_span.1);
            put_u16(&mut buf, *body_toks);
            put_u16(&mut buf, *alias_toks);
            put_u16(&mut buf, 0);
            put_u32(&mut buf, 0);
        }
        pad_to(&mut buf, phrases_off);
        for (span, field, doc_id) in &phrase_recs {
            put_u32(&mut buf, span.0);
            put_u16(&mut buf, span.1);
            buf.push(*field);
            buf.push(0);
            put_u32(&mut buf, *doc_id);
            put_u32(&mut buf, 0);
        }
        pad_to(&mut buf, terms_off);
        for (span, start, count) in &term_recs {
            put_u32(&mut buf, span.0);
            put_u16(&mut buf, span.1);
            put_u16(&mut buf, 0);
            put_u32(&mut buf, *start);
            put_u32(&mut buf, *count);
        }
        pad_to(&mut buf, postings_off);
        for (doc_id, tf) in &posting_recs {
            put_u32(&mut buf, *doc_id);
            put_u16(&mut buf, tf.title);
            put_u16(&mut buf, tf.alias);
            put_u16(&mut buf, tf.body);
            put_u16(&mut buf, 0);
        }
        pad8(&mut buf);
        if buf.len() != file_len {
            // Keep the declared length honest if padding differed.
            while buf.len() < file_len {
                buf.push(0);
            }
        }
        patch_file_len(&mut buf);
        Ok(buf)
    }
}

#[derive(Clone, Copy)]
enum Field {
    Title,
    Alias,
    Body,
}

fn intern(
    strings: &mut Vec<u8>,
    interned: &mut BTreeMap<String, (u32, u16)>,
    text: &str,
) -> Result<(u32, u16), IndexError> {
    if let Some(span) = interned.get(text) {
        return Ok(*span);
    }
    let off = u32::try_from(strings.len()).map_err(|_| IndexError::TooManyDocs)?;
    let len = u16::try_from(text.len()).map_err(|_| IndexError::QueryTooLong)?;
    strings.extend_from_slice(text.as_bytes());
    interned.insert(text.to_string(), (off, len));
    Ok((off, len))
}

fn normalize_owned(raw: &str) -> Result<String, IndexError> {
    let mut buf = [0u8; NORM_CAP];
    Ok(normalize_into(raw, &mut buf)?.to_string())
}

fn index_field(
    norm: &str,
    doc_id: u32,
    field: Field,
    postings: &mut BTreeMap<String, BTreeMap<u32, FieldTf>>,
) -> Result<u16, IndexError> {
    let mut count = 0u16;
    let mut local: BTreeMap<&str, u16> = BTreeMap::new();
    for_each_token(norm, |token| {
        if is_stopword(token) {
            return;
        }
        count = count.saturating_add(1);
        *local.entry(token).or_insert(0) += 1;
    });
    for (token, tf) in local {
        let entry = postings
            .entry(token.to_string())
            .or_default()
            .entry(doc_id)
            .or_default();
        match field {
            Field::Title => entry.title = entry.title.saturating_add(tf),
            Field::Alias => entry.alias = entry.alias.saturating_add(tf),
            Field::Body => entry.body = entry.body.saturating_add(tf),
        }
    }
    Ok(count)
}

fn pad_to(buf: &mut Vec<u8>, off: usize) {
    while buf.len() < off {
        buf.push(0);
    }
}
