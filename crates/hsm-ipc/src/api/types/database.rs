mod album;
mod artist;
mod playlist;
mod song;
mod track;
mod track_group;

use std::{collections::HashMap, fmt::Display, slice, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::InsertItem;

pub use album::*;
pub use artist::*;
pub use playlist::*;
pub use song::*;
pub use track::*;
pub use track_group::*;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProviderId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitySource {
    pub source_name: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MusicBrainzId(uuid::Uuid);

impl MusicBrainzId {
    pub fn parse_str(uuid_str: &str) -> Result<Self, uuid::Error> {
        Ok(Self(uuid::Uuid::try_parse(uuid_str)?))
    }
}

impl Display for MusicBrainzId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for MusicBrainzId {
    type Err = uuid::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_str(s)
    }
}

impl TryFrom<&str> for MusicBrainzId {
    type Error = uuid::Error;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::parse_str(value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistCreditItem {
    pub id: Option<ArtistId>,
    pub name: String,
    pub join_phrase: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ArtistCredit {
    Rich(Vec<ArtistCreditItem>),
    Simple { text: String, ids: Vec<ArtistId> },
}

impl ArtistCredit {
    pub fn text(&self) -> String {
        format!("{self}")
    }

    pub fn ids(&self) -> impl Iterator<Item = &ArtistId> {
        enum IdsIter<'a> {
            Rich(slice::Iter<'a, ArtistCreditItem>),
            Simple(slice::Iter<'a, ArtistId>),
        }

        impl<'a> Iterator for IdsIter<'a> {
            type Item = &'a ArtistId;

            fn next(&mut self) -> Option<Self::Item> {
                match self {
                    IdsIter::Simple(iter) => iter.next(),
                    IdsIter::Rich(iter) => loop {
                        let item = iter.next()?;

                        if let Some(id) = &item.id {
                            return Some(id);
                        }
                    },
                }
            }

            fn size_hint(&self) -> (usize, Option<usize>) {
                match self {
                    IdsIter::Simple(iter) => iter.size_hint(),
                    IdsIter::Rich(iter) => iter.size_hint(),
                }
            }
        }

        match self {
            ArtistCredit::Simple { text: _, ids } => IdsIter::Simple(ids.iter()),
            ArtistCredit::Rich(items) => IdsIter::Rich(items.iter()),
        }
    }
}

impl Display for ArtistCredit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArtistCredit::Simple { text, ids: _ } => write!(f, "{text}")?,
            ArtistCredit::Rich(items) => {
                for item in items {
                    write!(f, "{}{}", item.name, item.join_phrase)?;
                }
            }
        }

        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeneralFilterKey {
    /// Matches title/name, artist, or album/group depending on entity type
    #[default]
    Any,
    Title,
    Artist,
    Genre,
    /// If present (including ""), filters for entities that have playable tracks/groups.
    /// Non-empty strings filter by the associated track/group's provider.
    Provider,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeneralSorting {
    #[default]
    Unspecified,
    Title,
    Provider,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GeneralSearchQuery {
    pub filters: HashMap<GeneralFilterKey, String>,
    pub sort: GeneralSorting,
    /// Optional limit per entity category (or total results) so broad searches stay snappy
    pub limit: Option<usize>,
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
