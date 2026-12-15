use std::{fmt::Display, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{
    ArtistCredit, EntitySource, PlaylistSummary, ProviderFilter, ProviderId, SongId, SongSummary,
    StringFilter, TrackGroupId, TrackGroupSummary, search_query,
};

/// The databse identifier for a `Track`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackId(pub u64);

impl Display for TrackId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackSummary {
    pub id: TrackId,
    pub provider: ProviderId,
    pub source: EntitySource,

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
    pub source: EntitySource,

    pub title: String,
    pub length: Duration,
    pub artists: Option<ArtistCredit>,

    pub song: Option<SongSummary>,
    pub track_number: Option<u32>,
    pub track_group: Option<TrackGroupSummary>,
    pub in_playlists: Vec<PlaylistSummary>,
}

search_query! {
    query: TrackSearchQuery,
    output: TrackSummary,
    filter_key: TrackFilterKey {
        TitleGroupArtist(StringFilter),
        Title(StringFilter),
        TrackGroup(StringFilter),
        Artist(StringFilter),
        Song(StringFilter),
        Provider(ProviderFilter),
    },
    sort_key: TrackSortKey {
        Title,
        Provider,
    },
    extra_fields: {
        deduplicate_by_song: bool,
        treat_singles_as_no_group: bool,
    }
}
