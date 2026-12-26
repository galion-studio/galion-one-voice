// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Structured facts from one matched knowledge card.
//!
//! The composer reads these fields. It does not load a card file, open a
//! knowledge directory, or invent a field the caller left empty.

/// One matched card, already chosen by retrieval. Empty strings and an
/// empty fact list are allowed: the composer then speaks [`crate::UNKNOWN_REPLY`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchedCard {
    pub title: String,
    pub summary: String,
    pub facts: Vec<String>,
    pub source_domain: String,
}

impl MatchedCard {
    /// Build a card from borrowed fields. Facts keep caller order.
    pub fn new(
        title: impl Into<String>,
        summary: impl Into<String>,
        facts: impl IntoIterator<Item = impl Into<String>>,
        source_domain: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            summary: summary.into(),
            facts: facts.into_iter().map(Into::into).collect(),
            source_domain: source_domain.into(),
        }
    }
}
