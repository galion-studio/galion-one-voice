// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Synthetic turns only. No corpus text.

use horbm_dialogue::{
    rank_candidates, score_candidate, select_reply, DialogueState, Speaker, HISTORY_TURNS,
};

fn pick<'a>(input: &str, candidates: &[&'a str], state: &DialogueState) -> &'a str {
    let ranked = rank_candidates(input, candidates, state);
    let best = ranked.first().expect("at least one candidate");
    candidates[best.index]
}

#[test]
fn continuity_prefers_the_live_topic() {
    let state = DialogueState::new();
    let candidates = [
        "The tram timetable changed last night.",
        "The kettle is on the hob. Shall I pour a cup?",
        "ok",
    ];
    let chosen = pick("where did I leave the kettle", &candidates, &state);
    assert_eq!(chosen, "The kettle is on the hob. Shall I pour a cup?");
}

#[test]
fn previous_two_turns_keep_the_topic_alive() {
    let mut state = DialogueState::new();
    state.push_user("the garden gate is stuck");
    state.push_bot("I can look at the latch.");
    // Live line is short. The previous turns still name the gate.
    let candidates = [
        "The soup needs salt.",
        "The gate latch is rusted. Want me to oil it?",
        "Sure.",
    ];
    let chosen = pick("yeah", &candidates, &state);
    assert_eq!(chosen, "The gate latch is rusted. Want me to oil it?");
}

#[test]
fn repeating_the_last_bot_line_loses() {
    let mut state = DialogueState::new();
    state.push_user("is the window open");
    state.push_bot("The window is open. Should I close it?");
    let candidates = [
        "The window is open. Should I close it?",
        "It is still open. Do you want it shut?",
    ];
    let chosen = pick("and now", &candidates, &state);
    assert_eq!(chosen, "It is still open. Do you want it shut?");
    let repeat = score_candidate("and now", candidates[0], &state);
    let fresh = score_candidate("and now", candidates[1], &state);
    assert_eq!(repeat.novelty, 0);
    assert!(fresh.novelty > repeat.novelty);
    assert!(fresh.total > repeat.total);
}

#[test]
fn dead_end_one_word_loses_to_a_follow_up() {
    let state = DialogueState::new();
    let candidates = ["ok", "The map is on the desk. Which street are you on?"];
    let chosen = pick("I am looking at the map", &candidates, &state);
    assert_eq!(chosen, "The map is on the desk. Which street are you on?");
    let dead = score_candidate("I am looking at the map", "ok", &state);
    let open = score_candidate(
        "I am looking at the map",
        "The map is on the desk. Which street are you on?",
        &state,
    );
    assert!(open.pacing > dead.pacing);
}

#[test]
fn wall_of_text_loses_to_a_mid_length_reply() {
    let state = DialogueState::new();
    let wall = "The river path is long and the stones are wet and the lamps are out and the mill is closed and the bakery is shut and the bus is late and the rain is heavy and the bridge is icy and the clock is slow and the square is empty and the night is cold and the wind is sharp and the coat is thin and the walk is far.";
    let mid = "The river path is wet. Want the shorter street?";
    let candidates = [wall, mid];
    let chosen = pick("is the river path open", &candidates, &state);
    assert_eq!(chosen, mid);
    let wall_score = score_candidate("is the river path open", wall, &state);
    let mid_score = score_candidate("is the river path open", mid, &state);
    assert!(mid_score.pacing > wall_score.pacing);
}

#[test]
fn follow_up_hook_beats_a_closed_statement() {
    let state = DialogueState::new();
    let closed = "The lamp is on the shelf.";
    let hooked = "The lamp is on the shelf. Want it moved?";
    let candidates = [closed, hooked];
    let chosen = pick("where is the lamp", &candidates, &state);
    assert_eq!(chosen, hooked);
    let closed_score = score_candidate("where is the lamp", closed, &state);
    let hooked_score = score_candidate("where is the lamp", hooked, &state);
    assert!(hooked_score.pacing > closed_score.pacing);
}

#[test]
fn same_lines_pick_the_same_reply() {
    let mut a = DialogueState::new();
    let mut b = DialogueState::new();
    let candidates = [
        "The bus leaves at six. Need the stop name?",
        "I like blue paint.",
        "Hmm.",
    ];
    let first = select_reply("when does the bus leave", &candidates, &mut a).unwrap();
    let second = select_reply("when does the bus leave", &candidates, &mut b).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.text, "The bus leaves at six. Need the stop name?");
}

#[test]
fn history_keeps_only_the_last_eight_turns() {
    let mut state = DialogueState::new();
    for i in 0..6 {
        let user = format!("user line {i} about the kiln");
        let bot = format!("bot line {i} about the kiln");
        state.push_user(&user);
        state.push_bot(&bot);
    }
    assert_eq!(state.len(), HISTORY_TURNS);
    assert_eq!(state.turns()[0].text, "user line 2 about the kiln");
    assert_eq!(state.turns()[0].speaker, Speaker::User);
    assert_eq!(
        state.turns().last().unwrap().text,
        "bot line 5 about the kiln"
    );
}

#[test]
fn select_reply_records_both_sides() {
    let mut state = DialogueState::new();
    let reply = select_reply(
        "is the oven hot",
        &["The oven is hot. Need a tray?"],
        &mut state,
    )
    .unwrap();
    assert_eq!(reply.text, "The oven is hot. Need a tray?");
    assert_eq!(state.len(), 2);
    assert_eq!(state.turns()[0].speaker, Speaker::User);
    assert_eq!(state.turns()[1].speaker, Speaker::Bot);
}

#[test]
fn tie_break_is_stable() {
    let state = DialogueState::new();
    // Same topic, same length, same hook shape. Lexicographic order decides
    // after the numeric ties.
    let candidates = [
        "The kiln is warm. Ready to fire?",
        "The kiln is warm. Ready to load?",
    ];
    let ranked = rank_candidates("is the kiln warm", &candidates, &state);
    assert_eq!(ranked.len(), 2);
    assert_eq!(ranked[0].score.total, ranked[1].score.total);
    assert_eq!(ranked[0].text, "The kiln is warm. Ready to fire?");
}

#[test]
fn empty_input_still_ranks_from_history() {
    let mut state = DialogueState::new();
    state.push_user("the radio is quiet");
    state.push_bot("I can raise the volume.");
    let candidates = [
        "The soup is ready.",
        "The radio is still quiet. Want it louder?",
    ];
    let chosen = pick("", &candidates, &state);
    assert_eq!(chosen, "The radio is still quiet. Want it louder?");
}
