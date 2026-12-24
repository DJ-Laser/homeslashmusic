use std::{collections::HashMap, fmt::Display, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{
    AlbumId, ArtistCredit, MusicBrainzId, PlaylistId, ProviderFilter, ReleaseId, SearchSingleMode,
    StringFilter, TrackId, search_query,
};

/// The databse identifier for a `Song`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    pub mbid: Option<MusicBrainzId>,

    pub title: String,
    pub length: Option<Duration>,
    pub first_release_date: Option<String>,
    pub artists: Option<ArtistCredit>,
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SongDetails {
    pub id: SongId,
    pub mbid: Option<MusicBrainzId>,

    pub title: String,
    pub length: Option<Duration>,
    pub first_release_date: Option<String>,
    pub artists: Option<ArtistCredit>,
    pub genres: Vec<String>,

    pub tracks: Vec<TrackId>,
    pub in_releases: Vec<ReleaseId>,
    pub in_albums: Vec<AlbumId>,
    pub relationships: HashMap<SongRelationship, Vec<SongId>>,
    pub related_to: HashMap<SongRelationship, Vec<SongId>>,
    pub in_playlists: Vec<PlaylistId>,
}

search_query! {
    query: SongSearchQuery,
    output: SongSummary,
    filter_key: SongFilterKey {
        TitleArtist(StringFilter),
        Title(StringFilter),
        Release(StringFilter),
        Album(StringFilter),
        Artist(StringFilter),
        Genre(StringFilter),
        Provider(ProviderFilter),
    },
    sort_key: SongSortKey {
        Title,
        FirstReleaseDate,
    },
    extra_fields: {
        single_mode: SearchSingleMode,
    }
}
