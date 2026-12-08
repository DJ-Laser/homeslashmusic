use std::hash::Hash;

use serde::{Deserialize, Serialize};

use crate::{
    AlbumSummary, ArtistSummary, InsertItem, PlaylistSummary, SongSummary, TrackGroupSummary,
    TrackSummary,
};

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
    pub limit: Option<usize>,
    pub offset: usize,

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

    fn filters(&self) -> impl Iterator<Item = (Self::FilterKey, &str)> {
        self.filters.iter().map(|(&k, v)| (k, v.as_str()))
    }

    fn sort(&self) -> Self::SortKey {
        self.sort
    }

    fn reverse_sort(&self) -> bool {
        self.reverse_sort
    }

    fn limit(&self) -> Option<usize> {
        self.limit
    }

    fn offset(&self) -> usize {
        self.offset
    }
}

};
}

pub(crate) use search_query;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchPage<T> {
    pub total_count: usize,
    pub items: Vec<T>,
}

pub trait SearchQuery {
    type FilterKey: Copy + Hash;
    type SortKey: Copy;
    type Output;

    fn filters(&self) -> impl Iterator<Item = (Self::FilterKey, &str)>;
    fn sort(&self) -> Self::SortKey;
    fn reverse_sort(&self) -> bool;
    fn limit(&self) -> Option<usize>;
    fn offset(&self) -> usize;
}

search_query! {
    query: GeneralSearchQuery,
    output: SearchResult,
    filter_key: GeneralFilterKey {
        /// Matches title/name, artist, or album/group depending on entity type
        Any,
        Title,
        Artist,
        Genre,
        /// If present (including ""), filters for entities that have playable tracks/groups.
        /// Non-empty strings filter by the associated track/group's provider.
        Provider,
    },
    sort_key: GeneralSortKey {
        Title,
        Provider,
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

impl TryFrom<SearchResult> for InsertItem {
    type Error = SearchResult;

    fn try_from(value: SearchResult) -> Result<Self, Self::Error> {
        match value {
            SearchResult::Track(track) => Ok(InsertItem::Track(track.id)),
            SearchResult::Song(song) => Ok(InsertItem::Song(song.id)),
            SearchResult::TrackGroup(group) => Ok(InsertItem::TrackGroup(group.id)),
            SearchResult::Album(album) => Ok(InsertItem::Album(album.id)),
            SearchResult::Artist(artist) => Err(SearchResult::Artist(artist)),
            SearchResult::Playlist(playlist) => Ok(InsertItem::Playlist(playlist.id)),
        }
    }
}
