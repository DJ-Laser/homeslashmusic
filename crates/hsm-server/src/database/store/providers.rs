use std::{collections::HashMap, fmt::Display};

use serde::{Deserialize, Serialize};
use slotmap::DenseSlotMap;

use crate::{
    config::database::DatabaseConfig,
    database::store::{
        AlbumData, AlbumId, DatabaseStore, ReleaseData, ReleaseId, SongData, SongId, TrackData,
        TrackGroupData, TrackGroupId, TrackId,
    },
};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProviderId(String);

impl ProviderId {
    pub(in crate::database) fn from_name(name: String) -> Self {
        Self(name)
    }

    pub fn name(&self) -> &str {
        &self.0
    }
}

impl Display for ProviderId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl From<ProviderId> for hsm_ipc::ProviderId {
    fn from(value: ProviderId) -> Self {
        Self(value.0)
    }
}

impl From<hsm_ipc::ProviderId> for ProviderId {
    fn from(value: hsm_ipc::ProviderId) -> Self {
        Self(value.0)
    }
}

impl PartialEq<hsm_ipc::ProviderId> for ProviderId {
    fn eq(&self, other: &hsm_ipc::ProviderId) -> bool {
        self.0 == other.0
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProviderPriorities {
    priorities: HashMap<ProviderId, i32>,
}

impl ProviderPriorities {
    pub fn from_config(config: &DatabaseConfig) -> Self {
        Self {
            priorities: config
                .providers
                .iter()
                .map(|(name, config)| (ProviderId(name.clone()), config.priority))
                .collect(),
        }
    }

    pub fn get(&self, provider: &ProviderId) -> i32 {
        self.priorities.get(provider).copied().unwrap_or(0)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PreferrenceOverrides {
    /// Custom track ordering per song (missing IDs fall back to provider priority).
    pub song_tracks: HashMap<SongId, Vec<TrackId>>,
    /// Custom track-group ordering per release.
    pub release_track_groups: HashMap<ReleaseId, Vec<TrackGroupId>>,
    /// Custom release edition ordering per album.
    pub album_releases: HashMap<AlbumId, Vec<ReleaseId>>,
}

impl DatabaseStore {
    fn sort_by_override_and_priority<Id, P>(
        items: &mut [Id],
        override_order: Option<&[Id]>,
        mut priority_fn: P,
    ) where
        Id: Copy + Eq,
        P: FnMut(Id) -> (i32, usize), // (provider_priority, completeness_score)
    {
        items.sort_by(|&a, &b| {
            let pos_a = override_order.and_then(|o| o.iter().position(|&id| id == a));
            let pos_b = override_order.and_then(|o| o.iter().position(|&id| id == b));

            match (pos_a, pos_b) {
                (Some(ia), Some(ib)) => ia.cmp(&ib),
                (None, None) => priority_fn(b).cmp(&priority_fn(a)),

                //
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
            }
        });
    }

    pub(super) fn sort_song_tracks(
        song_id: SongId,
        tracks: &DenseSlotMap<TrackId, TrackData>,
        songs: &mut DenseSlotMap<SongId, SongData>,
        preference_overrides: &PreferrenceOverrides,
        provider_priorities: &ProviderPriorities,
    ) {
        let Some(song) = songs.get_mut(song_id) else {
            return;
        };

        let override_order = preference_overrides
            .song_tracks
            .get(&song_id)
            .map(Vec::as_slice);

        Self::sort_by_override_and_priority(&mut song.derived.tracks, override_order, |tid| {
            tracks
                .get(tid)
                .map_or((i32::MIN, 0), |t| (provider_priorities.get(&t.provider), 0))
        });
    }

    pub(super) fn sort_release_track_groups(
        release_id: ReleaseId,
        track_groups: &DenseSlotMap<TrackGroupId, TrackGroupData>,
        releases: &mut DenseSlotMap<ReleaseId, ReleaseData>,
        albums: &mut DenseSlotMap<AlbumId, AlbumData>,
        preference_overrides: &PreferrenceOverrides,
        provider_priorities: &ProviderPriorities,
    ) {
        let Some(release) = releases.get_mut(release_id) else {
            return;
        };

        let album_id = release.album;
        let override_order = preference_overrides
            .release_track_groups
            .get(&release_id)
            .map(Vec::as_slice);

        Self::sort_by_override_and_priority(
            &mut release.derived.track_groups,
            override_order,
            |gid| {
                track_groups.get(gid).map_or((i32::MIN, 0), |g| {
                    (provider_priorities.get(&g.provider), g.derived.tracks.len())
                })
            },
        );

        Self::sort_album_releases(
            album_id,
            track_groups,
            releases,
            albums,
            preference_overrides,
            provider_priorities,
        );
    }

    pub(super) fn sort_album_releases(
        album_id: AlbumId,
        track_groups: &DenseSlotMap<TrackGroupId, TrackGroupData>,
        releases: &DenseSlotMap<ReleaseId, ReleaseData>,
        albums: &mut DenseSlotMap<AlbumId, AlbumData>,
        preference_overrides: &PreferrenceOverrides,
        provider_priorities: &ProviderPriorities,
    ) {
        let Some(album) = albums.get_mut(album_id) else {
            return;
        };

        let override_order = preference_overrides
            .album_releases
            .get(&album_id)
            .map(Vec::as_slice);

        Self::sort_by_override_and_priority(&mut album.derived.releases, override_order, |rid| {
            releases.get(rid).map_or((i32::MIN, 0), |r| {
                // Best track-group priority for this release, then canonical track count
                let best_group_prio = r
                    .derived
                    .track_groups
                    .iter()
                    .filter_map(|&gid| track_groups.get(gid))
                    .map(|g| (provider_priorities.get(&g.provider), g.derived.tracks.len()))
                    .max()
                    .unwrap_or((i32::MIN, 0));

                (best_group_prio.0, best_group_prio.1.max(r.songs.len()))
            })
        });
    }
}
