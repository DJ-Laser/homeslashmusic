use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{
    AlbumId, AlbumSummary, ArtistCredit, EntitySource, PlaylistSummary, ProviderId, TrackSummary,
};

/// The databse identifier for a `TrackGroup`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackGroupId(pub u64);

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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TrackGroupFilterKey {
    #[default]
    TitleArtist,
    Title,
    Artist,
    Album,
    Provider,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TrackGroupSorting {
    #[default]
    Unspecified,
    Title,
    Provider,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackGroupSearchQuery {
    pub filters: HashMap<TrackGroupFilterKey, String>,
    pub sort: TrackGroupSorting,
}
