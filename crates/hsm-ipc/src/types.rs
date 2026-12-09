mod database;
mod player;
mod queue;
mod search;

use std::fmt::Display;

pub use database::*;
pub use player::*;
pub use queue::*;
pub use search::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Version {
    pub(crate) major: usize,
    pub(crate) minor: usize,
    pub(crate) patch: usize,
    pub(crate) commit: Box<str>,
}

impl Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            major,
            minor,
            patch,
            commit,
        } = self;

        write!(f, "{major}.{minor:0>2}.{patch} ({commit})")
    }
}
