//! Streaming partials. One string per 80 ms frame.
//!
//! [`ScriptedPartials`] is the test ear: the caller supplies the words and
//! the times. It does not listen to the samples and it does not invent a
//! line that was not in the script.
//!
//! [`crate::VoskPartials`] is the live ear. It feeds each frame to libvosk
//! and returns that call's partial. A missing library or model is an error
//! at open, not a made-up transcript.

/// Latest hypothesis for this frame. Empty means the ear has no words yet.
pub trait Partials {
    fn push_frame(&mut self, pcm: &[i16], t_ms: u64) -> String;

    /// End of the utterance. The default keeps the last partial.
    /// Vosk returns the line already in hand and clears the recognizer
    /// so the next take does not append.
    fn finish_utterance(&mut self) -> String {
        String::new()
    }

    /// Drop any hypothesis. The next samples are a new take.
    fn reset(&mut self) {}
}

/// Cues are `(frame_start_ms, text)`, any order. The text in force is the
/// latest cue at or before `t_ms`.
#[derive(Clone, Debug, Default)]
pub struct ScriptedPartials {
    cues: Vec<(u64, String)>,
    last: String,
}

impl ScriptedPartials {
    pub fn new(mut cues: Vec<(u64, String)>) -> Self {
        cues.sort_by_key(|(t, _)| *t);
        Self {
            cues,
            last: String::new(),
        }
    }
}

impl Partials for ScriptedPartials {
    fn push_frame(&mut self, _pcm: &[i16], t_ms: u64) -> String {
        if let Some((_, text)) = self.cues.iter().rev().find(|(t, _)| *t <= t_ms) {
            if text != &self.last {
                self.last = text.clone();
            }
        }
        self.last.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_holds_the_latest_line_and_does_not_look_ahead() {
        let mut ear = ScriptedPartials::new(vec![(160, "where is".into()), (0, "where".into())]);
        assert_eq!(ear.push_frame(&[], 0), "where");
        assert_eq!(ear.push_frame(&[], 80), "where");
        assert_eq!(ear.push_frame(&[], 160), "where is");
    }
}
