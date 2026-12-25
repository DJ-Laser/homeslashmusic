use hsm_ipc::{
    AlbumFilterKeyView, ArtistFilterKeyView, GeneralFilterKey, GeneralSearchQuery, GeneralSortKey,
    InsertItemFilterKey, InsertItemSearchQuery, InsertItemSortKey, InsertItemSummary,
    PlaylistFilterKeyView, ReleaseFilterKeyView, SearchQuery as _, SearchResult, SongFilterKeyView,
};

use crate::database::store::{DatabaseStore, search::SearchEngine};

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
