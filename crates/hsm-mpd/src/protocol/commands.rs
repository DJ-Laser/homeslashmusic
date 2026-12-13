mod channels;
mod connection;
mod database;
mod mounts;
mod outputs;
mod partitions;
mod playback;
mod playback_options;
mod playlists;
mod queue;
mod reflection;
mod status;

use std::{
    io::{self, Write as _},
    str::FromStr as _,
};

use enumflags2::BitFlag as _;
use futures_concurrency::future::Race as _;
use log::error;
use smol::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufWriter};
use thiserror::Error;

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind, ProtocolError},
        tokenizer::Tokenizer,
    },
    session::{ClientSession, IdleSubsystem, SessionError},
    transport::{MpdListener, SessionBuilder},
};

const MAX_INPUT_BUFFER_SIZE: u64 = 8192 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandListMode {
    Normal,
    WithListOk,
}

#[derive(Debug, Error)]
pub enum DispatchError {
    #[error(transparent)]
    Io(#[from] io::Error),

    #[error(transparent)]
    Protocol(#[from] ProtocolError),
}

#[derive(Debug)]
pub enum CommandDispatchError {
    Io(io::Error),
    Protocol(CommandError),
}

impl From<io::Error> for CommandDispatchError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<CommandError> for CommandDispatchError {
    fn from(value: CommandError) -> Self {
        Self::Protocol(value)
    }
}

impl From<SessionError> for CommandDispatchError {
    fn from(value: SessionError) -> Self {
        error!("Error connecting to hsm-server: {value}");
        Self::Protocol(CommandError {
            kind: ErrorKind::System,
            message: "Unexpected error occurred".into(),
        })
    }
}

impl From<hsm_ipc::client::ClientError> for CommandDispatchError {
    fn from(value: hsm_ipc::client::ClientError) -> Self {
        use hsm_ipc::client::ClientError;

        let error = match value {
            ClientError::Protocol(hsm_ipc::ProtocolError::NotFound(msg)) => CommandError {
                kind: ErrorKind::NoExist,
                message: msg,
            },
            ClientError::Protocol(hsm_ipc::ProtocolError::Arguments(msg)) => CommandError {
                kind: ErrorKind::Arg,
                message: msg,
            },
            ClientError::Protocol(hsm_ipc::ProtocolError::RequestNotPermitted(msg)) => {
                CommandError {
                    kind: ErrorKind::Permission,
                    message: msg,
                }
            }
            other => CommandError {
                kind: ErrorKind::System,
                message: other.to_string(),
            },
        };

        Self::Protocol(error)
    }
}

struct CommandContext<'a, S: SessionBuilder> {
    args: Tokenizer<'a>,
    writer: &'a mut Vec<u8>,
    session: &'a mut ClientSession<S::Reader, S::Writer>,
}

pub enum CommandOutcome {
    Continue,
    Silent,
    Close,
}

impl CommandOutcome {
    fn is_close(&self) -> bool {
        matches!(self, CommandOutcome::Close)
    }
}

pub async fn handle_command<L: MpdListener, S: SessionBuilder>(
    reader: &mut L::Reader,
    writer: &mut BufWriter<L::Writer>,
    session: &mut ClientSession<S::Reader, S::Writer>,
) -> Result<CommandOutcome, DispatchError> {
    let mut reader = reader.take(MAX_INPUT_BUFFER_SIZE);

    let mut input_buf = String::new();
    if reader.read_line(&mut input_buf).await? == 0 {
        return Ok(CommandOutcome::Close);
    }

    match input_buf.trim_end() {
        "command_list_begin" => {
            handle_command_list::<L, S>(
                CommandListMode::Normal,
                &mut input_buf,
                reader,
                writer,
                session,
            )
            .await
        }
        "command_list_ok_begin" => {
            handle_command_list::<L, S>(
                CommandListMode::WithListOk,
                &mut input_buf,
                reader,
                writer,
                session,
            )
            .await
        }

        _ => {
            let reader_limit = reader.limit();
            handle_single_command::<L, S>(
                true,
                &mut input_buf,
                0,
                reader.into_inner(),
                reader_limit,
                writer,
                session,
            )
            .await
        }
    }
}

async fn handle_command_list<L: MpdListener, S: SessionBuilder>(
    mode: CommandListMode,
    input_buf: &mut String,
    mut reader: smol::io::Take<&mut L::Reader>,
    writer: &mut BufWriter<L::Writer>,
    session: &mut ClientSession<S::Reader, S::Writer>,
) -> Result<CommandOutcome, DispatchError> {
    let mut command_byte_spans = Vec::new();

    loop {
        let line_start = input_buf.len();
        if reader.read_line(input_buf).await? == 0 {
            return Ok(CommandOutcome::Close);
        }

        let line_end = input_buf.len();

        if input_buf[line_start..line_end].trim_end() == "command_list_end" {
            break;
        }

        command_byte_spans.push(line_start..line_end);
    }

    let reader_limit = reader.limit();
    let reader = reader.into_inner();

    for (idx, command_span) in command_byte_spans.into_iter().enumerate() {
        let command = &mut input_buf[command_span];

        if handle_single_command::<L, S>(false, command, idx, reader, reader_limit, writer, session)
            .await?
            .is_close()
        {
            return Ok(CommandOutcome::Close);
        }

        if mode == CommandListMode::WithListOk {
            writer.write_all("list_OK\n".as_bytes()).await?;
        }
    }

    Ok(CommandOutcome::Continue)
}

async fn handle_single_command<L: MpdListener, S: SessionBuilder>(
    allow_idle: bool,
    input: &mut str,
    command_index: usize,
    reader: &mut L::Reader,
    reader_limit: u64,
    writer: &mut BufWriter<L::Writer>,
    session: &mut ClientSession<S::Reader, S::Writer>,
) -> Result<CommandOutcome, DispatchError> {
    let mut tokenizer = Tokenizer::new(input);
    let command_name = tokenizer
        .command_name()
        .map_err(|error| error.with_context(command_index, ""))?;

    let mut output_buf = Vec::new();

    let ctx = CommandContext::<S> {
        args: tokenizer,
        writer: &mut output_buf,
        session,
    };

    let (command_name, res) = dispatch_registered_command::<L, S>(
        command_name,
        allow_idle,
        reader.take(reader_limit),
        ctx,
    )
    .await;

    match res {
        Err(CommandDispatchError::Io(error)) => Err(DispatchError::Io(error)),
        Err(CommandDispatchError::Protocol(command_error)) => Err(DispatchError::Protocol(
            command_error.with_context(command_index, command_name),
        )),
        Ok(cf) => {
            if command_name != "noidle" {
                writer.write_all(&output_buf).await?;
            }
            Ok(cf)
        }
    }
}

async fn handle_idle<L: MpdListener, S: SessionBuilder>(
    mut reader: smol::io::Take<&mut L::Reader>,
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<CommandOutcome, CommandDispatchError> {
    const NOIDLE: &str = "noidle";

    let mut filter = IdleSubsystem::empty();
    let mut has_args = false;

    while let Some(name) = ctx.args.next_param()? {
        let subsystem = IdleSubsystem::from_str(name)?;
        filter.insert(subsystem);
        has_args = true;
    }

    if !has_args {
        filter = IdleSubsystem::all();
    }

    let mut line_buf = String::new();

    if (
        async {
            reader.read_line(&mut line_buf).await?;
            if line_buf.trim_end() == NOIDLE {
                Ok::<CommandOutcome, io::Error>(CommandOutcome::Continue)
            } else {
                Ok(CommandOutcome::Close)
            }
        },
        async {
            ctx.session.wait_for_subsystem_change(filter).await;
            Ok(CommandOutcome::Continue)
        },
    )
        .race()
        .await?
        .is_close()
    {
        return Ok(CommandOutcome::Close);
    }

    let changed = ctx.session.read_and_update_subsystems(filter);

    for subsystem in changed {
        writeln!(ctx.writer, "changed: {subsystem}")?;
    }

    Ok(CommandOutcome::Continue)
}

async fn handle_noidle(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<CommandOutcome, CommandDispatchError> {
    let [] = ctx.args.fixed_params().map_err(|_| CommandError {
        kind: ErrorKind::Unknown,
        message: "unknown command \"noidle\"".into(),
    })?;

    Ok(CommandOutcome::Silent)
}

macro_rules! register_commands {
    ($($module:ident :: $name:ident,)*) => {
        paste::paste! {
            $(
                const [<CMD_ $module:upper _ $name:upper>]: &str = const {
                    let s = stringify!($name);
                    match s.as_bytes() {
                        [b'r', b'#', rest @ ..] => match core::str::from_utf8(rest) {
                            Ok(stripped) => stripped,
                            Err(_) => unreachable!(),
                        },
                        _ => s,
                    }
                };
            )*

            pub const SUPPORTED_COMMANDS: &[&str] = &[
                $([<CMD_ $module:upper _ $name:upper>],)*
                "close",
                "idle",
            ];

            async fn dispatch_registered_command<L, S>(
                command_name: &str,
                allow_idle: bool,
                reader: smol::io::Take<&mut L::Reader>,
                ctx: CommandContext<'_, S>,
            ) -> (&'static str, Result<CommandOutcome, CommandDispatchError>)
            where
                L: MpdListener,
                S: SessionBuilder,
            {
                match command_name {
                    $(
                        [<CMD_ $module:upper _ $name:upper>] => (
                            [<CMD_ $module:upper _ $name:upper>],
                            $module::$name(ctx).await.map(|()| CommandOutcome::Continue),
                        ),
                    )*

                    "close" => ("close", Ok(CommandOutcome::Close)),
                    "idle" => (
                        "idle",
                        if allow_idle {
                            handle_idle::<L, S>(reader, ctx).await
                        } else {
                            Ok(CommandOutcome::Close)
                        },
                    ),
                    "noidle" => (
                        "noidle",
                        if allow_idle {
                            handle_noidle(ctx).await
                        } else {
                            Ok(CommandOutcome::Close)
                        },
                    ),

                    _ => (
                        "",
                        Err(
                            CommandError {
                                kind: ErrorKind::Unknown,
                                message: format!("unknown command \"{command_name}\""),
                            }
                            .into(),
                        ),
                    ),
                }
            }
        }
    };
}

register_commands! {
    status::clearerror,
    status::currentsong,
    status::status,
    status::stats,

    playback_options::consume,
    playback_options::crossfade,
    playback_options::mixrampdb,
    playback_options::mixrampdelay,
    playback_options::random,
    playback_options::repeat,
    playback_options::single,
    playback_options::setvol,
    playback_options::getvol,
    playback_options::replay_gain_mode,
    playback_options::replay_gain_status,
    playback_options::volume,

    playback::next,
    playback::pause,
    playback::play,
    playback::playid,
    playback::previous,
    playback::seek,
    playback::seekid,
    playback::seekcur,
    playback::stop,

    queue::add,
    queue::addid,
    queue::clear,
    queue::delete,
    queue::deleteid,
    queue::r#move,
    queue::moveid,
    queue::playlist,
    queue::playlistfind,
    queue::playlistid,
    queue::playlistinfo,
    queue::playlistsearch,
    queue::plchanges,
    queue::plchangesposid,
    queue::prio,
    queue::prioid,
    queue::rangeid,
    queue::shuffle,
    queue::swap,
    queue::swapid,
    queue::addtagid,
    queue::cleartagid,

    playlists::listplaylist,
    playlists::listplaylistinfo,
    playlists::searchplaylist,
    playlists::listplaylists,
    playlists::load,
    playlists::playlistadd,
    playlists::playlistclear,
    playlists::playlistdelete,
    playlists::playlistlength,
    playlists::playlistmove,
    playlists::rename,
    playlists::rm,
    playlists::save,

    database::albumart,
    database::count,
    database::find,
    database::findadd,
    database::list,
    database::listall,
    database::listallinfo,
    database::listfiles,
    database::lsinfo,
    database::readcomments,
    database::readpicture,
    database::rescan,
    database::search,
    database::searchadd,
    database::searchaddpl,
    database::searchcount,
    database::update,

    mounts::mount,
    mounts::unmount,
    mounts::listmounts,
    mounts::listneighbors,

    connection::kill,
    connection::password,
    connection::ping,
    connection::binarylimit,
    connection::tagtypes,
    connection::protocol,
    connection::stringnormalization,

    partitions::partition,
    partitions::listpartitions,
    partitions::newpartition,
    partitions::delpartition,
    partitions::moveoutput,

    outputs::disableoutput,
    outputs::enableoutput,
    outputs::toggleoutput,
    outputs::outputs,
    outputs::outputset,

    reflection::config,
    reflection::commands,
    reflection::notcommands,
    reflection::urlhandlers,
    reflection::decoders,

    channels::subscribe,
    channels::unsubscribe,
    channels::channels,
    channels::readmessages,
    channels::sendmessage,
}
