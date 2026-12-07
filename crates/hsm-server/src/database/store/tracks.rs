use std::{
    fmt::{Debug, Display},
    mem,
    time::Duration,
};

use log::error;
use serde::{Deserialize, Serialize};
use slotmap::DenseSlotMap;

use crate::database::{
    sources::{ProviderId, TrackLocation},
    store::{
        ArtistCredit, ArtistData, ArtistId, DatabaseStore, Lookup, MissingDatabaseId, PlaylistId,
        SongData, SongId, TrackGroupData, TrackGroupId,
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

#[derive(Debug, Clone, Default)]
pub struct DerivedTrackData {
    pub(super) in_playlists: Vec<PlaylistId>,
}

impl DerivedTrackData {
    /// Playlists this track is in.
    pub fn in_playlists(&self) -> &Vec<PlaylistId> {
        &self.in_playlists
    }

    pub fn clear(&mut self) {
        self.in_playlists.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackData {
    /// The name of the this track's provider.
    pub provider: ProviderId,
    /// The location of this track's audio data.
    pub location: TrackLocation,
    /// Track data derrived other database entries.
    #[serde(skip)]
    pub derived: DerivedTrackData,

    /// The song this track is audio for.
    pub song: Option<SongId>,
    /// The track group this track is in.
    pub track_group: Option<TrackGroupId>,

    /// The name of this track.
    pub title: String,
    /// The length of this track.
    pub length: Duration,
    /// The track number of this track.
    pub track_number: Option<u32>,

    pub artists: ArtistCredit,

    pub replay_gain: ReplayGain,
}

impl DatabaseStore {
    pub fn get_track(&self, id: TrackId) -> Result<&TrackData, MissingDatabaseId> {
        self.tracks.get(id).ok_or(MissingDatabaseId::Track(id))
    }

    pub fn lookup_track(&self, location: &TrackLocation) -> Option<TrackId> {
        self.lookup.track.get(location).copied()
    }

    pub(super) fn update_track_links(
        songs: &mut DenseSlotMap<SongId, SongData>,
        track_groups: &mut DenseSlotMap<TrackGroupId, TrackGroupData>,
        artists: &mut DenseSlotMap<ArtistId, ArtistData>,
        id: TrackId,
        track: &TrackData,
        remove: bool,
    ) {
        if let Some(song_id) = track.song
            && let Some(song) = songs.get_mut(song_id)
        {
            if remove {
                song.derived.tracks.retain(|stored_id| *stored_id != id);
            } else if !song.derived.tracks.contains(&id) {
                song.derived.tracks.push(id);
            }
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
        }

        for artist_id in track.artists.ids() {
            let Some(artist) = artists.get_mut(*artist_id) else {
                continue;
            };

            if remove {
                artist.derived.tracks.retain(|stored_id| *stored_id != id);
            } else if !artist.derived.tracks.contains(&id) {
                artist.derived.tracks.push(id);
            }
        }
    }

    fn insert_track(&mut self, track: TrackData) -> TrackId {
        self.tracks.insert_with_key(|id| {
            self.lookup.insert_track(track.location.clone(), id);

            Self::update_track_links(
                &mut self.songs,
                &mut self.track_groups,
                &mut self.artists,
                id,
                &track,
                false,
            );

            track
        })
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

        Self::update_track_links(
            &mut self.songs,
            &mut self.track_groups,
            &mut self.artists,
            id,
            db_track,
            true,
        );

        let old_track = mem::replace(db_track, track);
        db_track.derived = old_track.derived;

        Self::update_track_links(
            &mut self.songs,
            &mut self.track_groups,
            &mut self.artists,
            id,
            db_track,
            false,
        );

        id
    }

    pub fn remove_track(&mut self, id: TrackId) {
        if let Some(track) = self.tracks.remove(id) {
            self.lookup.track.remove(&track.location);

            Self::update_track_links(
                &mut self.songs,
                &mut self.track_groups,
                &mut self.artists,
                id,
                &track,
                true,
            );
        }
    }
}

impl Lookup {
    pub fn insert_track(&mut self, location: TrackLocation, id: TrackId) {
        self.track.insert(location, id);
    }
}

impl DatabaseStore {
    pub fn track_summary(&self, id: TrackId, track: &TrackData) -> hsm_ipc::TrackSummary {
        let song = track.song.and_then(|song_id| {
            self.get_song(song_id)
                .inspect_err(|err| error!("Failed to resolve song for track {id}: {err}"))
                .ok()
                .map(|song| (song_id.into(), song.title.clone()))
        });

        let track_group = track.track_group.and_then(|track_group_id| {
            self.get_track_group(track_group_id)
                .inspect_err(|err| error!("Failed to resolve track group for track {id}: {err}"))
                .ok()
                .map(|track_group| (track_group_id.into(), track_group.title.clone()))
        });

        hsm_ipc::TrackSummary {
            id: id.into(),
            provider: track.provider.clone().into(),
            source: track.location.clone().into(),
            title: track.title.clone(),
            length: track.length,
            artists: track.artists.clone().into(),
            song,
            track_number: track.track_number,
            track_group,
        }
    }

    pub fn get_track_details(
        &self,
        id: TrackId,
    ) -> Result<hsm_ipc::TrackDetails, MissingDatabaseId> {
        let track = self.get_track(id)?;

        let song = track.song.and_then(|song_id| {
            self.get_song(song_id)
                .inspect_err(|err| error!("Failed to resolve song for track {id}: {err}"))
                .ok()
                .map(|song| Self::song_summary(song_id, song))
        });

        let track_group = track.track_group.and_then(|track_group_id| {
            self.get_track_group(track_group_id)
                .inspect_err(|err| error!("Failed to resolve track group for track {id}: {err}"))
                .ok()
                .map(|track_group| self.track_group_summary(track_group_id, track_group))
        });

        let in_playlists = track
            .derived
            .in_playlists
            .iter()
            .filter_map(|&playlist_id| {
                self.get_playlist(playlist_id)
                    .inspect_err(|err| error!("Failed to resolve playlist for track {id}: {err}"))
                    .ok()
                    .map(|playlist| Self::playlist_summary(playlist_id, playlist))
            })
            .collect();

        Ok(hsm_ipc::TrackDetails {
            id: id.into(),
            provider: track.provider.clone().into(),
            source: track.location.clone().into(),
            title: track.title.clone(),
            length: track.length,
            artists: track.artists.clone().into(),
            song,
            track_number: track.track_number,
            track_group,
            in_playlists,
        })
    }
}
