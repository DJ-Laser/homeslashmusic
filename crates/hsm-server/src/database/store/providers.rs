use std::{collections::HashMap, fmt::Display};

use serde::{Deserialize, Serialize};

use crate::{
    config::database::DatabaseConfig,
    database::{
        MissingDatabaseId,
        store::{AlbumId, DatabaseStore, ReleaseId, SongId, TrackGroupId, TrackId},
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

    pub(super) fn sort_track_group_tracks(&mut self, track_group_id: TrackGroupId) {
        if let Some(track_group_tracks) = self.indexes.track_group_tracks.get_mut(&track_group_id) {
            track_group_tracks.sort_by_key(|&track_id| {
                self.tracks.get(track_id).map(|track| {
                    (
                        track.disc_number.unwrap_or(u32::MAX),
                        track.track_number.unwrap_or(u32::MAX),
                    )
                })
            });
        }
    }

    pub(super) fn sort_song_tracks(&mut self, song_id: SongId) {
        let Some(song_tracks) = self.indexes.song_tracks.get_mut(&song_id) else {
            return;
        };

        let override_order = self
            .preference_overrides
            .song_tracks
            .get(&song_id)
            .map(Vec::as_slice);

        Self::sort_by_override_and_priority(song_tracks, override_order, |tid| {
            self.tracks.get(tid).map_or((i32::MIN, 0), |t| {
                (self.provider_priorities.get(&t.provider), 0)
            })
        });
    }

    pub(super) fn sort_release_track_groups(&mut self, release_id: ReleaseId) {
        let Some(release_track_groups) = self.indexes.release_track_groups.get_mut(&release_id)
        else {
            return;
        };

        let override_order = self
            .preference_overrides
            .release_track_groups
            .get(&release_id)
            .map(Vec::as_slice);

        Self::sort_by_override_and_priority(release_track_groups, override_order, |gid| {
            self.track_groups.get(gid).map_or((i32::MIN, 0), |g| {
                (
                    self.provider_priorities.get(&g.provider),
                    self.indexes.track_group_tracks.get(&gid).len(),
                )
            })
        });
    }

    pub(super) fn sort_album_releases(&mut self, album_id: AlbumId) {
        let Some(album_releases) = self.indexes.album_releases.get_mut(&album_id) else {
            return;
        };

        let override_order = self
            .preference_overrides
            .album_releases
            .get(&album_id)
            .map(Vec::as_slice);

        Self::sort_by_override_and_priority(album_releases, override_order, |rid| {
            self.releases.get(rid).map_or((i32::MIN, 0), |r| {
                // Best track-group priority for this release, then canonical track count
                let best_group_prio = self
                    .indexes
                    .release_track_groups
                    .get(&rid)
                    .iter()
                    .filter_map(|&gid| {
                        self.track_groups.get(gid).map(|g| {
                            (
                                self.provider_priorities.get(&g.provider),
                                self.indexes.track_group_tracks.get(&gid).len(),
                            )
                        })
                    })
                    .max()
                    .unwrap_or((i32::MIN, 0));

                (best_group_prio.0, best_group_prio.1.max(r.songs.len()))
            })
        });
    }

    pub fn get_song_preferred_track(
        &self,
        id: SongId,
        provider: Option<&ProviderId>,
    ) -> Result<Option<hsm_ipc::TrackDetails>, MissingDatabaseId> {
        let song_tracks = self.song_tracks(&id);

        let track_id = match provider {
            Some(provider) => song_tracks.iter().copied().find(|&tid| {
                self.tracks
                    .get(tid)
                    .is_some_and(|t| &t.provider == provider)
            }),
            None => song_tracks.first().copied(),
        };

        track_id.map(|tid| self.get_track_details(tid)).transpose()
    }

    pub fn get_release_preferred_track_group(
        &self,
        id: ReleaseId,
        provider: Option<&ProviderId>,
    ) -> Result<Option<hsm_ipc::TrackGroupDetails>, MissingDatabaseId> {
        let release_track_groups = self.release_track_groups(&id);

        let group_id = match provider {
            Some(provider) => release_track_groups.iter().copied().find(|&gid| {
                self.track_groups
                    .get(gid)
                    .is_some_and(|g| &g.provider == provider)
            }),
            None => release_track_groups.first().copied(),
        };

        group_id
            .map(|gid| self.get_track_group_details(gid))
            .transpose()
    }

    pub fn get_album_preferred_track_group(
        &self,
        id: AlbumId,
        provider: Option<&ProviderId>,
    ) -> Result<Option<hsm_ipc::TrackGroupDetails>, MissingDatabaseId> {
        let album_releases = self.album_releases(&id);

        let group_id = match provider {
            Some(provider) => album_releases.iter().find_map(|&rid| {
                self.release_track_groups(&rid)
                    .iter()
                    .copied()
                    .find(|&gid| {
                        self.track_groups
                            .get(gid)
                            .is_some_and(|g| &g.provider == provider)
                    })
            }),
            None => album_releases
                .iter()
                .find_map(|&rid| self.release_track_groups(&rid).first().copied()),
        };

        group_id
            .map(|gid| self.get_track_group_details(gid))
            .transpose()
    }

    pub fn set_song_preferred_tracks(&mut self, id: SongId, track_ids: Vec<TrackId>) {
        let song_tracks = self.song_tracks(&id);
        let valid_tracks: Vec<TrackId> = track_ids
            .into_iter()
            .filter(|tid| song_tracks.contains(tid))
            .collect();

        if valid_tracks.is_empty() {
            self.preference_overrides.song_tracks.remove(&id);
        } else {
            self.preference_overrides
                .song_tracks
                .insert(id, valid_tracks);
        }

        self.sort_song_tracks(id);
    }

    pub fn set_release_preferred_track_groups(
        &mut self,
        id: ReleaseId,
        group_ids: Vec<TrackGroupId>,
    ) {
        let release_track_groups = self.release_track_groups(&id);
        let valid_groups: Vec<TrackGroupId> = group_ids
            .into_iter()
            .filter(|gid| release_track_groups.contains(gid))
            .collect();

        if valid_groups.is_empty() {
            self.preference_overrides.release_track_groups.remove(&id);
        } else {
            self.preference_overrides
                .release_track_groups
                .insert(id, valid_groups);
        }

        self.sort_release_track_groups(id);
    }

    pub fn set_album_preferred_releases(&mut self, id: AlbumId, release_ids: Vec<ReleaseId>) {
        let album_releases = self.album_releases(&id);
        let valid_releases: Vec<ReleaseId> = release_ids
            .into_iter()
            .filter(|rid| album_releases.contains(rid))
            .collect();

        if valid_releases.is_empty() {
            self.preference_overrides.album_releases.remove(&id);
        } else {
            self.preference_overrides
                .album_releases
                .insert(id, valid_releases);
        }

        self.sort_album_releases(id);
    }
}
