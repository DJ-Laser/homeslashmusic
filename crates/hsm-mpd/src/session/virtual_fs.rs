use std::{collections::HashMap, sync::Arc};

use hsm_ipc::{
    AlbumFilterKey, AlbumId, AlbumSearchQuery, ArtistFilterKey, ArtistSearchQuery, FilterExpr,
    PlaylistFilterKey, PlaylistSearchQuery, ProviderFilter, SearchQuery as _, SearchSingleMode,
    SongFilterKey, SongSearchQuery, StringFilter, TrackGroupDetails,
    client::{BatchRequestBuilder, nonblocking::Client},
    requests,
};
use smol::io::{AsyncBufRead, AsyncWrite};

use crate::{
    protocol::{VirtualFs, VirtualFsAudioFile},
    session::{IdleSubsystem, SessionError, SharedSessionState, SubsystemVersions},
};

struct IdleTracker {
    notify_rx: async_watch::Receiver<SubsystemVersions>,
    last_subsystem_versions: SubsystemVersions,
}

impl IdleTracker {
    async fn await_db_change(&mut self) {
        loop {
            if self.notify_rx.changed().await.is_err() {
                std::future::pending::<!>().await;
            }

            let latest = self.notify_rx.borrow_and_update();
            let changed = self.last_subsystem_versions.update(
                &latest,
                IdleSubsystem::Database | IdleSubsystem::StoredPlaylist,
            );

            if !changed.is_empty() {
                return;
            }
        }
    }
}

pub struct VirtualFsManager<R, W> {
    connection: Client<R, W>,
    idle_tracker: IdleTracker,
    shared_state: Arc<SharedSessionState>,
}

impl<R, W> VirtualFsManager<R, W> {
    pub(super) fn subscribe_new(
        connection: Client<R, W>,
        notify_tx: &async_watch::Sender<SubsystemVersions>,
        shared_state: Arc<SharedSessionState>,
    ) -> Self {
        Self {
            connection,
            idle_tracker: IdleTracker {
                notify_rx: notify_tx.subscribe(),
                last_subsystem_versions: notify_tx.borrow().clone(),
            },
            shared_state,
        }
    }
}

impl<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin> VirtualFsManager<R, W> {
    pub async fn run(mut self) -> Result<!, SessionError> {
        loop {
            let fs = Self::build_fs(&mut self.connection).await?;
            self.shared_state.virtual_fs_cache.store(Arc::new(fs));

            self.idle_tracker.await_db_change().await;
        }
    }

    async fn build_fs(connection: &mut Client<R, W>) -> Result<VirtualFs, SessionError> {
        fn sanitize_component(s: &str) -> String {
            s.replace('/', "_")
        }

        let mut fs = VirtualFs::default();

        let song_search = SongSearchQuery::new(FilterExpr::and([
            SongFilterKey::Provider(ProviderFilter::Exists),
            SongFilterKey::Album(StringFilter::NotExists),
        ]))
        .with_single_mode(SearchSingleMode::ExcludeAlbums);

        let playlist_search =
            PlaylistSearchQuery::new(PlaylistFilterKey::Provider(ProviderFilter::Exists));

        let album_search = AlbumSearchQuery::new(AlbumFilterKey::Provider(ProviderFilter::Exists))
            .with_single_mode(SearchSingleMode::ExcludeAlbums);

        let mut batch = BatchRequestBuilder::new();
        let artists = batch.push(requests::SearchArtists(
            ArtistSearchQuery::new(ArtistFilterKey::Provider(ProviderFilter::Exists))
                .with_limit(Some(0)),
        ));
        let songs = batch.push(requests::SearchSongs(song_search.clone()));
        let playlists = batch.push(requests::SearchPlaylists(playlist_search.clone()));
        let albums = batch.push(requests::SearchAlbums(album_search.clone()));

        let mut res = connection.send(batch.parallel()).await?;
        let artists = res.take(artists)?;
        let mut albums = res.take(albums)?;
        let mut songs = res.take(songs)?;
        let mut playlists = res.take(playlists)?;

        fs.set_num_albums(albums.total_count);
        fs.set_num_artists(artists.total_count);

        loop {
            for song in &songs.items {
                let path = sanitize_component(&song.title);
                fs.put_audio_file(
                    &path,
                    VirtualFsAudioFile::Song(song.id),
                    song.length.map_or_default(|length| length.as_secs()),
                );
            }

            let next_offset = songs.offset + songs.items.len() as u64;
            if next_offset >= songs.total_count {
                break;
            }

            songs = connection
                .send(requests::SearchSongs(
                    song_search.clone().with_offset(next_offset),
                ))
                .await?;
        }

        loop {
            for playlist in &playlists.items {
                let path = sanitize_component(&playlist.title);
                fs.put_playlist_file(&path, playlist.id);
            }

            let next_offset = playlists.offset + playlists.items.len() as u64;
            if next_offset >= playlists.total_count {
                break;
            }

            playlists = connection
                .send(requests::SearchPlaylists(
                    playlist_search.clone().with_offset(next_offset),
                ))
                .await?;
        }

        loop {
            let album_ids: Vec<_> = albums.items.iter().map(|a| a.id).collect();
            let track_groups: HashMap<AlbumId, TrackGroupDetails> = connection
                .send(requests::GetAlbumPreferredTrackGroups(album_ids, None))
                .await?
                .into_iter()
                .map(|track_group| (track_group.release.album.id, track_group))
                .collect();

            for album in &albums.items {
                let Some(track_group) = track_groups.get(&album.id) else {
                    continue;
                };

                let album_dir = sanitize_component(&album.title);

                for track in &track_group.tracks {
                    let file_name = sanitize_component(&track.song.title);
                    let full_path = format!("{album_dir}/{file_name}");

                    fs.put_audio_file(
                        &full_path,
                        VirtualFsAudioFile::Track(track.id),
                        track.length.as_secs(),
                    );
                }
            }

            let next_offset = albums.offset + albums.items.len() as u64;
            if next_offset >= albums.total_count {
                break;
            }

            albums = connection
                .send(requests::SearchAlbums(
                    album_search.clone().with_offset(next_offset),
                ))
                .await?;
        }

        Ok(fs)
    }
}
