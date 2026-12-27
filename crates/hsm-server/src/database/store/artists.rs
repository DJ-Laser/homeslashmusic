use std::{fmt::Display, mem};

use hsm_server_macros::Indexable;
use log::error;
use serde::{Deserialize, Serialize};

use crate::database::{
    sources::ArtistLocation,
    store::{DatabaseStore, EntityIndexes, MissingDatabaseId, MusicBrainzId},
};

slotmap::new_key_type! {
    pub struct ArtistId;
}

impl Display for ArtistId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.as_ffi())
    }
}

#[derive(Debug, Clone, Indexable, Serialize, Deserialize)]
#[indexable(id = ArtistId, indexes = EntityIndexes)]
pub struct ArtistData {
    /// The musicbrainz Artist id.
    #[indexable(container = artist_by_mbid)]
    pub mbid: Option<MusicBrainzId>,
    /// The locations of this artist.
    #[indexable(container = artist_by_location)]
    pub locations: Vec<ArtistLocation>,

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
        self.indexes.artist_by_mbid.get(&mbid)
    }

    pub fn lookup_artist_by_location(&self, location: &ArtistLocation) -> Option<ArtistId> {
        self.indexes.artist_by_location.get(location)
    }

    fn insert_artist(&mut self, artist: ArtistData) -> ArtistId {
        self.artists.insert(artist, &mut self.indexes)
    }

    pub fn add_location_to_artist_by_mbid(
        &mut self,
        mbid: MusicBrainzId,
        location: ArtistLocation,
    ) -> Result<ArtistId, ArtistLocation> {
        let Some(id) = self.lookup_artist_by_mbid(mbid) else {
            return Err(location);
        };

        self.artists.update_with(
            id,
            |artist| {
                if !artist.locations.contains(&location) {
                    artist.locations.push(location.clone());
                }
            },
            &mut self.indexes,
        );

        Ok(id)
    }

    pub fn update_or_insert_artist_by_mbid(
        &mut self,
        mbid: MusicBrainzId,
        mut artist: ArtistData,
    ) -> ArtistId {
        artist.mbid = Some(mbid);

        let Some(id) = self.lookup_artist_by_mbid(mbid) else {
            return self.insert_artist(artist);
        };

        if self
            .artists
            .update_with(
                id,
                |old_artist| {
                    for location in mem::take(&mut old_artist.locations) {
                        if !artist.locations.contains(&location) {
                            artist.locations.push(location);
                        }
                    }

                    *old_artist = artist;
                },
                &mut self.indexes,
            )
            .is_none()
        {
            error!(
                "Error updating artist with mbid {}: {}",
                mbid,
                MissingDatabaseId::Artist(id)
            );
        };

        id
    }

    pub fn remove_artist(&mut self, id: ArtistId) {
        self.artists.remove(id, &mut self.indexes);
    }

    pub fn get_artist_summary(
        &self,
        id: ArtistId,
    ) -> Result<hsm_ipc::ArtistSummary, MissingDatabaseId> {
        let artist = self.get_artist(id)?;

        Ok(hsm_ipc::ArtistSummary {
            id: id.into(),
            mbid: artist.mbid,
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

        let songs = self
            .indexes
            .artist_songs
            .get(&id)
            .iter()
            .map(|&song_id| {
                let song = self.get_song(song_id)?;
                Ok(hsm_ipc::IdAndName {
                    id: song_id.into(),
                    name: song.title.clone(),
                })
            })
            .collect::<Result<Vec<_>, MissingDatabaseId>>()?;

        let releases = self
            .indexes
            .artist_releases
            .get(&id)
            .iter()
            .map(|&release_id| {
                let release = self.get_release(release_id)?;
                Ok(hsm_ipc::IdAndName {
                    id: release_id.into(),
                    name: release.title.clone(),
                })
            })
            .collect::<Result<Vec<_>, MissingDatabaseId>>()?;

        let albums = self
            .indexes
            .artist_albums
            .get(&id)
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
            mbid: artist.mbid,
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
