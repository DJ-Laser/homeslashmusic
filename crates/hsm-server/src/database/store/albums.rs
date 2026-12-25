use std::{fmt::Display, mem};

use log::error;
use serde::{Deserialize, Serialize};
use slotmap::DenseSlotMap;

use crate::database::store::{
    ArtistCredit, ArtistData, ArtistId, DatabaseStore, Lookup, MissingDatabaseId, MusicBrainzId,
    PlaylistId, releases::ReleaseId,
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
    pub(super) releases: Vec<ReleaseId>,
    pub(super) in_playlists: Vec<PlaylistId>,
}

impl DerivedAlbumData {
    /// Releases for this album.
    pub fn releases(&self) -> &Vec<ReleaseId> {
        &self.releases
    }

    /// Playlists this album is in.
    pub fn in_playlists(&self) -> &Vec<PlaylistId> {
        &self.in_playlists
    }

    pub(super) fn clear(&mut self) {
        self.releases.clear();
        self.in_playlists.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlbumData {
    /// The `MusicBrainzId` for this album.
    pub mbid: Option<MusicBrainzId>,
    /// Album data derrived other database entries.
    #[serde(skip)]
    pub derived: DerivedAlbumData,

    /// Name of the album.
    pub title: String,
    /// The date this album was released.
    pub date: Option<String>,
    /// The genres associated with this album, sorted by relevance.
    pub artists: ArtistCredit,
    pub genres: Vec<String>,
    pub first_release_date: Option<String>,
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
            self.lookup.insert_album(&album, id);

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
        let Some(mbid) = album.mbid else {
            return self.insert_album(album);
        };

        let Some(id) = self.lookup_album(mbid) else {
            return self.insert_album(album);
        };

        let Some(db_album) = self.albums.get_mut(id) else {
            error!(
                "Error updating album with mbid {mbid}: {}",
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
            if let Some(mbid) = album.mbid {
                self.lookup.album.remove(&mbid);
            }

            Self::update_album_links(&mut self.artists, id, &album, true);
        }
    }

    pub fn get_album_summary(
        &self,
        id: AlbumId,
    ) -> Result<hsm_ipc::AlbumSummary, MissingDatabaseId> {
        let album = self.get_album(id)?;

        Ok(hsm_ipc::AlbumSummary {
            id: id.into(),
            mbid: album.mbid.map(Into::into),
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

        let release_ids = album.derived.releases().clone();
        //TODO: sort by preference

        let releases = release_ids
            .into_iter()
            .map(|release_id| {
                let release = self.get_release(release_id)?;
                Ok(hsm_ipc::IdAndName {
                    id: release_id.into(),
                    name: release.title.clone(),
                })
            })
            .collect::<Result<Vec<_>, MissingDatabaseId>>()?;

        Ok(hsm_ipc::AlbumDetails {
            id: id.into(),
            mbid: album.mbid.map(Into::into),
            title: album.title.clone(),
            first_release_date: album.first_release_date.clone(),
            genres: album.genres.clone(),
            artists: album.artists.clone().into(),
            releases,
            in_playlists: album
                .derived
                .in_playlists()
                .iter()
                .copied()
                .map(Into::into)
                .collect(),
        })
    }

    pub fn is_album_single(&self, album: &AlbumData) -> bool {
        !album.derived.releases().is_empty()
            && album.derived.releases().iter().all(|&rid| {
                self.get_release(rid)
                    .is_ok_and(|release| self.is_release_single(release))
            })
    }
}

impl Lookup {
    pub fn insert_album(&mut self, album: &AlbumData, id: AlbumId) {
        if let Some(mbid) = album.mbid {
            self.album.insert(mbid, id);
        }
    }
}
