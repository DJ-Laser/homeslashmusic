use std::{
    collections::{HashMap, HashSet},
    ops::Index,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use hsm_ipc::{InsertPosition, QueuedTrackId};
use rand::{Rng, seq::SliceRandom as _};

use crate::{
    audio::controlled_source::TrackGainFactors,
    database::{ReplayGain, TrackLocation},
};

use super::PlayerError;

#[derive(Debug, Clone)]
pub struct NewTrackListEntry {
    pub db_id: hsm_ipc::TrackId,
    pub location: TrackLocation,
    pub length: Duration,
    pub replay_gain: ReplayGain,
}

#[derive(Debug, Clone)]
pub struct TrackListEntry {
    pub queue_id: QueuedTrackId,
    pub db_id: hsm_ipc::TrackId,
    pub location: TrackLocation,
    pub length: Duration,
    pub replay_gain: ReplayGain,
    pub gain_factors: Arc<TrackGainFactors>,
}

impl TrackListEntry {
    fn clone_audio_data(&self) -> TrackAudioData {
        TrackAudioData {
            location: self.location.clone(),
            gain_factors: self.gain_factors.clone(),
        }
    }

    fn clone_snapshot(&self) -> QueuedTrackSnapshot {
        QueuedTrackSnapshot {
            queue_id: self.queue_id,
            db_id: self.db_id,
            location: self.location.clone(),
            length: self.length,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TrackAudioData {
    pub location: TrackLocation,
    pub gain_factors: Arc<TrackGainFactors>,
}

#[derive(Debug, Clone)]
pub struct QueuedTrackSnapshot {
    pub queue_id: QueuedTrackId,
    pub db_id: hsm_ipc::TrackId,
    pub location: TrackLocation,
    pub length: Duration,
}

/// `track_list` and `shuffle_order` must always have the same `len()`.
#[derive(Debug)]
struct TrackListInner {
    track_list: Vec<TrackListEntry>,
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
    pub fn insert_tracks<F: FnMut(&ReplayGain) -> (f32, f32)>(
        &mut self,
        index: usize,
        tracks: Vec<NewTrackListEntry>,
        mut calc_replay_gain: F,
    ) -> (Vec<QueuedTrackId>, impl Iterator<Item = usize> + use<F>) {
        self.assert_track_len_match();

        let num_tracks = tracks.len();
        let mut inserted_ids = Vec::with_capacity(num_tracks);

        let track_instances = tracks.into_iter().map(|track| {
            let (factor, max_factor) = calc_replay_gain(&track.replay_gain);

            let id = QueuedTrackId(self.next_track_id);
            let track = TrackListEntry {
                queue_id: id,
                db_id: track.db_id,
                location: track.location,
                length: track.length,
                replay_gain: track.replay_gain,
                gain_factors: Arc::new(TrackGainFactors::new(factor, max_factor)),
            };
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

    fn get(&self, index: usize) -> Option<&TrackListEntry> {
        self.assert_track_len_match();

        self.track_list
            .get(*self.shuffled_track_indicies.get(index)?)
    }

    pub fn get_shuffled_track_ids(&self) -> Vec<QueuedTrackId> {
        self.shuffled_track_indicies
            .iter()
            .copied()
            .map(|idx| self.track_list[idx].queue_id)
            .collect()
    }

    pub fn get_track_ids_set(&self) -> HashSet<QueuedTrackId> {
        self.track_list.iter().map(|track| track.queue_id).collect()
    }
}

impl Index<usize> for TrackListInner {
    type Output = TrackListEntry;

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
        (0..inner.len()).find(|&index| inner[index].queue_id == track_id)
    }

    pub fn get_track_id_at(&self, index: usize) -> Option<QueuedTrackId> {
        let inner = self.inner.lock().unwrap();
        inner.get(index).map(|track| track.queue_id)
    }

    pub fn get_track_at(&self, index: usize) -> Option<QueuedTrackSnapshot> {
        let inner = self.inner.lock().unwrap();
        inner.get(index).map(TrackListEntry::clone_snapshot)
    }

    pub fn get_queue_track(&self, index: usize) -> Option<TrackAudioData> {
        let inner = self.inner.lock().unwrap();

        inner.get(index).map(TrackListEntry::clone_audio_data)
    }

    pub fn get_queue_next_track(&self, index: usize) -> Option<TrackAudioData> {
        let inner = self.inner.lock().unwrap();

        (index < inner.len()).then(|| inner[(index + 1) % inner.len()].clone_audio_data())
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

    pub fn get_track_ids(&self) -> Vec<QueuedTrackId> {
        let inner = self.inner.lock().unwrap();

        inner
            .track_list
            .iter()
            .map(|track| track.queue_id)
            .collect()
    }

    pub fn get_tracks(&self) -> Vec<QueuedTrackSnapshot> {
        let inner = self.inner.lock().unwrap();

        inner
            .track_list
            .iter()
            .map(TrackListEntry::clone_snapshot)
            .collect()
    }

    pub fn get_track_by_id(&self, id: QueuedTrackId) -> Option<QueuedTrackSnapshot> {
        let inner = self.inner.lock().unwrap();

        inner
            .track_list
            .iter()
            .find(|track| track.queue_id == id)
            .map(TrackListEntry::clone_snapshot)
    }

    pub fn update_gain_factors(&self, mut calc_replay_gain: impl FnMut(&ReplayGain) -> (f32, f32)) {
        let inner = self.inner.lock().unwrap();
        for track in &inner.track_list {
            let (factor, max_factor) = calc_replay_gain(&track.replay_gain);
            track.gain_factors.set(factor, max_factor);
        }
    }
}

pub struct InsertTracksOutcome {
    pub inserted_ids: Vec<QueuedTrackId>,
    pub new_current_index: usize,
    pub current_track_changed: bool,
    pub next_track_changed: bool,
}

pub struct MoveTracksOutcome {
    pub first_missing_id: Option<QueuedTrackId>,
    pub first_duplicate_id: Option<QueuedTrackId>,
    pub new_current_index: usize,
    pub next_track_changed: bool,
}

pub struct RemoveTracksOutcome {
    pub first_missing_id: Option<QueuedTrackId>,
    pub new_current_index: usize,
    pub queue_became_empty: bool,
    pub current_track_removed: bool,
    pub next_track_changed: bool,
}

impl TrackList {
    pub fn insert_tracks(
        &self,
        current_index: usize,
        position: InsertPosition,
        tracks: Vec<NewTrackListEntry>,
        set_as_current: bool,
        calc_replay_gain: impl FnMut(&ReplayGain) -> (f32, f32),
    ) -> Result<InsertTracksOutcome, PlayerError> {
        #[expect(clippy::unwrap_in_result, reason = "Mutex poison is fatal")]
        let mut inner = self.inner.lock().unwrap();

        let track_list_started_empty = inner.is_empty();
        let unshuffled_current_index = inner
            .shuffled_track_indicies
            .get(current_index)
            .copied()
            .unwrap_or(0);

        let old_next_id = (!track_list_started_empty).then(|| {
            let next_visible = (current_index + 1) % inner.len();
            inner.track_list[inner.shuffled_track_indicies[next_visible]].queue_id
        });

        let find_track_index = |track_id: QueuedTrackId| -> Result<usize, PlayerError> {
            inner
                .track_list
                .iter()
                .position(|track| track.queue_id == track_id)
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

        let (inserted_ids, shuffle_indicies) =
            inner.insert_tracks(unshuffled_insert_index, tracks, calc_replay_gain);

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

        let new_next_id = (!inner.is_empty()).then(|| {
            let next_visible = (new_current_index + 1) % inner.len();
            inner.track_list[inner.shuffled_track_indicies[next_visible]].queue_id
        });

        self.len.store(inner.len(), Ordering::Release);

        if track_list_started_empty {
            Ok(InsertTracksOutcome {
                inserted_ids,
                new_current_index: 0,
                current_track_changed: !inner.is_empty(),
                next_track_changed: old_next_id != new_next_id,
            })
        } else {
            Ok(InsertTracksOutcome {
                inserted_ids,
                new_current_index,
                current_track_changed: set_as_current,
                next_track_changed: old_next_id != new_next_id,
            })
        }
    }

    fn move_impl<T>(
        insert_index: usize,
        items: &mut Vec<T>,
        map_id: impl Fn(&T) -> QueuedTrackId,
        moving_set: &HashSet<QueuedTrackId>,
        move_ids: &[QueuedTrackId],
    ) {
        let mut extracted_ids: HashMap<_, _> = items
            .extract_if(.., |item| moving_set.contains(&map_id(item)))
            .map(|item| (map_id(&item), item))
            .collect();

        items.splice(
            insert_index..insert_index,
            move_ids.iter().filter_map(|id| extracted_ids.remove(id)),
        );
    }

    pub fn move_tracks(
        &self,
        current_index: usize,
        position: InsertPosition,
        tracks: Vec<QueuedTrackId>,
    ) -> Result<MoveTracksOutcome, PlayerError> {
        #[expect(clippy::unwrap_in_result, reason = "Mutex poison is fatal")]
        let mut inner = self.inner.lock().unwrap();
        let inner = &mut *inner;

        if inner.is_empty() {
            return Ok(MoveTracksOutcome {
                first_missing_id: tracks.into_iter().next(),
                first_duplicate_id: None,
                new_current_index: 0,
                next_track_changed: false,
            });
        }

        // Verify anchor position
        if let InsertPosition::Before(id) | InsertPosition::After(id) = position
            && !inner.track_list.iter().any(|t| t.queue_id == id)
        {
            return Err(PlayerError::TrackIdNotFound(id));
        }

        let old_shuffled_track_ids = inner.get_shuffled_track_ids();
        let old_current_id = inner[current_index].queue_id;
        let old_next_id = inner[(current_index + 1) % inner.len()].queue_id;

        let existing_ids_set = inner.get_track_ids_set();
        let mut moving_set = HashSet::with_capacity(tracks.len());
        let mut move_ids = Vec::with_capacity(tracks.len());
        let mut first_missing_id = None;
        let mut first_duplicate_id = None;

        for move_id in tracks {
            if !moving_set.insert(move_id) {
                if first_duplicate_id.is_none() {
                    first_duplicate_id = Some(move_id);
                }

                continue;
            }

            if existing_ids_set.contains(&move_id) {
                move_ids.push(move_id);
            } else if first_missing_id.is_none() {
                first_missing_id = Some(move_id);
            }
        }

        if move_ids.is_empty() {
            return Ok(MoveTracksOutcome {
                first_missing_id,
                first_duplicate_id,
                new_current_index: current_index,
                next_track_changed: false,
            });
        }

        let insert_index = {
            let anchor_idx = match position {
                InsertPosition::Start => 0,
                InsertPosition::Before(anchor_id) => old_shuffled_track_ids
                    .iter()
                    .position(|&id| id == anchor_id)
                    .unwrap_or(0),
                InsertPosition::After(anchor_id) => old_shuffled_track_ids
                    .iter()
                    .position(|&id| id == anchor_id)
                    .map_or(old_shuffled_track_ids.len(), |i| i + 1),
                InsertPosition::BeforeCurrent => old_shuffled_track_ids
                    .iter()
                    .position(|&id| id == old_current_id)
                    .unwrap_or(0),
                InsertPosition::AfterCurrent => old_shuffled_track_ids
                    .iter()
                    .position(|&id| id == old_current_id)
                    .map_or(old_shuffled_track_ids.len(), |i| i + 1),
                InsertPosition::End => old_shuffled_track_ids.len(),
            };

            let removed_before = old_shuffled_track_ids[..anchor_idx]
                .iter()
                .filter(|id| moving_set.contains(id))
                .count();

            anchor_idx - removed_before
        };

        if self.shuffle_enabled() {
            Self::move_impl(
                insert_index,
                &mut inner.shuffled_track_indicies,
                |&index| inner.track_list[index].queue_id,
                &moving_set,
                &move_ids,
            );
        } else {
            Self::move_impl(
                insert_index,
                &mut inner.track_list,
                |track| track.queue_id,
                &moving_set,
                &move_ids,
            );
        }

        let new_current_index = inner
            .shuffled_track_indicies
            .iter()
            .position(|&index| inner.track_list[index].queue_id == old_current_id)
            .unwrap_or(0);

        let new_next_id = inner[(new_current_index + 1) % inner.len()].queue_id;

        Ok(MoveTracksOutcome {
            first_missing_id,
            first_duplicate_id,
            new_current_index,
            next_track_changed: old_next_id != new_next_id,
        })
    }

    pub fn remove_tracks(
        &self,
        current_index: usize,
        tracks: Vec<QueuedTrackId>,
    ) -> RemoveTracksOutcome {
        let mut inner = self.inner.lock().unwrap();

        if inner.is_empty() {
            return RemoveTracksOutcome {
                new_current_index: 0,
                queue_became_empty: false,
                current_track_removed: false,
                next_track_changed: false,
                first_missing_id: tracks.into_iter().next(),
            };
        }

        let old_shuffled_track_ids = inner.get_shuffled_track_ids();
        let old_current_id = inner[current_index].queue_id;
        let old_next_id = inner[(current_index + 1) % inner.len()].queue_id;

        let existing_ids_set = inner.get_track_ids_set();
        let first_missing_id = tracks
            .iter()
            .find(|id| !existing_ids_set.contains(id))
            .copied();

        let remove_set: HashSet<QueuedTrackId> = tracks.into_iter().collect();
        inner
            .track_list
            .retain(|track| !remove_set.contains(&track.queue_id));

        let id_to_unshuffled: HashMap<_, _> = inner
            .track_list
            .iter()
            .enumerate()
            .map(|(idx, track)| (track.queue_id, idx))
            .collect();

        inner.shuffled_track_indicies = old_shuffled_track_ids
            .iter()
            .filter_map(|id| id_to_unshuffled.get(id))
            .copied()
            .collect();

        self.len.store(inner.len(), Ordering::Release);

        if inner.track_list.is_empty() {
            return RemoveTracksOutcome {
                new_current_index: 0,
                queue_became_empty: true,
                current_track_removed: true,
                next_track_changed: true,
                first_missing_id,
            };
        }

        let existing_ids_set = inner.get_track_ids_set();
        let mut new_current_index = inner.len();

        for &search_id in &old_shuffled_track_ids[current_index..] {
            if existing_ids_set.contains(&search_id)
                && let Some(index) = inner
                    .shuffled_track_indicies
                    .iter()
                    .position(|&index| inner.track_list[index].queue_id == search_id)
            {
                new_current_index = index;
                break;
            }
        }

        let new_next_id = inner[(new_current_index + 1) % inner.len()].queue_id;

        RemoveTracksOutcome {
            new_current_index,
            queue_became_empty: false,
            current_track_removed: remove_set.contains(&old_current_id),
            next_track_changed: old_next_id != new_next_id,
            first_missing_id,
        }
    }
}
