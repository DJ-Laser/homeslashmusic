use std::{
    fmt::{Display, Write as _},
    mem, slice,
};

use log::error;
use serde::{Deserialize, Serialize};

use crate::database::{
    sources::ArtistLocation,
    store::{
        AlbumId, DatabaseStore, Lookup, MissingDatabaseId, MusicBrainzId, SongId, TrackGroupId,
        TrackId,
    },
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistCreditItem {
    pub id: Option<ArtistId>,
    pub name: String,
    pub join_phrase: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ArtistCredit {
    Rich(Vec<ArtistCreditItem>),
    Simple {
        text: Option<String>,
        ids: Vec<ArtistId>,
    },
}

impl ArtistCredit {
    pub fn new(text: Option<String>, ids: Vec<ArtistId>) -> Self {
        let Some(text) = text else {
            return Self::Simple { text, ids };
        };

        if ids.len() == 1 {
            return Self::Rich(vec![ArtistCreditItem {
                id: Some(*ids.first().expect("Len > 0")),
                name: text,
                join_phrase: String::new(),
            }]);
        }

        Self::Simple {
            text: Some(text),
            ids,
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
            ArtistCredit::Simple { text: _, ids } => IdsIter::Simple(ids.iter()),
            ArtistCredit::Rich(items) => IdsIter::Rich(items.iter()),
        }
    }

    pub fn text(&self) -> Option<String> {
        match self {
            ArtistCredit::Simple { text, ids: _ } => text.clone(),
            ArtistCredit::Rich(items) => {
                let mut text = String::new();
                for item in items {
                    write!(&mut text, "{}{}", item.name, item.join_phrase).ok()?;
                }

                Some(text)
            }
        }
    }
}

slotmap::new_key_type! {
    pub struct ArtistId;
}

impl Display for ArtistId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

#[derive(Debug, Clone, Default)]
pub struct DerivedArtistData {
    pub(super) tracks: Vec<TrackId>,
    pub(super) track_groups: Vec<TrackGroupId>,
    pub(super) songs: Vec<SongId>,
    pub(super) albums: Vec<AlbumId>,
}

impl DerivedArtistData {
    /// Tracks by this artist, unsorted
    pub fn tracks(&self) -> &Vec<TrackId> {
        &self.tracks
    }

    /// Track groups by this artist, unsorted
    pub fn track_groups(&self) -> &Vec<TrackGroupId> {
        &self.track_groups
    }

    /// Songs by this artist, unsorted
    pub fn songs(&self) -> &Vec<SongId> {
        &self.songs
    }

    /// Albums by this artist, unsorted
    pub fn albums(&self) -> &Vec<AlbumId> {
        &self.albums
    }

    pub(super) fn clear(&mut self) {
        self.tracks.clear();
        self.track_groups.clear();
        self.songs.clear();
        self.albums.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistData {
    /// The `MusicBrainzId` for this album
    pub mbid: Option<MusicBrainzId>,
    /// The locations of this artist
    pub locations: Vec<ArtistLocation>,
    /// Artist data derrived other database entries
    #[serde(skip)]
    pub derived: DerivedArtistData,

    /// Name of the artist
    pub name: String,
    /// Sorting key for the artist
    pub sort_name: Option<String>,
    /// The genres associated with this artist, sorted by relevance
    pub genres: Vec<String>,
}

impl DatabaseStore {
    pub fn get_artist(&self, id: ArtistId) -> Result<&ArtistData, MissingDatabaseId> {
        self.artists.get(id).ok_or(MissingDatabaseId::Artist(id))
    }

    pub fn lookup_artist_by_mbid(&self, mbid: MusicBrainzId) -> Option<ArtistId> {
        self.lookup.artist_by_mbid.get(&mbid).copied()
    }

    pub fn lookup_artist_by_location(&self, location: &ArtistLocation) -> Option<ArtistId> {
        self.lookup.artist_by_location.get(location).copied()
    }

    fn insert_artist(&mut self, artist: ArtistData) -> ArtistId {
        self.artists.insert_with_key(|id| {
            self.lookup
                .insert_artist(artist.mbid, &artist.locations, id);

            artist
        })
    }

    pub fn add_location_to_artist_by_mbid(
        &mut self,
        mbid: MusicBrainzId,
        location: ArtistLocation,
    ) -> Result<ArtistId, ArtistLocation> {
        let Some(id) = self.lookup_artist_by_mbid(mbid) else {
            return Err(location);
        };

        if let Some(db_artist) = self.artists.get_mut(id)
            && !db_artist.locations.contains(&location)
        {
            db_artist.locations.push(location);
        }

        Ok(id)
    }

    pub fn update_or_insert_artist_by_mbid(
        &mut self,
        mbid: MusicBrainzId,
        mut artist: ArtistData,
    ) -> ArtistId {
        let Some(id) = self.lookup_artist_by_mbid(mbid) else {
            artist.mbid = Some(mbid);
            return self.insert_artist(artist);
        };

        let Some(db_artist) = self.artists.get_mut(id) else {
            error!(
                "Error updating artist with mbid {}: {}",
                mbid,
                MissingDatabaseId::Artist(id)
            );

            return self.insert_artist(artist);
        };

        for location in db_artist.locations.drain(..) {
            if !artist.locations.contains(&location) {
                artist.locations.push(location);
            }
        }

        let old_artist = mem::replace(db_artist, artist);
        db_artist.derived = old_artist.derived;

        id
    }

    pub fn remove_artist(&mut self, id: ArtistId) {
        if let Some(artist) = self.artists.remove(id) {
            if let Some(mbid) = artist.mbid {
                self.lookup.artist_by_mbid.remove(&mbid);
            }

            for location in artist.locations {
                self.lookup.artist_by_location.remove(&location);
            }
        }
    }
}

impl Lookup {
    pub fn insert_artist(
        &mut self,
        mbid: Option<MusicBrainzId>,
        locations: &Vec<ArtistLocation>,
        id: ArtistId,
    ) {
        if let Some(mbid) = mbid {
            self.artist_by_mbid.insert(mbid, id);
        }

        for location in locations {
            self.artist_by_location.insert(location.clone(), id);
        }
    }
}
