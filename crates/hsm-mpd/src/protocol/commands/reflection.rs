use std::io::Write as _;

use crate::{
    protocol::commands::{CommandContext, CommandDispatchError, SUPPORTED_COMMANDS},
    transport::SessionBuilder,
};

pub async fn config(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    writeln!(ctx.writer, "pcre: 1")?;

    Ok(())
}

const DENIED_COMMANDS: &[&str] = &["kill"];

pub async fn commands(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    for &cmd in SUPPORTED_COMMANDS {
        if !DENIED_COMMANDS.contains(&cmd) {
            writeln!(ctx.writer, "command: {cmd}")?;
        }
    }

    Ok(())
}

pub async fn notcommands(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    for &cmd in DENIED_COMMANDS {
        writeln!(ctx.writer, "command: {cmd}")?;
    }

    Ok(())
}

pub async fn urlhandlers(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    // Intentional no-op
    Ok(())
}

pub async fn decoders(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    writeln!(ctx.writer, "plugin: symphonia")?;
    for suffix in ["mp3", "flac", "ogg", "opus", "wav", "m4a", "aac", "alac"] {
        writeln!(ctx.writer, "suffix: {suffix}")?;
    }
    for mime in [
        "audio/mpeg",
        "audio/flac",
        "audio/ogg",
        "audio/opus",
        "audio/wav",
        "audio/mp4",
        "audio/aac",
    ] {
        writeln!(ctx.writer, "mime_type: {mime}")?;
    }

    Ok(())
}
