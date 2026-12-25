use serde::{Deserialize, Serialize};

use crate::{
    AlbumSummary, ArtistSummary, InsertItem, PlaylistSummary, ProviderId, ReleaseSummary,
    SongSummary,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrdFilter<T> {
    GreaterThan(T),
    GreaterOrEqual(T),
    LessThan(T),
    LessOrEqual(T),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StringFilter {
    /// Matches if the filter key exists.
    Exists,
    /// Matches if the filter key does not exist.
    NotExists,
    /// Matches if the filter key is strictly equal.
    EqualExact(String),
    /// Matches if the filter key is equal when case folded and unicode normalized.
    EqualNormalized(String),

    /// Inverse of `EqualExact`.
    NotEqualExact(String),
    /// Inverse of `EqualNormalized`.
    NotEqualNormalized(String),

    /// Scores using a by-word fuzzy match on the filter key.
    ContainsFuzzy(String),
    /// Matches if the filter key is a strict substring.
    ContainsExact(String),
    /// Matches if the filter key is a substring when case folded and unicode normalized.
    ContainsNormalized(String),

    /// Inverse of `ContainsExact`.
    NotContainsExact(String),
    /// Inverse of `ContainsNormalized`.
    NotContainsNormalized(String),

    /// Matches if the filter key is a strict prefix.
    PrefixExact(String),
    /// Matches if the filter key is a prefix when case folded and unicode normalized.
    PrefixNormalized(String),
    /// Matches if the filter key is a strict suffix.
    SuffixExact(String),
    /// Matches if the filter key is a suffix when case folded and unicode normalized.
    SuffixNormalized(String),

    /// Inverse of `PrefixExact`.
    NotPrefixExact(String),
    /// Inverse of `PrefixNormalized`.
    NotPrefixNormalized(String),
    /// Inverse of `SuffixExact`.
    NotSuffixExact(String),
    /// Inverse of `SuffixNormalized`.
    NotSuffixNormalized(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderFilter {
    /// Matches if the entity has playable tracks from any provider.
    Exists,
    /// Matches if the entity has no playable tracks from any provider.
    NotExists,
    /// Matches if the entity has playable tracks from a specific provider.
    Exact(ProviderId),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchSingleMode {
    /// Include both the single's `Song` and its single-track `Album`/`Release`.
    #[default]
    Include,
    /// Exclude `Song` entities that represent a single (keep only the `Album`/`Release`).
    ExcludeSongs,
    /// Exclude `Album`/`Release` entities that represent a single (keep only the `Song`).
    ExcludeAlbums,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchReleaseMode {
    /// Return both `Album` and `Release` results independently.
    #[default]
    Both,
    /// If an `Album` has only 1 `Release`, return only the `Album` (suppressing the single `Release`).
    CollapseSingleRelease,
    /// Like `CollapseSingleRelease`, but doesn't return the album if multiple releases are present.
    AlbumsOrReleases,
    /// Always return `Album`s only (suppressing all `Release`s).
    AlbumsOnly,
    /// Always return `Release`s only (suppressing all `Album`s).
    ReleasesOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FilterExpr<F> {
    Pred(F),
    And(Vec<FilterExpr<F>>),
    Or(Vec<FilterExpr<F>>),
}

impl<F> FilterExpr<F> {
    pub fn empty() -> Self {
        Self::And(Vec::new())
    }

    pub fn and(values: impl IntoIterator<Item = impl Into<FilterExpr<F>>>) -> Self {
        Self::And(values.into_iter().map(Into::into).collect())
    }

    pub fn or(values: impl IntoIterator<Item = impl Into<FilterExpr<F>>>) -> Self {
        Self::Or(values.into_iter().map(Into::into).collect())
    }
}

impl<F> Default for FilterExpr<F> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<F> From<F> for FilterExpr<F> {
    fn from(value: F) -> Self {
        Self::Pred(value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchPage<T> {
    pub offset: u64,
    pub total_count: u64,
    pub items: Vec<T>,
}

pub trait SearchQuery {
    type FilterKey;
    type SortKey: Copy;
    type Output;

    #[must_use]
    fn new(filter: impl Into<FilterExpr<Self::FilterKey>>) -> Self;

    #[must_use]
    fn with_sort(self, sort: Self::SortKey) -> Self;
    #[must_use]
    fn with_reverse_sort(self, reverse_sort: bool) -> Self;
    #[must_use]
    fn with_limit(self, limit: Option<u64>) -> Self;
    #[must_use]
    fn with_offset(self, offset: u64) -> Self;

    fn filter(&self) -> &FilterExpr<Self::FilterKey>;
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
            $(
                $(#[$filter_meta:meta])*
                $filter:ident($filter_ty:ty),
            )*
        },
        sort_key: $sort_name:ident {
            $(
                $(#[$sort_meta:meta])*
                $sort:ident,
            )*
        },
        $(extra_fields: {
            $(
                $(#[$field_meta:meta])*
                $field_name:ident : $field_ty:ty,
            )*
        })?
    ) => {

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum $filter_name {
    $(
        $(#[$filter_meta])*
        $filter($filter_ty),
    )*
}

::paste::paste!{
#[cfg(feature = "server")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum [<$filter_name View>]<'a> {
    $(
        $(#[$filter_meta])*
        $filter(&'a $filter_ty),
    )*
}

#[cfg(feature = "server")]
impl<'a> From<&'a $filter_name> for [<$filter_name View>]<'a> {
    fn from(value: &'a $filter_name) -> Self {
        match value {
            $($filter_name::$filter(inner) => Self::$filter(inner),)*
        }
    }
}}



#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum $sort_name {
    #[default]
    $(
        $(#[$sort_meta])*
        $sort,
    )*
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct $query_name {
    pub filter: $crate::FilterExpr<$filter_name>,
    pub sort: $sort_name,
    pub reverse_sort: bool,
    pub limit: Option<u64>,
    pub offset: u64,

    $(
        $(
            $(#[$field_meta])*
            pub $field_name: $field_ty,
        )*
    )?
}

impl $crate::SearchQuery for $query_name {
    type FilterKey = $filter_name;
    type SortKey = $sort_name;
    type Output = $output_ty;

    fn new(filter: impl Into<$crate::FilterExpr<Self::FilterKey>>) -> Self {
        Self {
            filter: filter.into(),
            ..Default::default()
        }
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

    fn filter(&self) -> &$crate::FilterExpr<Self::FilterKey> {
        &self.filter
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

$(::paste::paste!{impl $query_name {
    $(#[must_use]
    pub fn [<with_ $field_name>](mut self, $field_name: $field_ty) -> Self {
        self.$field_name = $field_name;
        self
    })*
}})?

};
}

pub(crate) use search_query;

search_query! {
    query: GeneralSearchQuery,
    output: SearchResult,
    filter_key: GeneralFilterKey {
        /// Equivalent to the most general filter key for the filtered entity type
        Any(StringFilter),
        /// Matches track/album/etc title or artist name
        TitleOrName(StringFilter),
        /// Matches track/album/etc artists or artist name
        Artist(StringFilter),
        Genre(StringFilter),
        Provider(ProviderFilter),
    },
    sort_key: GeneralSortKey {
        Title,
    },
    extra_fields: {
        single_mode: SearchSingleMode,
        release_mode: SearchReleaseMode,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SearchResult {
    Song(SongSummary),
    Release(ReleaseSummary),
    Album(AlbumSummary),
    Artist(ArtistSummary),
    Playlist(PlaylistSummary),
}

search_query! {
    query: InsertItemSearchQuery,
    output: InsertItemSummary,
    filter_key: InsertItemFilterKey {
        /// Equivalent to the most general filter key for the filtered entity type
        Any(StringFilter),
        Title(StringFilter),
        Artist(StringFilter),
        Genre(StringFilter),
        Provider(ProviderFilter),
    },
    sort_key: InsertItemSortKey {
        Title,
    },
    extra_fields: {
        single_mode: SearchSingleMode,
        release_mode: SearchReleaseMode,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InsertItemSummary {
    Song(SongSummary),
    Release(ReleaseSummary),
    Album(AlbumSummary),
    Playlist(PlaylistSummary),
}

impl From<InsertItemSummary> for InsertItem {
    fn from(value: InsertItemSummary) -> Self {
        match value {
            InsertItemSummary::Song(song) => InsertItem::Song(song.id),
            InsertItemSummary::Release(release) => InsertItem::Release(release.id),

            InsertItemSummary::Album(album) => InsertItem::Album(album.id),
            InsertItemSummary::Playlist(playlist) => InsertItem::Playlist(playlist.id),
        }
    }
}
