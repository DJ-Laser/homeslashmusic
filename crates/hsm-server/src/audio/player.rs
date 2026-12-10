use std::{
    sync::{
        Arc, RwLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use float_cmp::approx_eq;
use hsm_ipc::{
    ControlsEvent, Event, InsertPosition, LoopMode, PlaybackEvent, PlaybackState, QueuedTrack,
    QueuedTrackId, SeekOffset, SeekPosition, SingleMode,
};
use log::error;
use rodio::mixer::Mixer;
use smol::channel;
use thiserror::Error;

use crate::{
    audio::{
        InsertTrackData,
        controlled_source::{
            self, Controls, SeekError, SourceEvent, TrackGainFactors, wrap_source,
        },
        decoder::{LoadTrackError, TrackDecoder},
        output::{PlayerAudioOutput, SourceQueue, SourceQueueState},
        track_list::{QueueTrackData, TrackList},
    },
    config::player::{PlayerConfig, ReplayGainMode},
    database::ReplayGain,
};

#[derive(Debug, Error)]
pub enum PlayerError {
    #[error("Failed to load track: {0}")]
    LoadTrack(#[from] LoadTrackError),

    #[error("Track id {0} not in track list")]
    TrackIdNotFound(QueuedTrackId),

    #[error("Track index {0} greater than length of track list")]
    TrackIndexNotFound(u64),

    #[error("Failed to seek: {0}")]
    SeekFailed(#[from] SeekError),
}

#[derive(Debug)]
pub struct Player {
    config: RwLock<PlayerConfig>,

    tracks: TrackList,
    current_track_index: AtomicUsize,

    controls: Arc<Controls>,
    source_queue: Arc<SourceQueue>,

    event_tx: async_broadcast::Sender<Event>,
    source_tx: channel::Sender<SourceEvent>,
    source_rx: channel::Receiver<SourceEvent>,

    _guard_tx: channel::Sender<!>,
}

impl Player {
    pub fn connect_new(
        config: PlayerConfig,
        event_tx: async_broadcast::Sender<Event>,
        mixer: &Mixer,
        guard_tx: channel::Sender<!>,
    ) -> Self {
        let (player, source) = Self::new(config, event_tx, guard_tx);
        mixer.add(source);
        player
    }

    pub fn new(
        config: PlayerConfig,
        event_tx: async_broadcast::Sender<Event>,
        guard_tx: channel::Sender<!>,
    ) -> (Self, PlayerAudioOutput) {
        let (source_tx, source_rx) = channel::unbounded();

        let player = Self {
            config: RwLock::new(config),

            tracks: TrackList::new(),
            current_track_index: AtomicUsize::new(0),

            controls: Arc::new(Controls::new()),
            source_queue: Arc::new(SourceQueue::new()),

            event_tx,
            source_tx,
            source_rx,
            _guard_tx: guard_tx,
        };

        let audio_source = PlayerAudioOutput::new(player.source_queue.clone());

        (player, audio_source)
    }

    fn emit(&self, event: hsm_ipc::Event) {
        match self.event_tx.try_broadcast(event) {
            Ok(_) | Err(async_broadcast::TrySendError::Inactive(_)) => (),
            Err(async_broadcast::TrySendError::Full(_)) => {
                error!("Player event channel full");
            }
            Err(async_broadcast::TrySendError::Closed(_)) => {
                error!("Player event channel closed");
            }
        }
    }

    fn emit_playback(&self, event: PlaybackEvent) {
        self.emit(hsm_ipc::Event::Playback(event));
    }

    fn emit_controls(&self, event: ControlsEvent) {
        self.emit(hsm_ipc::Event::Controls(event));
    }

    fn emit_current_track_at_start(&self) {
        let current_track = self.current_track();
        self.emit_playback(PlaybackEvent::CurrentTrack(
            current_track.map(|track| (track, Duration::ZERO)),
        ));
    }

    fn is_stopped(&self) -> bool {
        matches!(self.playback_state(), PlaybackState::Stopped)
    }

    fn set_playback_state(&self, new_state: PlaybackState) -> PlaybackState {
        let prev_state = self.controls.set_playback_state(new_state);

        if prev_state != new_state {
            self.emit_playback(PlaybackEvent::PlaybackState(new_state));
        }

        prev_state
    }

    fn calculate_gain_factors(&self, replay_gain: &ReplayGain) -> (f32, f32) {
        let Some(ref config) = self.config.read().unwrap().replay_gain else {
            return (1.0, f32::INFINITY);
        };

        let use_album = match config.mode {
            ReplayGainMode::Track => false,
            ReplayGainMode::Album => true,
            ReplayGainMode::Auto => !self.shuffle(),
        };

        let (gain_db, peak) = (if use_album {
            replay_gain.get_album_values()
        } else {
            replay_gain.get_track_values()
        })
        .map_or((config.fallback_preamp_db, None), |(gain, peak)| {
            (gain + config.preamp_db, peak)
        });

        let factor = 10.0_f32.powf(gain_db / 20.0);
        let max_factor = if config.limit_clipping {
            if let Some(peak) = peak
                && peak > 0.0
            {
                1.0 / peak
            } else {
                1.0
            }
        } else {
            f32::INFINITY
        };

        (factor, max_factor)
    }

    fn refresh_replay_gain(&self) {
        self.tracks
            .update_gain_factors(|replay_gain| self.calculate_gain_factors(replay_gain));
    }

    fn clear_source_queue(&self) {
        let mut source_queue = self.source_queue.lock();

        if source_queue.is_playing() {
            source_queue.invalidate();
            self.controls.skip_one();
        }
    }

    /// If `wait_for_empty_queue` is true, this function will loop until the queue become open for replacement
    /// If it is not ensured that the queue is empty beforehand it can cause an infinite loop and lockup.
    async fn queue_track(&self, track: QueueTrackData, wait_for_empty_queue: bool) {
        let decoder = match TrackDecoder::new(track.location).await {
            Ok(source) => source,
            Err(error) => {
                error!("Failed to load track: {error}");
                return;
            }
        };

        loop {
            {
                let mut source_queue = self.source_queue.lock();
                if wait_for_empty_queue || !source_queue.is_queued() {
                    let source = Box::new(wrap_source(
                        decoder,
                        self.controls.clone(),
                        self.source_tx.clone(),
                        track.gain_factors,
                    ));

                    *source_queue = SourceQueueState::Queued(source);
                    break;
                }
            }

            smol::Timer::after(controlled_source::SOURCE_UPDATE_INTERVAL * 3).await;
        }
    }

    async fn queue_next_track(&self) {
        let current_track_index = self.current_track_index.load(Ordering::Acquire);
        let loop_next = match self.loop_mode() {
            LoopMode::Off => current_track_index + 1 < self.tracks.len(),
            LoopMode::Queue => true,
            LoopMode::Track => false,
        };

        if !loop_next || self.single_mode() != SingleMode::Off {
            self.source_queue.lock().invalidate();
            return;
        }

        if let Some(next_track) = self.tracks.get_queue_next_track(current_track_index) {
            self.queue_track(next_track, false).await;
        }
    }

    /// If `use_queued` is true this function will use the source waiting in queue instead of reloading the current track.
    /// Because this function queues the next track, `use_queued` should only be true if the `current_track_index` is exactly one more.
    /// than the last call to `queue_current_track`.
    async fn queue_current_track(&self, use_queued: bool) {
        let current_track_index = self.current_track_index.load(Ordering::Acquire);
        let Some(current_track) = self.tracks.get_queue_track(current_track_index) else {
            return;
        };

        let load_necessary = {
            let mut source_queue = self.source_queue.lock();
            match *source_queue {
                // Skip the current track so the queued one plays
                SourceQueueState::Queued(_) => {
                    self.controls.skip_one();
                    if !use_queued {
                        source_queue.invalidate();
                    }

                    !use_queued
                }

                // No queued track means the current track ended and the next (queued) track began playing
                // If `use_queued` is false skip and load a new track
                SourceQueueState::Playing => {
                    if !use_queued {
                        self.controls.skip_current();
                    }

                    !use_queued
                }

                // No track playing, load the current track
                SourceQueueState::None => true,
            }
        };

        if load_necessary {
            self.queue_track(current_track, true).await;
        }

        self.queue_next_track().await;
    }

    async fn stop_or_wrap_track(&self, reverse: bool) {
        let should_loop = self.controls.loop_mode() != LoopMode::Off;

        // Don't skip to end if loop is off
        let new_index = if should_loop && reverse {
            self.tracks.len() - 1
        } else {
            0
        };

        self.current_track_index.store(new_index, Ordering::Release);

        if should_loop {
            if !self.is_stopped() {
                self.queue_current_track(false).await;
            }
        } else {
            self.stop();
        }
    }

    /// Stop or queue the next track based on the current loop mode.
    async fn advance_track(&self) {
        match self.single_mode() {
            SingleMode::Once => {
                self.set_single_mode(SingleMode::Off).await;
                self.stop();
            }
            SingleMode::On => self.stop(),
            SingleMode::Off => (),
        }

        if self.loop_mode() != LoopMode::Track {
            self.go_to_next_track().await;
        }
    }
}

impl Player {
    pub async fn run(&self) -> Result<(), PlayerError> {
        loop {
            let event = self
                .source_rx
                .recv()
                .await
                .expect("Source channel should never close");

            if event.indicates_end() && !matches!(event, SourceEvent::Skipped) {
                self.advance_track().await;
            }

            match event {
                SourceEvent::LoopError(error) => error!("Error looping source: {error}"),
                SourceEvent::Seek(position) => self.emit_playback(PlaybackEvent::Seek(position)),
                _ => (),
            }
        }
    }

    pub fn reload_config(&self, new_config: PlayerConfig) {
        let mut old_config = self.config.write().unwrap();

        let replay_gain_changed = old_config.replay_gain != new_config.replay_gain;
        *old_config = new_config;
        drop(old_config);

        if replay_gain_changed {
            self.refresh_replay_gain();
        }
    }

    pub fn playback_state(&self) -> PlaybackState {
        self.controls.playback_state()
    }

    pub async fn play(&self) {
        if self.is_stopped() {
            if self.tracks.is_empty() {
                return;
            }

            self.queue_current_track(false).await;
        }

        self.set_playback_state(PlaybackState::Playing);
    }

    pub fn pause(&self) {
        let prev_state = self.controls.playback_state();

        // Don't un-stop playback on pause
        if matches!(prev_state, PlaybackState::Playing) {
            self.set_playback_state(PlaybackState::Paused);
        }
    }

    pub async fn toggle_playback(&self) {
        let current_state = self.controls.playback_state();
        match current_state {
            PlaybackState::Paused | PlaybackState::Stopped => self.play().await,
            PlaybackState::Playing => self.pause(),
        }
    }

    pub fn stop(&self) {
        self.clear_source_queue();
        self.set_playback_state(PlaybackState::Stopped);
        self.controls.reset_position();
    }

    pub fn current_track_id(&self) -> Option<QueuedTrackId> {
        self.tracks
            .get_track_id_at(self.current_track_index.load(Ordering::Acquire))
    }

    pub fn current_track(&self) -> Option<QueuedTrack> {
        self.tracks
            .get_track_at(self.current_track_index.load(Ordering::Acquire))
    }

    pub async fn go_to_track(&self, track_id: QueuedTrackId) -> Result<(), PlayerError> {
        let Some(track_index) = self.tracks.get_track_index(track_id) else {
            return Err(PlayerError::TrackIdNotFound(track_id));
        };

        self.current_track_index
            .store(track_index, Ordering::Release);
        self.emit_current_track_at_start();

        if !self.is_stopped() {
            self.queue_current_track(false).await;
        }

        Ok(())
    }

    pub async fn go_to_index(&self, index_u64: u64) -> Result<(), PlayerError> {
        let Ok(index) = usize::try_from(index_u64) else {
            return Err(PlayerError::TrackIndexNotFound(index_u64));
        };

        if index >= self.tracks.len() {
            return Err(PlayerError::TrackIndexNotFound(index_u64));
        }

        self.current_track_index.store(index, Ordering::Release);
        self.emit_current_track_at_start();

        if !self.is_stopped() {
            self.queue_current_track(false).await;
        }

        Ok(())
    }

    pub async fn go_to_next_track(&self) {
        let new_index = 1 + self.current_track_index.fetch_add(1, Ordering::Release);

        if new_index >= self.tracks.len() {
            self.stop_or_wrap_track(false).await;
        } else if !self.is_stopped() {
            self.queue_current_track(true).await;
        }

        self.emit_current_track_at_start();
    }

    pub async fn go_to_previous_track(&self) -> Result<(), PlayerError> {
        const RESTART_THRESHOLD: Duration = Duration::from_secs(5);

        if self.position() > RESTART_THRESHOLD {
            self.seek(SeekPosition::To(Duration::ZERO)).await
        } else {
            let current_index = self.current_track_index.load(Ordering::Acquire);

            if current_index == 0 {
                self.stop_or_wrap_track(true).await;
            } else {
                self.current_track_index
                    .store(current_index - 1, Ordering::Release);

                if !self.is_stopped() {
                    self.queue_current_track(false).await;
                }
            }

            self.emit_current_track_at_start();

            Ok(())
        }
    }

    pub fn shuffle(&self) -> bool {
        self.tracks.shuffle_enabled()
    }

    pub async fn set_shuffle(&self, shuffle: bool) {
        let prev_shuffle = self.tracks.set_shuffle(shuffle);
        if shuffle != prev_shuffle {
            let current_index = self.current_track_index.load(Ordering::Acquire);
            let new_index = self.tracks.arrange_tracks(shuffle, current_index);

            self.refresh_replay_gain();

            self.current_track_index.store(new_index, Ordering::Release);

            self.emit_controls(ControlsEvent::Shuffle(shuffle));
            self.emit(hsm_ipc::Event::QueueModified);

            if !self.is_stopped() {
                self.queue_next_track().await;
            }
        }
    }

    pub fn loop_mode(&self) -> LoopMode {
        self.controls.loop_mode()
    }

    pub async fn set_loop_mode(&self, loop_mode: LoopMode) {
        let prev_mode = self.controls.set_loop_mode(loop_mode);

        if loop_mode != prev_mode {
            if !self.is_stopped() {
                self.queue_next_track().await;
            }

            self.emit_controls(ControlsEvent::LoopMode(loop_mode));
        }
    }

    pub fn single_mode(&self) -> SingleMode {
        self.controls.single_mode()
    }

    pub async fn set_single_mode(&self, single_mode: SingleMode) {
        let prev_mode = self.controls.set_single_mode(single_mode);

        if single_mode != prev_mode {
            if !self.is_stopped() {
                self.queue_next_track().await;
            }

            self.emit_controls(ControlsEvent::SingleMode(single_mode));
        }
    }

    pub fn volume(&self) -> f32 {
        self.controls.volume()
    }

    pub fn set_volume(&self, volume: f32) {
        let clamped_volume = volume.clamp(0.0, 1.0);
        let prev_volume = self.controls.set_volume(clamped_volume);

        if approx_eq!(f32, clamped_volume, prev_volume) {
            self.emit_controls(ControlsEvent::Volume(clamped_volume));
        }
    }

    pub fn position(&self) -> Duration {
        self.controls.position()
    }

    pub async fn seek(&self, seek_position: SeekPosition) -> Result<(), PlayerError> {
        if matches!(*self.source_queue.lock(), SourceQueueState::None) {
            return Ok(());
        }

        self.controls
            .seek(seek_position)
            .await
            .map_err(|_| SeekError::ErrorChannelClosed)??;

        Ok(())
    }

    pub async fn seek_current(&self, seek_offset: SeekOffset) -> Result<(), PlayerError> {
        self.seek(seek_offset.into()).await
    }

    pub async fn seek_to(
        &self,
        track_id: QueuedTrackId,
        position: Duration,
    ) -> Result<bool, PlayerError> {
        if let Some(track) = self.current_track()
            && track.id == track_id
        {
            self.seek(SeekPosition::To(position)).await?;

            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn get_track_ids(&self) -> Vec<QueuedTrackId> {
        self.tracks.get_track_ids()
    }

    pub fn get_tracks(&self) -> Vec<QueuedTrack> {
        self.tracks.get_tracks()
    }

    pub fn clear_tracks(&self) {
        self.stop();
        self.tracks.clear();
        self.current_track_index.store(0, Ordering::Release);

        self.emit(hsm_ipc::Event::QueueModified);
        self.emit_playback(PlaybackEvent::CurrentTrack(None));
    }

    /// Inserts new tracks at a specified position in the track list.
    pub async fn insert_tracks(
        &self,
        position: InsertPosition,
        tracks: Vec<InsertTrackData>,
        set_as_current: bool,
    ) -> Result<Option<QueuedTrackId>, PlayerError> {
        let current_index = self.current_track_index.load(Ordering::Acquire);

        let tracks = tracks
            .into_iter()
            .map(|track| {
                let (gain_factor, max_factor) = self.calculate_gain_factors(&track.replay_gain);
                track.with_gain(Arc::new(TrackGainFactors::new(gain_factor, max_factor)))
            })
            .collect();

        let (new_current_index, first_id, needs_load) =
            self.tracks
                .insert_tracks(current_index, position, tracks, set_as_current)?;

        self.current_track_index
            .store(new_current_index, Ordering::Release);

        self.emit(hsm_ipc::Event::QueueModified);

        if needs_load {
            if !self.is_stopped() {
                self.queue_current_track(false).await;
            }

            self.emit_current_track_at_start();
        } else if !self.is_stopped() {
            self.queue_current_track(true).await;
        }

        Ok(first_id)
    }
}
