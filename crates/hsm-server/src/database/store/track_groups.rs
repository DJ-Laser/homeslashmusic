use std::{fmt::Display, mem};

use log::error;
use serde::{Deserialize, Serialize};
use slotmap::DenseSlotMap;

use crate::database::{
    sources::{ProviderId, TrackGroupLocation},
    store::{
        AlbumData, AlbumId, ArtistCredit, ArtistData, ArtistId, DatabaseStore, Lookup,
        MissingDatabaseId, PlaylistId, TrackId,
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

    /// The album this track group is for.
    pub album: Option<AlbumId>,

    /// Name of the track group.
    pub title: String,
    /// The total number of tracks included in this track group.
    pub track_count: Option<u32>,

    pub artists: ArtistCredit,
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
        self.track_groups.insert_with_key(|id| {
            self.lookup
                .insert_track_group(track_group.location.clone(), id);

            Self::update_track_group_links(
                &mut self.albums,
                &mut self.artists,
                id,
                &track_group,
                false,
            );

            track_group
        })
    }

    pub(super) fn update_track_group_links(
        albums: &mut DenseSlotMap<AlbumId, AlbumData>,
        artists: &mut DenseSlotMap<ArtistId, ArtistData>,
        id: TrackGroupId,
        track_group: &TrackGroupData,
        remove: bool,
    ) {
        if let Some(album_id) = track_group.album
            && let Some(album) = albums.get_mut(album_id)
        {
            if remove {
                album
                    .derived
                    .track_groups
                    .retain(|stored_id| *stored_id != id);
            } else if !album.derived.track_groups.contains(&id) {
                album.derived.track_groups.push(id);
            }
        }

        for artist_id in track_group.artists.ids() {
            let Some(artist) = artists.get_mut(*artist_id) else {
                continue;
            };

            if remove {
                artist
                    .derived
                    .track_groups
                    .retain(|stored_id| *stored_id != id);
            } else if !artist.derived.track_groups.contains(&id) {
                artist.derived.track_groups.push(id);
            }
        }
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

        Self::update_track_group_links(
            &mut self.albums,
            &mut self.artists,
            id,
            db_track_group,
            true,
        );

        let old_track_group = mem::replace(db_track_group, track_group);
        db_track_group.derived = old_track_group.derived;

        Self::update_track_group_links(
            &mut self.albums,
            &mut self.artists,
            id,
            db_track_group,
            false,
        );

        id
    }

    pub fn remove_track_group(&mut self, id: TrackGroupId) {
        if let Some(track_group) = self.track_groups.remove(id) {
            self.lookup.track_group.remove(&track_group.location);

            Self::update_track_group_links(
                &mut self.albums,
                &mut self.artists,
                id,
                &track_group,
                true,
            );
        }
    }
}

impl Lookup {
    pub fn insert_track_group(&mut self, location: TrackGroupLocation, id: TrackGroupId) {
        self.track_group.insert(location, id);
    }
}

impl DatabaseStore {
    pub fn track_group_summary(
        &self,
        id: TrackGroupId,
        track_group: &TrackGroupData,
    ) -> hsm_ipc::TrackGroupSummary {
        let album = track_group.album.and_then(|album_id| {
            self.get_album(album_id)
                .inspect_err(|err| error!("Failed to resolve album for track {id}: {err}"))
                .ok()
                .map(|album| (album_id.into(), album.title.clone()))
        });

        hsm_ipc::TrackGroupSummary {
            id: id.into(),
            provider: track_group.provider.clone().into(),
            source: track_group.location.clone().into(),
            title: track_group.title.clone(),
            track_count: track_group.track_count,
            artists: track_group.artists.clone().into(),
            album,
        }
    }

    pub fn get_track_group_details(
        &self,
        id: TrackGroupId,
    ) -> Result<hsm_ipc::TrackGroupDetails, MissingDatabaseId> {
        let track_group = self.get_track_group(id)?;

        let album = track_group.album.and_then(|album_id| {
            self.get_album(album_id)
                .inspect_err(|err| error!("Failed to resolve album for track group {id}: {err}"))
                .ok()
                .map(|album| Self::album_summary(album_id, album))
        });

        let mut tracks: Vec<_> = track_group
            .derived
            .tracks
            .iter()
            .filter_map(|&track_id| {
                self.get_track(track_id)
                    .inspect_err(|err| {
                        error!("Failed to resolve track for track group {id}: {err}");
                    })
                    .ok()
                    .map(|track| self.track_summary(track_id, track))
            })
            .collect();
        tracks.sort_by(|a, b| {
            a.track_number
                .unwrap_or(u32::MAX)
                .cmp(&b.track_number.unwrap_or(u32::MAX))
                .then_with(|| a.title.cmp(&b.title))
        });

        let in_playlists = track_group
            .derived
            .in_playlists
            .iter()
            .filter_map(|&playlist_id| {
                self.get_playlist(playlist_id)
                    .inspect_err(|err| {
                        error!("Failed to resolve playlist for track group {id}: {err}");
                    })
                    .ok()
                    .map(|playlist| Self::playlist_summary(playlist_id, playlist))
            })
            .collect();

        Ok(hsm_ipc::TrackGroupDetails {
            id: id.into(),
            provider: track_group.provider.clone().into(),
            source: track_group.location.clone().into(),
            title: track_group.title.clone(),
            track_count: track_group.track_count,
            artists: track_group.artists.clone().into(),
            album,
            tracks,
            in_playlists,
        })
    }
}
