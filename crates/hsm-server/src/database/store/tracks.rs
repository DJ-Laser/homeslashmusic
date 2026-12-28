use std::{
    fmt::{Debug, Display},
    time::Duration,
};

use hsm_server_macros::Indexable;
use log::error;
use serde::{Deserialize, Serialize};

use crate::database::{
    sources::TrackLocation,
    store::{DatabaseStore, EntityIndexes, MissingDatabaseId, ProviderId, SongId, TrackGroupId},
};

slotmap::new_key_type! {
    pub struct TrackId;
}

impl Display for TrackId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.as_ffi())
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

#[derive(Debug, Clone, Indexable, Serialize, Deserialize)]
#[indexable(id = TrackId, indexes = EntityIndexes)]
pub struct TrackData {
    /// The name of the this track's provider.
    pub provider: ProviderId,
    /// The location of this track's audio data.
    #[indexable(container = track_by_location)]
    pub location: TrackLocation,

    /// The song this track is audio for.
    #[indexable(container = song_tracks)]
    pub song: SongId,
    /// The track group this track is in.
    #[indexable(container = track_group_tracks)]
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
        self.track_by_location(location)
    }

    fn on_track_changed(&mut self, song_id: Option<SongId>, track_group_id: Option<TrackGroupId>) {
        if let Some(song_id) = song_id {
            self.sort_song_tracks(song_id);
        }

        if let Some(track_group_id) = track_group_id {
            if let Some(track_group) = self.track_groups.get(track_group_id) {
                self.sort_release_track_groups(track_group.release);
            }

            self.sort_track_group_tracks(track_group_id);
        }
    }

    fn insert_track(&mut self, track: TrackData) -> TrackId {
        let song_id = track.song;
        let track_group_id = track.track_group;

        let id = self.tracks.insert(track, &mut self.indexes);
        self.on_track_changed(Some(song_id), track_group_id);

        id
    }

    pub fn update_or_insert_track(&mut self, track: TrackData) -> TrackId {
        let Some(id) = self.lookup_track(&track.location) else {
            return self.insert_track(track);
        };

        let new_song = track.song;
        let new_group = track.track_group;

        let Some(old_track) = self.tracks.update(id, track, &mut self.indexes) else {
            error!(
                "Error updating track with location: {}",
                MissingDatabaseId::Track(id)
            );
            return id;
        };

        self.on_track_changed(Some(new_song), new_group);
        self.on_track_changed(
            (old_track.song != new_song).then_some(old_track.song),
            (old_track.track_group != new_group)
                .then_some(old_track.track_group)
                .flatten(),
        );

        id
    }

    pub fn remove_track(&mut self, id: TrackId) {
        if let Some(removed) = self.tracks.remove(id, &mut self.indexes) {
            self.on_track_changed(Some(removed.song), removed.track_group);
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
