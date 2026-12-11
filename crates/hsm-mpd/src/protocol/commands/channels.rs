use crate::{
    protocol::{
        ack::{CommandError, ErrorKind},
        commands::{CommandContext, CommandDispatchError},
    },
    transport::SessionBuilder,
};

fn validate_channel_name(name: &str) -> Result<(), CommandError> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
    {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: "invalid channel name".into(),
        });
    }

    Ok(())
}

pub async fn subscribe(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [name] = ctx.args.fixed_params()?;
    validate_channel_name(name)?;

    // Intentional no-op
    Ok(())
}

pub async fn unsubscribe(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [name] = ctx.args.fixed_params()?;
    validate_channel_name(name)?;

    Err(CommandError {
        kind: ErrorKind::NoExist,
        message: "not subscribed to this channel".into(),
    }
    .into())
}

pub async fn channels(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    // Intentional no-op
    Ok(())
}

pub async fn readmessages(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    // Intentional no-op
    Ok(())
}

pub async fn sendmessage(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [channel, _text] = ctx.args.fixed_params()?;
    validate_channel_name(channel)?;

    Err(CommandError {
        kind: ErrorKind::NoExist,
        message: "nobody is subscribed to this channel".into(),
    }
    .into())
}
