use std::fmt::Display;

use hsm_server_macros::Indexable;
use log::error;
use serde::{Deserialize, Serialize};

use crate::database::store::{
    ArtistCredit, DatabaseStore, EntityIndexes, MissingDatabaseId, MusicBrainzId,
};

slotmap::new_key_type! {
    pub struct AlbumId;
}

impl Display for AlbumId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.as_ffi())
    }
}

#[derive(Debug, Clone, Indexable, Serialize, Deserialize)]
#[indexable(id = AlbumId, indexes = EntityIndexes)]
pub struct AlbumData {
    /// The `MusicBrainzId` for this album.
    #[indexable(container = album_by_mbid)]
    pub mbid: Option<MusicBrainzId>,

    /// Name of the album.
    pub title: String,
    /// The date this album was released.
    pub first_release_date: Option<String>,
    /// The genres associated with this album, sorted by relevance.
    #[indexable(container = artist_albums)]
    pub artists: ArtistCredit,
    pub genres: Vec<String>,
}

impl DatabaseStore {
    pub fn get_album(&self, id: AlbumId) -> Result<&AlbumData, MissingDatabaseId> {
        self.albums.get(id).ok_or(MissingDatabaseId::Album(id))
    }

    pub fn lookup_album(&self, mbid: MusicBrainzId) -> Option<AlbumId> {
        self.indexes.album_by_mbid.get(&mbid)
    }

    pub fn insert_album(&mut self, album: AlbumData) -> AlbumId {
        self.albums.insert(album, &mut self.indexes)
    }

    pub fn update_or_insert_album(&mut self, album: AlbumData) -> AlbumId {
        let Some(mbid) = album.mbid else {
            return self.insert_album(album);
        };

        let Some(id) = self.lookup_album(mbid) else {
            return self.insert_album(album);
        };

        if self.albums.update(id, album, &mut self.indexes).is_none() {
            error!(
                "Error updating album with mbid {mbid}: {}",
                MissingDatabaseId::Album(id)
            );
        };

        id
    }

    pub fn remove_album(&mut self, id: AlbumId) {
        self.albums.remove(id, &mut self.indexes);
        self.preference_overrides.album_releases.remove(&id);
    }

    pub fn get_album_summary(
        &self,
        id: AlbumId,
    ) -> Result<hsm_ipc::AlbumSummary, MissingDatabaseId> {
        let album = self.get_album(id)?;

        Ok(hsm_ipc::AlbumSummary {
            id: id.into(),
            mbid: album.mbid,
            title: album.title.clone(),
            first_release_date: album.first_release_date.clone(),
            genres: album.genres.clone(),
            artists: album.artists.clone().into(),
        })
    }

    pub fn get_album_details(
        &self,
        id: AlbumId,
    ) -> Result<hsm_ipc::AlbumDetails, MissingDatabaseId> {
        let album = self.get_album(id)?;

        let release_ids = self.indexes.album_releases.get(&id);

        let releases = release_ids
            .into_iter()
            .map(|&release_id| {
                let release = self.get_release(release_id)?;
                Ok(hsm_ipc::IdAndName {
                    id: release_id.into(),
                    name: release.title.clone(),
                })
            })
            .collect::<Result<Vec<_>, MissingDatabaseId>>()?;

        Ok(hsm_ipc::AlbumDetails {
            id: id.into(),
            mbid: album.mbid,
            title: album.title.clone(),
            first_release_date: album.first_release_date.clone(),
            genres: album.genres.clone(),
            artists: album.artists.clone().into(),
            releases,
            in_playlists: self
                .indexes
                .album_in_playlists
                .get(&id)
                .iter()
                .copied()
                .map(Into::into)
                .collect(),
        })
    }

    pub fn is_album_single(&self, id: AlbumId) -> bool {
        let releases = self.indexes.album_releases.get(&id);

        !releases.is_empty()
            && releases
                .iter()
                .all(|&rid| self.get_release(rid).is_ok_and(Self::is_release_single))
    }
}
