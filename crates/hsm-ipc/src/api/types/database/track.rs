use std::{collections::HashMap, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{
    ArtistCredit, PlaylistSummary, ProviderId, SongId, SongSummary, TrackGroupId, TrackGroupSummary,
};

/// The databse identifier for a `Track`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum TrackSource {
    LocalFile(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackSummary {
    pub id: TrackId,
    pub provider: ProviderId,
    pub source: TrackSource,

    pub title: String,
    pub length: Duration,
    pub artists: Option<ArtistCredit>,

    pub song: Option<(SongId, String)>,
    pub track_number: Option<u32>,
    pub track_group: Option<(TrackGroupId, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackDetails {
    pub id: TrackId,
    pub provider: ProviderId,
    pub source: TrackSource,

    pub title: String,
    pub length: Duration,
    pub artists: Option<ArtistCredit>,

    pub song: Option<SongSummary>,
    pub track_number: Option<u32>,
    pub track_group: Option<TrackGroupSummary>,
    pub in_playlists: Vec<PlaylistSummary>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TrackFilterKey {
    #[default]
    TitleGroupArtist,
    Title,
    TrackGroup,
    Artist,
    /// If present (including ""), filters for tracks that have an associated song.
    /// Non-empty strings filter by the associated song's title.
    Song,
    Provider,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]

pub enum TrackSorting {
    #[default]
    Unspecified,
    Title,
    Provider,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackSearchQuery {
    pub filters: HashMap<TrackFilterKey, String>,
    pub sort: TrackSorting,
}
