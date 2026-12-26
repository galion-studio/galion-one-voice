// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Synthetic fixtures only. No cards, no dialogue, no weights.

use horbm_index::{
    decide, encode, query, Decision, Doc, IndexBuilder, IndexView, MatchKind, QueryScratch,
    UNKNOWN_REPLY,
};

fn fixture() -> Vec<u8> {
    encode(&[
        Doc {
            id: "kettle",
            title: "Kettle",
            aliases: &["the kettle", "how are you"],
            body: "The kettle is on the hob.",
        },
        Doc {
            id: "lamp",
            title: "Lamp",
            aliases: &["desk lamp"],
            body: "The lamp is on the desk.",
        },
        Doc {
            id: "kitchen-notes",
            title: "Kitchen notes",
            aliases: &[],
            body: "A kettle sits near the hob beside a spare kettle.",
        },
        Doc {
            id: "who-built",
            title: "Who built Galion",
            aliases: &["who made galion"],
            body: "Galion Labs built Galion.",
        },
        Doc {
            id: "what-is-horbm",
            title: "What is HORBM",
            aliases: &["what is horbm"],
            body: "HORBM is the heuristic open-retrieval brain.",
        },
    ])
    .expect("encode synthetic fixture")
}

fn ask<'a>(
    bytes: &'a [u8],
    text: &str,
    k: usize,
) -> (horbm_index::QueryOutcome, Vec<horbm_index::Hit<'a>>) {
    let view = IndexView::open(bytes).expect("open");
    let mut scratch = QueryScratch::for_index(&view);
    let mut hits = vec![
        horbm_index::Hit {
            doc_id: 0,
            id: "",
            title: "",
            body: "",
            score: 0.0,
            kind: MatchKind::Miss,
        };
        k
    ];
    let outcome = query(&view, text, &mut scratch, &mut hits).expect("query");
    hits.truncate(outcome.hits);
    (outcome, hits)
}

#[test]
fn exact_title_is_unambiguous() {
    let bytes = fixture();
    let (outcome, hits) = ask(&bytes, "Kettle", 4);
    assert_eq!(outcome.kind, MatchKind::Exact);
    assert_eq!(hits[0].id, "kettle");
    assert_eq!(hits[0].body, "The kettle is on the hob.");
    assert!(outcome.unambiguous(0.5));
    match decide(&outcome, &hits, 0.5) {
        Decision::Hit(hit) => assert_eq!(hit.id, "kettle"),
        Decision::Unknown => panic!("exact title should speak"),
    }
}

#[test]
fn contraction_and_punctuation_still_hit_the_alias() {
    let bytes = fixture();
    let (outcome, hits) = ask(&bytes, "How are you?", 4);
    assert_eq!(outcome.kind, MatchKind::Exact);
    assert_eq!(hits[0].id, "kettle");
}

#[test]
fn prefix_of_a_unique_title_hits() {
    let bytes = fixture();
    let (outcome, hits) = ask(&bytes, "kett", 4);
    assert_eq!(outcome.kind, MatchKind::Prefix);
    assert_eq!(hits[0].id, "kettle");
    assert!(outcome.unambiguous(0.5));
}

#[test]
fn question_words_are_kept_for_lexical_rank() {
    let bytes = fixture();
    let (who, who_hits) = ask(&bytes, "who built galion", 4);
    assert!(who.hits >= 1);
    assert_eq!(who_hits[0].id, "who-built");

    let (what, what_hits) = ask(&bytes, "what is horbm", 4);
    assert!(what.hits >= 1);
    assert_eq!(what_hits[0].id, "what-is-horbm");
}

#[test]
fn title_weight_beats_repeated_body_mentions() {
    let bytes = fixture();
    let (outcome, hits) = ask(&bytes, "where is the kettle", 4);
    assert_eq!(outcome.kind, MatchKind::Lexical);
    assert_eq!(hits[0].id, "kettle");
    assert!(hits[0].score > 0.0);
    assert_eq!(outcome.margin, outcome.score1 - outcome.score2);
    if outcome.hits > 1 {
        assert!(outcome.margin_ratio >= 1.0);
    }
}

#[test]
fn two_identical_titles_are_a_tie() {
    let bytes = encode(&[
        Doc {
            id: "red",
            title: "Kettle",
            aliases: &[],
            body: "The kettle is red.",
        },
        Doc {
            id: "blue",
            title: "Kettle",
            aliases: &[],
            body: "The kettle is blue.",
        },
    ])
    .unwrap();
    let (outcome, hits) = ask(&bytes, "kettle", 4);
    assert_eq!(outcome.kind, MatchKind::Exact);
    assert_eq!(outcome.hits, 2);
    assert_eq!(outcome.margin, 0.0);
    assert!(!outcome.unambiguous(0.1));
    match decide(&outcome, &hits, 0.1) {
        Decision::Unknown => {}
        Decision::Hit(_) => panic!("a title tie is not a guess"),
    }
}

#[test]
fn a_miss_is_unknown() {
    let bytes = fixture();
    let (outcome, hits) = ask(&bytes, "population of atlantis", 4);
    assert_eq!(outcome.kind, MatchKind::Miss);
    assert_eq!(outcome.hits, 0);
    match decide(&outcome, &hits, 0.5) {
        Decision::Unknown => assert_eq!(UNKNOWN_REPLY, "I don't know."),
        Decision::Hit(_) => panic!("unknown query must miss"),
    }
}

#[test]
fn stopword_only_query_without_a_phrase_misses() {
    let bytes = fixture();
    let (outcome, _) = ask(&bytes, "the a an", 4);
    assert_eq!(outcome.hits, 0);
}

#[test]
fn serialize_roundtrip_keeps_ids_and_scores() {
    let bytes = fixture();
    let view = IndexView::open(&bytes).unwrap();
    assert_eq!(view.doc_count(), 5);
    assert_eq!(&bytes[0..4], b"HIX1");
    let again = IndexView::open(view.bytes()).unwrap();
    assert_eq!(again.doc(0).unwrap().id, "kettle");
    let (outcome, hits) = ask(again.bytes(), "desk lamp", 2);
    assert_eq!(outcome.kind, MatchKind::Exact);
    assert_eq!(hits[0].id, "lamp");
}

#[test]
fn truncated_and_bad_magic_are_rejected() {
    let bytes = fixture();
    assert!(IndexView::open(&bytes[..8]).is_err());
    let mut bad = bytes.clone();
    bad[0] = b'X';
    assert!(IndexView::open(&bad).is_err());
}

#[test]
fn duplicate_id_is_rejected() {
    let mut builder = IndexBuilder::new();
    builder
        .add(Doc {
            id: "kettle",
            title: "Kettle",
            aliases: &[],
            body: "One.",
        })
        .unwrap();
    let err = builder
        .add(Doc {
            id: "kettle",
            title: "Other",
            aliases: &[],
            body: "Two.",
        })
        .unwrap_err();
    assert_eq!(err, horbm_index::IndexError::DuplicateId);
}

#[test]
fn scratch_can_be_reused() {
    let bytes = fixture();
    let view = IndexView::open(&bytes).unwrap();
    let mut scratch = QueryScratch::for_index(&view);
    let mut hits = [horbm_index::Hit {
        doc_id: 0,
        id: "",
        title: "",
        body: "",
        score: 0.0,
        kind: MatchKind::Miss,
    }; 4];
    let first = query(&view, "lamp", &mut scratch, &mut hits).unwrap();
    assert_eq!(hits[0].id, "lamp");
    let second = query(&view, "kettle", &mut scratch, &mut hits).unwrap();
    assert_eq!(hits[0].id, "kettle");
    assert_eq!(first.kind, MatchKind::Exact);
    assert_eq!(second.kind, MatchKind::Exact);
}

#[test]
fn whats_contraction_matches_what_is() {
    let bytes = fixture();
    let (outcome, hits) = ask(&bytes, "What's HORBM?", 4);
    assert!(outcome.hits >= 1);
    assert_eq!(hits[0].id, "what-is-horbm");
}
