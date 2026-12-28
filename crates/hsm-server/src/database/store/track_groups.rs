use std::fmt::Display;

use hsm_server_macros::Indexable;
use log::error;
use serde::{Deserialize, Serialize};

use crate::database::{
    sources::TrackGroupLocation,
    store::{DatabaseStore, EntityIndexes, MissingDatabaseId, ProviderId, ReleaseId},
};

slotmap::new_key_type! {
    pub struct TrackGroupId;
}

impl Display for TrackGroupId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.as_ffi())
    }
}

#[derive(Debug, Clone, Indexable, Serialize, Deserialize)]
#[indexable(id = TrackGroupId, indexes = EntityIndexes)]
pub struct TrackGroupData {
    /// The name of the this track group's provider.
    pub provider: ProviderId,
    /// The location of this track group.
    #[indexable(container = track_group_by_location)]
    pub location: TrackGroupLocation,

    /// The release this track group is for.
    #[indexable(container = release_track_groups)]
    pub release: ReleaseId,
}

impl DatabaseStore {
    pub fn get_track_group(&self, id: TrackGroupId) -> Result<&TrackGroupData, MissingDatabaseId> {
        self.track_groups
            .get(id)
            .ok_or(MissingDatabaseId::TrackGroup(id))
    }

    pub fn lookup_track_group(&self, location: &TrackGroupLocation) -> Option<TrackGroupId> {
        self.track_group_by_location(location)
    }

    fn on_track_group_changed(&mut self, release_id: Option<ReleaseId>) {
        if let Some(release_id) = release_id {
            self.sort_release_track_groups(release_id);
        }
    }

    fn insert_track_group(&mut self, track_group: TrackGroupData) -> TrackGroupId {
        let release_id = track_group.release;

        let id = self.track_groups.insert(track_group, &mut self.indexes);
        self.on_track_group_changed(Some(release_id));

        id
    }

    pub fn update_or_insert_track_group(&mut self, track_group: TrackGroupData) -> TrackGroupId {
        let Some(id) = self.lookup_track_group(&track_group.location) else {
            return self.insert_track_group(track_group);
        };

        let new_release = track_group.release;

        let Some(old_group) = self.track_groups.update(id, track_group, &mut self.indexes) else {
            error!(
                "Error updating track group: {}",
                MissingDatabaseId::TrackGroup(id)
            );
            return id;
        };

        self.on_track_group_changed(Some(new_release));
        self.on_track_group_changed(
            (old_group.release != new_release).then_some(old_group.release),
        );

        id
    }

    pub fn remove_track_group(&mut self, id: TrackGroupId) {
        if let Some(removed) = self.track_groups.remove(id, &mut self.indexes) {
            self.on_track_group_changed(Some(removed.release));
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

        let mut tracks: Vec<hsm_ipc::TrackDetails> = self
            .indexes
            .track_group_tracks
            .get(&id)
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
