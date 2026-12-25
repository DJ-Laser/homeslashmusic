use std::{collections::HashMap, fmt::Display, mem, time::Duration};

use hsm_ipc::SongRelationship;
use log::error;
use serde::{Deserialize, Serialize};
use slotmap::DenseSlotMap;

use crate::database::store::{
    AlbumId, ArtistCredit, ArtistData, ArtistId, DatabaseStore, Lookup, MissingDatabaseId,
    MusicBrainzId, PlaylistId, TrackData, TrackGroupData, TrackGroupId, TrackId,
    releases::{ReleaseData, ReleaseId},
};

slotmap::new_key_type! {
    pub struct SongId;
}

impl Display for SongId {
    #[expect(
        clippy::use_debug,
        reason = "slotmap debug formats as \"{idx}v{gen}\", which is a good key representation"
    )]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, Default)]
pub struct DerivedSongData {
    pub(super) tracks: Vec<TrackId>,
    pub(super) related_to: HashMap<SongRelationship, Vec<SongId>>,

    pub(super) in_releases: Vec<ReleaseId>,
    pub(super) in_albums: Vec<AlbumId>,
    pub(super) in_playlists: Vec<PlaylistId>,
}

impl DerivedSongData {
    /// The tracks that contain audio for this song.
    pub fn tracks(&self) -> &Vec<TrackId> {
        &self.tracks
    }

    /// Songs that are remixes/compilations of this song.
    pub fn related_to(&self) -> &HashMap<SongRelationship, Vec<SongId>> {
        &self.related_to
    }

    /// Releases this song is in.
    pub fn in_releases(&self) -> &Vec<ReleaseId> {
        &self.in_releases
    }

    /// Albums this song is in.
    pub fn in_albums(&self) -> &Vec<AlbumId> {
        &self.in_albums
    }

    /// Playlists this song is in.
    pub fn in_playlists(&self) -> &Vec<PlaylistId> {
        &self.in_playlists
    }

    pub(super) fn clear(&mut self) {
        self.tracks.clear();
        self.related_to.clear();
        self.in_playlists.clear();
        self.in_releases.clear();
        self.in_albums.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SongData {
    /// The `MusicBrainzId` for this song.
    pub mbid: Option<MusicBrainzId>,
    /// Song data derrived other database entries.
    #[serde(skip)]
    pub derived: DerivedSongData,

    /// Name of the song.
    pub title: String,
    /// The length of this song.
    pub length: Option<Duration>,
    /// The date this song was released.
    pub first_release_date: Option<String>,

    pub artists: ArtistCredit,

    /// The genres associated with this song, sorted by relevance.
    pub genres: Vec<String>,

    /// Relationships from this song to the songs it remixes/compiles.
    pub relationships: HashMap<SongRelationship, Vec<SongId>>,
}

impl DatabaseStore {
    pub fn get_song(&self, id: SongId) -> Result<&SongData, MissingDatabaseId> {
        self.songs.get(id).ok_or(MissingDatabaseId::Song(id))
    }

    pub fn lookup_song(&self, mbid: MusicBrainzId) -> Option<SongId> {
        self.lookup.song.get(&mbid).copied()
    }

    pub(super) fn update_song_links(
        artists: &mut DenseSlotMap<ArtistId, ArtistData>,
        id: SongId,
        song: &SongData,
        remove: bool,
    ) {
        for artist_id in song.artists.ids() {
            let Some(artist) = artists.get_mut(*artist_id) else {
                continue;
            };

            if remove {
                artist.derived.songs.retain(|stored_id| *stored_id != id);
            } else if !artist.derived.songs.contains(&id) {
                artist.derived.songs.push(id);
            }
        }
    }

    pub(super) fn refresh_song_release_album_links(
        songs: &mut DenseSlotMap<SongId, SongData>,
        tracks: &DenseSlotMap<TrackId, TrackData>,
        track_groups: &DenseSlotMap<TrackGroupId, TrackGroupData>,
        releases: &DenseSlotMap<ReleaseId, ReleaseData>,
        song_id: SongId,
    ) {
        let Some(song) = songs.get_mut(song_id) else {
            return;
        };

        song.derived.in_releases.clear();
        song.derived.in_albums.clear();

        for &track_id in &song.derived.tracks {
            let Some(track) = tracks.get(track_id) else {
                continue;
            };
            let Some(group_id) = track.track_group else {
                continue;
            };
            let Some(group) = track_groups.get(group_id) else {
                continue;
            };
            let release_id = group.release;
            if !song.derived.in_releases.contains(&release_id) {
                song.derived.in_releases.push(release_id);
            }

            if let Some(release) = releases.get(release_id)
                && !song.derived.in_albums.contains(&release.album)
            {
                song.derived.in_albums.push(release.album);
            }
        }
    }

    pub(super) fn update_song_relationship_links(
        songs: &mut DenseSlotMap<SongId, SongData>,
        id: SongId,
        remove: bool,
    ) {
        let Some(relationships) = songs
            .get_mut(id)
            .map(|song| mem::take(&mut song.relationships))
        else {
            return;
        };

        for (relationship, targets) in &relationships {
            for &target_id in targets {
                let Some(target) = songs.get_mut(target_id) else {
                    continue;
                };

                if remove {
                    if let Some(list) = target.derived.related_to.get_mut(relationship) {
                        list.retain(|song_id| *song_id != id);
                        if list.is_empty() {
                            target.derived.related_to.remove(relationship);
                        }
                    }
                } else {
                    let list = target
                        .derived
                        .related_to
                        .entry(relationship.clone())
                        .or_default();
                    if !list.contains(&id) {
                        list.push(id);
                    }
                }
            }
        }

        let Some(song) = songs.get_mut(id) else {
            return;
        };

        song.relationships = relationships;
    }

    fn fix_song_relationships(id: SongId, mut song: SongData) -> SongData {
        for targets in song.relationships.values_mut() {
            targets.retain(|song_id| *song_id != id);
        }

        song.relationships.retain(|_, targets| !targets.is_empty());

        song
    }

    fn insert_song(&mut self, song: SongData) -> SongId {
        let id = self.songs.insert_with_key(|id| {
            let song = Self::fix_song_relationships(id, song);
            self.lookup.insert_song(&song, id);

            Self::update_song_links(&mut self.artists, id, &song, false);

            song
        });

        Self::update_song_relationship_links(&mut self.songs, id, false);

        id
    }

    pub fn update_or_insert_song(&mut self, song: SongData) -> SongId {
        let Some(mbid) = song.mbid else {
            return self.insert_song(song);
        };

        let Some(id) = self.lookup_song(mbid) else {
            return self.insert_song(song);
        };

        Self::update_song_relationship_links(&mut self.songs, id, true);

        let song = Self::fix_song_relationships(id, song);
        let Some(db_song) = self.songs.get_mut(id) else {
            error!(
                "Error updating song with mbid {mbid}: {}",
                MissingDatabaseId::Song(id)
            );

            return self.insert_song(song);
        };

        Self::update_song_links(&mut self.artists, id, db_song, true);
        Self::update_song_links(&mut self.artists, id, &song, false);

        let old_song = mem::replace(db_song, song);
        db_song.derived = old_song.derived;

        Self::update_song_relationship_links(&mut self.songs, id, false);

        id
    }

    pub fn remove_song(&mut self, id: SongId) {
        Self::update_song_relationship_links(&mut self.songs, id, true);

        if let Some(song) = self.songs.remove(id) {
            if let Some(mbid) = song.mbid {
                self.lookup.song.remove(&mbid);
            }

            Self::update_song_links(&mut self.artists, id, &song, true);
        }
    }

    pub fn get_song_summary(&self, id: SongId) -> Result<hsm_ipc::SongSummary, MissingDatabaseId> {
        let song = self.get_song(id)?;

        Ok(hsm_ipc::SongSummary {
            id: id.into(),
            mbid: song.mbid.map(Into::into),
            title: song.title.clone(),
            length: song.length,
            first_release_date: song.first_release_date.clone(),
            artists: song.artists.clone().into(),
            genres: song.genres.clone(),
        })
    }

    pub fn get_song_details(&self, id: SongId) -> Result<hsm_ipc::SongDetails, MissingDatabaseId> {
        let song = self.get_song(id)?;
        let tracks = song.derived.tracks().clone();
        //TODO: sort by preference

        Ok(hsm_ipc::SongDetails {
            id: id.into(),
            mbid: song.mbid.map(Into::into),
            title: song.title.clone(),
            length: song.length,
            first_release_date: song.first_release_date.clone(),
            artists: song.artists.clone().into(),
            genres: song.genres.clone(),

            tracks: tracks.into_iter().map(Into::into).collect(),
            in_releases: song
                .derived
                .in_releases()
                .iter()
                .copied()
                .map(Into::into)
                .collect(),
            in_albums: song
                .derived
                .in_albums()
                .iter()
                .copied()
                .map(Into::into)
                .collect(),
            relationships: song
                .relationships
                .iter()
                .map(|(rel, ids)| {
                    (
                        rel.clone().into(),
                        ids.iter().copied().map(Into::into).collect(),
                    )
                })
                .collect(),
            related_to: song
                .derived
                .related_to()
                .iter()
                .map(|(rel, ids)| {
                    (
                        rel.clone().into(),
                        ids.iter().copied().map(Into::into).collect(),
                    )
                })
                .collect(),
            in_playlists: song
                .derived
                .in_playlists()
                .iter()
                .copied()
                .map(Into::into)
                .collect(),
        })
    }

    pub(super) fn is_song_single(&self, song: &SongData) -> bool {
        song.derived.in_releases().is_empty()
            || song.derived.in_releases().iter().all(|&rid| {
                self.get_release(rid)
                    .is_ok_and(|release| self.is_release_single(release))
            })
    }
}

impl Lookup {
    pub fn insert_song(&mut self, song: &SongData, id: SongId) {
        if let Some(mbid) = song.mbid {
            self.song.insert(mbid, id);
        }
    }
}
