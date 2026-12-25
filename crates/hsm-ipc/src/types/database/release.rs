use std::fmt::Display;

use serde::{Deserialize, Serialize};

use crate::{
    AlbumId, ArtistCredit, IdAndName, PlaylistId, ProviderFilter, SearchReleaseMode,
    SearchSingleMode, SongId, StringFilter, TrackGroupId, search_query,
};

/// The databse identifier for a `Release`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReleaseId(pub u64);

impl Display for ReleaseId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseSummary {
    pub id: ReleaseId,

    pub title: String,
    pub release_date: Option<String>,
    pub artists: Option<ArtistCredit>,
    pub album: IdAndName<AlbumId>,

    /// Cannonical track count for this release.
    /// May or may not match the number of tracks in the preferred track group.
    pub track_count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseDetails {
    pub id: ReleaseId,

    pub title: String,
    pub release_date: Option<String>,
    pub artists: Option<ArtistCredit>,
    pub album: IdAndName<AlbumId>,

    /// Cannonical track count for this release.
    /// May or may not match the number of tracks in the preferred track group.
    pub track_count: Option<u32>,
    /// Track groups for this release in preference order.
    pub track_groups: Vec<TrackGroupId>,

    /// Songs on this release in disc/track order.
    pub songs: Vec<IdAndName<SongId>>,
    pub in_playlists: Vec<PlaylistId>,
}

search_query! {
    query: ReleaseSearchQuery,
    output: ReleaseSummary,
    filter_key: ReleaseFilterKey {
        TitleArtist(StringFilter),
        Title(StringFilter),
        Artist(StringFilter),
        Album(StringFilter),
        Genre(StringFilter),
        Provider(ProviderFilter),
    },
    sort_key: ReleaseSortKey {
        Title,
        ReleaseDate,
    },
    extra_fields: {
        single_mode: SearchSingleMode,
        release_mode: SearchReleaseMode,
    }
}
