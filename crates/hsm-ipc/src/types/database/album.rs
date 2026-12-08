use std::fmt::Display;

use serde::{Deserialize, Serialize};

use crate::{ArtistCredit, MusicBrainzId, PlaylistSummary, TrackGroupSummary, search_query};

/// The databse identifier for an `Album`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumId(pub u64);

impl Display for AlbumId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlbumSummary {
    pub id: AlbumId,
    pub mbid: MusicBrainzId,

    pub title: String,
    pub date: Option<String>,
    pub genres: Vec<String>,
    pub artists: Option<ArtistCredit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlbumDetails {
    pub id: AlbumId,
    pub mbid: MusicBrainzId,

    pub title: String,
    pub date: Option<String>,
    pub genres: Vec<String>,
    pub artists: Option<ArtistCredit>,

    /// Track groups with audio for this album across providers.
    pub track_groups: Vec<TrackGroupSummary>,
    pub in_playlists: Vec<PlaylistSummary>,
}

search_query! {
    query: AlbumSearchQuery,
    output: AlbumSummary,
    filter_key: AlbumFilterKey {
        TitleArtist,
        Title,
        Artist,
        Genre,
        /// If present (including ""), filters for songs that have playable tracks.
        /// Non-empty strings filter by the associated track's provider.
        Provider,
    },
    sort_key: AlbumSortKey {
        Title,
        Date,
    },
}
