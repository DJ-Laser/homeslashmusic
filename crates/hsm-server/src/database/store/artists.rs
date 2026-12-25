use std::{collections::HashSet, fmt::Display, mem};

use log::error;
use serde::{Deserialize, Serialize};

use crate::database::{
    sources::{ArtistLocation, ProviderId},
    store::{
        AlbumId, DatabaseStore, Lookup, MissingDatabaseId, MusicBrainzId, SongId,
        releases::ReleaseId,
    },
};

slotmap::new_key_type! {
    pub struct ArtistId;
}

impl Display for ArtistId {
    #[expect(
        clippy::use_debug,
        reason = "slotmap debug formats as \"{idx}v{gen}\", which is a good key representation"
    )]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, Default)]
pub struct DerivedArtistData {
    pub(super) songs: Vec<SongId>,
    pub(super) releases: Vec<ReleaseId>,
    pub(super) albums: Vec<AlbumId>,
}

impl DerivedArtistData {
    /// Songs by this artist.
    pub fn songs(&self) -> &Vec<SongId> {
        &self.songs
    }

    /// Releases by this artist.
    pub fn releases(&self) -> &Vec<ReleaseId> {
        &self.releases
    }

    /// Albums by this artist.
    pub fn albums(&self) -> &Vec<AlbumId> {
        &self.albums
    }

    pub(super) fn clear(&mut self) {
        self.songs.clear();
        self.releases.clear();
        self.albums.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistData {
    /// The MusicBrainz Artist id.
    pub mbid: Option<MusicBrainzId>,
    pub providers: HashSet<ProviderId>,
    /// The locations of this artist.
    pub locations: Vec<ArtistLocation>,
    /// Artist data derrived other database entries.
    #[serde(skip)]
    pub derived: DerivedArtistData,

    /// Name of the artist.
    pub name: String,
    /// Sorting key for the artist.
    pub sort_name: Option<String>,
    /// The genres associated with this artist, sorted by relevance.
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
            self.lookup.insert_artist(&artist, id);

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
            db_artist.locations.push(location.clone());
        }

        self.lookup.artist_by_location.insert(location, id);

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

        for location in &artist.locations {
            if !db_artist.locations.contains(location) {
                self.lookup.artist_by_location.insert(location.clone(), id);
            }
        }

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

    pub fn get_artist_summary(
        &self,
        id: ArtistId,
    ) -> Result<hsm_ipc::ArtistSummary, MissingDatabaseId> {
        let artist = self.get_artist(id)?;

        Ok(hsm_ipc::ArtistSummary {
            id: id.into(),
            mbid: artist.mbid.map(Into::into),
            sources: artist.locations.iter().cloned().map(Into::into).collect(),
            name: artist.name.clone(),
            sort_name: artist.sort_name.clone(),
            genres: artist.genres.clone(),
        })
    }

    pub fn get_artist_details(
        &self,
        id: ArtistId,
    ) -> Result<hsm_ipc::ArtistDetails, MissingDatabaseId> {
        let artist = self.get_artist(id)?;

        let songs = artist
            .derived
            .songs()
            .iter()
            .map(|&song_id| {
                let song = self.get_song(song_id)?;
                Ok(hsm_ipc::IdAndName {
                    id: song_id.into(),
                    name: song.title.clone(),
                })
            })
            .collect::<Result<Vec<_>, MissingDatabaseId>>()?;

        let releases = artist
            .derived
            .releases()
            .iter()
            .map(|&release_id| {
                let release = self.get_release(release_id)?;
                Ok(hsm_ipc::IdAndName {
                    id: release_id.into(),
                    name: release.title.clone(),
                })
            })
            .collect::<Result<Vec<_>, MissingDatabaseId>>()?;

        let albums = artist
            .derived
            .albums()
            .iter()
            .map(|&album_id| {
                let album = self.get_album(album_id)?;
                Ok(hsm_ipc::IdAndName {
                    id: album_id.into(),
                    name: album.title.clone(),
                })
            })
            .collect::<Result<Vec<_>, MissingDatabaseId>>()?;

        Ok(hsm_ipc::ArtistDetails {
            id: id.into(),
            mbid: artist.mbid.map(Into::into),
            sources: artist.locations.iter().cloned().map(Into::into).collect(),
            name: artist.name.clone(),
            sort_name: artist.sort_name.clone(),
            genres: artist.genres.clone(),
            songs,
            releases,
            albums,
        })
    }
}

impl Lookup {
    pub fn insert_artist(&mut self, artist: &ArtistData, id: ArtistId) {
        if let Some(mbid) = artist.mbid {
            self.artist_by_mbid.insert(mbid, id);
        }

        for location in &artist.locations {
            self.artist_by_location.insert(location.clone(), id);
        }
    }
}
