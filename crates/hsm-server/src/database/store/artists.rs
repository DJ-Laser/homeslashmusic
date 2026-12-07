use std::{fmt::Display, mem};

use hsm_ipc::ArtistSummary;
use log::error;
use serde::{Deserialize, Serialize};

use crate::database::{
    sources::ArtistLocation,
    store::{
        AlbumId, DatabaseStore, Lookup, MissingDatabaseId, MusicBrainzId, SongId, TrackGroupId,
        TrackId,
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
    pub(super) tracks: Vec<TrackId>,
    pub(super) track_groups: Vec<TrackGroupId>,
    pub(super) songs: Vec<SongId>,
    pub(super) albums: Vec<AlbumId>,
}

impl DerivedArtistData {
    /// Tracks by this artist, unsorted.
    pub fn tracks(&self) -> &Vec<TrackId> {
        &self.tracks
    }

    /// Track groups by this artist, unsorted.
    pub fn track_groups(&self) -> &Vec<TrackGroupId> {
        &self.track_groups
    }

    /// Songs by this artist, unsorted.
    pub fn songs(&self) -> &Vec<SongId> {
        &self.songs
    }

    /// Albums by this artist, unsorted.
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
    /// The `MusicBrainzId` for this album.
    pub mbid: Option<MusicBrainzId>,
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

impl DatabaseStore {
    pub fn artist_summary(id: ArtistId, artist: &ArtistData) -> hsm_ipc::ArtistSummary {
        ArtistSummary {
            id: id.into(),
            mbid: artist.mbid,
            sources: artist.locations.iter().map(|l| l.clone().into()).collect(),
            name: artist.name.clone(),
            sort_name: artist.sort_name.clone(),
            genres: artist.genres.clone(),
        }
    }

    pub fn get_artist_details(
        &self,
        id: ArtistId,
    ) -> Result<hsm_ipc::ArtistDetails, MissingDatabaseId> {
        let artist = self.get_artist(id)?;

        let albums = artist
            .derived
            .albums
            .iter()
            .filter_map(|&album_id| {
                self.get_album(album_id)
                    .inspect_err(|err| error!("Failed to resolve album for artist {id}: {err}"))
                    .ok()
                    .map(|album| Self::album_summary(album_id, album))
            })
            .collect();

        let track_groups = artist
            .derived
            .track_groups
            .iter()
            .filter_map(|&group_id| {
                self.get_track_group(group_id)
                    .inspect_err(|err| {
                        error!("Failed to resolve track group for artist {id}: {err}");
                    })
                    .ok()
                    .map(|group| self.track_group_summary(group_id, group))
            })
            .collect();

        let songs = artist
            .derived
            .songs
            .iter()
            .filter_map(|&song_id| {
                self.get_song(song_id)
                    .inspect_err(|err| error!("Failed to resolve song for artist {id}: {err}"))
                    .ok()
                    .map(|song| Self::song_summary(song_id, song))
            })
            .collect();

        let tracks = artist
            .derived
            .tracks
            .iter()
            .filter_map(|&track_id| {
                self.get_track(track_id)
                    .inspect_err(|err| error!("Failed to resolve track for artist {id}: {err}"))
                    .ok()
                    .map(|track| self.track_summary(track_id, track))
            })
            .collect();

        Ok(hsm_ipc::ArtistDetails {
            id: id.into(),
            mbid: artist.mbid,
            sources: artist.locations.iter().cloned().map(Into::into).collect(),
            name: artist.name.clone(),
            sort_name: artist.sort_name.clone(),
            genres: artist.genres.clone(),
            albums,
            track_groups,
            songs,
            tracks,
        })
    }
}
