use std::{collections::HashMap, fmt::Display, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{ArtistCredit, MusicBrainzId, PlaylistSummary, TrackSummary, search_query};

/// The databse identifier for a `Song`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SongId(pub u64);

impl Display for SongId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum SongRelationship {
    Remix,
    Mashup,
    DjMix,
    Compilation,
}

impl Display for SongRelationship {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SongRelationship::Remix => f.write_str("Remix"),
            SongRelationship::Mashup => f.write_str("Mashup"),
            SongRelationship::DjMix => f.write_str("DJ-Mix"),
            SongRelationship::Compilation => f.write_str("Compilation"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SongSummary {
    pub id: SongId,
    pub mbid: MusicBrainzId,

    pub title: String,
    pub length: Option<Duration>,
    pub date: Option<String>,
    pub artists: Option<ArtistCredit>,
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SongDetails {
    pub id: SongId,
    pub mbid: MusicBrainzId,

    pub title: String,
    pub length: Option<Duration>,
    pub date: Option<String>,
    pub artists: Option<ArtistCredit>,
    pub genres: Vec<String>,

    /// Playable tracks with audio for this song across providers.
    pub tracks: Vec<TrackSummary>,
    /// Outgoing relationships (e.g., remixes/samples/compiles).
    pub relationships: HashMap<SongRelationship, Vec<SongSummary>>,
    /// Incoming relationships (songs that remix/compile this song).
    pub related_to: HashMap<SongRelationship, Vec<SongSummary>>,
    pub in_playlists: Vec<PlaylistSummary>,
}

search_query! {
    query: SongSearchQuery,
    output: SongSummary,
    filter_key: SongFilterKey {
        TitleArtist,
        Title,
        Artist,
        Genre,
        /// If present (including ""), filters for songs that have playable tracks.
        /// Non-empty strings filter by the associated track's provider.
        Provider,
    },
    sort_key: SongSortKey {
        Title,
        Date,
    },
}
