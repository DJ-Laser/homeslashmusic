use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{
    AlbumSummary, EntitySource, MusicBrainzId, SongSummary, TrackGroupSummary, TrackSummary,
};

/// The databse identifier for an `Artist`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistId(pub u64);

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

    /// Tracks credited to this artist
    pub tracks: Vec<TrackSummary>,
    /// Track groups credited to this artist
    pub track_groups: Vec<TrackGroupSummary>,
    /// Songs credited to this artist
    pub songs: Vec<SongSummary>,
    /// Albums credited to this artist
    pub albums: Vec<AlbumSummary>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArtistFilterKey {
    #[default]
    Name,
    Genre,
    /// If present (including ""), filters for artists that have playable tracks/groups.
    /// Non-empty strings filter by the associated track/group's provider.
    Provider,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArtistSorting {
    #[default]
    Unspecified,
    Name,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArtistSearchQuery {
    pub filters: HashMap<ArtistFilterKey, String>,
    pub sort: ArtistSorting,
}
