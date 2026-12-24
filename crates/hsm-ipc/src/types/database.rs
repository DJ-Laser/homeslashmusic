mod album;
mod artist;
mod playlist;
mod release;
mod song;
mod track;
mod track_group;

use std::{fmt::Display, hash::Hash, slice, str::FromStr};

use serde::{Deserialize, Serialize};

pub use album::*;
pub use artist::*;
pub use playlist::*;
pub use release::*;
pub use song::*;
pub use track::*;
pub use track_group::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdAndName<I> {
    pub id: I,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct JobId(pub u32);

impl Display for JobId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ProviderId(pub String);

impl ProviderId {
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl Display for ProviderId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitySource {
    pub source_name: String,
    pub url: Option<String>,
}

impl Display for EntitySource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { source_name, url } = self;

        if let Some(url) = url {
            writeln!(f, "{source_name}: {url}")
        } else {
            writeln!(f, "{source_name}")
        }
    }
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

    pub fn has_text(&self) -> bool {
        match self {
            ArtistCredit::Rich(artist_credit_items) => !artist_credit_items.is_empty(),
            ArtistCredit::Simple { text, .. } => !text.is_empty(),
        }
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
            ArtistCredit::Simple { ids, .. } => IdsIter::Simple(ids.iter()),
            ArtistCredit::Rich(items) => IdsIter::Rich(items.iter()),
        }
    }
}

impl Display for ArtistCredit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArtistCredit::Simple { text, .. } => write!(f, "{text}")?,
            ArtistCredit::Rich(items) => {
                for item in items {
                    write!(f, "{}{}", item.name, item.join_phrase)?;
                }
            }
        }

        Ok(())
    }
}
