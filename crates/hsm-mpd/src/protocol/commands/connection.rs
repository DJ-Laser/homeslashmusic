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

    Err(CommandError::new(
        ErrorKind::Permission,
        "you don't have permission for \"kill\"",
    )
    .into())
}

pub async fn password(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_password] = ctx.args.fixed_params()?;

    Err(CommandError::new(ErrorKind::Password, "incorrect password").into())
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
        return Err(CommandError::number_too_large(limit).into());
    } else if limit < MIN_BINARY_LIMIT {
        return Err(CommandError::number_too_small(limit).into());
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
            return Err(CommandError::arg("Not enough arguments"));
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
            return Err(CommandError::unknown_subcommand().into());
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
            return Err(CommandError::arg("Not enough arguments"));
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
            return Err(CommandError::unknown_subcommand().into());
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
            return Err(CommandError::arg("Not enough arguments"));
        }

        for option in options {
            if &**option != "strip_diacritics" {
                return Err(CommandError::arg("Unknown string normalization"));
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
            return Err(CommandError::unknown_subcommand().into());
        }
    }

    Ok(())
}
