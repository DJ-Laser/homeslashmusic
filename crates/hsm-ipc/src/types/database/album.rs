use std::fmt::Display;

use serde::{Deserialize, Serialize};

use crate::{
    ArtistCredit, IdAndName, MusicBrainzId, PlaylistId, ProviderFilter, ReleaseId,
    SearchSingleMode, StringFilter, search_query,
};

/// The databse identifier for an `Album`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AlbumId(pub u64);

impl Display for AlbumId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlbumSummary {
    pub id: AlbumId,
    pub mbid: Option<MusicBrainzId>,

    pub title: String,
    pub first_release_date: Option<String>,
    pub genres: Vec<String>,
    pub artists: Option<ArtistCredit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlbumDetails {
    pub id: AlbumId,
    pub mbid: Option<MusicBrainzId>,

    pub title: String,
    pub first_release_date: Option<String>,
    pub genres: Vec<String>,
    pub artists: Option<ArtistCredit>,

    /// Relases for this album, sorted by preference.
    pub releases: Vec<IdAndName<ReleaseId>>,
    pub in_playlists: Vec<PlaylistId>,
}

search_query! {
    query: AlbumSearchQuery,
    output: AlbumSummary,
    filter_key: AlbumFilterKey {
        TitleArtist(StringFilter),
        Title(StringFilter),
        Artist(StringFilter),
        Genre(StringFilter),
        Provider(ProviderFilter),
    },
    sort_key: AlbumSortKey {
        Title,
        FirstReleaseDate,
    },
    extra_fields: {
        single_mode: SearchSingleMode,
    }
}
