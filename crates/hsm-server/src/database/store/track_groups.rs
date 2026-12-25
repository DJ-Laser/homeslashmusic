use std::{fmt::Display, mem};

use log::error;
use serde::{Deserialize, Serialize};
use slotmap::DenseSlotMap;

use crate::database::{
    sources::TrackGroupLocation,
    store::{
        AlbumData, AlbumId, DatabaseStore, Lookup, MissingDatabaseId, PlaylistId,
        PreferrenceOverrides, ProviderId, ProviderPriorities, SongData, SongId, TrackData, TrackId,
        releases::{ReleaseData, ReleaseId},
    },
};

slotmap::new_key_type! {
    pub struct TrackGroupId;
}

impl Display for TrackGroupId {
    #[expect(
        clippy::use_debug,
        reason = "slotmap debug formats as \"{idx}v{gen}\", which is a good key representation"
    )]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, Default)]
pub struct DerivedTrackGroupData {
    pub(super) tracks: Vec<TrackId>,
    pub(super) in_playlists: Vec<PlaylistId>,
}

impl DerivedTrackGroupData {
    /// Tracks in this track group.
    pub fn tracks(&self) -> &Vec<TrackId> {
        &self.tracks
    }

    /// Playlists this track group is in.
    pub fn in_playlists(&self) -> &Vec<PlaylistId> {
        &self.in_playlists
    }

    pub(super) fn clear(&mut self) {
        self.tracks.clear();
        self.in_playlists.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackGroupData {
    /// The name of the this track group's provider.
    pub provider: ProviderId,
    /// The location of this track group.
    pub location: TrackGroupLocation,
    /// Track group data derrived other database entries.
    #[serde(skip)]
    pub derived: DerivedTrackGroupData,

    /// The release this track group is for.
    pub release: ReleaseId,
}

impl DatabaseStore {
    pub fn get_track_group(&self, id: TrackGroupId) -> Result<&TrackGroupData, MissingDatabaseId> {
        self.track_groups
            .get(id)
            .ok_or(MissingDatabaseId::TrackGroup(id))
    }

    pub fn lookup_track_group(&self, location: &TrackGroupLocation) -> Option<TrackGroupId> {
        self.lookup.track_group.get(location).copied()
    }

    fn insert_track_group(&mut self, track_group: TrackGroupData) -> TrackGroupId {
        let id = self.track_groups.insert_with_key(|id| {
            self.lookup.insert_track_group(&track_group, id);
            track_group
        });

        if let Some(inserted) = self.track_groups.get(id) {
            Self::update_track_group_links(
                &self.tracks,
                &self.track_groups,
                &mut self.songs,
                &mut self.releases,
                &mut self.albums,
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
    pub(super) fn update_track_group_links(
        tracks: &DenseSlotMap<TrackId, TrackData>,
        track_groups: &DenseSlotMap<TrackGroupId, TrackGroupData>,
        songs: &mut DenseSlotMap<SongId, SongData>,
        releases: &mut DenseSlotMap<ReleaseId, ReleaseData>,
        albums: &mut DenseSlotMap<AlbumId, AlbumData>,
        preference_overrides: &PreferrenceOverrides,
        provider_priorities: &ProviderPriorities,
        id: TrackGroupId,
        track_group: &TrackGroupData,
        remove: bool,
    ) {
        if let Some(release) = releases.get_mut(track_group.release) {
            if remove {
                release
                    .derived
                    .track_groups
                    .retain(|stored_id| *stored_id != id);
            } else if !release.derived.track_groups.contains(&id) {
                release.derived.track_groups.push(id);
            }
        }

        for &track_id in &track_group.derived.tracks {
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

        Self::sort_release_track_groups(
            track_group.release,
            track_groups,
            releases,
            albums,
            preference_overrides,
            provider_priorities,
        );
    }

    pub fn update_or_insert_track_group(&mut self, track_group: TrackGroupData) -> TrackGroupId {
        let Some(id) = self.lookup_track_group(&track_group.location) else {
            return self.insert_track_group(track_group);
        };

        let Some(db_track_group) = self.track_groups.get_mut(id) else {
            error!(
                "Error updating track group with location {}: {}",
                track_group.location,
                MissingDatabaseId::TrackGroup(id)
            );

            return self.insert_track_group(track_group);
        };

        let mut old_track_group = mem::replace(db_track_group, track_group);
        db_track_group.derived = mem::take(&mut old_track_group.derived);

        Self::update_track_group_links(
            &self.tracks,
            &self.track_groups,
            &mut self.songs,
            &mut self.releases,
            &mut self.albums,
            &self.preference_overrides,
            &self.provider_priorities,
            id,
            &old_track_group,
            true,
        );

        if let Some(updated_track_group) = self.track_groups.get(id) {
            Self::update_track_group_links(
                &self.tracks,
                &self.track_groups,
                &mut self.songs,
                &mut self.releases,
                &mut self.albums,
                &self.preference_overrides,
                &self.provider_priorities,
                id,
                updated_track_group,
                false,
            );
        }

        id
    }

    pub fn remove_track_group(&mut self, id: TrackGroupId) {
        if let Some(track_group) = self.track_groups.remove(id) {
            self.lookup.track_group.remove(&track_group.location);

            Self::update_track_group_links(
                &self.tracks,
                &self.track_groups,
                &mut self.songs,
                &mut self.releases,
                &mut self.albums,
                &self.preference_overrides,
                &self.provider_priorities,
                id,
                &track_group,
                true,
            );
        }
    }

    pub fn get_track_group_id_bundle(
        &self,
        id: TrackGroupId,
    ) -> Result<hsm_ipc::TrackGroupIdBundle, MissingDatabaseId> {
        let track_group = self.get_track_group(id)?;
        let release = self.get_release(track_group.release)?;
        let album = self.get_album(release.album)?;

        Ok(hsm_ipc::TrackGroupIdBundle {
            id: id.into(),
            relase: hsm_ipc::IdAndName {
                id: track_group.release.into(),
                name: release.title.clone(),
            },
            album: hsm_ipc::IdAndName {
                id: release.album.into(),
                name: album.title.clone(),
            },
        })
    }

    pub fn get_track_group_details(
        &self,
        id: TrackGroupId,
    ) -> Result<hsm_ipc::TrackGroupDetails, MissingDatabaseId> {
        let track_group = self.get_track_group(id)?;
        let release = self.get_release(track_group.release)?;

        let mut tracks: Vec<hsm_ipc::TrackDetails> = track_group
            .derived
            .tracks()
            .iter()
            .map(|&track_id| self.get_track_details(track_id))
            .collect::<Result<_, _>>()?;

        tracks.sort_by_key(|track| {
            (
                track.disc_number.unwrap_or(u32::MAX),
                track.track_number.unwrap_or(u32::MAX),
            )
        });

        Ok(hsm_ipc::TrackGroupDetails {
            id: id.into(),
            provider: track_group.provider.clone().into(),
            source: track_group.location.clone().into(),
            release: self.get_release_summary(track_group.release)?,
            track_count: u32::try_from(release.songs.len())
                .ok()
                .filter(|&count| count > 0),
            tracks,
        })
    }
}

impl Lookup {
    pub fn insert_track_group(&mut self, track_group: &TrackGroupData, id: TrackGroupId) {
        self.track_group.insert(track_group.location.clone(), id);
    }
}
