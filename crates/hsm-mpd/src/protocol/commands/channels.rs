use std::io::Write as _;

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind},
        commands::{CommandContext, CommandDispatchError},
    },
    session::ChannelError,
    transport::SessionBuilder,
};

impl From<ChannelError> for CommandDispatchError {
    fn from(value: ChannelError) -> Self {
        match value {
            ChannelError::SubscriptionLimitExceeded => {
                CommandError::new(ErrorKind::Exist, "subscription list is full").into()
            }
            ChannelError::AlreadySubscribed => {
                CommandError::new(ErrorKind::Exist, "already subscribed to this channel").into()
            }
            ChannelError::NotSubscribed => {
                CommandError::new(ErrorKind::NoExist, "not subscribed to this channel").into()
            }
            ChannelError::ChannelNoExist => {
                CommandError::new(ErrorKind::NoExist, "nobody is subscribed to this channel").into()
            }
        }
    }
}

fn validate_channel_name(name: &str) -> Result<(), CommandError> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
    {
        return Err(CommandError::arg("invalid channel name"));
    }

    Ok(())
}

pub async fn subscribe(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [name] = ctx.args.fixed_params()?;
    validate_channel_name(name)?;

    ctx.session.subscribe(name.into())?;

    Ok(())
}

pub async fn unsubscribe(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [name] = ctx.args.fixed_params()?;
    validate_channel_name(name)?;

    ctx.session.unsubscribe(name)?;

    Ok(())
}

pub async fn channels(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    for channel in ctx.session.channels() {
        writeln!(ctx.writer, "channel: {channel}")?;
    }

    Ok(())
}

pub async fn readmessages(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    for message in ctx.session.read_messages() {
        writeln!(ctx.writer, "channel: {}", message.channel)?;
        writeln!(ctx.writer, "message: {}", message.message)?;
    }

    Ok(())
}

pub async fn sendmessage(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [channel, message] = ctx.args.fixed_params()?;
    validate_channel_name(channel)?;

    ctx.session.send_message(channel, message)?;

    Ok(())
}
