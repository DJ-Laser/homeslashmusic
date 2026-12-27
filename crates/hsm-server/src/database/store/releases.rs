use std::fmt::Display;

use hsm_ipc::MusicBrainzId;
use hsm_server_macros::Indexable;
use log::error;
use serde::{Deserialize, Serialize};

use crate::database::store::{
    AlbumId, ArtistCredit, DatabaseStore, EntityIndexes, MissingDatabaseId, SongId,
};

slotmap::new_key_type! {
    pub struct ReleaseId;
}

impl Display for ReleaseId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.as_ffi())
    }
}

#[derive(Debug, Clone, Indexable, Serialize, Deserialize)]
#[indexable(id = ReleaseId, indexes = EntityIndexes)]
pub struct ReleaseData {
    /// The musicbrainz Release id for this release.
    #[indexable(container = release_by_mbid)]
    pub mbid: Option<MusicBrainzId>,

    /// The album this release is for.
    #[indexable(container = album_releases)]
    pub album: AlbumId,
    /// Songs included in this release.
    #[indexable(container = song_in_releases)]
    pub songs: Vec<SongId>,

    /// Name of the release.
    pub title: String,
    #[indexable(container = artist_releases)]
    pub artists: ArtistCredit,
    pub release_date: Option<String>,
}

impl DatabaseStore {
    pub fn get_release(&self, id: ReleaseId) -> Result<&ReleaseData, MissingDatabaseId> {
        self.releases.get(id).ok_or(MissingDatabaseId::Release(id))
    }

    pub fn lookup_release(&self, mbid: MusicBrainzId) -> Option<ReleaseId> {
        self.indexes.release_by_mbid.get(&mbid)
    }

    fn insert_release(&mut self, release: ReleaseData) -> ReleaseId {
        self.releases.insert(release, &mut self.indexes)
    }

    pub fn update_or_insert_release(&mut self, release: ReleaseData) -> ReleaseId {
        let Some(mbid) = release.mbid else {
            return self.insert_release(release);
        };

        let Some(id) = self.lookup_release(mbid) else {
            return self.insert_release(release);
        };

        if self
            .releases
            .update(id, release, &mut self.indexes)
            .is_none()
        {
            error!(
                "Error updating release with mbid {mbid}: {}",
                MissingDatabaseId::Release(id)
            );
        };

        id
    }

    pub fn remove_release(&mut self, id: ReleaseId) {
        self.releases.remove(id, &mut self.indexes);
        self.preference_overrides.release_track_groups.remove(&id);
    }

    pub fn get_release_summary(
        &self,
        id: ReleaseId,
    ) -> Result<hsm_ipc::ReleaseSummary, MissingDatabaseId> {
        let release = self.get_release(id)?;
        let album = self.get_album(release.album)?;

        Ok(hsm_ipc::ReleaseSummary {
            id: id.into(),
            title: release.title.clone(),
            release_date: release.release_date.clone(),
            artists: release.artists.clone().into(),
            album: hsm_ipc::IdAndName {
                id: release.album.into(),
                name: album.title.clone(),
            },
            track_count: u32::try_from(release.songs.len())
                .ok()
                .filter(|&count| count > 0),
        })
    }

    pub fn get_release_details(
        &self,
        id: ReleaseId,
    ) -> Result<hsm_ipc::ReleaseDetails, MissingDatabaseId> {
        let release = self.get_release(id)?;
        let album = self.get_album(release.album)?;

        let track_groups = self.indexes.release_track_groups.get(&id);

        let songs = release
            .songs
            .iter()
            .map(|&song_id| {
                let song = self.get_song(song_id)?;
                Ok(hsm_ipc::IdAndName {
                    id: song_id.into(),
                    name: song.title.clone(),
                })
            })
            .collect::<Result<Vec<_>, MissingDatabaseId>>()?;

        Ok(hsm_ipc::ReleaseDetails {
            id: id.into(),
            title: release.title.clone(),
            release_date: release.release_date.clone(),
            artists: release.artists.clone().into(),
            album: hsm_ipc::IdAndName {
                id: release.album.into(),
                name: album.title.clone(),
            },
            track_count: u32::try_from(release.songs.len())
                .ok()
                .filter(|&count| count > 0),
            track_groups: track_groups.into_iter().copied().map(Into::into).collect(),
            songs,
            in_playlists: self
                .indexes
                .release_in_playlists
                .get(&id)
                .iter()
                .copied()
                .map(Into::into)
                .collect(),
        })
    }

    pub fn is_release_single(release: &ReleaseData) -> bool {
        release.songs.len() == 1
    }
}
