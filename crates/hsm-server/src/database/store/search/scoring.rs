use hsm_ipc::{
    AlbumFilterKeyView, ArtistFilterKeyView, PlaylistFilterKeyView, SongFilterKeyView,
    TrackFilterKeyView, TrackGroupFilterKeyView,
};
use log::error;

use crate::database::store::{
    AlbumData, AlbumId, ArtistData, ArtistId, DatabaseStore, PlaylistData, PlaylistId, SongData,
    SongId, TrackData, TrackGroupData, TrackGroupId, TrackId, search::engine::ItemScorer,
};

impl DatabaseStore {
    pub(super) fn score_track<'a>(
        &self,
        id: TrackId,
        track: &TrackData,
        key: TrackFilterKeyView<'a>,
        scorer: &mut ItemScorer<'a>,
    ) -> Option<u32> {
        match key {
            TrackFilterKeyView::Title(filter) => scorer.score_str(filter, &track.title),
            TrackFilterKeyView::Artist(filter) => {
                let artists_text = track.artists.text();
                scorer.score_optional(filter, artists_text.as_deref())
            }
            TrackFilterKeyView::TrackGroup(filter) => {
                let group_title = track.track_group.and_then(|gid| {
                    self.get_track_group(gid)
                        .inspect_err(|err| {
                            error!("Failed to resolve track group for track {id}: {err}");
                        })
                        .ok()
                        .map(|g| g.title.as_str())
                });

                scorer.score_optional(filter, group_title)
            }
            TrackFilterKeyView::Provider(filter) => {
                scorer.score_provider(filter, Some(&track.provider))
            }
            TrackFilterKeyView::Song(filter) => {
                let song_title = track.song.and_then(|sid| {
                    self.get_song(sid)
                        .inspect_err(|err| {
                            error!("Failed to resolve song for track {id}: {err}");
                        })
                        .ok()
                        .map(|s| s.title.as_str())
                });

                scorer.score_optional(filter, song_title)
            }
            TrackFilterKeyView::TitleGroupArtist(filter) => {
                let artists_text = track.artists.text();
                let group_title = track.track_group.and_then(|gid| {
                    self.get_track_group(gid)
                        .inspect_err(|err| {
                            error!("Failed to resolve track group for track {id}: {err}");
                        })
                        .ok()
                        .map(|g| g.title.as_str())
                });

                scorer.score_combined(
                    filter,
                    [
                        Some(track.title.as_str()),
                        group_title,
                        artists_text.as_deref(),
                    ],
                )
            }
        }
    }

    pub(super) fn score_track_group<'a>(
        &self,
        id: TrackGroupId,
        track_group: &TrackGroupData,
        key: TrackGroupFilterKeyView<'a>,
        scorer: &mut ItemScorer<'a>,
    ) -> Option<u32> {
        match key {
            TrackGroupFilterKeyView::Title(filter) => scorer.score_str(filter, &track_group.title),
            TrackGroupFilterKeyView::Artist(filter) => {
                let artists_text = track_group.artists.text();
                scorer.score_optional(filter, artists_text.as_deref())
            }
            TrackGroupFilterKeyView::Album(filter) => {
                let album_title = track_group.album.and_then(|aid| {
                    self.get_album(aid)
                        .inspect_err(|err| {
                            error!("Failed to resolve album for track group {id}: {err}");
                        })
                        .ok()
                        .map(|a| a.title.as_str())
                });
                scorer.score_optional(filter, album_title)
            }
            TrackGroupFilterKeyView::Provider(filter) => {
                scorer.score_provider(filter, Some(&track_group.provider))
            }
            TrackGroupFilterKeyView::TitleArtist(filter) => {
                let artists_text = track_group.artists.text();

                scorer.score_combined(
                    filter,
                    [Some(track_group.title.as_str()), artists_text.as_deref()],
                )
            }
        }
    }

    pub(super) fn score_song<'a>(
        &self,
        id: SongId,
        song: &SongData,
        key: SongFilterKeyView<'a>,
        scorer: &mut ItemScorer<'a>,
    ) -> Option<u32> {
        match key {
            SongFilterKeyView::Title(filter) => scorer.score_str(filter, &song.title),
            SongFilterKeyView::Artist(filter) => {
                let artists_text = song.artists.text();
                scorer.score_optional(filter, artists_text.as_deref())
            }
            SongFilterKeyView::Genre(filter) => {
                scorer.score_many(filter, song.genres.iter().map(String::as_str))
            }
            SongFilterKeyView::Provider(filter) => {
                let providers = song.derived.tracks().iter().filter_map(|&tid| {
                    self.get_track(tid)
                        .inspect_err(|err| {
                            error!("Failed to resolve track for song {id}: {err}");
                        })
                        .ok()
                        .map(|t| &t.provider)
                });
                scorer.score_providers(filter, providers)
            }
            SongFilterKeyView::TitleArtist(filter) => {
                let artists_text = song.artists.text();

                scorer.score_combined(filter, [Some(song.title.as_str()), artists_text.as_deref()])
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
                let providers = album.derived.track_groups().iter().filter_map(|&gid| {
                    self.get_track_group(gid)
                        .inspect_err(|err| {
                            error!("Failed to resolve track group for album {id}: {err}");
                        })
                        .ok()
                        .map(|g| &g.provider)
                });
                scorer.score_providers(filter, providers)
            }
            AlbumFilterKeyView::TitleArtist(filter) => {
                let artists_text = album.artists.text();

                scorer.score_combined(
                    filter,
                    [Some(album.title.as_str()), artists_text.as_deref()],
                )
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
                let providers = artist
                    .derived
                    .tracks()
                    .iter()
                    .filter_map(|&tid| {
                        self.get_track(tid)
                            .inspect_err(|err| {
                                error!("Failed to resolve track for artist {id}: {err}");
                            })
                            .ok()
                            .map(|t| &t.provider)
                    })
                    .chain(artist.derived.track_groups().iter().filter_map(|&gid| {
                        self.get_track_group(gid)
                            .inspect_err(|err| {
                                error!("Failed to resolve track group for artist {id}: {err}");
                            })
                            .ok()
                            .map(|g| &g.provider)
                    }));

                scorer.score_providers(filter, providers)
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
                scorer.score_providers(filter, Some(&playlist.provider))
            }
        }
    }
}
