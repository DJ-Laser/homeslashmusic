use hsm_ipc::{
    AlbumFilterKey, ArtistFilterKey, PlaylistFilterKey, SongFilterKey, TrackFilterKey,
    TrackGroupFilterKey,
};
use log::error;

use crate::database::store::{
    AlbumData, AlbumId, ArtistData, ArtistId, DatabaseStore, PlaylistData, PlaylistId, SongData,
    SongId, TrackData, TrackGroupData, TrackGroupId, TrackId, search::engine::SearchPattern,
};

impl DatabaseStore {
    pub(super) fn score_track(
        &self,
        id: TrackId,
        track: &TrackData,
        key: TrackFilterKey,
        mut pat: SearchPattern,
    ) -> Option<u32> {
        match key {
            TrackFilterKey::Title => pat.score(&track.title),
            TrackFilterKey::Artist => {
                let artists_text = track.artists.text();
                pat.score_optional(artists_text.as_deref())
            }
            TrackFilterKey::TrackGroup => {
                let group_title = track.track_group.and_then(|gid| {
                    self.get_track_group(gid)
                        .inspect_err(|err| {
                            error!("Failed to resolve track group for track {id}: {err}");
                        })
                        .ok()
                        .map(|g| g.title.as_str())
                });

                pat.score_optional(group_title)
            }
            TrackFilterKey::Provider => pat.score(track.provider.name()),
            TrackFilterKey::Song => {
                let song_title = track.song.and_then(|sid| {
                    self.get_song(sid)
                        .inspect_err(|err| {
                            error!("Failed to resolve song for track {id}: {err}");
                        })
                        .ok()
                        .map(|s| s.title.as_str())
                });

                pat.score_optional(song_title)
            }
            TrackFilterKey::TitleGroupArtist => {
                let artists_text = track.artists.text();
                let group_title = track.track_group.and_then(|gid| {
                    self.get_track_group(gid)
                        .inspect_err(|err| {
                            error!("Failed to resolve track group for track {id}: {err}");
                        })
                        .ok()
                        .map(|g| g.title.as_str())
                });

                pat.score_joined([
                    Some(track.title.as_str()),
                    group_title,
                    artists_text.as_deref(),
                ])
            }
        }
    }

    pub(super) fn score_track_group(
        &self,
        id: TrackGroupId,
        track_group: &TrackGroupData,
        key: TrackGroupFilterKey,
        mut pat: SearchPattern,
    ) -> Option<u32> {
        match key {
            TrackGroupFilterKey::Title => pat.score(&track_group.title),
            TrackGroupFilterKey::Artist => {
                let artists_text = track_group.artists.text();
                pat.score_optional(artists_text.as_deref())
            }
            TrackGroupFilterKey::Album => {
                let album_title = track_group.album.and_then(|aid| {
                    self.get_album(aid)
                        .inspect_err(|err| {
                            error!("Failed to resolve album for track group {id}: {err}");
                        })
                        .ok()
                        .map(|a| a.title.as_str())
                });
                pat.score_optional(album_title)
            }
            TrackGroupFilterKey::Provider => pat.score(track_group.provider.name()),
            TrackGroupFilterKey::TitleArtist => {
                let artists_text = track_group.artists.text();

                pat.score_joined([Some(track_group.title.as_str()), artists_text.as_deref()])
            }
        }
    }

    pub(super) fn score_song(
        &self,
        id: SongId,
        song: &SongData,
        key: SongFilterKey,
        mut pat: SearchPattern,
    ) -> Option<u32> {
        match key {
            SongFilterKey::Title => pat.score(&song.title),
            SongFilterKey::Artist => {
                let artists_text = song.artists.text();
                pat.score_optional(artists_text.as_deref())
            }
            SongFilterKey::Genre => pat.score_many(&song.genres),
            SongFilterKey::Provider => {
                let providers = song.derived.tracks().iter().filter_map(|&tid| {
                    self.get_track(tid)
                        .inspect_err(|err| {
                            error!("Failed to resolve track for song {id}: {err}");
                        })
                        .ok()
                        .map(|t| &t.provider)
                });
                pat.score_providers(providers)
            }
            SongFilterKey::TitleArtist => {
                let artists_text = song.artists.text();

                pat.score_joined([Some(song.title.as_str()), artists_text.as_deref()])
            }
        }
    }

    pub(super) fn score_album(
        &self,
        id: AlbumId,
        album: &AlbumData,
        key: AlbumFilterKey,
        mut pat: SearchPattern,
    ) -> Option<u32> {
        match key {
            AlbumFilterKey::Title => pat.score(&album.title),
            AlbumFilterKey::Artist => {
                let artists_text = album.artists.text();
                pat.score_optional(artists_text.as_deref())
            }
            AlbumFilterKey::Genre => pat.score_many(&album.genres),
            AlbumFilterKey::Provider => {
                let providers = album.derived.track_groups().iter().filter_map(|&gid| {
                    self.get_track_group(gid)
                        .inspect_err(|err| {
                            error!("Failed to resolve track group for album {id}: {err}");
                        })
                        .ok()
                        .map(|g| &g.provider)
                });
                pat.score_providers(providers)
            }
            AlbumFilterKey::TitleArtist => {
                let artists_text = album.artists.text();

                pat.score_joined([Some(album.title.as_str()), artists_text.as_deref()])
            }
        }
    }

    pub(super) fn score_artist(
        &self,
        id: ArtistId,
        artist: &ArtistData,
        key: ArtistFilterKey,
        mut pat: SearchPattern,
    ) -> Option<u32> {
        match key {
            ArtistFilterKey::Name => pat.score(&artist.name),
            ArtistFilterKey::Genre => pat.score_many(&artist.genres),
            ArtistFilterKey::Provider => {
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

                pat.score_providers(providers)
            }
        }
    }

    pub(super) fn score_playlist(
        _id: PlaylistId,
        playlist: &PlaylistData,
        key: PlaylistFilterKey,
        mut pat: SearchPattern,
    ) -> Option<u32> {
        match key {
            PlaylistFilterKey::Title => pat.score(&playlist.title),
            PlaylistFilterKey::Genre => pat.score_many(&playlist.genres),
            PlaylistFilterKey::Provider => pat.score(playlist.provider.name()),
        }
    }
}
