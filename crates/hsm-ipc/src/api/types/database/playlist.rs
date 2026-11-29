use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{AlbumSummary, ProviderId, SongSummary, TrackGroupSummary, TrackSummary};

/// The databse identifier for a `Playlist`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum PlaylistSource {
    LocalFile(String),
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
    pub source: PlaylistSource,

    pub title: String,
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistDetails {
    pub id: PlaylistId,
    pub provider: ProviderId,
    pub source: PlaylistSource,

    pub title: String,
    pub genres: Vec<String>,

    pub entries: Vec<PlaylistEntry>,
    pub in_playlists: Vec<PlaylistSummary>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlaylistFilterKey {
    #[default]
    TitleGenre,
    Title,
    Genre,
    Provider,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlaylistSorting {
    #[default]
    Unspecified,
    Title,
    Provider,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlaylistSearchQuery {
    pub filters: HashMap<PlaylistFilterKey, String>,
    pub sort: PlaylistSorting,
}
