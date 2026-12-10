use std::hash::Hash;

use serde::{Deserialize, Serialize};

use crate::{
    AlbumSummary, ArtistSummary, InsertItem, PlaylistSummary, SongSummary, TrackGroupSummary,
    TrackSummary,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchPage<T> {
    pub total_count: u64,
    pub items: Vec<T>,
}

pub trait SearchQuery {
    type FilterKey: Copy + Hash;
    type SortKey: Copy;
    type Output;

    /// Creates a new search query with no filters.
    fn empty() -> Self;

    /// Creates a new search query with the default filter.
    fn new(query: String) -> Self;

    #[must_use]
    fn with_filter(self, filter: Self::FilterKey, query: String) -> Self;
    #[must_use]
    fn with_sort(self, sort: Self::SortKey) -> Self;
    #[must_use]
    fn with_reverse_sort(self, reverse_sort: bool) -> Self;
    #[must_use]
    fn with_limit(self, limit: Option<u64>) -> Self;
    #[must_use]
    fn with_offset(self, offset: u64) -> Self;

    fn filters(&self) -> impl Iterator<Item = (Self::FilterKey, &str)>;
    fn sort(&self) -> Self::SortKey;
    fn reverse_sort(&self) -> bool;
    fn limit(&self) -> Option<u64>;
    fn offset(&self) -> u64;
}

macro_rules! search_query {
    (
        query: $query_name:ident,
        output: $output_ty:ty,
        filter_key: $filter_name:ident {
            $(#[$first_filter_meta:meta])*
            $first_filter:ident
            $(,
                $(#[$filter_meta:meta])*
                $filter:ident
            )* $(,)?
        },
        sort_key: $sort_name:ident {
            $(
                $(#[$sort_meta:meta])*
                $sort:ident
            ),* $(,)?
        }
        $(, extra_fields: {
            $(
                $(#[$field_meta:meta])*
                $field_vis:vis $field_name:ident : $field_ty:ty
            ),* $(,)?
        })? $(,)?
    ) => {

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum $filter_name {
    #[default]
    $(#[$first_filter_meta])*
    $first_filter,
    $(
        $(#[$filter_meta])*
        $filter,
    )*
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum $sort_name {
    #[default]
    Unspecified,
    $(
        $(#[$sort_meta])*
        $sort,
    )*
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct $query_name {
    pub filters: std::collections::HashMap<$filter_name, String>,
    pub sort: $sort_name,
    pub reverse_sort: bool,
    pub limit: Option<u64>,
    pub offset: u64,

    $(
        $(
            $(#[$field_meta])*
            $field_vis $field_name: $field_ty,
        )*
    )?
}

impl $crate::SearchQuery for $query_name {
    type FilterKey = $filter_name;
    type SortKey = $sort_name;
    type Output = $output_ty;

    fn empty() -> Self {
        Default::default()
    }

    fn new(query: String) -> Self {
        Self {
            filters: std::collections::HashMap::from(
                [($filter_name::default(), query)]
            ),
            ..Default::default()
        }
    }

    fn with_filter(mut self, filter: Self::FilterKey, query: String) -> Self {
        self.filters.insert(filter, query);
        self
    }

    fn with_sort(mut self, sort: Self::SortKey) -> Self {
        self.sort = sort;
        self
    }

    fn with_reverse_sort(mut self, reverse_sort: bool) -> Self {
        self.reverse_sort = reverse_sort;
        self
    }

    fn with_limit(mut self, limit: Option<u64>) -> Self {
        self.limit = limit;
        self
    }

    fn with_offset(mut self, offset: u64) -> Self {
        self.offset = offset;
        self
    }

    fn filters(&self) -> impl Iterator<Item = (Self::FilterKey, &str)> {
        self.filters.iter().map(|(&k, v)| (k, v.as_str()))
    }

    fn sort(&self) -> Self::SortKey {
        self.sort
    }

    fn reverse_sort(&self) -> bool {
        self.reverse_sort
    }

    fn limit(&self) -> Option<u64> {
        self.limit
    }

    fn offset(&self) -> u64 {
        self.offset
    }
}

};
}

pub(crate) use search_query;

search_query! {
    query: SongOrTrackSearchQuery,
    output: SongOrTrack,
    filter_key: SongOrTrackFilterKey {
        TitleAlbumArtist,
        Title,
        Artist,
        /// If present (including ""), filters for songs that have playable tracks.
        /// Non-empty strings filter by the associated track's provider.
        /// Tracks not linked to a song will be filtered by provider if the string is non-empty.
        Provider,
    },
    sort_key: SongOrTrackSortKey {
        Title,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SongOrTrack {
    Track(TrackSummary),
    Song(SongSummary),
}

impl From<SongOrTrack> for InsertItem {
    fn from(value: SongOrTrack) -> Self {
        match value {
            SongOrTrack::Track(track) => InsertItem::Track(track.id),
            SongOrTrack::Song(song) => InsertItem::Song(song.id),
        }
    }
}

search_query! {
    query: AlbumOrTrackGroupSearchQuery,
    output: AlbumOrTrackGroup,
    filter_key: AlbumOrTrackGroupFilterKey {
        TitleArtist,
        Title,
        Artist,
        /// If present (including ""), filters for albums that have playable tracks groups.
        /// Non-empty strings filter by the associated track's provider.
        /// Track groups not linked to an album will be filtered by provider if the string is non-empty.
        Provider,
    },
    sort_key: AlbumOrTrackGroupSortKey {
        Title,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AlbumOrTrackGroup {
    TrackGroup(TrackGroupSummary),
    Album(AlbumSummary),
}

impl From<AlbumOrTrackGroup> for InsertItem {
    fn from(value: AlbumOrTrackGroup) -> Self {
        match value {
            AlbumOrTrackGroup::TrackGroup(group) => InsertItem::TrackGroup(group.id),
            AlbumOrTrackGroup::Album(album) => InsertItem::Album(album.id),
        }
    }
}

search_query! {
    query: GeneralSearchQuery,
    output: SearchResult,
    filter_key: GeneralFilterKey {
        /// Equivalent to the most general filter key for the filtered entity type
        Any,
        /// Matches track/album/etc title or artist name
        TitleOrName,
        /// Matches track/album/etc artists or artist name
        Artist,
        Genre,
        /// If present (including ""), filters for entities that have playable tracks/groups.
        /// Non-empty strings filter by the associated track/group's provider.
        Provider,
    },
    sort_key: GeneralSortKey {
        Title,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SearchResult {
    Track(TrackSummary),
    Song(SongSummary),
    TrackGroup(TrackGroupSummary),
    Album(AlbumSummary),
    Artist(ArtistSummary),
    Playlist(PlaylistSummary),
}

search_query! {
    query: InsertItemSearchQuery,
    output: InsertItemSummary,
    filter_key: InsertItemFilterKey {
        /// Equivalent to the most general filter key for the filtered entity type
        Any,
        Title,
        Artist,
        Genre,
        /// If present (including ""), filters for entities that have playable tracks/groups.
        /// Non-empty strings filter by the associated track/group's provider.
        Provider,
    },
    sort_key: InsertItemSortKey {
        Title,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InsertItemSummary {
    Track(TrackSummary),
    Song(SongSummary),
    TrackGroup(TrackGroupSummary),
    Album(AlbumSummary),
    Playlist(PlaylistSummary),
}

impl From<InsertItemSummary> for InsertItem {
    fn from(value: InsertItemSummary) -> Self {
        match value {
            InsertItemSummary::Track(track) => InsertItem::Track(track.id),
            InsertItemSummary::Song(song) => InsertItem::Song(song.id),
            InsertItemSummary::TrackGroup(group) => InsertItem::TrackGroup(group.id),
            InsertItemSummary::Album(album) => InsertItem::Album(album.id),
            InsertItemSummary::Playlist(playlist) => InsertItem::Playlist(playlist.id),
        }
    }
}
