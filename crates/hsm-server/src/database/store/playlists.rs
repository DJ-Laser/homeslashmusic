use std::fmt::Display;

use hsm_server_macros::Indexable;
use log::error;
use serde::{Deserialize, Serialize};

use crate::database::{
    sources::PlaylistLocation,
    store::{
        AlbumId, DatabaseStore, EntityIndexes, IndexContainer, MissingDatabaseId, ProviderId,
        SongId, releases::ReleaseId, tables::IndexOperation,
    },
};

slotmap::new_key_type! {
    pub struct PlaylistId;
}

impl Display for PlaylistId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.as_ffi())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaylistEntry {
    /// Play the preferred track for the song.
    Song(SongId),
    /// Play the preferred track group for the release.
    Release(ReleaseId),
    /// Play the preferred track group for the album.
    Album(AlbumId),
    /// Play the contents of the playlist.
    Playlist(PlaylistId),
}

#[derive(Debug, Clone, Indexable, Serialize, Deserialize)]
#[indexable(id = PlaylistId, indexes = EntityIndexes)]
pub struct PlaylistData {
    /// The name of the this playlist's provider.
    pub provider: ProviderId,
    /// The location of this playlist.
    #[indexable(container = playlist_by_location)]
    pub location: PlaylistLocation,
    /// All entries in the playlist, sorted by play order.
    #[indexable(custom = index_playlist_entries)]
    pub entries: Vec<PlaylistEntry>,

    /// Name of the playlist.
    pub title: String,
    /// The genres associated with this playlist, sorted by relevance.
    pub genres: Vec<String>,
}

fn index_playlist_entries(
    entries: &[PlaylistEntry],
    indexes: &mut EntityIndexes,
    operation: IndexOperation<PlaylistId>,
) {
    for entry in entries {
        match *entry {
            PlaylistEntry::Song(song_id) => {
                indexes.song_in_playlists.update_key(song_id, operation);
            }
            PlaylistEntry::Release(release_id) => {
                indexes
                    .release_in_playlists
                    .update_key(release_id, operation);
            }
            PlaylistEntry::Album(album_id) => {
                indexes.album_in_playlists.update_key(album_id, operation);
            }
            PlaylistEntry::Playlist(playlist_id) => {
                indexes
                    .playlist_in_playlists
                    .update_key(playlist_id, operation);
            }
        }
    }
}

impl DatabaseStore {
    pub fn get_playlist(&self, id: PlaylistId) -> Result<&PlaylistData, MissingDatabaseId> {
        self.playlists
            .get(id)
            .ok_or(MissingDatabaseId::Playlist(id))
    }

    pub fn lookup_playlist(&self, location: &PlaylistLocation) -> Option<PlaylistId> {
        self.indexes.playlist_by_location.get(location)
    }

    fn insert_playlist(&mut self, playlist: PlaylistData) -> PlaylistId {
        self.playlists.insert(playlist, &mut self.indexes)
    }

    pub fn update_or_insert_playlist(&mut self, playlist: PlaylistData) -> PlaylistId {
        let Some(id) = self.lookup_playlist(&playlist.location) else {
            return self.insert_playlist(playlist);
        };

        if self
            .playlists
            .update(id, playlist, &mut self.indexes)
            .is_none()
        {
            error!(
                "Error updating playlist: {}",
                MissingDatabaseId::Playlist(id)
            );
        };

        id
    }

    pub fn remove_playlist(&mut self, id: PlaylistId) {
        self.playlists.remove(id, &mut self.indexes);
    }

    pub fn get_playlist_summary(
        &self,
        id: PlaylistId,
    ) -> Result<hsm_ipc::PlaylistSummary, MissingDatabaseId> {
        let playlist = self.get_playlist(id)?;

        Ok(hsm_ipc::PlaylistSummary {
            id: id.into(),
            provider: playlist.provider.clone().into(),
            source: playlist.location.clone().into(),
            title: playlist.title.clone(),
            genres: playlist.genres.clone(),
        })
    }

    pub fn get_playlist_details(
        &self,
        id: PlaylistId,
    ) -> Result<hsm_ipc::PlaylistDetails, MissingDatabaseId> {
        let playlist = self.get_playlist(id)?;

        let entries = playlist
            .entries
            .iter()
            .map(|entry| match *entry {
                PlaylistEntry::Song(song_id) => {
                    let song = self.get_song(song_id)?;
                    Ok(hsm_ipc::PlaylistEntry::Song(hsm_ipc::IdAndName {
                        id: song_id.into(),
                        name: song.title.clone(),
                    }))
                }
                PlaylistEntry::Release(release_id) => {
                    let release = self.get_release(release_id)?;
                    Ok(hsm_ipc::PlaylistEntry::Release(hsm_ipc::IdAndName {
                        id: release_id.into(),
                        name: release.title.clone(),
                    }))
                }
                PlaylistEntry::Album(album_id) => {
                    let album = self.get_album(album_id)?;
                    Ok(hsm_ipc::PlaylistEntry::Album(hsm_ipc::IdAndName {
                        id: album_id.into(),
                        name: album.title.clone(),
                    }))
                }
                PlaylistEntry::Playlist(playlist_id) => {
                    let nested_playlist = self.get_playlist(playlist_id)?;
                    Ok(hsm_ipc::PlaylistEntry::Playlist(hsm_ipc::IdAndName {
                        id: playlist_id.into(),
                        name: nested_playlist.title.clone(),
                    }))
                }
            })
            .collect::<Result<Vec<_>, MissingDatabaseId>>()?;

        let in_playlists = self
            .indexes
            .playlist_in_playlists
            .get(&id)
            .iter()
            .map(|&parent_id| self.get_playlist_summary(parent_id))
            .collect::<Result<Vec<_>, MissingDatabaseId>>()?;

        Ok(hsm_ipc::PlaylistDetails {
            id: id.into(),
            provider: playlist.provider.clone().into(),
            source: playlist.location.clone().into(),
            title: playlist.title.clone(),
            genres: playlist.genres.clone(),
            entries,
            in_playlists,
        })
    }
}
