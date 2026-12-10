use std::{
    ops::Index,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use hsm_ipc::{InsertPosition, QueuedTrack, QueuedTrackId, QueuedTrackMetadata};
use rand::{Rng, seq::SliceRandom as _};

use crate::{
    audio::controlled_source::TrackGainFactors,
    database::{ReplayGain, TrackLocation},
};

use super::PlayerError;

#[derive(Debug, Clone)]
pub struct InsertTrackData {
    pub metadata: QueuedTrackMetadata,
    pub location: TrackLocation,
    pub replay_gain: ReplayGain,
}

impl InsertTrackData {
    pub fn with_gain(self, gain_factors: Arc<TrackGainFactors>) -> ProcessedInsertTrackData {
        ProcessedInsertTrackData {
            metadata: self.metadata,
            location: self.location,
            replay_gain: self.replay_gain,
            gain_factors,
        }
    }
}

pub struct ProcessedInsertTrackData {
    pub metadata: QueuedTrackMetadata,
    pub location: TrackLocation,
    pub replay_gain: ReplayGain,
    pub gain_factors: Arc<TrackGainFactors>,
}

impl ProcessedInsertTrackData {
    fn with_id(self, id: QueuedTrackId) -> PlayerTrackData {
        PlayerTrackData {
            id,
            metadata: self.metadata,
            location: self.location,
            replay_gain: self.replay_gain,
            gain_factors: self.gain_factors,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlayerTrackData {
    pub id: QueuedTrackId,
    pub metadata: QueuedTrackMetadata,
    pub location: TrackLocation,
    pub replay_gain: ReplayGain,
    pub gain_factors: Arc<TrackGainFactors>,
}

impl From<&PlayerTrackData> for QueuedTrack {
    fn from(val: &PlayerTrackData) -> Self {
        QueuedTrack {
            id: val.id,
            metadata: val.metadata.clone(),
        }
    }
}

impl PlayerTrackData {
    fn clone_queue_data(&self) -> QueueTrackData {
        QueueTrackData {
            location: self.location.clone(),
            gain_factors: self.gain_factors.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueueTrackData {
    pub location: TrackLocation,
    pub gain_factors: Arc<TrackGainFactors>,
}

/// `track_list` and `shuffle_order` must always have the same `len()`.
#[derive(Debug)]
struct TrackListInner {
    track_list: Vec<PlayerTrackData>,
    shuffled_track_indicies: Vec<usize>,
    next_track_id: u64,
}

impl TrackListInner {
    pub fn new() -> Self {
        Self {
            track_list: Vec::new(),
            shuffled_track_indicies: Vec::new(),
            next_track_id: 0,
        }
    }

    fn assert_track_len_match(&self) {
        debug_assert_eq!(
            self.track_list.len(),
            self.shuffled_track_indicies.len(),
            "Track list and shuffle indicies must always be the same length"
        );
    }

    pub fn clear(&mut self) {
        self.assert_track_len_match();

        self.track_list.clear();
        self.shuffled_track_indicies.clear();
    }

    pub fn len(&self) -> usize {
        self.assert_track_len_match();

        self.track_list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.assert_track_len_match();

        self.track_list.is_empty()
    }

    /// Inserts tracks into the `track_list`.
    /// Returns the ids assigned to the inserted tracks.
    /// Does not insert shuffle indicies, instead returns an iterator of shuffle indicies to insert.
    /// These indicies must be added into `shuffled_track_indicies` before calling any other method.
    pub fn insert_tracks(
        &mut self,
        index: usize,
        tracks: Vec<ProcessedInsertTrackData>,
    ) -> (Vec<QueuedTrackId>, impl Iterator<Item = usize> + use<>) {
        self.assert_track_len_match();

        let num_tracks = tracks.len();
        let mut inserted_ids = Vec::with_capacity(num_tracks);

        let track_instances = tracks.into_iter().map(|track| {
            let id = QueuedTrackId(self.next_track_id);
            let track = track.with_id(id);
            inserted_ids.push(id);

            self.next_track_id += 1;
            track
        });

        self.track_list.splice(index..index, track_instances);

        // Update shuffle indicies to point to the updated track positions
        for shuffle_index in &mut self.shuffled_track_indicies {
            if *shuffle_index >= index {
                *shuffle_index += num_tracks;
            }
        }

        // return shuffle indicies corresponding to the inserted tracks
        (inserted_ids, index..(index + num_tracks))
    }

    /// Shuffles the `shuffled_track_indicies`.
    ///
    /// Returns the new index of `current_index`.
    /// Currently `current_index` will always be moved to index 0.
    fn shuffle_tracks(&mut self, current_index: usize, rng: &mut impl Rng) -> usize {
        self.assert_track_len_match();

        if self.track_list.is_empty() {
            return 0;
        }

        let current_track = self.shuffled_track_indicies.remove(current_index);
        self.shuffled_track_indicies.shuffle(rng);

        let new_index = 0;
        self.shuffled_track_indicies
            .insert(new_index, current_track);

        new_index
    }

    fn order_tracks(&mut self) {
        self.assert_track_len_match();

        self.shuffled_track_indicies.clear();
        self.shuffled_track_indicies
            .extend(0..self.track_list.len());
    }

    fn get(&self, index: usize) -> Option<&PlayerTrackData> {
        self.assert_track_len_match();

        self.track_list
            .get(*self.shuffled_track_indicies.get(index)?)
    }
}

impl Index<usize> for TrackListInner {
    type Output = PlayerTrackData;

    fn index(&self, index: usize) -> &Self::Output {
        self.assert_track_len_match();

        &self.track_list[self.shuffled_track_indicies[index]]
    }
}

/// Manages the track list and index.
///
/// To reduce the need for locking, relevant data is stored in atomics insteadd of locking the track list.
#[derive(Debug)]
pub struct TrackList {
    inner: Mutex<TrackListInner>,
    len: AtomicUsize,
    shuffle_enabled: AtomicBool,
}

impl TrackList {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(TrackListInner::new()),
            len: AtomicUsize::new(0),
            shuffle_enabled: AtomicBool::new(false),
        }
    }

    pub fn len(&self) -> usize {
        self.len.load(Ordering::Acquire)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get_track_index(&self, track_id: QueuedTrackId) -> Option<usize> {
        let inner = self.inner.lock().unwrap();
        (0..inner.len()).find(|&index| inner[index].id == track_id)
    }

    pub fn get_track_id_at(&self, index: usize) -> Option<QueuedTrackId> {
        let inner = self.inner.lock().unwrap();
        inner.get(index).map(|track| track.id)
    }

    pub fn get_track_at(&self, index: usize) -> Option<QueuedTrack> {
        let inner = self.inner.lock().unwrap();
        inner.get(index).map(Into::into)
    }

    pub fn get_queue_track(&self, index: usize) -> Option<QueueTrackData> {
        let inner = self.inner.lock().unwrap();

        inner.get(index).map(PlayerTrackData::clone_queue_data)
    }

    pub fn get_queue_next_track(&self, index: usize) -> Option<QueueTrackData> {
        let inner = self.inner.lock().unwrap();

        (index < inner.len()).then(|| inner[(index + 1) % inner.len()].clone_queue_data())
    }

    pub fn shuffle_enabled(&self) -> bool {
        self.shuffle_enabled.load(Ordering::Acquire)
    }

    /// Returns the previous `shuffle_enabled` value.
    pub fn set_shuffle(&self, shuffle: bool) -> bool {
        self.shuffle_enabled.swap(shuffle, Ordering::AcqRel)
    }

    /// Returns the new position of `current_index` after the shuffle/order.
    pub fn arrange_tracks(&self, shuffle: bool, current_index: usize) -> usize {
        let mut inner = self.inner.lock().unwrap();

        if shuffle {
            inner.shuffle_tracks(current_index, &mut rand::rng())
        } else {
            // After `order_tracks` is run `shuffled_track_indicies` maps exactly to `track_list`.
            let track_index = if inner.is_empty() {
                0
            } else {
                inner.shuffled_track_indicies[current_index]
            };

            inner.order_tracks();
            track_index
        }
    }

    pub fn clear(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.clear();
        self.len.store(0, Ordering::Release);
    }

    /// Returns the new position of `current_index`, the id of the first added track, and whether the current track changed.
    pub fn insert_tracks(
        &self,
        current_index: usize,
        position: InsertPosition,
        tracks: Vec<ProcessedInsertTrackData>,
        set_as_current: bool,
    ) -> Result<(usize, Vec<QueuedTrackId>, bool), PlayerError> {
        #[expect(clippy::unwrap_in_result, reason = "Mutex poison is fatal")]
        let mut inner = self.inner.lock().unwrap();

        let track_list_started_empty = inner.is_empty();
        let unshuffled_current_index = inner
            .shuffled_track_indicies
            .get(current_index)
            .copied()
            .unwrap_or(0);

        let find_track_index = |track_id: QueuedTrackId| -> Result<usize, PlayerError> {
            inner
                .track_list
                .iter()
                .position(|track| track.id == track_id)
                .ok_or(PlayerError::TrackIdNotFound(track_id))
        };

        let unshuffled_insert_index = match position {
            InsertPosition::Start => 0,
            InsertPosition::Before(track_id) => find_track_index(track_id)?,
            InsertPosition::After(track_id) => find_track_index(track_id)? + 1,
            InsertPosition::BeforeCurrent => {
                // Insert tracks into the tracks list after the current song, even if it has been shuffled
                if track_list_started_empty {
                    0
                } else {
                    unshuffled_current_index
                }
            }
            InsertPosition::AfterCurrent => {
                // Insert tracks into the tracks list after the current song, even if it has been shuffled
                if track_list_started_empty {
                    0
                } else {
                    unshuffled_current_index.saturating_add_signed(1)
                }
            }
            InsertPosition::End => inner.len(),
        };

        let (inserted_ids, shuffle_indicies) = inner.insert_tracks(unshuffled_insert_index, tracks);

        let shuffled_track_indicies = &mut inner.shuffled_track_indicies;
        if self.shuffle_enabled.load(Ordering::Acquire) {
            let mut rng = rand::rng();

            // Move new shuffle indicies to random locations
            for shuffle_index in shuffle_indicies {
                let new_index = rng.random_range(0..=shuffled_track_indicies.len());

                shuffled_track_indicies.insert(new_index, shuffle_index);
            }
        } else {
            shuffled_track_indicies.splice(
                unshuffled_insert_index..unshuffled_insert_index,
                shuffle_indicies,
            );
        }

        let new_current_index = shuffled_track_indicies
            .iter()
            .position(|&idx| {
                idx == (if set_as_current {
                    unshuffled_insert_index
                } else {
                    unshuffled_current_index
                })
            })
            .unwrap_or(0);

        self.len.store(inner.len(), Ordering::Release);

        if track_list_started_empty {
            Ok((0, inserted_ids, !inner.is_empty()))
        } else {
            Ok((new_current_index, inserted_ids, set_as_current))
        }
    }

    pub fn get_track_ids(&self) -> Vec<QueuedTrackId> {
        let inner = self.inner.lock().unwrap();

        inner.track_list.iter().map(|track| track.id).collect()
    }

    pub fn get_tracks(&self) -> Vec<QueuedTrack> {
        let inner = self.inner.lock().unwrap();

        inner.track_list.iter().map(Into::into).collect()
    }

    pub fn update_gain_factors(&self, mut calc: impl FnMut(&ReplayGain) -> (f32, f32)) {
        let inner = self.inner.lock().unwrap();
        for track in &inner.track_list {
            let (factor, max_factor) = calc(&track.replay_gain);
            track.gain_factors.set(factor, max_factor);
        }
    }
}
