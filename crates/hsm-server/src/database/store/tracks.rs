use std::{
    fmt::{Debug, Display},
    mem,
    time::Duration,
};

use log::error;
use serde::{Deserialize, Serialize};
use slotmap::DenseSlotMap;

use crate::database::{
    sources::TrackLocation,
    store::{
        AlbumData, AlbumId, DatabaseStore, Lookup, MissingDatabaseId, PreferrenceOverrides,
        ProviderId, ProviderPriorities, SongData, SongId, TrackGroupData, TrackGroupId,
        releases::{ReleaseData, ReleaseId},
    },
};

slotmap::new_key_type! {
    pub struct TrackId;
}

impl Display for TrackId {
    #[expect(
        clippy::use_debug,
        reason = "slotmap debug formats as \"{idx}v{gen}\", which is a good key representation"
    )]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayGain {
    /// Single track gain in decibels.
    pub track_gain: Option<f32>,
    /// Single track amplitude in linear 0..1.
    pub track_peak: Option<f32>,
    /// Full album gain in decibels.
    pub album_gain: Option<f32>,
    /// Full album amplitude in linear 0..1.
    pub album_peak: Option<f32>,
}

impl ReplayGain {
    fn get_values(
        preferred_gain: Option<f32>,
        preferred_peak: Option<f32>,
        fallback_gain: Option<f32>,
        fallback_peak: Option<f32>,
    ) -> Option<(f32, Option<f32>)> {
        let (gain, peak) = if let Some(gain) = preferred_gain {
            (gain, preferred_peak)
        } else {
            let gain = fallback_gain?;
            (gain, fallback_peak)
        };

        let peak = peak.filter(|&p| p > 0.0);
        Some((gain, peak))
    }

    /// Get the track `(gain, peak)`, falling back to album values.
    pub fn get_track_values(&self) -> Option<(f32, Option<f32>)> {
        Self::get_values(
            self.track_gain,
            self.track_peak,
            self.album_gain,
            self.album_peak,
        )
    }

    /// Get the album `(gain, peak)` falling back to track values.
    pub fn get_album_values(&self) -> Option<(f32, Option<f32>)> {
        Self::get_values(
            self.album_gain,
            self.album_peak,
            self.track_gain,
            self.track_peak,
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackData {
    /// The name of the this track's provider.
    pub provider: ProviderId,
    /// The location of this track's audio data.
    pub location: TrackLocation,

    /// The song this track is audio for.
    pub song: SongId,
    /// The track group this track is in.
    pub track_group: Option<TrackGroupId>,

    /// The length of this track.
    pub length: Duration,
    /// The track number of this track.
    pub track_number: Option<u32>,
    /// The disc number of this track.
    pub disc_number: Option<u32>,

    pub replay_gain: ReplayGain,
}

impl DatabaseStore {
    pub fn get_track(&self, id: TrackId) -> Result<&TrackData, MissingDatabaseId> {
        self.tracks.get(id).ok_or(MissingDatabaseId::Track(id))
    }

    pub fn lookup_track(&self, location: &TrackLocation) -> Option<TrackId> {
        self.lookup.track.get(location).copied()
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Best solution until rust supports partially borrowing methods"
    )]
    pub(super) fn update_track_links(
        tracks: &DenseSlotMap<TrackId, TrackData>,
        track_groups: &mut DenseSlotMap<TrackGroupId, TrackGroupData>,
        songs: &mut DenseSlotMap<SongId, SongData>,
        releases: &mut DenseSlotMap<ReleaseId, ReleaseData>,
        albums: &mut DenseSlotMap<AlbumId, AlbumData>,
        preference_overrides: &PreferrenceOverrides,
        provider_priorities: &ProviderPriorities,
        id: TrackId,
        track: &TrackData,
        remove: bool,
    ) {
        if let Some(song) = songs.get_mut(track.song) {
            if remove {
                song.derived.tracks.retain(|stored_id| *stored_id != id);
            } else if !song.derived.tracks.contains(&id) {
                song.derived.tracks.push(id);
            }

            Self::sort_song_tracks(
                track.song,
                tracks,
                songs,
                preference_overrides,
                provider_priorities,
            );
        }

        if let Some(track_group_id) = track.track_group
            && let Some(track_group) = track_groups.get_mut(track_group_id)
        {
            if remove {
                track_group
                    .derived
                    .tracks
                    .retain(|stored_id| *stored_id != id);
            } else if !track_group.derived.tracks.contains(&id) {
                track_group.derived.tracks.push(id);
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

        Self::refresh_song_release_album_links(songs, tracks, track_groups, releases, track.song);
    }

    fn insert_track(&mut self, track: TrackData) -> TrackId {
        let id = self.tracks.insert_with_key(|id| {
            self.lookup.insert_track(&track, id);

            track
        });

        if let Some(inserted) = self.tracks.get(id) {
            Self::update_track_links(
                &self.tracks,
                &mut self.track_groups,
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

    pub fn update_or_insert_track(&mut self, track: TrackData) -> TrackId {
        let Some(id) = self.lookup_track(&track.location) else {
            return self.insert_track(track);
        };

        let Some(db_track) = self.tracks.get_mut(id) else {
            error!(
                "Error updating track with location {}: {}",
                track.location,
                MissingDatabaseId::Track(id)
            );

            return self.insert_track(track);
        };

        let old_track = mem::replace(db_track, track);

        Self::update_track_links(
            &self.tracks,
            &mut self.track_groups,
            &mut self.songs,
            &mut self.releases,
            &mut self.albums,
            &self.preference_overrides,
            &self.provider_priorities,
            id,
            &old_track,
            true,
        );

        if let Some(updated_track) = self.tracks.get(id) {
            Self::update_track_links(
                &self.tracks,
                &mut self.track_groups,
                &mut self.songs,
                &mut self.releases,
                &mut self.albums,
                &self.preference_overrides,
                &self.provider_priorities,
                id,
                updated_track,
                false,
            );
        }

        id
    }

    pub fn remove_track(&mut self, id: TrackId) {
        if let Some(track) = self.tracks.remove(id) {
            self.lookup.track.remove(&track.location);

            Self::update_track_links(
                &self.tracks,
                &mut self.track_groups,
                &mut self.songs,
                &mut self.releases,
                &mut self.albums,
                &self.preference_overrides,
                &self.provider_priorities,
                id,
                &track,
                true,
            );
        }
    }

    pub fn get_track_details(
        &self,
        id: TrackId,
    ) -> Result<hsm_ipc::TrackDetails, MissingDatabaseId> {
        let track = self.get_track(id)?;
        let track_group = track
            .track_group
            .map(|id| self.get_track_group_id_bundle(id))
            .transpose()?;

        Ok(hsm_ipc::TrackDetails {
            id: id.into(),
            provider: track.provider.clone().into(),
            source: track.location.clone().into(),
            song: self.get_song_summary(track.song)?,
            track_group,
            length: track.length,
            track_number: track.track_number,
            disc_number: track.disc_number,
        })
    }
}

impl Lookup {
    pub fn insert_track(&mut self, track: &TrackData, id: TrackId) {
        self.track.insert(track.location.clone(), id);
    }
}
