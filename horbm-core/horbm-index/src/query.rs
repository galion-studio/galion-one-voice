// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Byte-slice query path. After [`QueryScratch::for_index`], a query does
//! not allocate.

use crate::format::{
    avg_len, doc_body_str, doc_id_str, doc_title_str, parse_header, phrase_text, read_doc,
    read_phrase, read_posting, read_term, term_text, Header, B_ALIAS, B_BODY, B_TITLE, K1, W_ALIAS,
    W_BODY, W_TITLE,
};
use crate::normalize::{for_each_token, is_stopword, normalize_into, NORM_CAP};
use crate::IndexError;

/// Score given to a unique exact title or alias match.
pub const EXACT_SCORE: f32 = 1000.0;
/// Score given to a unique prefix title or alias match.
pub const PREFIX_SCORE: f32 = 500.0;
/// Shortest query that may take the unique-prefix path.
pub const MIN_PREFIX_BYTES: usize = 3;
/// Most query tokens scored on the BM25F path.
pub const MAX_QUERY_TOKENS: usize = 32;
/// Spoken when the caller decides the hit is not unambiguous.
pub const UNKNOWN_REPLY: &str = "I don't know.";

/// How the top hit was chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchKind {
    Miss,
    Exact,
    Prefix,
    Lexical,
}

/// One scored document. Strings borrow the index bytes.
#[derive(Clone, Copy, Debug)]
pub struct Hit<'a> {
    pub doc_id: u32,
    pub id: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub score: f32,
    pub kind: MatchKind,
}

/// Top-K outcome. `margin` is `score1 - score2`. `margin_ratio` is
/// `score1 / score2` when a second score is present.
#[derive(Clone, Copy, Debug)]
pub struct QueryOutcome {
    pub hits: usize,
    pub score1: f32,
    pub score2: f32,
    pub margin: f32,
    pub margin_ratio: f32,
    pub kind: MatchKind,
}

impl QueryOutcome {
    pub fn miss() -> Self {
        Self {
            hits: 0,
            score1: 0.0,
            score2: 0.0,
            margin: 0.0,
            margin_ratio: 0.0,
            kind: MatchKind::Miss,
        }
    }

    /// Unique exact and unique prefix hits are unambiguous. A lexical hit
    /// is unambiguous when it is alone or its margin is at least `min_margin`.
    pub fn unambiguous(&self, min_margin: f32) -> bool {
        if self.hits == 0 {
            return false;
        }
        if matches!(self.kind, MatchKind::Exact | MatchKind::Prefix) && self.hits == 1 {
            return true;
        }
        self.hits == 1 || self.margin >= min_margin
    }
}

/// What the caller should speak.
#[derive(Clone, Copy, Debug)]
pub enum Decision<'a> {
    Hit(Hit<'a>),
    Unknown,
}

impl<'a> Decision<'a> {
    pub fn reply_or_unknown(self) -> &'a str {
        match self {
            Decision::Hit(hit) => hit.body,
            Decision::Unknown => UNKNOWN_REPLY,
        }
    }
}

/// Pick the top hit when [`QueryOutcome::unambiguous`] holds.
pub fn decide<'a>(outcome: &QueryOutcome, hits: &[Hit<'a>], min_margin: f32) -> Decision<'a> {
    if outcome.unambiguous(min_margin) {
        if let Some(hit) = hits.first().copied() {
            return Decision::Hit(hit);
        }
    }
    Decision::Unknown
}

/// Opened HIX1 buffer. The bytes stay borrowed.
#[derive(Clone, Copy, Debug)]
pub struct IndexView<'a> {
    bytes: &'a [u8],
    header: Header,
}

impl<'a> IndexView<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, IndexError> {
        let header = parse_header(bytes)?;
        let view = Self { bytes, header };
        view.validate()?;
        Ok(view)
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    pub fn doc_count(&self) -> usize {
        self.header.n_docs as usize
    }

    pub fn doc(&self, doc_id: u32) -> Result<Hit<'a>, IndexError> {
        let rec = read_doc(self.bytes, &self.header, doc_id)?;
        Ok(Hit {
            doc_id,
            id: doc_id_str(self.bytes, &self.header, rec)?,
            title: doc_title_str(self.bytes, &self.header, rec)?,
            body: doc_body_str(self.bytes, &self.header, rec)?,
            score: 0.0,
            kind: MatchKind::Miss,
        })
    }

    fn validate(&self) -> Result<(), IndexError> {
        let mut prev_phrase: Option<&str> = None;
        for i in 0..self.header.n_phrases {
            let rec = read_phrase(self.bytes, &self.header, i)?;
            if rec.doc_id >= self.header.n_docs {
                return Err(IndexError::BadLayout);
            }
            if rec.field != crate::format::FIELD_TITLE && rec.field != crate::format::FIELD_ALIAS {
                return Err(IndexError::BadLayout);
            }
            let text = phrase_text(self.bytes, &self.header, rec)?;
            if let Some(prev) = prev_phrase {
                if text < prev {
                    return Err(IndexError::BadLayout);
                }
            }
            prev_phrase = Some(text);
        }
        let mut prev_term: Option<&str> = None;
        for i in 0..self.header.n_terms {
            let rec = read_term(self.bytes, &self.header, i)?;
            let text = term_text(self.bytes, &self.header, rec)?;
            if let Some(prev) = prev_term {
                if text <= prev {
                    return Err(IndexError::BadLayout);
                }
            }
            prev_term = Some(text);
            let end = rec
                .post_start
                .checked_add(rec.post_count)
                .ok_or(IndexError::BadLayout)?;
            if end > self.header.n_postings {
                return Err(IndexError::BadLayout);
            }
            for p in rec.post_start..end {
                let posting = read_posting(self.bytes, &self.header, p)?;
                if posting.doc_id >= self.header.n_docs {
                    return Err(IndexError::BadLayout);
                }
            }
        }
        for i in 0..self.header.n_docs {
            let rec = read_doc(self.bytes, &self.header, i)?;
            let _ = doc_id_str(self.bytes, &self.header, rec)?;
            let _ = doc_title_str(self.bytes, &self.header, rec)?;
            let _ = doc_body_str(self.bytes, &self.header, rec)?;
        }
        Ok(())
    }
}

/// Score arrays sized once for one opened index.
#[derive(Clone, Debug)]
pub struct QueryScratch {
    scores: Vec<f32>,
    stamp: Vec<u32>,
    gen: u32,
}

impl QueryScratch {
    pub fn for_index(view: &IndexView<'_>) -> Self {
        let n = view.doc_count();
        Self {
            scores: vec![0.0; n],
            stamp: vec![0; n],
            gen: 1,
        }
    }

    pub fn doc_capacity(&self) -> usize {
        self.scores.len()
    }
}

/// Query `raw` against `view`. Writes at most `out.len()` hits, highest
/// score first. Does not allocate when `scratch` already fits the index.
pub fn query<'a>(
    view: &IndexView<'a>,
    raw: &str,
    scratch: &mut QueryScratch,
    out: &mut [Hit<'a>],
) -> Result<QueryOutcome, IndexError> {
    if scratch.scores.len() < view.doc_count() {
        return Err(IndexError::ScratchTooSmall);
    }
    if out.is_empty() {
        return Ok(QueryOutcome::miss());
    }
    let mut norm_buf = [0u8; NORM_CAP];
    let norm = normalize_into(raw, &mut norm_buf)?;
    if norm.is_empty() {
        return Ok(QueryOutcome::miss());
    }

    if let Some(outcome) = exact_hits(view, norm, out)? {
        return Ok(outcome);
    }
    if norm.len() >= MIN_PREFIX_BYTES {
        if let Some(outcome) = unique_prefix(view, norm, out)? {
            return Ok(outcome);
        }
    }
    lexical(view, norm, scratch, out)
}

fn exact_hits<'a>(
    view: &IndexView<'a>,
    norm: &str,
    out: &mut [Hit<'a>],
) -> Result<Option<QueryOutcome>, IndexError> {
    let start = lower_bound_phrase(view, norm)?;
    let mut n = 0usize;
    let mut i = start;
    while i < view.header.n_phrases {
        let rec = read_phrase(view.bytes, &view.header, i)?;
        let text = phrase_text(view.bytes, &view.header, rec)?;
        if text != norm {
            break;
        }
        if !already_have(out, n, rec.doc_id) && n < out.len() {
            out[n] = scored_hit(view, rec.doc_id, EXACT_SCORE, MatchKind::Exact)?;
            n += 1;
        }
        i += 1;
    }
    if n == 0 {
        return Ok(None);
    }
    sort_hits(&mut out[..n]);
    Ok(Some(finish(out, n, MatchKind::Exact)))
}

fn unique_prefix<'a>(
    view: &IndexView<'a>,
    norm: &str,
    out: &mut [Hit<'a>],
) -> Result<Option<QueryOutcome>, IndexError> {
    let start = lower_bound_phrase(view, norm)?;
    let mut found: Option<u32> = None;
    let mut i = start;
    while i < view.header.n_phrases {
        let rec = read_phrase(view.bytes, &view.header, i)?;
        let text = phrase_text(view.bytes, &view.header, rec)?;
        if !text.starts_with(norm) {
            break;
        }
        match found {
            None => found = Some(rec.doc_id),
            Some(id) if id == rec.doc_id => {}
            Some(_) => return Ok(None),
        }
        i += 1;
    }
    let Some(doc_id) = found else {
        return Ok(None);
    };
    out[0] = scored_hit(view, doc_id, PREFIX_SCORE, MatchKind::Prefix)?;
    Ok(Some(finish(out, 1, MatchKind::Prefix)))
}

fn lexical<'a>(
    view: &IndexView<'a>,
    norm: &str,
    scratch: &mut QueryScratch,
    out: &mut [Hit<'a>],
) -> Result<QueryOutcome, IndexError> {
    let mut tokens = [""; MAX_QUERY_TOKENS];
    let mut n_tok = 0usize;
    for_each_token(norm, |token| {
        if is_stopword(token) || n_tok >= MAX_QUERY_TOKENS {
            return;
        }
        if tokens[..n_tok].contains(&token) {
            return;
        }
        tokens[n_tok] = token;
        n_tok += 1;
    });
    if n_tok == 0 {
        return Ok(QueryOutcome::miss());
    }

    bump_gen(scratch);
    let n_docs = view.header.n_docs;
    let avg_title = avg_len(view.header.avg_title_milli);
    let avg_alias = avg_len(view.header.avg_alias_milli);
    let avg_body = avg_len(view.header.avg_body_milli);

    for token in tokens.iter().take(n_tok) {
        let Some(term_i) = find_term(view, token)? else {
            continue;
        };
        let term = read_term(view.bytes, &view.header, term_i)?;
        let df = term.post_count;
        if df == 0 {
            continue;
        }
        let idf = idf(n_docs, df);
        let end = term.post_start + term.post_count;
        for p in term.post_start..end {
            let posting = read_posting(view.bytes, &view.header, p)?;
            let rec = read_doc(view.bytes, &view.header, posting.doc_id)?;
            let weighted = field_tf(
                posting.title_tf,
                rec.title_toks,
                avg_title,
                B_TITLE,
                W_TITLE,
            ) + field_tf(
                posting.alias_tf,
                rec.alias_toks,
                avg_alias,
                B_ALIAS,
                W_ALIAS,
            ) + field_tf(posting.body_tf, rec.body_toks, avg_body, B_BODY, W_BODY);
            if weighted <= 0.0 {
                continue;
            }
            let add = idf * (weighted * (K1 + 1.0)) / (K1 + weighted);
            let idx = posting.doc_id as usize;
            if scratch.stamp[idx] != scratch.gen {
                scratch.stamp[idx] = scratch.gen;
                scratch.scores[idx] = 0.0;
            }
            scratch.scores[idx] += add;
        }
    }

    let mut n = 0usize;
    for doc_id in 0..n_docs {
        let idx = doc_id as usize;
        if scratch.stamp[idx] != scratch.gen {
            continue;
        }
        let score = scratch.scores[idx];
        if score <= 0.0 {
            continue;
        }
        insert_topk(view, out, &mut n, doc_id, score)?;
    }
    if n == 0 {
        return Ok(QueryOutcome::miss());
    }
    Ok(finish(out, n, MatchKind::Lexical))
}

fn insert_topk<'a>(
    view: &IndexView<'a>,
    out: &mut [Hit<'a>],
    n: &mut usize,
    doc_id: u32,
    score: f32,
) -> Result<(), IndexError> {
    let hit = scored_hit(view, doc_id, score, MatchKind::Lexical)?;
    if *n < out.len() {
        out[*n] = hit;
        *n += 1;
        sort_hits(&mut out[..*n]);
        return Ok(());
    }
    let last = *n - 1;
    if score > out[last].score || (score == out[last].score && hit.id < out[last].id) {
        out[last] = hit;
        sort_hits(&mut out[..*n]);
    }
    Ok(())
}

fn sort_hits(hits: &mut [Hit<'_>]) {
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(b.id))
    });
}

fn finish(out: &[Hit<'_>], n: usize, kind: MatchKind) -> QueryOutcome {
    let score1 = out[0].score;
    let score2 = if n > 1 { out[1].score } else { 0.0 };
    let margin = if n > 1 { score1 - score2 } else { score1 };
    let margin_ratio = if n > 1 && score2 > 0.0 {
        score1 / score2
    } else if score1 > 0.0 {
        f32::INFINITY
    } else {
        0.0
    };
    QueryOutcome {
        hits: n,
        score1,
        score2,
        margin,
        margin_ratio,
        kind,
    }
}

fn scored_hit<'a>(
    view: &IndexView<'a>,
    doc_id: u32,
    score: f32,
    kind: MatchKind,
) -> Result<Hit<'a>, IndexError> {
    let mut hit = view.doc(doc_id)?;
    hit.score = score;
    hit.kind = kind;
    Ok(hit)
}

fn already_have(out: &[Hit<'_>], n: usize, doc_id: u32) -> bool {
    out[..n].iter().any(|hit| hit.doc_id == doc_id)
}

fn lower_bound_phrase(view: &IndexView<'_>, key: &str) -> Result<u32, IndexError> {
    let mut lo = 0u32;
    let mut hi = view.header.n_phrases;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let rec = read_phrase(view.bytes, &view.header, mid)?;
        let text = phrase_text(view.bytes, &view.header, rec)?;
        if text < key {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Ok(lo)
}

fn find_term(view: &IndexView<'_>, key: &str) -> Result<Option<u32>, IndexError> {
    let mut lo = 0u32;
    let mut hi = view.header.n_terms;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let rec = read_term(view.bytes, &view.header, mid)?;
        let text = term_text(view.bytes, &view.header, rec)?;
        match text.cmp(key) {
            core::cmp::Ordering::Less => lo = mid + 1,
            core::cmp::Ordering::Greater => hi = mid,
            core::cmp::Ordering::Equal => return Ok(Some(mid)),
        }
    }
    Ok(None)
}

fn bump_gen(scratch: &mut QueryScratch) {
    scratch.gen = scratch.gen.wrapping_add(1);
    if scratch.gen == 0 {
        scratch.stamp.fill(0);
        scratch.gen = 1;
    }
}

fn idf(n_docs: u32, df: u32) -> f32 {
    let n = n_docs as f32;
    let d = df as f32;
    (1.0 + (n - d + 0.5) / (d + 0.5)).ln()
}

fn field_tf(tf: u16, field_len: u16, avg: f32, b: f32, weight: f32) -> f32 {
    if tf == 0 {
        return 0.0;
    }
    let len = if field_len == 0 {
        1.0
    } else {
        field_len as f32
    };
    let avg = if avg <= 0.0 { 1.0 } else { avg };
    let denom = 1.0 - b + b * (len / avg);
    weight * (tf as f32) / denom
}
