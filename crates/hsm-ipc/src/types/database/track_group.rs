use std::fmt::Display;

use serde::{Deserialize, Serialize};

use crate::{
    AlbumId, AlbumSummary, ArtistCredit, EntitySource, PlaylistSummary, ProviderId, TrackSummary,
    search_query,
};

/// The databse identifier for a `TrackGroup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackGroupId(pub u64);

impl Display for TrackGroupId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackGroupSummary {
    pub id: TrackGroupId,
    pub provider: ProviderId,
    pub source: EntitySource,

    pub title: String,
    pub track_count: Option<u32>,
    pub artists: Option<ArtistCredit>,

    pub album: Option<(AlbumId, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackGroupDetails {
    pub id: TrackGroupId,
    pub provider: ProviderId,
    pub source: EntitySource,

    pub title: String,
    pub track_count: Option<u32>,
    pub artists: Option<ArtistCredit>,

    pub album: Option<AlbumSummary>,
    pub tracks: Vec<TrackSummary>,
    pub in_playlists: Vec<PlaylistSummary>,
}

search_query! {
    query: TrackGroupSearchQuery,
    output: TrackGroupSummary,
    filter_key: TrackGroupFilterKey {
        TitleArtist,
        Title,
        Artist,
        Album,
        Provider,
    },
    sort_key: TrackGroupSortKey {
        Title,
        Provider,
    },
}
