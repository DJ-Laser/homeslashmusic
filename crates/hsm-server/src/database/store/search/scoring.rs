use hsm_ipc::{
    AlbumFilterKeyView, ArtistFilterKeyView, PlaylistFilterKeyView, ReleaseFilterKeyView,
    SongFilterKeyView,
};
use log::error;

use crate::database::store::{
    AlbumData, AlbumId, ArtistData, ArtistId, DatabaseStore, PlaylistData, PlaylistId, ReleaseId,
    SongData, SongId, releases::ReleaseData, search::engine::ItemScorer,
};

impl DatabaseStore {
    pub(super) fn score_song<'a>(
        &self,
        id: SongId,
        song: &SongData,
        key: SongFilterKeyView<'a>,
        scorer: &mut ItemScorer<'a>,
    ) -> Option<u32> {
        match key {
            SongFilterKeyView::Title(filter) => scorer.score_str(filter, &song.title),
            SongFilterKeyView::Release(filter) => scorer.score_many(
                filter,
                self.indexes
                    .song_in_releases
                    .get(&id)
                    .iter()
                    .filter_map(|&rid| {
                        self.get_release(rid)
                            .inspect_err(|err| {
                                error!("Failed to resolve track for song {id}: {err}");
                            })
                            .map(|album| album.title.as_str())
                            .ok()
                    }),
            ),
            SongFilterKeyView::Album(filter) => scorer.score_many(
                filter,
                self.indexes
                    .song_in_albums
                    .get(&id)
                    .iter()
                    .filter_map(|&aid| {
                        self.get_album(aid)
                            .inspect_err(|err| {
                                error!("Failed to resolve track for song {id}: {err}");
                            })
                            .map(|album| album.title.as_str())
                            .ok()
                    }),
            ),
            SongFilterKeyView::Artist(filter) => {
                let artists_text = song.artists.text();
                scorer.score_optional(filter, artists_text.as_deref())
            }
            SongFilterKeyView::Genre(filter) => {
                scorer.score_many(filter, song.genres.iter().map(String::as_str))
            }
            SongFilterKeyView::Provider(filter) => {
                let providers = self.indexes.song_tracks.get(&id).iter().filter_map(|&tid| {
                    self.get_track(tid)
                        .inspect_err(|err| {
                            error!("Failed to resolve track for song {id}: {err}");
                        })
                        .ok()
                        .map(|t| &t.provider)
                });
                ItemScorer::score_providers(filter, providers)
            }
            SongFilterKeyView::TitleArtist(filter) => {
                let artists_text = song.artists.text();

                scorer.score_combined(filter, [Some(song.title.as_str()), artists_text.as_deref()])
            }
            SongFilterKeyView::IsSingle(filter) => {
                (self.is_song_single(id) == *filter).then_some(0)
            }
        }
    }

    pub(super) fn score_release<'a>(
        &self,
        id: ReleaseId,
        release: &ReleaseData,
        key: ReleaseFilterKeyView<'a>,
        scorer: &mut ItemScorer<'a>,
    ) -> Option<u32> {
        match key {
            ReleaseFilterKeyView::Title(filter) => scorer.score_str(filter, &release.title),
            ReleaseFilterKeyView::Album(filter) => {
                let album_title = self
                    .get_album(release.album)
                    .inspect_err(|err| {
                        error!("Failed to resolve album for release {id}: {err}");
                    })
                    .map(|album| album.title.as_str())
                    .ok();
                scorer.score_optional(filter, album_title)
            }
            ReleaseFilterKeyView::Artist(filter) => {
                let artists_text = release.artists.text();
                scorer.score_optional(filter, artists_text.as_deref())
            }
            ReleaseFilterKeyView::Genre(filter) => {
                let genres = self
                    .get_album(release.album)
                    .inspect_err(|err| {
                        error!("Failed to resolve album for release {id}: {err}");
                    })
                    .map_or([].as_slice(), |album| album.genres.as_slice());
                scorer.score_many(filter, genres.iter().map(String::as_str))
            }
            ReleaseFilterKeyView::Provider(filter) => {
                let providers = self
                    .indexes
                    .release_track_groups
                    .get(&id)
                    .iter()
                    .filter_map(|&gid| {
                        self.get_track_group(gid)
                            .inspect_err(|err| {
                                error!("Failed to resolve track group for release {id}: {err}");
                            })
                            .ok()
                            .map(|g| &g.provider)
                    });
                ItemScorer::score_providers(filter, providers)
            }
            ReleaseFilterKeyView::TitleArtist(filter) => {
                let artists_text = release.artists.text();

                scorer.score_combined(
                    filter,
                    [Some(release.title.as_str()), artists_text.as_deref()],
                )
            }
            ReleaseFilterKeyView::IsSingle(filter) => {
                (Self::is_release_single(release) == *filter).then_some(0)
            }
        }
    }

    pub(super) fn score_album<'a>(
        &self,
        id: AlbumId,
        album: &AlbumData,
        key: AlbumFilterKeyView<'a>,
        scorer: &mut ItemScorer<'a>,
    ) -> Option<u32> {
        match key {
            AlbumFilterKeyView::Title(filter) => scorer.score_str(filter, &album.title),
            AlbumFilterKeyView::Artist(filter) => {
                let artists_text = album.artists.text();
                scorer.score_optional(filter, artists_text.as_deref())
            }
            AlbumFilterKeyView::Genre(filter) => {
                scorer.score_many(filter, album.genres.iter().map(String::as_str))
            }
            AlbumFilterKeyView::Provider(filter) => {
                let providers = self
                    .indexes
                    .album_releases
                    .get(&id)
                    .iter()
                    .flat_map(|&rid| {
                        let track_groups = self.indexes.release_track_groups.get(&rid);

                        track_groups.iter().filter_map(move |&gid| {
                            self.get_track_group(gid)
                                .inspect_err(|err| {
                                    error!(
                                        "Failed to resolve track group for release {rid}: {err}"
                                    );
                                })
                                .ok()
                                .map(|g| &g.provider)
                        })
                    });
                ItemScorer::score_providers(filter, providers)
            }
            AlbumFilterKeyView::TitleArtist(filter) => {
                let artists_text = album.artists.text();

                scorer.score_combined(
                    filter,
                    [Some(album.title.as_str()), artists_text.as_deref()],
                )
            }
            AlbumFilterKeyView::IsSingle(filter) => {
                (self.is_album_single(id) == *filter).then_some(0)
            }
        }
    }

    pub(super) fn score_artist<'a>(
        &self,
        id: ArtistId,
        artist: &ArtistData,
        key: ArtistFilterKeyView<'a>,
        scorer: &mut ItemScorer<'a>,
    ) -> Option<u32> {
        match key {
            ArtistFilterKeyView::Name(filter) => scorer.score_str(filter, &artist.name),
            ArtistFilterKeyView::Genre(filter) => {
                scorer.score_many(filter, artist.genres.iter().map(String::as_str))
            }
            ArtistFilterKeyView::Provider(filter) => {
                let song_providers = self.indexes.artist_songs.get(&id).iter().flat_map(|&sid| {
                    let tracks = self.indexes.song_tracks.get(&sid);

                    tracks.iter().filter_map(move |&tid| {
                        self.get_track(tid)
                            .inspect_err(|err| {
                                error!("Failed to resolve track for song {sid}: {err}");
                            })
                            .ok()
                            .map(|t| &t.provider)
                    })
                });

                let release_providers =
                    self.indexes
                        .artist_releases
                        .get(&id)
                        .iter()
                        .flat_map(|&rid| {
                            let groups = self.indexes.release_track_groups.get(&rid);

                            groups.iter().filter_map(move |&gid| {
                                self.get_track_group(gid)
                                    .inspect_err(|err| {
                                        error!(
                                            "Failed to resolve track group for release {rid}: {err}"
                                        );
                                    })
                                    .ok()
                                    .map(|g| &g.provider)
                            })
                        });

                let album_providers = self.indexes.artist_albums.get(&id).iter().flat_map(|&aid| {
                    let releases = self.indexes.album_releases.get(&aid);

                    releases.iter().flat_map(move |&rid| {
                        let groups = self.indexes.release_track_groups.get(&rid);

                        groups.iter().filter_map(move |&gid| {
                            self.get_track_group(gid)
                                .inspect_err(|err| {
                                    error!(
                                        "Failed to resolve track group for release {rid}: {err}"
                                    );
                                })
                                .ok()
                                .map(|g| &g.provider)
                        })
                    })
                });

                ItemScorer::score_providers(
                    filter,
                    song_providers
                        .chain(release_providers)
                        .chain(album_providers),
                )
            }
        }
    }

    pub(super) fn score_playlist<'a>(
        _id: PlaylistId,
        playlist: &PlaylistData,
        key: PlaylistFilterKeyView<'a>,
        scorer: &mut ItemScorer<'a>,
    ) -> Option<u32> {
        match key {
            PlaylistFilterKeyView::Title(filter) => scorer.score_str(filter, &playlist.title),
            PlaylistFilterKeyView::Genre(filter) => {
                scorer.score_many(filter, playlist.genres.iter().map(String::as_str))
            }
            PlaylistFilterKeyView::Provider(filter) => {
                ItemScorer::score_providers(filter, Some(&playlist.provider))
            }
        }
    }
}
