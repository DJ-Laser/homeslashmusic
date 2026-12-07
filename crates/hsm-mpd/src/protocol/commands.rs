use std::io;

use smol::io::{AsyncBufRead, AsyncReadExt as _, AsyncWrite};

use crate::protocol::{
    ack::{ErrorKind, ProtocolError},
    tokenizer::Tokenizer,
};

const MAX_INPUT_BUFFER_SIZE: u64 = 8192 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandListMode {
    Normal,
    WithListOk,
}

#[derive(Debug, thiserror::Error)]
pub enum DispatchError {
    #[error(transparent)]
    Io(#[from] io::Error),

    #[error(transparent)]
    Protocol(#[from] ProtocolError),
}

fn unknown_command(command_name: &str, command_index: usize) -> ProtocolError {
    ProtocolError {
        kind: ErrorKind::Unknown,
        command_index,
        command: "",
        message: format!("unknown command \"{command_name}\""),
    }
}

pub async fn handle_command<R, W>(reader: &mut R, writer: &mut W) -> Result<(), DispatchError>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut reader = reader.take(MAX_INPUT_BUFFER_SIZE);

    let mut line = String::new();
    reader.read_to_string(&mut line).await?;

    let mut tokenizer = Tokenizer::new(&mut line);
    let command_name = tokenizer
        .command_name()
        .map_err(|error| error.with_context(0, ""))?;

    match command_name {
        "command_list_begin" => {
            if !tokenizer.is_empty() {
                return Err(unknown_command(command_name, 0).into());
            }

            handle_command_list(&mut reader, writer, CommandListMode::Normal).await?;
        }
        "command_list_ok_begin" => {
            if !tokenizer.is_empty() {
                return Err(unknown_command(command_name, 0).into());
            }

            handle_command_list(&mut reader, writer, CommandListMode::WithListOk).await?;
        }
        _ => todo!(),
    }

    Ok(())
}

pub async fn handle_command_list<R, W>(
    reader: &mut R,
    writer: &mut W,
    mode: CommandListMode,
) -> Result<(), DispatchError>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    todo!()
}
