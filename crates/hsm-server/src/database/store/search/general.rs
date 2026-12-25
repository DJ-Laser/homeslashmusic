use hsm_ipc::{
    AlbumFilterKeyView, AlbumSummary, ArtistFilterKeyView, ArtistSummary, GeneralFilterKey,
    GeneralSearchQuery, GeneralSortKey, InsertItemFilterKey, InsertItemSearchQuery,
    InsertItemSortKey, InsertItemSummary, PlaylistFilterKeyView, PlaylistSummary,
    ReleaseFilterKeyView, ReleaseSummary, SearchQuery, SearchReleaseMode, SearchResult,
    SearchSingleMode, SongFilterKeyView, SongSummary,
};

use crate::database::store::{
    AlbumData, DatabaseStore, SongData, releases::ReleaseData, search::SearchEngine,
};

fn title_or_name(res: &SearchResult) -> &str {
    match res {
        SearchResult::Song(s) => &s.title,
        SearchResult::Release(r) => &r.title,
        SearchResult::Album(a) => &a.title,
        SearchResult::Artist(a) => a.sort_name.as_deref().unwrap_or(&a.name),
        SearchResult::Playlist(p) => &p.title,
    }
}

fn insert_item_title(res: &InsertItemSummary) -> &str {
    match res {
        InsertItemSummary::Song(s) => &s.title,
        InsertItemSummary::Release(r) => &r.title,
        InsertItemSummary::Album(a) => &a.title,
        InsertItemSummary::Playlist(p) => &p.title,
    }
}

impl DatabaseStore {
    fn should_include_song(&self, song: &SongData, single_mode: SearchSingleMode) -> bool {
        !(single_mode == SearchSingleMode::ExcludeSongs && self.is_song_single(song))
    }

    fn should_include_album(
        &self,
        album: &AlbumData,
        single_mode: SearchSingleMode,
        release_mode: SearchReleaseMode,
    ) -> bool {
        if single_mode == SearchSingleMode::ExcludeAlbums && self.is_album_single(album) {
            return false;
        }

        match release_mode {
            SearchReleaseMode::Both
            | SearchReleaseMode::CollapseSingleRelease
            | SearchReleaseMode::AlbumsOnly => true,
            SearchReleaseMode::AlbumsOrReleases => album.derived.releases().len() <= 1,
            SearchReleaseMode::ReleasesOnly => false,
        }
    }

    fn should_include_release(
        &self,
        release: &ReleaseData,
        single_mode: SearchSingleMode,
        release_mode: SearchReleaseMode,
    ) -> bool {
        if single_mode == SearchSingleMode::ExcludeAlbums && self.is_release_single(release) {
            return false;
        }

        match release_mode {
            SearchReleaseMode::Both | SearchReleaseMode::ReleasesOnly => true,
            SearchReleaseMode::CollapseSingleRelease | SearchReleaseMode::AlbumsOrReleases => self
                .get_album(release.album)
                .map_or(true, |album| album.derived.releases().len() > 1),
            SearchReleaseMode::AlbumsOnly => false,
        }
    }

    fn search_songs_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(&Q::FilterKey) -> Option<SongFilterKeyView<'_>>,
        map_out: impl Fn(SongSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
        single_mode: SearchSingleMode,
    ) where
        Q: SearchQuery,
    {
        engine.search_into(
            &self.songs,
            |(id, song), key, scorer| {
                if !self.should_include_song(song, single_mode) {
                    return None;
                }

                map_key(key).map_or(Some(0), |k| self.score_song(id, song, k, scorer))
            },
            |(id, _)| self.get_song_summary(id).map(&map_out),
            out,
        );
    }

    fn search_releases_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(&Q::FilterKey) -> Option<ReleaseFilterKeyView<'_>>,
        map_out: impl Fn(ReleaseSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
        single_mode: SearchSingleMode,
        release_mode: SearchReleaseMode,
    ) where
        Q: SearchQuery,
    {
        if release_mode == SearchReleaseMode::AlbumsOnly {
            return;
        }

        engine.search_into(
            &self.releases,
            |(id, release), key, scorer| {
                if !self.should_include_release(release, single_mode, release_mode) {
                    return None;
                }

                map_key(key).and_then(|k: ReleaseFilterKeyView<'_>| {
                    self.score_release(id, release, k, scorer)
                })
            },
            |(id, _)| self.get_release_summary(id).map(&map_out),
            out,
        );
    }

    fn search_albums_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(&Q::FilterKey) -> Option<AlbumFilterKeyView<'_>>,
        map_out: impl Fn(AlbumSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
        single_mode: SearchSingleMode,
        release_mode: SearchReleaseMode,
    ) where
        Q: SearchQuery,
    {
        if release_mode == SearchReleaseMode::ReleasesOnly {
            return;
        }

        engine.search_into(
            &self.albums,
            |(id, album), key, scorer| {
                if !self.should_include_album(album, single_mode, release_mode) {
                    return None;
                }

                map_key(key).and_then(|k| self.score_album(id, album, k, scorer))
            },
            |(id, _)| self.get_album_summary(id).map(&map_out),
            out,
        );
    }

    fn search_artists_into<Q>(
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
                map_key(key).and_then(|k| self.score_artist(id, artist, k, scorer))
            },
            |(id, _)| self.get_artist_summary(id).map(&map_out),
            out,
        );
    }

    fn search_playlists_into<Q>(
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

impl DatabaseStore {
    pub fn search_general(&self, query: &GeneralSearchQuery) -> hsm_ipc::SearchPage<SearchResult> {
        let mut engine = SearchEngine::new(query);

        let mut scored: Vec<(SearchResult, u32)> = Vec::new();

        self.search_songs_into(
            &mut engine,
            |key| match key {
                GeneralFilterKey::Any(filter) => Some(SongFilterKeyView::TitleArtist(filter)),
                GeneralFilterKey::TitleOrName(filter) => Some(SongFilterKeyView::Title(filter)),
                GeneralFilterKey::Artist(filter) => Some(SongFilterKeyView::Artist(filter)),
                GeneralFilterKey::Genre(filter) => Some(SongFilterKeyView::Genre(filter)),
                GeneralFilterKey::Provider(filter) => Some(SongFilterKeyView::Provider(filter)),
            },
            SearchResult::Song,
            &mut scored,
            query.single_mode,
        );

        self.search_releases_into(
            &mut engine,
            |key| match key {
                GeneralFilterKey::Any(filter) => Some(ReleaseFilterKeyView::TitleArtist(filter)),
                GeneralFilterKey::TitleOrName(filter) => Some(ReleaseFilterKeyView::Title(filter)),
                GeneralFilterKey::Artist(filter) => Some(ReleaseFilterKeyView::Artist(filter)),
                GeneralFilterKey::Genre(filter) => Some(ReleaseFilterKeyView::Genre(filter)),
                GeneralFilterKey::Provider(filter) => Some(ReleaseFilterKeyView::Provider(filter)),
            },
            SearchResult::Release,
            &mut scored,
            query.single_mode,
            query.release_mode,
        );

        self.search_albums_into(
            &mut engine,
            |key| match key {
                GeneralFilterKey::Any(filter) => Some(AlbumFilterKeyView::TitleArtist(filter)),
                GeneralFilterKey::TitleOrName(filter) => Some(AlbumFilterKeyView::Title(filter)),
                GeneralFilterKey::Artist(filter) => Some(AlbumFilterKeyView::Artist(filter)),
                GeneralFilterKey::Genre(filter) => Some(AlbumFilterKeyView::Genre(filter)),
                GeneralFilterKey::Provider(filter) => Some(AlbumFilterKeyView::Provider(filter)),
            },
            SearchResult::Album,
            &mut scored,
            query.single_mode,
            query.release_mode,
        );

        self.search_artists_into(
            &mut engine,
            |key| match key {
                GeneralFilterKey::Any(filter)
                | GeneralFilterKey::TitleOrName(filter)
                | GeneralFilterKey::Artist(filter) => Some(ArtistFilterKeyView::Name(filter)),
                GeneralFilterKey::Genre(filter) => Some(ArtistFilterKeyView::Genre(filter)),
                GeneralFilterKey::Provider(filter) => Some(ArtistFilterKeyView::Provider(filter)),
            },
            SearchResult::Artist,
            &mut scored,
        );

        self.search_playlists_into(
            &mut engine,
            |key| match key {
                GeneralFilterKey::Any(filter) | GeneralFilterKey::TitleOrName(filter) => {
                    Some(PlaylistFilterKeyView::Title(filter))
                }
                GeneralFilterKey::Artist(_) => None,
                GeneralFilterKey::Genre(filter) => Some(PlaylistFilterKeyView::Genre(filter)),
                GeneralFilterKey::Provider(filter) => Some(PlaylistFilterKeyView::Provider(filter)),
            },
            SearchResult::Playlist,
            &mut scored,
        );

        engine.sort(scored, |a, b| match query.sort() {
            GeneralSortKey::Title => title_or_name(a).cmp(title_or_name(b)),
        })
    }

    pub fn search_insert_items(
        &self,
        query: &InsertItemSearchQuery,
    ) -> hsm_ipc::SearchPage<InsertItemSummary> {
        let mut engine = SearchEngine::new(query);
        let mut scored = Vec::new();

        self.search_songs_into(
            &mut engine,
            |key| match key {
                InsertItemFilterKey::Any(filter) => Some(SongFilterKeyView::TitleArtist(filter)),
                InsertItemFilterKey::Title(filter) => Some(SongFilterKeyView::Title(filter)),
                InsertItemFilterKey::Artist(filter) => Some(SongFilterKeyView::Artist(filter)),
                InsertItemFilterKey::Genre(filter) => Some(SongFilterKeyView::Genre(filter)),
                InsertItemFilterKey::Provider(filter) => Some(SongFilterKeyView::Provider(filter)),
            },
            InsertItemSummary::Song,
            &mut scored,
            query.single_mode,
        );

        self.search_releases_into(
            &mut engine,
            |key| match key {
                InsertItemFilterKey::Any(filter) => Some(ReleaseFilterKeyView::TitleArtist(filter)),
                InsertItemFilterKey::Title(filter) => Some(ReleaseFilterKeyView::Title(filter)),
                InsertItemFilterKey::Artist(filter) => Some(ReleaseFilterKeyView::Artist(filter)),
                InsertItemFilterKey::Genre(filter) => Some(ReleaseFilterKeyView::Genre(filter)),
                InsertItemFilterKey::Provider(filter) => {
                    Some(ReleaseFilterKeyView::Provider(filter))
                }
            },
            InsertItemSummary::Release,
            &mut scored,
            query.single_mode,
            query.release_mode,
        );

        self.search_albums_into(
            &mut engine,
            |key| match key {
                InsertItemFilterKey::Any(filter) => Some(AlbumFilterKeyView::TitleArtist(filter)),
                InsertItemFilterKey::Title(filter) => Some(AlbumFilterKeyView::Title(filter)),
                InsertItemFilterKey::Artist(filter) => Some(AlbumFilterKeyView::Artist(filter)),
                InsertItemFilterKey::Genre(filter) => Some(AlbumFilterKeyView::Genre(filter)),
                InsertItemFilterKey::Provider(filter) => Some(AlbumFilterKeyView::Provider(filter)),
            },
            InsertItemSummary::Album,
            &mut scored,
            query.single_mode,
            query.release_mode,
        );

        self.search_playlists_into(
            &mut engine,
            |key| match key {
                InsertItemFilterKey::Any(filter) | InsertItemFilterKey::Title(filter) => {
                    Some(PlaylistFilterKeyView::Title(filter))
                }
                InsertItemFilterKey::Artist(_) => None,
                InsertItemFilterKey::Genre(filter) => Some(PlaylistFilterKeyView::Genre(filter)),
                InsertItemFilterKey::Provider(filter) => {
                    Some(PlaylistFilterKeyView::Provider(filter))
                }
            },
            InsertItemSummary::Playlist,
            &mut scored,
        );

        engine.sort(scored, |a, b| match query.sort() {
            InsertItemSortKey::Title => insert_item_title(a).cmp(insert_item_title(b)),
        })
    }
}
