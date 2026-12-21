mod ack;
mod args;
mod commands;
mod filters;
mod resposnes;
mod tokenizer;
mod virtual_fs;

use std::{fmt::Write as _, io};

use smol::io::{AsyncWriteExt as _, BufWriter};

use crate::{
    protocol::commands::{CommandOutcome, DispatchError, handle_command},
    session::ClientSession,
    transport::{MpdListener, SessionBuilder},
};

pub use args::ProtocolFeature;
pub use filters::TagType;
pub use virtual_fs::{VirtualFs, VirtualFsAudioFile};

const MPD_GREETING: &str = "OK MPD 0.25.0\n";

pub async fn handle_client<L: MpdListener, S: SessionBuilder>(
    mut reader: L::Reader,
    writer: L::Writer,
    mut session: ClientSession<S::Reader, S::Writer>,
) -> io::Result<()> {
    let mut writer = BufWriter::new(writer);
    let mut error_buf = String::new();
    writer.write_all(MPD_GREETING.as_bytes()).await?;
    writer.flush().await?;

    loop {
        match handle_command::<L, S>(&mut reader, &mut writer, &mut session).await {
            Err(DispatchError::Io(error)) if error.kind() == io::ErrorKind::UnexpectedEof => {
                return Ok(());
            }
            Err(DispatchError::Io(error)) => return Err(error),
            Err(DispatchError::Protocol(error)) => {
                error_buf.clear();
                _ = writeln!(error_buf, "{error}");
                writer.write_all(error_buf.as_bytes()).await?;
            }
            Ok(CommandOutcome::Continue) => {
                writer.write_all("OK\n".as_bytes()).await?;
            }
            Ok(CommandOutcome::Silent) => {}
            Ok(CommandOutcome::Close) => {
                writer.flush().await?;
                return Ok(());
            }
        }

        writer.flush().await?;
    }
}
