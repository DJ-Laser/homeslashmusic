use hsm_ipc::{
    AlbumFilterKeyView, AlbumSummary, ArtistFilterKeyView, ArtistSummary, PlaylistFilterKeyView,
    PlaylistSummary, ReleaseFilterKeyView, ReleaseSummary, SearchQuery, SongFilterKeyView,
    SongSummary,
};

use crate::database::store::{DatabaseStore, search::SearchEngine};

impl DatabaseStore {
    pub fn search_songs_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(&Q::FilterKey) -> Option<SongFilterKeyView<'_>>,
        map_out: impl Fn(SongSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
    ) where
        Q: SearchQuery,
    {
        engine.search_into(
            &self.songs,
            |(id, song), key, scorer| {
                map_key(key).map_or(Some(0), |k| self.score_song(id, song, k, scorer))
            },
            |(id, _)| self.get_song_summary(id).map(&map_out),
            out,
        );
    }

    pub fn search_releases_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(&Q::FilterKey) -> Option<ReleaseFilterKeyView<'_>>,
        map_out: impl Fn(ReleaseSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
    ) where
        Q: SearchQuery,
    {
        engine.search_into(
            &self.releases,
            |(id, song), key, scorer| {
                map_key(key).map_or(Some(0), |k| self.score_release(id, song, k, scorer))
            },
            |(id, _)| self.get_release_summary(id).map(&map_out),
            out,
        );
    }

    pub fn search_albums_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(&Q::FilterKey) -> Option<AlbumFilterKeyView<'_>>,
        map_out: impl Fn(AlbumSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
    ) where
        Q: SearchQuery,
    {
        engine.search_into(
            &self.albums,
            |(id, album), key, scorer| {
                map_key(key).map_or(Some(0), |k| self.score_album(id, album, k, scorer))
            },
            |(id, _)| self.get_album_summary(id).map(&map_out),
            out,
        );
    }

    pub fn search_artists_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(&Q::FilterKey) -> Option<ArtistFilterKeyView<'_>>,
        map_out: impl Fn(ArtistSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
    ) where
        Q: SearchQuery,
    {
        engine.search_into(
            &self.artists,
            |(id, artist), key, scorer| {
                map_key(key).map_or(Some(0), |k| self.score_artist(id, artist, k, scorer))
            },
            |(id, _)| self.get_artist_summary(id).map(&map_out),
            out,
        );
    }

    pub fn search_playlists_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(&Q::FilterKey) -> Option<PlaylistFilterKeyView<'_>>,
        map_out: impl Fn(PlaylistSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
    ) where
        Q: SearchQuery,
    {
        engine.search_into(
            &self.playlists,
            |(id, playlist), key, scorer| {
                map_key(key).and_then(|k| Self::score_playlist(id, playlist, k, scorer))
            },
            |(id, _)| self.get_playlist_summary(id).map(&map_out),
            out,
        );
    }
}
