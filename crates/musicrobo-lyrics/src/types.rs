use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricsSource {
    LrcMux,
    LrcLib,
    LocalCache,
    ForcedAligned,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncedWord {
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncedLine {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    pub words: Vec<SyncedWord>,
    /// True if word timings came from ELRC/TTML/aligner rather than proportional line split.
    pub has_word_timings: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsTrack {
    pub cache_key: String,
    pub source: LyricsSource,
    pub is_synced: bool,
    pub lines: Vec<SyncedLine>,
    pub plain_text: Option<String>,
}
