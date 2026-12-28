use std::{collections::BTreeMap, ops::ControlFlow};

use hsm_ipc::{InsertItem, PlaylistId, SongId, TrackId};

use crate::protocol::ack::CommandError;

#[derive(Debug, Clone, Copy)]
pub enum VirtualFsAudioFile {
    Track(TrackId),
    Song(SongId),
}

impl From<VirtualFsAudioFile> for InsertItem {
    fn from(value: VirtualFsAudioFile) -> Self {
        match value {
            VirtualFsAudioFile::Track(id) => Self::Track(id),
            VirtualFsAudioFile::Song(id) => Self::Song(id),
        }
    }
}

#[derive(Debug, Clone)]
pub enum VirtualFsNode {
    AudioFile(VirtualFsAudioFile),
    PlaylistFile(PlaylistId),

    Directory(BTreeMap<String, VirtualFsNode>),
}

#[derive(Debug, Clone, Copy)]
pub enum VirtualFsRef<'a> {
    AudioFile(VirtualFsAudioFile),
    PlaylistFile(PlaylistId),

    Directory(&'a BTreeMap<String, VirtualFsNode>),
}

impl VirtualFsRef<'_> {
    pub fn for_each_direct(&self, mut f: impl FnMut(Self)) {
        if let VirtualFsRef::Directory(entries) = self {
            for entry in entries.values() {
                f(entry.into());
            }
        }
    }

    pub fn for_each_recursive<F: FnMut(Self)>(&self, f: &mut F) {
        f(*self);
        if let VirtualFsRef::Directory(entries) = self {
            for entry in entries.values() {
                Self::from(entry).for_each_recursive(f);
            }
        }
    }

    pub fn filter_map_recursive<T>(&self, mut f: impl FnMut(Self) -> Option<T>) -> Vec<T> {
        let mut items = Vec::new();
        self.for_each_recursive(&mut |node| items.extend(f(node)));
        items
    }

    fn for_each_path_impl<B, F: FnMut(&str, Self) -> ControlFlow<B>>(
        &self,
        path: &str,
        f: &mut F,
    ) -> ControlFlow<B> {
        f(path, *self)?;

        if let VirtualFsRef::Directory(entries) = self {
            for (path_segment, entry) in *entries {
                Self::from(entry).for_each_path_impl(&format!("{path}/{path_segment}"), f)?;
            }
        }

        ControlFlow::Continue(())
    }

    pub fn for_each_with_path<B>(
        &self,
        node_path: &str,
        mut f: impl FnMut(&str, Self) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        let path = node_path
            .split('/')
            .filter(|segment| !segment.is_empty())
            .collect::<Vec<_>>()
            .join("/");

        self.for_each_path_impl(&path, &mut f)
    }

    pub fn for_direct_children_with_path<B>(
        &self,
        node_path: &str,
        mut f: impl FnMut(&str, Self) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        let path = node_path
            .split('/')
            .filter(|segment| !segment.is_empty())
            .collect::<Vec<_>>()
            .join("/");

        if let VirtualFsRef::Directory(entries) = self {
            for (path_segment, entry) in *entries {
                f(&format!("{path}/{path_segment}"), entry.into())?;
            }
        }

        ControlFlow::Continue(())
    }
}

impl<'a> From<&'a VirtualFsNode> for VirtualFsRef<'a> {
    fn from(value: &'a VirtualFsNode) -> Self {
        match value {
            VirtualFsNode::AudioFile(item) => VirtualFsRef::AudioFile(*item),
            VirtualFsNode::PlaylistFile(id) => VirtualFsRef::PlaylistFile(*id),
            VirtualFsNode::Directory(entries) => VirtualFsRef::Directory(entries),
        }
    }
}

#[derive(Debug, Default)]
pub struct VirtualFs {
    dirs: BTreeMap<String, VirtualFsNode>,
    num_playlists: u64,
    num_artists: u64,
    num_albums: u64,
    num_songs: u64,
    total_song_duration_secs: u64,
}

impl VirtualFs {
    pub fn lookup_path(
        &self,
        path: &str,
        not_found_error: impl Fn() -> CommandError,
    ) -> Result<VirtualFsRef<'_>, CommandError> {
        let mut current_node = VirtualFsRef::Directory(&self.dirs);

        if path == "/" {
            return Ok(current_node);
        }

        if let Some('/') = path.chars().next() {
            return Err(CommandError::bad_absolute_path());
        }

        let components = path.split('/');

        for component in components {
            if component.is_empty() {
                continue;
            }

            if matches!(component, "." | "..") {
                return Err(CommandError::bad_relative_path());
            }

            let VirtualFsRef::Directory(entries) = current_node else {
                return Err(not_found_error());
            };

            let Some(next_node) = entries.get(component) else {
                return Err(not_found_error());
            };

            current_node = next_node.into();
        }

        Ok(current_node)
    }

    pub fn lookup_file(
        &self,
        path: &str,
        not_found_error: impl Fn() -> CommandError,
    ) -> Result<VirtualFsAudioFile, CommandError> {
        let VirtualFsRef::AudioFile(song) = self.lookup_path(path, &not_found_error)? else {
            return Err(not_found_error());
        };

        Ok(song)
    }

    pub fn lookup_playlist(
        &self,
        path: &str,
        not_found_error: impl Fn() -> CommandError,
    ) -> Result<PlaylistId, CommandError> {
        let VirtualFsRef::PlaylistFile(playlist) = self.lookup_path(path, &not_found_error)? else {
            return Err(not_found_error());
        };

        Ok(playlist)
    }

    pub fn lookup_dir(
        &self,
        path: &str,
        not_found_error: impl Fn() -> CommandError,
    ) -> Result<&BTreeMap<String, VirtualFsNode>, CommandError> {
        let VirtualFsRef::Directory(entries) = self.lookup_path(path, &not_found_error)? else {
            return Err(not_found_error());
        };

        Ok(entries)
    }

    pub fn num_playlists(&self) -> u64 {
        self.num_playlists
    }

    pub fn num_artists(&self) -> u64 {
        self.num_artists
    }

    pub fn num_albums(&self) -> u64 {
        self.num_albums
    }

    pub fn num_songs(&self) -> u64 {
        self.num_songs
    }

    pub fn total_song_duration_secs(&self) -> u64 {
        self.total_song_duration_secs
    }

    fn put(&mut self, path: &str, node: VirtualFsNode) -> bool {
        let mut components = path.split('/').filter(|c| !c.is_empty()).peekable();
        let mut current_dir = &mut self.dirs;

        let file_name = loop {
            // return false if path is empty
            let Some(component) = components.next() else {
                return false;
            };

            // Break on final component
            if components.peek().is_none() {
                break component;
            }

            // Intermediate directory segment
            let entry = current_dir
                .entry(component.to_owned())
                .or_insert_with(|| VirtualFsNode::Directory(BTreeMap::new()));

            let VirtualFsNode::Directory(entries) = entry else {
                // If the provided path includes a file as a directory component, don't insert this path.
                return false;
            };

            current_dir = entries;
        };

        if let VirtualFsNode::Directory(new_entries) = &node
            && let Some(VirtualFsNode::Directory(entries)) = current_dir.get_mut(file_name)
        {
            entries.extend(new_entries.iter().map(|(k, v)| (k.clone(), v.clone())));
        } else {
            let unique_name = if current_dir.contains_key(file_name) {
                let mut suffix = 1_usize;
                loop {
                    let candidate = format!("{file_name} ({suffix})");
                    if !current_dir.contains_key(&candidate) {
                        break candidate;
                    }
                    suffix += 1;
                }
            } else {
                file_name.to_owned()
            };

            current_dir.insert(unique_name, node);
        }

        true
    }

    pub fn put_audio_file(&mut self, path: &str, audio: VirtualFsAudioFile, duration_secs: u64) {
        if self.put(path, VirtualFsNode::AudioFile(audio)) {
            self.num_songs += 1;
            self.total_song_duration_secs += duration_secs;
        }
    }

    pub fn put_playlist_file(&mut self, path: &str, playlist: PlaylistId) {
        if self.put(path, VirtualFsNode::PlaylistFile(playlist)) {
            self.num_playlists += 1;
        }
    }

    pub fn set_num_artists(&mut self, num_artists: u64) {
        self.num_artists = num_artists;
    }

    pub fn set_num_albums(&mut self, num_albums: u64) {
        self.num_albums = num_albums;
    }
}
