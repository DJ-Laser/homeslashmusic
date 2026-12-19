use std::{num::ParseFloatError, time::Duration};

use clap::{Args, Parser, Subcommand, ValueEnum};
use hsm_ipc::{
    InsertItemFilterKey, InsertItemSearchQuery, SearchQuery as _, SearchReleaseMode,
    SearchSingleMode, SeekPosition, StringFilter,
};

#[derive(Debug, Parser)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    Play {
        #[command(flatten)]
        query: Option<SearchQuery>,
    },

    Pause,
    #[command(alias = "p")]
    PlayPause,
    Stop,

    #[command(alias = "n")]
    Next,
    #[command(alias = "prev")]
    Previous,

    #[command(alias = "vol")]
    Volume {
        volume: Option<f32>,
    },
    Loop {
        loop_mode: Option<LoopMode>,
    },
    Shuffle {
        shuffle: Option<ShuffleMode>,
    },

    Seek {
        #[arg(value_parser = parse_seek_position)]
        #[arg(allow_negative_numbers = true)]
        seek_position: SeekPosition,
    },

    #[command(args_conflicts_with_subcommands = true)]
    #[command(alias = "q")]
    Queue {
        #[command(subcommand)]
        command: Option<QueueCommand>,
        #[command(flatten)]
        query: Option<SearchQuery>,
    },

    Update,
}

#[derive(Debug, Subcommand)]
pub enum QueueCommand {
    Clear,
    Replace {
        #[command(flatten)]
        query: SearchQuery,
    },
    #[command(alias = "append")]
    Add {
        #[command(flatten)]
        query: SearchQuery,
    },
    Next {
        #[command(flatten)]
        query: SearchQuery,
    },
}

#[derive(Debug, Args)]
pub struct SearchQuery {
    #[arg(num_args = 1..)]
    words: Vec<String>,
}

impl SearchQuery {
    pub fn string(&self) -> String {
        self.words.join(" ")
    }
}

impl From<&SearchQuery> for InsertItemSearchQuery {
    fn from(val: &SearchQuery) -> Self {
        InsertItemSearchQuery::new(InsertItemFilterKey::Any(StringFilter::ContainsFuzzy(
            val.string(),
        )))
        .with_release_mode(SearchReleaseMode::CollapseSingleRelease)
        .with_single_mode(SearchSingleMode::ExcludeAlbums)
    }
}

#[derive(Debug, Clone, ValueEnum)]
pub enum LoopMode {
    Off,
    #[value(alias = "one")]
    Track,
    #[value(aliases = ["on", "all"])]
    Playlist,
}

impl From<LoopMode> for hsm_ipc::LoopMode {
    fn from(val: LoopMode) -> Self {
        match val {
            LoopMode::Off => hsm_ipc::LoopMode::Off,
            LoopMode::Track => hsm_ipc::LoopMode::Track,
            LoopMode::Playlist => hsm_ipc::LoopMode::Queue,
        }
    }
}

#[derive(Debug, Clone, ValueEnum)]
pub enum ShuffleMode {
    Off,
    On,
}

impl From<ShuffleMode> for bool {
    fn from(val: ShuffleMode) -> Self {
        match val {
            ShuffleMode::Off => false,
            ShuffleMode::On => true,
        }
    }
}

fn parse_seek_position(s: &str) -> Result<SeekPosition, ParseFloatError> {
    if let Some(s) = s.strip_prefix("+") {
        let secs: f64 = s.parse()?;
        return Ok(SeekPosition::Forward(Duration::from_secs_f64(secs)));
    }

    if let Some(s) = s.strip_prefix("-") {
        let secs: f64 = s.parse()?;
        return Ok(SeekPosition::Backward(Duration::from_secs_f64(secs)));
    }

    let secs: f64 = s.parse()?;
    Ok(SeekPosition::To(Duration::from_secs_f64(secs)))
}
