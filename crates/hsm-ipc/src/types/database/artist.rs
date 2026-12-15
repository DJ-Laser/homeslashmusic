use std::fmt::Display;

use serde::{Deserialize, Serialize};

use crate::{
    AlbumSummary, EntitySource, MusicBrainzId, ProviderFilter, SongSummary, StringFilter,
    TrackGroupSummary, TrackSummary, search_query,
};

/// The databse identifier for an `Artist`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistId(pub u64);

impl Display for ArtistId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistSummary {
    pub id: ArtistId,
    pub mbid: Option<MusicBrainzId>,
    pub sources: Vec<EntitySource>,

    pub name: String,
    pub sort_name: Option<String>,
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistDetails {
    pub id: ArtistId,
    pub mbid: Option<MusicBrainzId>,
    pub sources: Vec<EntitySource>,

    pub name: String,
    pub sort_name: Option<String>,
    pub genres: Vec<String>,

    /// Tracks credited to this artist.
    pub tracks: Vec<TrackSummary>,
    /// Track groups credited to this artist.
    pub track_groups: Vec<TrackGroupSummary>,
    /// Songs credited to this artist.
    pub songs: Vec<SongSummary>,
    /// Albums credited to this artist.
    pub albums: Vec<AlbumSummary>,
}

search_query! {
    query: ArtistSearchQuery,
    output: ArtistSummary,
    filter_key: ArtistFilterKey {
        Name(StringFilter),
        Genre(StringFilter),
        Provider(ProviderFilter),
    },
    sort_key: ArtistSortKey {
        Name,
    },
}
