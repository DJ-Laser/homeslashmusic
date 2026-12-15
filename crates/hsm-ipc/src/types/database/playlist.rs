use std::fmt::Display;

use serde::{Deserialize, Serialize};

use crate::{
    AlbumSummary, EntitySource, ProviderFilter, ProviderId, SongSummary, StringFilter, TrackGroupSummary, TrackSummary, search_query,
};

/// The databse identifier for a `Playlist`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistId(pub u64);

impl Display for PlaylistId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PlaylistEntry {
    Track(TrackSummary),
    TrackGroup(TrackGroupSummary),
    Song(SongSummary),
    Album(AlbumSummary),
    Playlist(PlaylistSummary),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistSummary {
    pub id: PlaylistId,
    pub provider: ProviderId,
    pub source: EntitySource,

    pub title: String,
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistDetails {
    pub id: PlaylistId,
    pub provider: ProviderId,
    pub source: EntitySource,

    pub title: String,
    pub genres: Vec<String>,

    pub entries: Vec<PlaylistEntry>,
    pub in_playlists: Vec<PlaylistSummary>,
}

search_query! {
    query: PlaylistSearchQuery,
    output: PlaylistSummary,
    filter_key: PlaylistFilterKey {
        Title(StringFilter),
        Genre(StringFilter),
        Provider(ProviderFilter),
    },
    sort_key: PlaylistSortKey {
        Title,
        Provider,
    },
}
