use std::{fmt::Display, mem};

use hsm_ipc::MusicBrainzId;
use log::error;
use serde::{Deserialize, Serialize};
use slotmap::DenseSlotMap;

use crate::database::store::{
    AlbumData, AlbumId, ArtistCredit, ArtistData, ArtistId, DatabaseStore, Lookup,
    MissingDatabaseId, PlaylistId, PreferrenceOverrides, ProviderPriorities, SongData, SongId,
    TrackData, TrackGroupData, TrackGroupId, TrackId,
};

slotmap::new_key_type! {
    pub struct ReleaseId;
}

impl Display for ReleaseId {
    #[expect(
        clippy::use_debug,
        reason = "slotmap debug formats as \"{idx}v{gen}\", which is a good key representation"
    )]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, Default)]
pub struct DerivedReleaseData {
    pub(super) track_groups: Vec<TrackGroupId>,
    pub(super) in_playlists: Vec<PlaylistId>,
}

impl DerivedReleaseData {
    /// Tracks in this release.
    pub fn track_groups(&self) -> &Vec<TrackGroupId> {
        &self.track_groups
    }

    /// Playlists this release is in.
    pub fn in_playlists(&self) -> &Vec<PlaylistId> {
        &self.in_playlists
    }

    pub(super) fn clear(&mut self) {
        self.track_groups.clear();
        self.in_playlists.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseData {
    /// The MusicBrainz Release id for this release.
    pub mbid: Option<MusicBrainzId>,

    /// Release data derrived other database entries.
    #[serde(skip)]
    pub derived: DerivedReleaseData,

    /// The album this release is for.
    pub album: AlbumId,
    /// Songs included in this release.
    pub songs: Vec<SongId>,

    /// Name of the release.
    pub title: String,
    pub artists: ArtistCredit,
    pub release_date: Option<String>,
}

impl DatabaseStore {
    pub fn get_release(&self, id: ReleaseId) -> Result<&ReleaseData, MissingDatabaseId> {
        self.releases.get(id).ok_or(MissingDatabaseId::Release(id))
    }

    pub fn lookup_release(&self, mbid: MusicBrainzId) -> Option<ReleaseId> {
        self.lookup.release.get(&mbid).copied()
    }

    fn insert_release(&mut self, release: ReleaseData) -> ReleaseId {
        let id = self.releases.insert_with_key(|id| {
            self.lookup.insert_release(&release, id);
            release
        });

        if let Some(inserted) = self.releases.get(id) {
            Self::update_release_links(
                &self.tracks,
                &self.track_groups,
                &mut self.songs,
                &self.releases,
                &mut self.albums,
                &mut self.artists,
                &self.preference_overrides,
                &self.provider_priorities,
                id,
                inserted,
                false,
            );
        }

        id
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Best solution until rust supports partially borrowing methods"
    )]
    pub(super) fn update_release_links(
        tracks: &DenseSlotMap<TrackId, TrackData>,
        track_groups: &DenseSlotMap<TrackGroupId, TrackGroupData>,
        songs: &mut DenseSlotMap<SongId, SongData>,
        releases: &DenseSlotMap<ReleaseId, ReleaseData>,
        albums: &mut DenseSlotMap<AlbumId, AlbumData>,
        artists: &mut DenseSlotMap<ArtistId, ArtistData>,
        preference_overrides: &PreferrenceOverrides,
        provider_priorities: &ProviderPriorities,
        id: ReleaseId,
        release: &ReleaseData,
        remove: bool,
    ) {
        if let Some(album) = albums.get_mut(release.album) {
            if remove {
                album.derived.releases.retain(|stored_id| *stored_id != id);
            } else if !album.derived.releases.contains(&id) {
                album.derived.releases.push(id);
            }
        }

        for &song_id in &release.songs {
            Self::refresh_song_release_album_links(songs, tracks, track_groups, releases, song_id);
        }

        for artist_id in release.artists.ids() {
            let Some(artist) = artists.get_mut(*artist_id) else {
                continue;
            };

            if remove {
                artist.derived.releases.retain(|stored_id| *stored_id != id);
            } else if !artist.derived.releases.contains(&id) {
                artist.derived.releases.push(id);
            }
        }

        for &group_id in &release.derived.track_groups {
            let Some(group) = track_groups.get(group_id) else {
                continue;
            };

            for &track_id in &group.derived.tracks {
                if let Some(track) = tracks.get(track_id) {
                    Self::refresh_song_release_album_links(
                        songs,
                        tracks,
                        track_groups,
                        releases,
                        track.song,
                    );
                }
            }
        }

        Self::sort_album_releases(
            release.album,
            track_groups,
            releases,
            albums,
            preference_overrides,
            provider_priorities,
        );
    }

    pub fn update_or_insert_release(&mut self, release: ReleaseData) -> ReleaseId {
        let Some(mbid) = release.mbid else {
            return self.insert_release(release);
        };

        let Some(id) = self.lookup_release(mbid) else {
            return self.insert_release(release);
        };

        let Some(db_release) = self.releases.get_mut(id) else {
            error!(
                "Error updating release with mbid {mbid}: {}",
                MissingDatabaseId::Release(id)
            );

            return self.insert_release(release);
        };

        let mut old_release = mem::replace(db_release, release);
        db_release.derived = mem::take(&mut old_release.derived);

        Self::update_release_links(
            &self.tracks,
            &self.track_groups,
            &mut self.songs,
            &self.releases,
            &mut self.albums,
            &mut self.artists,
            &self.preference_overrides,
            &self.provider_priorities,
            id,
            &old_release,
            true,
        );

        if let Some(updated_release) = self.releases.get(id) {
            Self::update_release_links(
                &self.tracks,
                &self.track_groups,
                &mut self.songs,
                &self.releases,
                &mut self.albums,
                &mut self.artists,
                &self.preference_overrides,
                &self.provider_priorities,
                id,
                updated_release,
                false,
            );
        }

        id
    }

    pub fn remove_release(&mut self, id: ReleaseId) {
        if let Some(release) = self.releases.remove(id) {
            if let Some(mbid) = release.mbid {
                self.lookup.release.remove(&mbid);
            }

            Self::update_release_links(
                &self.tracks,
                &self.track_groups,
                &mut self.songs,
                &self.releases,
                &mut self.albums,
                &mut self.artists,
                &self.preference_overrides,
                &self.provider_priorities,
                id,
                &release,
                true,
            );
        }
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

        let track_groups = release.derived.track_groups().clone();
        //TODO: Sort by preference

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
            track_groups: track_groups.into_iter().map(Into::into).collect(),
            songs,
            in_playlists: release
                .derived
                .in_playlists()
                .iter()
                .copied()
                .map(Into::into)
                .collect(),
        })
    }

    pub fn is_release_single(&self, release: &ReleaseData) -> bool {
        release.songs.len() == 1
    }
}

impl Lookup {
    pub fn insert_release(&mut self, release: &ReleaseData, id: ReleaseId) {
        if let Some(mbid) = release.mbid {
            self.release.insert(mbid, id);
        }
    }
}
