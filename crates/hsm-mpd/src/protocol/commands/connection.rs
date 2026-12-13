use std::{io::Write as _, str::FromStr as _};

use enumflags2::{BitFlag as _, BitFlags};

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind},
        args::{ProtocolFeature, parse_unsigned_int},
        commands::{CommandContext, CommandDispatchError},
    },
    transport::SessionBuilder,
};

const MIN_BINARY_LIMIT: usize = 64;
const MAX_BINARY_LIMIT: usize = 2 * 1024 * 1024;

pub async fn kill(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    Err(CommandError {
        kind: ErrorKind::Permission,
        message: "you don't have permission for kill".into(),
    }
    .into())
}

pub async fn password(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_password] = ctx.args.fixed_params()?;

    Err(CommandError {
        kind: ErrorKind::Password,
        message: "incorrect password".into(),
    }
    .into())
}

pub async fn ping(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    Ok(())
}

pub async fn binarylimit(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [size] = ctx.args.fixed_params()?;
    let limit = parse_unsigned_int(size)? as usize;

    if limit > MAX_BINARY_LIMIT {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Number too large: {limit}"),
        }
        .into());
    } else if limit < MIN_BINARY_LIMIT {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: "value too small: {limit}".into(),
        }
        .into());
    }

    ctx.session.set_binary_limit(limit);
    Ok(())
}

pub async fn tagtypes(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..)?;

    match params.first().map(|s| &**s) {
        None | Some("available") => {
            for tag in [
                "Artist",
                "ArtistSort",
                "Album",
                "AlbumSort",
                "AlbumArtist",
                "AlbumArtistSort",
                "Title",
                "Track",
                "Name",
                "Genre",
                "Date",
                "OriginalDate",
                "Composer",
                "Performer",
                "Conductor",
                "Work",
                "Grouping",
                "Comment",
                "Disc",
                "Label",
                "MUSICBRAINZ_ARTISTID",
                "MUSICBRAINZ_ALBUMID",
                "MUSICBRAINZ_ALBUMARTISTID",
                "MUSICBRAINZ_TRACKID",
                "MUSICBRAINZ_RELEASETRACKID",
                "MUSICBRAINZ_WORKID",
            ] {
                writeln!(ctx.writer, "tagtype: {tag}")?;
            }
        }
        Some("clear" | "all") => {}
        Some("disable" | "enable" | "reset") => {
            let names = &params[1..];

            if names.is_empty() {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Not enough arguments".into(),
                }
                .into());
            }
        }
        _ => {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Unknown sub command".into(),
            }
            .into());
        }
    }

    Ok(())
}

pub async fn protocol(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..)?;

    match params.first().map(|s| &**s) {
        None => {
            for feature in ctx.session.protocol_features() {
                writeln!(ctx.writer, "feature: {feature}")?;
            }
        }
        Some("available") => {
            for feature in ProtocolFeature::all() {
                writeln!(ctx.writer, "feature: {feature}")?;
            }
        }
        Some("clear") => {
            *ctx.session.protocol_features_mut() = ProtocolFeature::empty();
        }
        Some("all") => {
            *ctx.session.protocol_features_mut() = ProtocolFeature::all();
        }
        Some("enable") => {
            let features = &params[1..];

            if features.is_empty() {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Not enough arguments".into(),
                }
                .into());
            }

            let parsed = features
                .iter()
                .map(|s| {
                    ProtocolFeature::from_str(s).map_err(|()| CommandError {
                        kind: ErrorKind::Arg,
                        message: format!("Unknown protocol feature: {s}"),
                    })
                })
                .collect::<Result<BitFlags<ProtocolFeature>, _>>()?;

            *ctx.session.protocol_features_mut() |= parsed;
        }
        Some("disable") => {
            let features = &params[1..];

            if features.is_empty() {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Not enough arguments".into(),
                }
                .into());
            }

            let parsed = features
                .iter()
                .map(|s| {
                    ProtocolFeature::from_str(s).map_err(|()| CommandError {
                        kind: ErrorKind::Arg,
                        message: format!("Unknown protocol feature: {s}"),
                    })
                })
                .collect::<Result<BitFlags<ProtocolFeature>, _>>()?;

            *ctx.session.protocol_features_mut() &= !parsed;
        }
        _ => {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Unknown sub command".into(),
            }
            .into());
        }
    }

    Ok(())
}

pub async fn stringnormalization(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..)?;

    match params.first().map(|s| &**s) {
        None | Some("available") => {
            writeln!(ctx.writer, "option: strip_diacritics")?;
        }
        Some("clear" | "all") => {}
        Some("disable" | "enable") => {
            let options = &params[1..];

            if options.is_empty() {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Not enough arguments".into(),
                }
                .into());
            }
        }
        _ => {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Unknown sub command".into(),
            }
            .into());
        }
    }

    Ok(())
}
