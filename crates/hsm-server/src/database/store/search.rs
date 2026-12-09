mod engine;
mod general;
mod partials;
mod scoring;
mod sorting;

use hsm_ipc::{
    AlbumSearchQuery, AlbumSummary, ArtistSearchQuery, ArtistSummary, PlaylistSearchQuery,
    PlaylistSummary, SongSearchQuery, SongSummary, TrackGroupSearchQuery, TrackGroupSummary,
    TrackSearchQuery, TrackSummary,
};

use crate::database::store::{DatabaseStore, search::engine::SearchEngine};

pub const SEARCH_DEFAULT_LIMIT: usize = 100;
pub const SEARCH_MAX_LIMIT: usize = 1000;

impl DatabaseStore {
    pub fn search_tracks(&self, query: &TrackSearchQuery) -> hsm_ipc::SearchPage<TrackSummary> {
        SearchEngine::search(
            query,
            &self.tracks,
            |(id, track), key, pat| self.score_track(id, track, key, pat),
            |(id, track)| self.track_summary(id, track),
            Self::sort_track,
        )
    }

    pub fn search_track_groups(
        &self,
        query: &TrackGroupSearchQuery,
    ) -> hsm_ipc::SearchPage<TrackGroupSummary> {
        SearchEngine::search(
            query,
            &self.track_groups,
            |(id, track_group), key, pat| self.score_track_group(id, track_group, key, pat),
            |(id, track_group)| self.track_group_summary(id, track_group),
            Self::sort_track_group,
        )
    }

    pub fn search_songs(&self, query: &SongSearchQuery) -> hsm_ipc::SearchPage<SongSummary> {
        SearchEngine::search(
            query,
            &self.songs,
            |(id, song), key, pat| self.score_song(id, song, key, pat),
            |(id, song)| Self::song_summary(id, song),
            Self::sort_song,
        )
    }

    pub fn search_albums(&self, query: &AlbumSearchQuery) -> hsm_ipc::SearchPage<AlbumSummary> {
        SearchEngine::search(
            query,
            &self.albums,
            |(id, album), key, pat| self.score_album(id, album, key, pat),
            |(id, album)| Self::album_summary(id, album),
            Self::sort_album,
        )
    }

    pub fn search_artists(&self, query: &ArtistSearchQuery) -> hsm_ipc::SearchPage<ArtistSummary> {
        SearchEngine::search(
            query,
            &self.artists,
            |(id, artist), key, pat| self.score_artist(id, artist, key, pat),
            |(id, artist)| Self::artist_summary(id, artist),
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
            |(id, playlist), key, pat| Self::score_playlist(id, playlist, key, pat),
            |(id, playlist)| Self::playlist_summary(id, playlist),
            Self::sort_playlist,
        )
    }
}
