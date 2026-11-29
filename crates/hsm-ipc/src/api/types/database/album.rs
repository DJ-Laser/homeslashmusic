use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{ArtistCredit, MusicBrainzId, PlaylistSummary, TrackGroupDetails};

/// The databse identifier for an `Album`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumId(pub u64);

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

    /// Track groups with audio for this album across providers
    pub track_groups: Vec<TrackGroupDetails>,
    pub in_playlists: Vec<PlaylistSummary>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlbumFilterKey {
    #[default]
    TitleArtist,
    Title,
    Artist,
    Genre,
    /// If present (including ""), filters for songs that have playable tracks.
    /// Non-empty strings filter by the associated track's provider.
    Provider,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlbumSorting {
    #[default]
    Unspecified,
    Title,
    Date,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AlbumSearchQuery {
    pub filters: HashMap<AlbumFilterKey, String>,
    pub sort: AlbumSorting,
}
