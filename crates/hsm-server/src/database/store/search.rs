mod engine;
mod general;
mod partials;
mod scoring;
mod sorting;

use hsm_ipc::{
    AlbumSearchQuery, AlbumSummary, ArtistSearchQuery, ArtistSummary, PlaylistSearchQuery,
    PlaylistSummary, SongSearchQuery, SongSummary,
};

use crate::database::store::{DatabaseStore, search::engine::SearchEngine};

pub const SEARCH_DEFAULT_LIMIT: usize = 100;
pub const SEARCH_MAX_LIMIT: usize = 1000;

impl DatabaseStore {
    pub fn search_songs(&self, query: &SongSearchQuery) -> hsm_ipc::SearchPage<SongSummary> {
        SearchEngine::search(
            query,
            &self.songs,
            |(id, song), key, pat| self.score_song(id, song, key.into(), pat),
            |(id, _)| self.get_song_summary(id),
            Self::sort_song,
        )
    }

    pub fn search_albums(&self, query: &AlbumSearchQuery) -> hsm_ipc::SearchPage<AlbumSummary> {
        SearchEngine::search(
            query,
            &self.albums,
            |(id, album), key, pat| self.score_album(id, album, key.into(), pat),
            |(id, _)| self.get_album_summary(id),
            Self::sort_album,
        )
    }

    pub fn search_artists(&self, query: &ArtistSearchQuery) -> hsm_ipc::SearchPage<ArtistSummary> {
        SearchEngine::search(
            query,
            &self.artists,
            |(id, artist), key, pat| self.score_artist(id, artist, key.into(), pat),
            |(id, _)| self.get_artist_summary(id),
            Self::sort_artist,
        )
    }

    pub fn search_playlists(
        &self,
        query: &PlaylistSearchQuery,
    ) -> hsm_ipc::SearchPage<PlaylistSummary> {
        SearchEngine::search(
            query,
            &self.playlists,
            |(id, playlist), key, pat| Self::score_playlist(id, playlist, key.into(), pat),
            |(id, _)| self.get_playlist_summary(id),
            Self::sort_playlist,
        )
    }
}
