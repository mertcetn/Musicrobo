pub mod cache;
pub mod lrclib;
pub mod lrcmux;
pub mod normalize;
pub mod parser;
pub mod planner;
pub mod types;

pub use cache::{default_lyrics_cache_dir, load_cached_lyrics, save_cached_lyrics};
pub use lrclib::{
    ForcedAlignerHook, LyricsProvider, LyricsProviderPreference, fetch_lyrics_for_track,
    fetch_lyrics_for_track_with_provider,
};
pub use lrcmux::LrcMuxClient;
pub use normalize::{NormalizedTrackQuery, normalize_track_query};
pub use parser::{parse_elrc_or_lrc, parse_ttml};
pub use planner::{KineticPhraseLayout, PlannedWord, WordTier, plan_kinetic_phrase};
pub use types::{LyricsSource, LyricsTrack, SyncedLine, SyncedWord};
