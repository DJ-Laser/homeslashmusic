use std::{io::Write as _, str::FromStr as _};

use enumflags2::{BitFlags, make_bitflags};

use crate::{
    protocol::{
        TagType,
        ack::{CommandError, ErrorKind},
        commands::{CommandContext, CommandDispatchError},
    },
    transport::SessionBuilder,
};

const STICKER_TAGS: BitFlags<TagType> = make_bitflags!(TagType::{
    Artist
    | Album
    | AlbumArtist
    | Title
    | Genre
    | Composer
    | Performer
    | Conductor
    | Work
    | Ensemble
    | Location
    | Label
    | MusicBrainzArtistId
    | MusicBrainzAlbumId
    | MusicBrainzAlbumArtistId
    | MusicBrainzReleaseTrackId
    | MusicBrainzWorkId
});

fn validate_sticker_type(raw: &str) -> Result<(), CommandError> {
    if matches!(raw, "filter" | "playlist" | "song") {
        return Ok(());
    }

    if let Ok(tag) = TagType::from_str(raw)
        && STICKER_TAGS.contains(tag)
    {
        return Ok(());
    }

    Err(CommandError {
        kind: ErrorKind::Arg,
        message: format!("Unknown sticker type: {raw}"),
    })
}

pub async fn stickertypes(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    writeln!(ctx.writer, "stickertype: filter")?;
    writeln!(ctx.writer, "stickertype: playlist")?;
    writeln!(ctx.writer, "stickertype: song")?;

    for tag in STICKER_TAGS {
        writeln!(ctx.writer, "stickertype: {tag}")?;
    }

    Ok(())
}

pub async fn stickernames(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    Err(CommandError::sticker_db_disabled().into())
}

pub async fn stickernamestypes(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;
    if let Some(sticker_type) = params.first() {
        validate_sticker_type(sticker_type)?;
    }

    Err(CommandError::sticker_db_disabled().into())
}

pub async fn sticker(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let _params = ctx.args.params(3..)?;

    Err(CommandError::sticker_db_disabled().into())
}
