use std::{io::Write as _, str::FromStr as _};

use enumflags2::{BitFlag as _, BitFlags};

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind},
        args::{ProtocolFeature, parse_unsigned_int},
        commands::{CommandContext, CommandDispatchError},
        filters::TagType,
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

    let parse_tags = || {
        let tags = &params[1..];

        if tags.is_empty() {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Not enough arguments".into(),
            });
        }

        tags.iter()
            .map(|s| TagType::from_str(s))
            .collect::<Result<BitFlags<TagType>, _>>()
    };

    match params.first().map(|s| &**s) {
        None => {
            for tag in ctx.session.tag_types() {
                writeln!(ctx.writer, "tagtype: {tag}")?;
            }
        }
        Some("available") => {
            for tag in TagType::all() {
                writeln!(ctx.writer, "tagtype: {tag}")?;
            }
        }
        Some("clear") => *ctx.session.tag_types_mut() = TagType::empty(),
        Some("all") => *ctx.session.tag_types_mut() = TagType::all(),
        Some("enable") => {
            *ctx.session.tag_types_mut() |= parse_tags()?;
        }
        Some("disable") => {
            *ctx.session.tag_types_mut() &= !parse_tags()?;
        }
        Some("reset") => {
            *ctx.session.tag_types_mut() = parse_tags()?;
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

    let parse_features = || {
        let features = &params[1..];

        if features.is_empty() {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Not enough arguments".into(),
            });
        }

        features
            .iter()
            .map(|s| ProtocolFeature::from_str(s))
            .collect::<Result<BitFlags<ProtocolFeature>, _>>()
    };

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
            *ctx.session.protocol_features_mut() |= parse_features()?;
        }
        Some("disable") => {
            *ctx.session.protocol_features_mut() &= !parse_features()?;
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

    let parse_options = || {
        let options = &params[1..];

        if options.is_empty() {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Not enough arguments".into(),
            });
        }

        for option in options {
            if &**option != "strip_diacritics" {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Unknown string normalization".into(),
                });
            }
        }

        Ok(())
    };

    match params.first().map(|s| &**s) {
        None | Some("available") => {
            writeln!(ctx.writer, "stringnormalization: strip_diacritics")?;
        }
        Some("clear" | "all") => {}
        Some("disable" | "enable") => parse_options()?,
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
