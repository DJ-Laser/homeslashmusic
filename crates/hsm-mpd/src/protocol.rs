mod ack;
mod args;
mod commands;
mod responses;
mod tokenizer;

pub use args::*;

use std::io;

use smol::io::{AsyncBufRead, AsyncBufReadExt as _, AsyncWrite, AsyncWriteExt as _};

use crate::session::ClientSession;

const MPD_GREETING: &str = "OK MPD 0.25.0\n";

pub async fn handle_client<R, W>(
    reader: &mut R,
    writer: &mut W,
    session: ClientSession<impl AsyncBufRead + Unpin, impl AsyncWrite + Unpin>,
) -> io::Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    writer.write_all(MPD_GREETING.as_bytes()).await?;
    writer.flush().await?;

    let mut line_buf = String::new();
    loop {
        line_buf.clear();
        if reader.read_line(&mut line_buf).await? == 0 {
            return Ok(());
        }

        let _ = &line_buf;
        todo!()
    }
}
