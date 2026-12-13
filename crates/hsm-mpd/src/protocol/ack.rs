use thiserror::Error;

#[expect(dead_code, reason = "Enum lists all of the mpd error variants")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ErrorKind {
    NotList = 1,
    Arg = 2,
    Password = 3,
    Permission = 4,
    Unknown = 5,

    NoExist = 50,
    PlaylistMax = 51,
    System = 52,
    PlaylistLoad = 53,
    UpdateAlready = 54,
    PlayerSync = 55,
    Exist = 56,
}

impl ErrorKind {
    pub const fn code(self) -> u8 {
        self as u8
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("ACK [{}@{command_index}] {{{command}}} {message}", kind.code())]
pub struct ProtocolError {
    pub kind: ErrorKind,
    pub command_index: usize,
    pub command: &'static str,
    pub message: String,
}

#[derive(Debug)]
pub struct CommandError {
    pub kind: ErrorKind,
    pub message: String,
}

impl CommandError {
    pub fn with_context(self, command_index: usize, command: &'static str) -> ProtocolError {
        ProtocolError {
            kind: self.kind,
            command_index,
            command,
            message: self.message,
        }
    }
}

pub fn no_such_song() -> CommandError {
    CommandError {
        kind: ErrorKind::NoExist,
        message: "No such song".into(),
    }
}

pub fn no_such_directory() -> CommandError {
    CommandError {
        kind: ErrorKind::NoExist,
        message: "No such directory".into(),
    }
}

pub fn no_such_playlist() -> CommandError {
    CommandError {
        kind: ErrorKind::NoExist,
        message: "No such playlist".into(),
    }
}

pub fn stored_playlists_disabled() -> CommandError {
    CommandError {
        kind: ErrorKind::Unknown,
        message: "Stored playlists are disabled".into(),
    }
}
