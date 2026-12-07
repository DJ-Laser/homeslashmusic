use std::{fmt::Display, mem};

use log::error;
use serde::{Deserialize, Serialize};
use slotmap::DenseSlotMap;

use crate::database::store::{
    ArtistCredit, ArtistData, ArtistId, DatabaseStore, Lookup, MissingDatabaseId, MusicBrainzId,
    PlaylistId, TrackGroupId,
};

slotmap::new_key_type! {
    pub struct AlbumId;
}

impl Display for AlbumId {
    #[expect(
        clippy::use_debug,
        reason = "slotmap debug formats as \"{idx}v{gen}\", which is a good key representation"
    )]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, Default)]
pub struct DerivedAlbumData {
    pub(super) track_groups: Vec<TrackGroupId>,
    pub(super) in_playlists: Vec<PlaylistId>,
}

impl DerivedAlbumData {
    /// Track groups for this album.
    pub fn track_groups(&self) -> &Vec<TrackGroupId> {
        &self.track_groups
    }

    /// Playlists this album is in.
    pub fn in_playlists(&self) -> &Vec<PlaylistId> {
        &self.in_playlists
    }

    pub(super) fn clear(&mut self) {
        self.track_groups.clear();
        self.in_playlists.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlbumData {
    /// The `MusicBrainzId` for this album.
    pub mbid: MusicBrainzId,
    /// Album data derrived other database entries.
    #[serde(skip)]
    pub derived: DerivedAlbumData,

    /// Name of the album.
    pub title: String,
    /// The date this album was released.
    pub date: Option<String>,
    /// The genres associated with this album, sorted by relevance.
    pub genres: Vec<String>,

    pub artists: ArtistCredit,
}

impl DatabaseStore {
    pub fn get_album(&self, id: AlbumId) -> Result<&AlbumData, MissingDatabaseId> {
        self.albums.get(id).ok_or(MissingDatabaseId::Album(id))
    }

    pub fn lookup_album(&self, mbid: MusicBrainzId) -> Option<AlbumId> {
        self.lookup.album.get(&mbid).copied()
    }

    fn insert_album(&mut self, album: AlbumData) -> AlbumId {
        self.albums.insert_with_key(|id| {
            self.lookup.insert_album(album.mbid, id);

            Self::update_album_links(&mut self.artists, id, &album, false);

            album
        })
    }

    pub(super) fn update_album_links(
        artists: &mut DenseSlotMap<ArtistId, ArtistData>,
        id: AlbumId,
        album: &AlbumData,
        remove: bool,
    ) {
        for artist_id in album.artists.ids() {
            let Some(artist) = artists.get_mut(*artist_id) else {
                continue;
            };

            if remove {
                artist.derived.albums.retain(|stored_id| *stored_id != id);
            } else if !artist.derived.albums.contains(&id) {
                artist.derived.albums.push(id);
            }
        }
    }

    pub fn update_or_insert_album(&mut self, album: AlbumData) -> AlbumId {
        let Some(id) = self.lookup_album(album.mbid) else {
            return self.insert_album(album);
        };

        let Some(db_album) = self.albums.get_mut(id) else {
            error!(
                "Error updating album with mbid {}: {}",
                album.mbid,
                MissingDatabaseId::Album(id)
            );

            return self.insert_album(album);
        };

        Self::update_album_links(&mut self.artists, id, db_album, true);

        let old_album = mem::replace(db_album, album);
        db_album.derived = old_album.derived;

        Self::update_album_links(&mut self.artists, id, db_album, false);

        id
    }

    pub fn remove_album(&mut self, id: AlbumId) {
        if let Some(album) = self.albums.remove(id) {
            self.lookup.album.remove(&album.mbid);

            Self::update_album_links(&mut self.artists, id, &album, true);
        }
    }
}

impl Lookup {
    pub fn insert_album(&mut self, mbid: MusicBrainzId, id: AlbumId) {
        self.album.insert(mbid, id);
    }
}

impl DatabaseStore {
    pub fn album_summary(id: AlbumId, album: &AlbumData) -> hsm_ipc::AlbumSummary {
        hsm_ipc::AlbumSummary {
            id: id.into(),
            mbid: album.mbid,
            title: album.title.clone(),
            date: album.date.clone(),
            genres: album.genres.clone(),
            artists: album.artists.clone().into(),
        }
    }

    pub fn get_album_details(
        &self,
        id: AlbumId,
    ) -> Result<hsm_ipc::AlbumDetails, MissingDatabaseId> {
        let album = self.get_album(id)?;

        let track_groups = album
            .derived
            .track_groups
            .iter()
            .filter_map(|&group_id| {
                self.get_track_group(group_id)
                    .inspect_err(|err| {
                        error!("Failed to resolve track group for album {id}: {err}");
                    })
                    .ok()
                    .map(|group| self.track_group_summary(group_id, group))
            })
            .collect();

        let in_playlists = album
            .derived
            .in_playlists
            .iter()
            .filter_map(|&playlist_id| {
                self.get_playlist(playlist_id)
                    .inspect_err(|err| error!("Failed to resolve playlist for album {id}: {err}"))
                    .ok()
                    .map(|playlist| Self::playlist_summary(playlist_id, playlist))
            })
            .collect();

        Ok(hsm_ipc::AlbumDetails {
            id: id.into(),
            mbid: album.mbid,
            title: album.title.clone(),
            date: album.date.clone(),
            genres: album.genres.clone(),
            artists: album.artists.clone().into(),
            track_groups,
            in_playlists,
        })
    }
}
