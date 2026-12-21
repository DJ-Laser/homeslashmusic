use std::fmt::Display;

use hsm_ipc::QueuedTrackId;
use num_traits::Unsigned;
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
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn arg(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Arg,
            message: message.into(),
        }
    }

    pub fn with_context(self, command_index: usize, command: &'static str) -> ProtocolError {
        ProtocolError {
            kind: self.kind,
            command_index,
            command,
            message: self.message,
        }
    }

    pub fn number_too_large(num: impl Display) -> Self {
        Self {
            kind: ErrorKind::Arg,
            message: format!("Number too large: {num}"),
        }
    }

    pub fn number_is_negative(num: impl Display) -> Self {
        Self {
            kind: ErrorKind::Arg,
            message: format!("Number is negative: {num}"),
        }
    }

    pub fn number_too_small(num: impl Display) -> Self {
        Self {
            kind: ErrorKind::Arg,
            message: format!("Number too small: {num}"),
        }
    }

    pub fn no_such_song() -> Self {
        Self {
            kind: ErrorKind::NoExist,
            message: "No such song".into(),
        }
    }

    pub fn no_such_directory() -> Self {
        Self {
            kind: ErrorKind::NoExist,
            message: "No such directory".into(),
        }
    }

    pub fn no_such_playlist() -> Self {
        Self {
            kind: ErrorKind::NoExist,
            message: "No such playlist".into(),
        }
    }

    pub fn stored_playlists_disabled() -> Self {
        Self {
            kind: ErrorKind::Unknown,
            message: "Stored playlists are disabled".into(),
        }
    }

    pub fn no_current_song() -> Self {
        Self {
            kind: ErrorKind::PlayerSync,
            message: "No current song".into(),
        }
    }

    pub fn unknown_subcommand() -> Self {
        Self {
            kind: ErrorKind::Arg,
            message: "Unknown subcommand".into(),
        }
    }

    pub fn bad_song_index(pos: impl Unsigned + Display + Copy) -> Self {
        Self {
            kind: ErrorKind::Arg,
            message: format!("Bad song index: {pos}"),
        }
    }

    pub fn no_such_song_id(id: QueuedTrackId) -> Self {
        Self {
            kind: ErrorKind::NoExist,
            message: format!("No such song: {id}"),
        }
    }

    pub fn not_playing() -> Self {
        Self {
            kind: ErrorKind::PlayerSync,
            message: "Not playing".into(),
        }
    }

    pub fn no_such_output(output: impl Display) -> Self {
        Self {
            kind: ErrorKind::NoExist,
            message: format!("No such output: {output}"),
        }
    }

    pub fn sticker_db_disabled() -> Self {
        Self {
            kind: ErrorKind::Unknown,
            message: "sticker database is disabled".into(),
        }
    }

    pub fn bad_absolute_path() -> Self {
        Self {
            kind: ErrorKind::Permission,
            message: "Access to local files is not allowed".into(),
        }
    }

    pub fn bad_relative_path() -> Self {
        Self {
            kind: ErrorKind::Arg,
            message: "Bad relative path".into(),
        }
    }
}
