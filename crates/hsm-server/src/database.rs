mod persistence;
mod sources;
mod store;

use std::{
    collections::HashSet,
    mem,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicU32, Ordering},
    },
};

use hsm_ipc::{JobId, QueuedTrack};
use log::{error, info, warn};
use smol::{Executor, Task, channel};
use thiserror::Error;

use crate::{
    audio::{NewTrackListEntry, QueuedTrackSnapshot},
    config::database::DatabaseConfig,
    database::{
        persistence::{AutosaveTask, SaveDbError, load_db, save_db, start_autosave_task},
        store::{DatabaseStore, ProviderPriorities, fetch_incomplete_mbids},
    },
};

pub use persistence::LoadDbError;
pub use sources::TrackLocation;
pub use store::{InsertItemError, MissingDatabaseId, ReplayGain};

#[derive(Debug, Error)]
pub enum ReloadConfigError {
    #[error(transparent)]
    SaveDb(#[from] SaveDbError),
}

#[derive(Debug)]

struct DatabaseState {
    config: DatabaseConfig,
    store: DatabaseStore,
}

#[derive(Debug)]
struct MusicDatabase {
    next_job_id: AtomicU32,
    active_jobs: Mutex<HashSet<JobId>>,

    state: RwLock<DatabaseState>,
    mbid_wake_tx: channel::Sender<()>,
    autosave_wake_tx: channel::Sender<()>,
    event_tx: async_broadcast::Sender<hsm_ipc::Event>,
}

#[derive(Debug, Clone)]
pub struct DatabaseHandle(Arc<MusicDatabase>);

impl DatabaseHandle {
    fn read_config<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&DatabaseConfig) -> R,
    {
        f(&self.0.state.read().unwrap().config)
    }

    fn read_db<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&DatabaseStore) -> R,
    {
        f(&self.0.state.read().unwrap().store)
    }

    fn write_state<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut DatabaseState) -> R,
    {
        let state = &mut self.0.state.write().unwrap();
        let ret = f(state);

        _ = self.0.autosave_wake_tx.try_send(());

        if state.store.has_incomplete_mbids() {
            _ = self.0.mbid_wake_tx.try_send(());
        }

        ret
    }

    fn write_db<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut DatabaseStore) -> R,
    {
        self.write_state(|state| f(&mut state.store))
    }

    pub async fn reload_config(&self, new_config: DatabaseConfig) -> Result<(), ReloadConfigError> {
        let old_config = {
            let mut state = self.0.state.write().unwrap();
            mem::replace(&mut state.config, new_config.clone())
        };

        self.write_db(|db| {
            db.rebuild_providers(ProviderPriorities::from_config(&new_config));
        });

        if new_config.database_file_path != old_config.database_file_path {
            match save_db(self, new_config.database_file_path.clone()).await {
                Ok(()) => {}
                Err(error) => {
                    // Roll back path if the database fails to save
                    error!(
                        "Failed to save database to {}: {error}. Using old path",
                        new_config.database_file_path.display()
                    );
                    self.0.state.write().unwrap().config.database_file_path =
                        old_config.database_file_path;
                    return Err(error.into());
                }
            }

            if let Err(error) = smol::fs::remove_file(&old_config.database_file_path).await {
                warn!(
                    "Failed to remove old databse file at {}: {error}",
                    old_config.database_file_path.display()
                );
            }
        }

        Ok(())
    }

    pub fn get_providers(&self) -> Vec<hsm_ipc::ProviderId> {
        self.read_config(|config| {
            config
                .providers
                .keys()
                .map(|name| hsm_ipc::ProviderId(name.clone()))
                .collect()
        })
    }

    fn emit(&self, event: hsm_ipc::DatabaseEvent) {
        match self
            .0
            .event_tx
            .try_broadcast(hsm_ipc::Event::Database(event))
        {
            Ok(_) | Err(async_broadcast::TrySendError::Inactive(_)) => (),
            Err(async_broadcast::TrySendError::Full(_)) => {
                error!("Player event channel full");
            }
            Err(async_broadcast::TrySendError::Closed(_)) => {
                error!("Player event channel closed");
            }
        }
    }

    pub fn spawn_update(
        &self,
        executor: &Arc<Executor<'static>>,
        providers: Option<Vec<hsm_ipc::ProviderId>>,
    ) -> (JobId, Task<()>) {
        let job_id = JobId(self.0.next_job_id.fetch_add(1, Ordering::Relaxed));
        self.0.active_jobs.lock().unwrap().insert(job_id.clone());

        let task_executor = executor.clone();
        let task_handle = self.clone();
        let task_job_id = job_id.clone();

        let task = executor.spawn(async move {
            task_handle.emit(hsm_ipc::DatabaseEvent::UpdateStarted(task_job_id.clone()));

            sources::update_sources(
                task_executor,
                task_handle.clone(),
                providers.map(|providers| providers.into_iter().map(Into::into).collect()),
            )
            .await;

            task_handle
                .0
                .active_jobs
                .lock()
                .unwrap()
                .remove(&task_job_id);

            task_handle.emit(hsm_ipc::DatabaseEvent::UpdateFinished(task_job_id));
        });

        (job_id, task)
    }

    pub fn active_job_ids(&self) -> Vec<JobId> {
        self.0.active_jobs.lock().unwrap().iter().cloned().collect()
    }

    pub fn get_insert_tracks_single(
        &self,
        item: &hsm_ipc::InsertItem,
    ) -> Result<Vec<NewTrackListEntry>, InsertItemError> {
        let mut insert_tracks = Vec::new();
        self.read_db(|db| db.get_insert_tracks(item, &mut insert_tracks))?;

        Ok(insert_tracks)
    }

    pub fn get_insert_tracks(
        &self,
        items: impl IntoIterator<Item = hsm_ipc::InsertItem>,
    ) -> Vec<NewTrackListEntry> {
        let mut insert_tracks = Vec::new();
        self.read_db(|db| {
            for item in items {
                // Ignore missing items
                _ = db.get_insert_tracks(&item, &mut insert_tracks);
            }
        });

        insert_tracks
    }

    pub fn get_queue_track(&self, queue_snapshot: QueuedTrackSnapshot) -> QueuedTrack {
        QueuedTrack {
            queue_id: queue_snapshot.queue_id,
            track: self
                .read_db(|db| db.get_track_details(queue_snapshot.db_id.into()))
                .ok(),
            cached_source: queue_snapshot.location.into(),
            cached_length: queue_snapshot.length,
        }
    }

    pub fn get_queue_tracks(
        &self,
        queue_snapshots: impl IntoIterator<Item = QueuedTrackSnapshot>,
    ) -> Vec<QueuedTrack> {
        let mut queue_tracks = Vec::new();
        for queue_snapshot in queue_snapshots {
            queue_tracks.push(QueuedTrack {
                queue_id: queue_snapshot.queue_id,
                track: self
                    .read_db(|db| db.get_track_details(queue_snapshot.db_id.into()))
                    .ok(),
                cached_source: queue_snapshot.location.into(),
                cached_length: queue_snapshot.length,
            });
        }

        queue_tracks
    }

    pub fn get_track(
        &self,
        id: hsm_ipc::TrackId,
    ) -> Result<hsm_ipc::TrackDetails, MissingDatabaseId> {
        self.read_db(|db| db.get_track_details(id.into()))
    }

    pub fn get_track_group(
        &self,
        id: hsm_ipc::TrackGroupId,
    ) -> Result<hsm_ipc::TrackGroupDetails, MissingDatabaseId> {
        self.read_db(|db| db.get_track_group_details(id.into()))
    }

    pub fn get_song(&self, id: hsm_ipc::SongId) -> Result<hsm_ipc::SongDetails, MissingDatabaseId> {
        self.read_db(|db| db.get_song_details(id.into()))
    }

    pub fn get_release(
        &self,
        id: hsm_ipc::ReleaseId,
    ) -> Result<hsm_ipc::ReleaseDetails, MissingDatabaseId> {
        self.read_db(|db| db.get_release_details(id.into()))
    }

    pub fn get_album(
        &self,
        id: hsm_ipc::AlbumId,
    ) -> Result<hsm_ipc::AlbumDetails, MissingDatabaseId> {
        self.read_db(|db| db.get_album_details(id.into()))
    }

    pub fn get_artist(
        &self,
        id: hsm_ipc::ArtistId,
    ) -> Result<hsm_ipc::ArtistDetails, MissingDatabaseId> {
        self.read_db(|db| db.get_artist_details(id.into()))
    }

    pub fn get_playlist(
        &self,
        id: hsm_ipc::PlaylistId,
    ) -> Result<hsm_ipc::PlaylistDetails, MissingDatabaseId> {
        self.read_db(|db| db.get_playlist_details(id.into()))
    }

    pub fn get_tracks(
        &self,
        ids: impl IntoIterator<Item = hsm_ipc::TrackId>,
    ) -> Vec<hsm_ipc::TrackDetails> {
        self.read_db(|db| {
            ids.into_iter()
                .filter_map(|id| db.get_track_details(id.into()).ok())
                .collect()
        })
    }

    pub fn get_track_groups(
        &self,
        ids: impl IntoIterator<Item = hsm_ipc::TrackGroupId>,
    ) -> Vec<hsm_ipc::TrackGroupDetails> {
        self.read_db(|db| {
            ids.into_iter()
                .filter_map(|id| db.get_track_group_details(id.into()).ok())
                .collect()
        })
    }

    pub fn get_songs(
        &self,
        ids: impl IntoIterator<Item = hsm_ipc::SongId>,
    ) -> Vec<hsm_ipc::SongDetails> {
        self.read_db(|db| {
            ids.into_iter()
                .filter_map(|id| db.get_song_details(id.into()).ok())
                .collect()
        })
    }

    pub fn get_releases(
        &self,
        ids: impl IntoIterator<Item = hsm_ipc::ReleaseId>,
    ) -> Vec<hsm_ipc::ReleaseDetails> {
        self.read_db(|db| {
            ids.into_iter()
                .filter_map(|id| db.get_release_details(id.into()).ok())
                .collect()
        })
    }

    pub fn get_albums(
        &self,
        ids: impl IntoIterator<Item = hsm_ipc::AlbumId>,
    ) -> Vec<hsm_ipc::AlbumDetails> {
        self.read_db(|db| {
            ids.into_iter()
                .filter_map(|id| db.get_album_details(id.into()).ok())
                .collect()
        })
    }

    pub fn get_artists(
        &self,
        ids: impl IntoIterator<Item = hsm_ipc::ArtistId>,
    ) -> Vec<hsm_ipc::ArtistDetails> {
        self.read_db(|db| {
            ids.into_iter()
                .filter_map(|id| db.get_artist_details(id.into()).ok())
                .collect()
        })
    }

    pub fn get_playlists(
        &self,
        ids: impl IntoIterator<Item = hsm_ipc::PlaylistId>,
    ) -> Vec<hsm_ipc::PlaylistDetails> {
        self.read_db(|db| {
            ids.into_iter()
                .filter_map(|id| db.get_playlist_details(id.into()).ok())
                .collect()
        })
    }

    pub fn search_general(
        &self,
        query: &hsm_ipc::GeneralSearchQuery,
    ) -> hsm_ipc::SearchPage<hsm_ipc::SearchResult> {
        self.read_db(|db| db.search_general(query))
    }

    pub fn search_insert_items(
        &self,
        query: &hsm_ipc::InsertItemSearchQuery,
    ) -> hsm_ipc::SearchPage<hsm_ipc::InsertItemSummary> {
        self.read_db(|db| db.search_insert_items(query))
    }

    pub fn search_songs(
        &self,
        query: &hsm_ipc::SongSearchQuery,
    ) -> hsm_ipc::SearchPage<hsm_ipc::SongSummary> {
        self.read_db(|db| db.search_songs(query))
    }

    pub fn search_releases(
        &self,
        query: &hsm_ipc::ReleaseSearchQuery,
    ) -> hsm_ipc::SearchPage<hsm_ipc::ReleaseSummary> {
        self.read_db(|db| db.search_releases(query))
    }

    pub fn search_albums(
        &self,
        query: &hsm_ipc::AlbumSearchQuery,
    ) -> hsm_ipc::SearchPage<hsm_ipc::AlbumSummary> {
        self.read_db(|db| db.search_albums(query))
    }

    pub fn search_artists(
        &self,
        query: &hsm_ipc::ArtistSearchQuery,
    ) -> hsm_ipc::SearchPage<hsm_ipc::ArtistSummary> {
        self.read_db(|db| db.search_artists(query))
    }

    pub fn search_playlists(
        &self,
        query: &hsm_ipc::PlaylistSearchQuery,
    ) -> hsm_ipc::SearchPage<hsm_ipc::PlaylistSummary> {
        self.read_db(|db| db.search_playlists(query))
    }

    pub fn get_song_preferred_track(
        &self,
        id: hsm_ipc::SongId,
        provider: Option<hsm_ipc::ProviderId>,
    ) -> Result<Option<hsm_ipc::TrackDetails>, MissingDatabaseId> {
        self.read_db(|db| db.get_song_preferred_track(id.into(), provider.map(Into::into).as_ref()))
    }

    pub fn get_song_preferred_tracks(
        &self,
        ids: impl IntoIterator<Item = hsm_ipc::SongId>,
        provider: Option<hsm_ipc::ProviderId>,
    ) -> Vec<hsm_ipc::TrackDetails> {
        let provider = provider.map(Into::into);

        self.read_db(|db| {
            ids.into_iter()
                .filter_map(|id| {
                    db.get_song_preferred_track(id.into(), provider.as_ref())
                        .ok()
                        .flatten()
                })
                .collect()
        })
    }

    pub fn get_release_preferred_track_group(
        &self,
        id: hsm_ipc::ReleaseId,
        provider: Option<hsm_ipc::ProviderId>,
    ) -> Result<Option<hsm_ipc::TrackGroupDetails>, MissingDatabaseId> {
        self.read_db(|db| {
            db.get_release_preferred_track_group(id.into(), provider.map(Into::into).as_ref())
        })
    }

    pub fn get_release_preferred_track_groups(
        &self,
        ids: impl IntoIterator<Item = hsm_ipc::ReleaseId>,
        provider: Option<hsm_ipc::ProviderId>,
    ) -> Vec<hsm_ipc::TrackGroupDetails> {
        let provider = provider.map(Into::into);

        self.read_db(|db| {
            ids.into_iter()
                .filter_map(|id| {
                    db.get_release_preferred_track_group(id.into(), provider.as_ref())
                        .ok()
                        .flatten()
                })
                .collect()
        })
    }

    pub fn get_album_preferred_track_group(
        &self,
        id: hsm_ipc::AlbumId,
        provider: Option<hsm_ipc::ProviderId>,
    ) -> Result<Option<hsm_ipc::TrackGroupDetails>, MissingDatabaseId> {
        self.read_db(|db| {
            db.get_album_preferred_track_group(id.into(), provider.map(Into::into).as_ref())
        })
    }

    pub fn get_album_preferred_track_groups(
        &self,
        ids: impl IntoIterator<Item = hsm_ipc::AlbumId>,
        provider: Option<hsm_ipc::ProviderId>,
    ) -> Vec<hsm_ipc::TrackGroupDetails> {
        let provider = provider.map(Into::into);

        self.read_db(|db| {
            ids.into_iter()
                .filter_map(|id| {
                    db.get_album_preferred_track_group(id.into(), provider.as_ref())
                        .ok()
                        .flatten()
                })
                .collect()
        })
    }

    pub fn set_song_preferred_tracks(
        &self,
        id: hsm_ipc::SongId,
        track_ids: Vec<hsm_ipc::TrackId>,
    ) -> Result<(), MissingDatabaseId> {
        self.write_db(|db| {
            db.set_song_preferred_tracks(id.into(), track_ids.into_iter().map(Into::into).collect())
        })
    }

    pub fn set_release_preferred_track_groups(
        &self,
        id: hsm_ipc::ReleaseId,
        group_ids: Vec<hsm_ipc::TrackGroupId>,
    ) -> Result<(), MissingDatabaseId> {
        self.write_db(|db| {
            db.set_release_preferred_track_groups(
                id.into(),
                group_ids.into_iter().map(Into::into).collect(),
            )
        })
    }

    pub fn set_album_preferred_releases(
        &self,
        id: hsm_ipc::AlbumId,
        release_ids: Vec<hsm_ipc::ReleaseId>,
    ) -> Result<(), MissingDatabaseId> {
        self.write_db(|db| {
            db.set_album_preferred_releases(
                id.into(),
                release_ids.into_iter().map(Into::into).collect(),
            )
        })
    }
}

fn start_database(
    executor: &Arc<Executor<'static>>,
    mut store: DatabaseStore,
    config: DatabaseConfig,
    event_tx: async_broadcast::Sender<hsm_ipc::Event>,
) -> (DatabaseHandle, AutosaveTask) {
    store.rebuild_providers(ProviderPriorities::from_config(&config));
    store.check_integrity();

    let (mbid_wake_tx, mbid_wake_rx) = channel::bounded(1);
    let (autosave_wake_tx, autosave_wake_rx) = channel::bounded(1);

    let handle = DatabaseHandle(Arc::new(MusicDatabase {
        next_job_id: AtomicU32::new(0),
        active_jobs: Mutex::new(HashSet::new()),

        state: RwLock::new(DatabaseState { config, store }),
        mbid_wake_tx,
        autosave_wake_tx: autosave_wake_tx.clone(),
        event_tx,
    }));

    executor
        .spawn(fetch_incomplete_mbids(handle.clone(), mbid_wake_rx))
        .detach();

    let autosaver = start_autosave_task(
        executor,
        handle.clone(),
        (autosave_wake_tx, autosave_wake_rx),
    );

    (handle, autosaver)
}

pub async fn load_or_init_database(
    executor: &Arc<Executor<'static>>,
    config: DatabaseConfig,
    event_tx: async_broadcast::Sender<hsm_ipc::Event>,
) -> Result<(DatabaseHandle, AutosaveTask), LoadDbError> {
    let store = load_db(config.database_file_path.clone()).await?;

    let handle = if let Some(mut store) = store {
        store.rebuild_derived();
        info!(
            "Loaded database file from {}",
            config.database_file_path.display()
        );
        start_database(executor, store, config, event_tx)
    } else {
        info!(
            "Database file not found at {}",
            config.database_file_path.display()
        );
        info!(
            "Initializing blank database at {}",
            config.database_file_path.display()
        );
        start_database(executor, DatabaseStore::default(), config, event_tx)
    };

    Ok(handle)
}

impl DatabaseStore {
    pub fn check_integrity(&self) {
        todo!()
    }
}
