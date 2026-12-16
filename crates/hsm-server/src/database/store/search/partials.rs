use hsm_ipc::{
    AlbumFilterKeyView, AlbumSummary, ArtistFilterKeyView, ArtistSummary, PlaylistFilterKeyView,
    PlaylistSummary, SearchQuery, SongFilterKeyView, SongSummary, TrackFilterKeyView,
    TrackGroupFilterKeyView, TrackGroupSummary, TrackSummary,
};

use crate::database::store::{DatabaseStore, search::SearchEngine};

impl DatabaseStore {
    pub fn search_tracks_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(&Q::FilterKey) -> Option<TrackFilterKeyView<'_>>,
        map_out: impl Fn(TrackSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
    ) where
        Q: SearchQuery,
    {
        engine.search_into(
            &self.tracks,
            |(id, track), key, scorer| {
                map_key(key).map_or(Some(0), |k| self.score_track(id, track, k, scorer))
            },
            |(id, track)| map_out(self.track_summary(id, track)),
            out,
        );
    }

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
            |(id, song)| map_out(Self::song_summary(id, song)),
            out,
        );
    }

    pub fn search_track_groups_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(&Q::FilterKey) -> Option<TrackGroupFilterKeyView<'_>>,
        map_out: impl Fn(TrackGroupSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
    ) where
        Q: SearchQuery,
    {
        engine.search_into(
            &self.track_groups,
            |(id, track_group), key, scorer| {
                map_key(key).map_or(Some(0), |k| {
                    self.score_track_group(id, track_group, k, scorer)
                })
            },
            |(id, track_group)| map_out(self.track_group_summary(id, track_group)),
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
            |(id, album)| map_out(Self::album_summary(id, album)),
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
            |(id, artist)| map_out(Self::artist_summary(id, artist)),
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
            |(id, playlist)| map_out(Self::playlist_summary(id, playlist)),
            out,
        );
    }
}
