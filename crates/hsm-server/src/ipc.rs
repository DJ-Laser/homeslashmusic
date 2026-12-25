use std::{
    mem::DropGuard,
    path::{Path, PathBuf},
    time::Duration,
};

use futures_concurrency::concurrent_stream::{ConcurrentStream as _, IntoConcurrentStream as _};
use hsm_ipc::{
    AlbumDetails, AlbumSummary, ArtistDetails, ArtistSummary, InsertItemSummary, JobId, LoopMode,
    PlaybackState, PlaylistDetails, PlaylistSummary, ProviderId, QueuedTrack, QueuedTrackId,
    ReleaseDetails, ReleaseSummary, SearchPage, SearchResult, SeekPosition, SingleMode,
    SongDetails, SongSummary, TrackDetails, TrackGroupDetails, requests, server::RequestHandler,
};
use log::{error, info, warn};
use smol::{
    io::{self, BufReader},
    net::unix::{UnixListener, UnixStream},
    stream::StreamExt as _,
};
use thiserror::Error;

use crate::{
    AppHandle,
    audio::PlayerError,
    database::{InsertItemError, MissingDatabaseId},
};

#[derive(Debug, Error)]
pub enum IpcServerError {
    #[error(
        "The homeslashmusic socket file was already in use at {0} Is another `hsm-server` instance running?"
    )]
    SocketInUse(PathBuf),

    #[error("Failed to create ipc socket: {0}")]
    CreateFailed(#[source] io::Error),

    #[error("Listener unexpectedly closed")]
    ListenerClosed,
}

async fn is_socket_in_use(socket_path: &Path) -> Result<bool, IpcServerError> {
    let socket_in_use = match UnixStream::connect(&socket_path).await {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
            smol::fs::remove_file(&socket_path).await.map(|()| false)
        }
        Err(error) => Err(error),
        Ok(_) => Ok(true),
    }
    .map_err(IpcServerError::CreateFailed)?;

    Ok(socket_in_use)
}

fn cleanup_socket(socket_path: &Path) {
    if let Err(error) = std::fs::remove_file(socket_path) {
        error!("Failed to remove ipc socket file: {error}");
    }
}

pub async fn run_ipc_server(handle: AppHandle) -> Result<(), IpcServerError> {
    let socket_path = PathBuf::from(hsm_ipc::socket::socket_path());
    if is_socket_in_use(&socket_path).await? {
        return Err(IpcServerError::SocketInUse(socket_path));
    }

    if let Some(parent) = socket_path.parent() {
        smol::fs::create_dir_all(parent)
            .await
            .map_err(IpcServerError::CreateFailed)?;
    }

    let listener = DropGuard::new(
        UnixListener::bind(&socket_path).map_err(IpcServerError::CreateFailed)?,
        |_| cleanup_socket(&socket_path),
    );

    info!("Listening for ipc clients on {}", socket_path.display());

    while let Some(stream) = listener.incoming().next().await {
        match stream {
            Err(error) => {
                error!("Failed accept ipc client connection: {error}");
            }
            Ok(stream) => {
                let stream_handle = handle.clone();
                handle
                    .executor
                    .spawn(async move {
                        let mut reader = BufReader::new(stream.clone());
                        let mut writer = stream;

                        if let Err(error) = hsm_ipc::server::handle_connection(
                            &stream_handle,
                            &mut reader,
                            &mut writer,
                        )
                        .await
                        {
                            warn!("Error handling client connection: {error}");
                        }
                    })
                    .detach();
            }
        }
    }

    Err(IpcServerError::ListenerClosed)
}

impl From<PlayerError> for hsm_ipc::ProtocolError {
    fn from(value: PlayerError) -> Self {
        match value {
            PlayerError::TrackIdNotFound(_) | PlayerError::TrackIndexNotFound(_) => {
                hsm_ipc::ProtocolError::NotFound(value.to_string())
            }

            PlayerError::DuplicateTrackId(_) => {
                hsm_ipc::ProtocolError::Arguments(value.to_string())
            }

            _ => hsm_ipc::ProtocolError::Server(value.to_string()),
        }
    }
}

impl From<InsertItemError> for hsm_ipc::ProtocolError {
    fn from(value: InsertItemError) -> Self {
        match value {
            InsertItemError::Missing(_) => hsm_ipc::ProtocolError::NotFound(value.to_string()),
            InsertItemError::SongNoTracks(_)
            | InsertItemError::ReleaseNoTrackGroups(_)
            | InsertItemError::AlbumNoTrackGroups(_)
            | InsertItemError::PlaylistsUnsupported => {
                hsm_ipc::ProtocolError::Arguments(value.to_string())
            }
        }
    }
}

impl From<MissingDatabaseId> for hsm_ipc::ProtocolError {
    fn from(value: MissingDatabaseId) -> Self {
        hsm_ipc::ProtocolError::NotFound(value.to_string())
    }
}

impl RequestHandler for AppHandle {
    fn subscribe_events(&self) -> async_broadcast::Receiver<hsm_ipc::Event> {
        self.subscribe()
    }

    async fn handle_parallel(
        &self,
        requests: Vec<impl Future<Output = Result<String, hsm_ipc::ProtocolError>> + Send>,
    ) -> Vec<Result<String, hsm_ipc::ProtocolError>> {
        requests
            .into_co_stream()
            .map(async |f| f.await)
            .collect()
            .await
    }

    async fn handle_get_version(
        &self,
        _request: requests::GetVersion,
    ) -> Result<hsm_ipc::Version, hsm_ipc::ProtocolError> {
        Ok(hsm_ipc::version())
    }

    async fn handle_get_playback_state(
        &self,
        _request: requests::GetPlaybackState,
    ) -> Result<PlaybackState, hsm_ipc::ProtocolError> {
        Ok(self.player.playback_state())
    }

    async fn handle_play(&self, _request: requests::Play) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.play().await;
        Ok(())
    }

    async fn handle_pause(&self, _request: requests::Pause) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.pause();
        Ok(())
    }

    async fn handle_stop_playback(
        &self,
        _request: requests::StopPlayback,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.stop();
        Ok(())
    }

    async fn handle_toggle_playback(
        &self,
        _request: requests::TogglePlayback,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.toggle_playback().await;
        Ok(())
    }

    async fn handle_get_current_queued_track(
        &self,
        _request: requests::GetCurrentQueuedTrack,
    ) -> Result<Option<QueuedTrack>, hsm_ipc::ProtocolError> {
        let Some(current_track) = self.player.current_track() else {
            return Ok(None);
        };

        Ok(Some(self.database.get_queue_track(current_track)))
    }

    async fn handle_get_current_queued_track_id(
        &self,
        _request: requests::GetCurrentQueuedTrackId,
    ) -> Result<Option<QueuedTrackId>, hsm_ipc::ProtocolError> {
        let current_track_id = self.player.current_track_id();

        Ok(current_track_id)
    }

    async fn handle_go_to_track(
        &self,
        requests::GoToTrack(track_id): requests::GoToTrack,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.go_to_track(track_id).await?;

        Ok(())
    }

    async fn handle_go_to_queue_index(
        &self,
        requests::GoToQueueIndex(index): requests::GoToQueueIndex,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.go_to_index(index).await?;

        Ok(())
    }

    async fn handle_go_to_next_track(
        &self,
        _request: requests::GoToNextTrack,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.go_to_next_track().await;
        Ok(())
    }

    async fn handle_go_to_previous_track(
        &self,
        _request: requests::GoToPreviousTrack,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.go_to_previous_track().await?;
        Ok(())
    }

    async fn handle_get_loop_mode(
        &self,
        _request: requests::GetLoopMode,
    ) -> Result<LoopMode, hsm_ipc::ProtocolError> {
        Ok(self.player.loop_mode())
    }

    async fn handle_set_loop_mode(
        &self,
        requests::SetLoopMode(loop_mode): requests::SetLoopMode,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.set_loop_mode(loop_mode).await;
        Ok(())
    }

    async fn handle_get_single_mode(
        &self,
        _request: requests::GetSingleMode,
    ) -> Result<SingleMode, hsm_ipc::ProtocolError> {
        Ok(self.player.single_mode())
    }

    async fn handle_set_single_mode(
        &self,
        requests::SetSingleMode(single_mode): requests::SetSingleMode,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.set_single_mode(single_mode).await;
        Ok(())
    }

    async fn handle_get_shuffle(
        &self,
        _request: requests::GetShuffle,
    ) -> Result<bool, hsm_ipc::ProtocolError> {
        Ok(self.player.shuffle())
    }

    async fn handle_set_shuffle(
        &self,
        requests::SetShuffle(shuffle): requests::SetShuffle,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.set_shuffle(shuffle).await;
        Ok(())
    }

    async fn handle_get_volume(
        &self,
        _request: requests::GetVolume,
    ) -> Result<f32, hsm_ipc::ProtocolError> {
        Ok(self.player.volume())
    }

    async fn handle_set_volume(
        &self,
        requests::SetVolume(volume): requests::SetVolume,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.set_volume(volume);
        Ok(())
    }

    async fn handle_get_position(
        &self,
        _request: requests::GetPosition,
    ) -> Result<Duration, hsm_ipc::ProtocolError> {
        Ok(self.player.position())
    }

    async fn handle_seek_current(
        &self,
        requests::SeekCurrent(seek_offset): requests::SeekCurrent,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.seek(seek_offset.into()).await?;
        Ok(())
    }

    async fn handle_seek_to(
        &self,
        requests::SeekTo(track_id, position): requests::SeekTo,
    ) -> Result<bool, hsm_ipc::ProtocolError> {
        if let Some(current_track_id) = self.player.current_track_id()
            && current_track_id == track_id
        {
            self.player.seek(SeekPosition::To(position)).await?;

            Ok(true)
        } else {
            Ok(false)
        }
    }

    async fn handle_get_queued_tracks(
        &self,
        _request: requests::GetQueuedTracks,
    ) -> Result<Vec<QueuedTrack>, hsm_ipc::ProtocolError> {
        let queue_tracks = self.player.get_tracks();

        Ok(self.database.get_queue_tracks(queue_tracks))
    }

    async fn handle_get_queued_track_ids(
        &self,
        _request: requests::GetQueuedTrackIds,
    ) -> Result<Vec<QueuedTrackId>, hsm_ipc::ProtocolError> {
        Ok(self.player.get_track_ids())
    }

    async fn handle_clear_queue(
        &self,
        _request: requests::ClearQueue,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.clear_tracks();
        Ok(())
    }

    async fn handle_load_item(
        &self,
        requests::LoadItem(item, position): requests::LoadItem,
    ) -> Result<Vec<QueuedTrackId>, hsm_ipc::ProtocolError> {
        let insert_tracks = self.database.get_insert_tracks_single(&item)?;

        let queued_ids = self
            .player
            .insert_tracks(position, insert_tracks, false)
            .await?;

        Ok(queued_ids)
    }

    async fn handle_load_items(
        &self,
        requests::LoadItems(items, position): requests::LoadItems,
    ) -> Result<Vec<QueuedTrackId>, hsm_ipc::ProtocolError> {
        let insert_tracks = self.database.get_insert_tracks(items);

        let queued_ids = self
            .player
            .insert_tracks(position, insert_tracks, false)
            .await?;

        Ok(queued_ids)
    }

    async fn handle_move_tracks(
        &self,
        requests::MoveTracks(tracks, position): requests::MoveTracks,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.move_tracks(position, tracks).await?;

        Ok(())
    }

    async fn handle_remove_tracks(
        &self,
        requests::RemoveTracks(tracks): requests::RemoveTracks,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.player.remove_tracks(tracks).await?;

        Ok(())
    }

    async fn handle_update_database(
        &self,
        _request: requests::UpdateDatabase,
    ) -> Result<JobId, hsm_ipc::ProtocolError> {
        let (job_id, task) = self.database.spawn_update(&self.executor, None);
        task.detach();

        Ok(job_id)
    }

    async fn handle_update_providers(
        &self,
        requests::UpdateProviders(providers): requests::UpdateProviders,
    ) -> Result<JobId, hsm_ipc::ProtocolError> {
        let (job_id, task) = self.database.spawn_update(&self.executor, Some(providers));
        task.detach();

        Ok(job_id)
    }

    async fn handle_active_jobs(
        &self,
        _request: requests::ActiveJobs,
    ) -> Result<Vec<JobId>, hsm_ipc::ProtocolError> {
        Ok(self.database.active_job_ids())
    }

    async fn handle_get_providers(
        &self,
        _request: requests::GetProviders,
    ) -> Result<Vec<ProviderId>, hsm_ipc::ProtocolError> {
        Ok(self.database.get_providers())
    }

    async fn handle_search(
        &self,
        requests::Search(query): requests::Search,
    ) -> Result<SearchPage<SearchResult>, hsm_ipc::ProtocolError> {
        Ok(self.database.search_general(&query))
    }

    async fn handle_search_insert_items(
        &self,
        requests::SearchInsertItems(query): requests::SearchInsertItems,
    ) -> Result<SearchPage<InsertItemSummary>, hsm_ipc::ProtocolError> {
        Ok(self.database.search_insert_items(&query))
    }

    async fn handle_search_songs(
        &self,
        requests::SearchSongs(query): requests::SearchSongs,
    ) -> Result<SearchPage<SongSummary>, hsm_ipc::ProtocolError> {
        Ok(self.database.search_songs(&query))
    }

    async fn handle_search_releases(
        &self,
        requests::SearchReleases(query): requests::SearchReleases,
    ) -> Result<SearchPage<ReleaseSummary>, hsm_ipc::ProtocolError> {
        Ok(self.database.search_releases(&query))
    }

    async fn handle_search_albums(
        &self,
        requests::SearchAlbums(query): requests::SearchAlbums,
    ) -> Result<SearchPage<AlbumSummary>, hsm_ipc::ProtocolError> {
        Ok(self.database.search_albums(&query))
    }

    async fn handle_search_artists(
        &self,
        requests::SearchArtists(query): requests::SearchArtists,
    ) -> Result<SearchPage<ArtistSummary>, hsm_ipc::ProtocolError> {
        Ok(self.database.search_artists(&query))
    }

    async fn handle_search_playlists(
        &self,
        requests::SearchPlaylists(query): requests::SearchPlaylists,
    ) -> Result<SearchPage<PlaylistSummary>, hsm_ipc::ProtocolError> {
        Ok(self.database.search_playlists(&query))
    }

    async fn handle_get_track(
        &self,
        requests::GetTrack(id): requests::GetTrack,
    ) -> Result<TrackDetails, hsm_ipc::ProtocolError> {
        let track = self.database.get_track(id)?;

        Ok(track)
    }

    async fn handle_get_track_group(
        &self,
        requests::GetTrackGroup(id): requests::GetTrackGroup,
    ) -> Result<TrackGroupDetails, hsm_ipc::ProtocolError> {
        let track_group = self.database.get_track_group(id)?;

        Ok(track_group)
    }

    async fn handle_get_song(
        &self,
        requests::GetSong(id): requests::GetSong,
    ) -> Result<SongDetails, hsm_ipc::ProtocolError> {
        let song = self.database.get_song(id)?;

        Ok(song)
    }

    async fn handle_get_release(
        &self,
        requests::GetRelease(id): requests::GetRelease,
    ) -> Result<ReleaseDetails, hsm_ipc::ProtocolError> {
        let release = self.database.get_release(id)?;

        Ok(release)
    }

    async fn handle_get_album(
        &self,
        requests::GetAlbum(id): requests::GetAlbum,
    ) -> Result<AlbumDetails, hsm_ipc::ProtocolError> {
        let album = self.database.get_album(id)?;

        Ok(album)
    }

    async fn handle_get_artist(
        &self,
        requests::GetArtist(id): requests::GetArtist,
    ) -> Result<ArtistDetails, hsm_ipc::ProtocolError> {
        let artist = self.database.get_artist(id)?;

        Ok(artist)
    }

    async fn handle_get_playlist(
        &self,
        requests::GetPlaylist(id): requests::GetPlaylist,
    ) -> Result<PlaylistDetails, hsm_ipc::ProtocolError> {
        let playlist = self.database.get_playlist(id)?;

        Ok(playlist)
    }

    async fn handle_get_tracks(
        &self,
        requests::GetTracks(ids): requests::GetTracks,
    ) -> Result<Vec<TrackDetails>, hsm_ipc::ProtocolError> {
        Ok(self.database.get_tracks(ids))
    }

    async fn handle_get_track_groups(
        &self,
        requests::GetTrackGroups(ids): requests::GetTrackGroups,
    ) -> Result<Vec<TrackGroupDetails>, hsm_ipc::ProtocolError> {
        Ok(self.database.get_track_groups(ids))
    }

    async fn handle_get_songs(
        &self,
        requests::GetSongs(ids): requests::GetSongs,
    ) -> Result<Vec<SongDetails>, hsm_ipc::ProtocolError> {
        Ok(self.database.get_songs(ids))
    }

    async fn handle_get_releases(
        &self,
        requests::GetReleases(ids): requests::GetReleases,
    ) -> Result<Vec<ReleaseDetails>, hsm_ipc::ProtocolError> {
        Ok(self.database.get_releases(ids))
    }

    async fn handle_get_albums(
        &self,
        requests::GetAlbums(ids): requests::GetAlbums,
    ) -> Result<Vec<AlbumDetails>, hsm_ipc::ProtocolError> {
        Ok(self.database.get_albums(ids))
    }

    async fn handle_get_artists(
        &self,
        requests::GetArtists(ids): requests::GetArtists,
    ) -> Result<Vec<ArtistDetails>, hsm_ipc::ProtocolError> {
        Ok(self.database.get_artists(ids))
    }

    async fn handle_get_playlists(
        &self,
        requests::GetPlaylists(ids): requests::GetPlaylists,
    ) -> Result<Vec<PlaylistDetails>, hsm_ipc::ProtocolError> {
        Ok(self.database.get_playlists(ids))
    }

    async fn handle_get_song_preferred_track(
        &self,
        requests::GetSongPreferredTrack(id, provider): requests::GetSongPreferredTrack,
    ) -> Result<Option<TrackDetails>, hsm_ipc::ProtocolError> {
        let track = self.database.get_song_preferred_track(id, provider)?;

        Ok(track)
    }

    async fn handle_get_song_preferred_tracks(
        &self,
        requests::GetSongPreferredTracks(ids, provider): requests::GetSongPreferredTracks,
    ) -> Result<Vec<TrackDetails>, hsm_ipc::ProtocolError> {
        Ok(self.database.get_song_preferred_tracks(ids, provider))
    }

    async fn handle_get_release_preferred_track_group(
        &self,
        requests::GetReleasePreferredTrackGroup(id, provider): requests::GetReleasePreferredTrackGroup,
    ) -> Result<Option<TrackGroupDetails>, hsm_ipc::ProtocolError> {
        let track_group = self
            .database
            .get_release_preferred_track_group(id, provider)?;

        Ok(track_group)
    }

    async fn handle_get_release_preferred_track_groups(
        &self,
        requests::GetReleasePreferredTrackGroups(ids, provider): requests::GetReleasePreferredTrackGroups,
    ) -> Result<Vec<TrackGroupDetails>, hsm_ipc::ProtocolError> {
        Ok(self
            .database
            .get_release_preferred_track_groups(ids, provider))
    }

    async fn handle_get_album_preferred_track_group(
        &self,
        requests::GetAlbumPreferredTrackGroup(id, provider): requests::GetAlbumPreferredTrackGroup,
    ) -> Result<Option<TrackGroupDetails>, hsm_ipc::ProtocolError> {
        let track_group = self
            .database
            .get_album_preferred_track_group(id, provider)?;

        Ok(track_group)
    }

    async fn handle_get_album_preferred_track_groups(
        &self,
        requests::GetAlbumPreferredTrackGroups(ids, provider): requests::GetAlbumPreferredTrackGroups,
    ) -> Result<Vec<TrackGroupDetails>, hsm_ipc::ProtocolError> {
        Ok(self
            .database
            .get_album_preferred_track_groups(ids, provider))
    }

    async fn handle_set_song_preferred_tracks(
        &self,
        requests::SetSongPreferredTracks(id, track_ids): requests::SetSongPreferredTracks,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.database.set_song_preferred_tracks(id, track_ids)?;

        Ok(())
    }

    async fn handle_set_release_preferred_track_groups(
        &self,
        requests::SetReleasePreferredTrackGroups(id, group_ids): requests::SetReleasePreferredTrackGroups,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.database
            .set_release_preferred_track_groups(id, group_ids)?;

        Ok(())
    }

    async fn handle_set_album_preferred_releases(
        &self,
        requests::SetAlbumPreferredReleases(id, release_ids): requests::SetAlbumPreferredReleases,
    ) -> Result<(), hsm_ipc::ProtocolError> {
        self.database
            .set_album_preferred_releases(id, release_ids)?;

        Ok(())
    }
}
