use std::io;

use duplicate::duplicate_item;
#[cfg(any(feature = "server", feature = "async-client"))]
use futures_lite::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use paste::paste;
use serde::{Serialize, de::DeserializeOwned};

#[cfg(feature = "server")]
pub fn to_bytes<T: Serialize>(value: &T) -> serde_bytes::ByteBuf {
    let bytes = rmp_serde::to_vec_named(value).expect("Should not fail to serialize to vec");
    serde_bytes::ByteBuf::from(bytes)
}

#[cfg(feature = "client")]
pub fn from_bytes<T: DeserializeOwned>(bytes: &serde_bytes::ByteBuf) -> Option<T> {
    rmp_serde::from_slice(&bytes[..]).ok()
}

const MAX_REQUEST_FRAME_SIZE: usize = 1024 * 1024; // 1 MiB
const MAX_RESPONSE_FRAME_SIZE: usize = 8 * 1024 * 1024; // 8 MiB

#[derive(Debug, Clone, Copy)]
pub enum FrameKind {
    ClientRequest,
    ServerResponse,
}

impl FrameKind {
    fn max_size(self) -> usize {
        match self {
            Self::ClientRequest => MAX_REQUEST_FRAME_SIZE,
            Self::ServerResponse => MAX_RESPONSE_FRAME_SIZE,
        }
    }
}

#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    FrameTooLarge { got: usize, max: usize },
    Decode,
    Eof,
}

#[duplicate_item(
    [
        suffix           [ nonblocking ]
        cfg_attr         [ #[cfg(any(feature = "server", feature = "async-client"))] ]
        async_kw         [ async ]
        ReadTrait        [ AsyncRead + Unpin ]
        await_call(expr) [ expr.await ]
    ]
    [
        suffix           [ blocking ]
        cfg_attr         [ #[cfg(feature = "client")] ]
        async_kw         []
        ReadTrait        [ io::Read ]
        await_call(expr) [ expr ]
    ]
)]
paste! {
cfg_attr
pub async_kw fn [<read_frame_ suffix>]<R, T>(
    reader: &mut R,
    read_buf: &mut Vec<u8>,
    frame: FrameKind,
) -> Result<T, ReadError>
where
    R: ReadTrait,
    T: DeserializeOwned,
{
    let mut len_bytes = [0_u8; 4];

    loop {
        match await_call([ reader.read(&mut len_bytes[..1]) ]) {
            Ok(0) => return Err(ReadError::Eof),
            Ok(_) => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {},
            Err(e) => return Err(ReadError::Io(e)),
        }
    }

    // 2. Read the remaining 3 header bytes: EOF here means a truncated frame
    await_call([ reader.read_exact(&mut len_bytes[1..]) ])
        .map_err(ReadError::Io)?;


    let payload_len = u32::from_le_bytes(len_bytes) as usize;
    if payload_len > frame.max_size() {
        return Err(ReadError::FrameTooLarge {
            got: payload_len,
            max: frame.max_size()
        });
    }

    read_buf.resize(payload_len, 0);
    await_call([ reader.read_exact(read_buf) ])
        .map_err(ReadError::Io)?;

    let msg = rmp_serde::from_slice(read_buf).map_err(|_| ReadError::Decode)?;

    Ok(msg)
}
}

#[derive(Debug)]
pub enum WriteError {
    Io(io::Error),
    FrameTooLarge(usize),
}

struct BoundedWriter<'a> {
    buf: &'a mut Vec<u8>,
    written: usize,
    max_len: usize,
    overflowed: bool,
}

impl<'a> BoundedWriter<'a> {
    pub fn new(buf: &'a mut Vec<u8>, max_len: usize) -> Self {
        Self {
            buf,
            written: 0,
            max_len,
            overflowed: false,
        }
    }

    pub fn is_overflowed(&self) -> bool {
        self.overflowed
    }
}

impl io::Write for BoundedWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let Some(new_len) = self.written.checked_add(buf.len()) else {
            self.overflowed = true;
            return Err(io::Error::other("frame size overflow"));
        };

        if new_len > self.max_len {
            self.overflowed = true;
            return Err(io::Error::other("frame exceeded max size"));
        }

        self.buf.extend_from_slice(buf);
        self.written = new_len;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[duplicate_item(
    [
        suffix           [ nonblocking ]
        cfg_attr         [ #[cfg(any(feature = "server", feature = "async-client"))] ]
        async_kw         [ async ]
        WriteTrait       [ AsyncWrite + Unpin ]
        await_call(expr) [ expr.await ]
    ]
    [
        suffix           [ blocking ]
        cfg_attr         [ #[cfg(feature = "client")] ]
        async_kw         []
        WriteTrait       [ io::Write ]
        await_call(expr) [ expr ]
    ]
)]
paste! {
cfg_attr
pub async_kw fn [<write_frame_ suffix>]<W, T>(
    writer: &mut W,
    value: &T,
    scratch_buf: &mut Vec<u8>,
    frame: FrameKind,
) -> Result<(), WriteError>
where
    W: WriteTrait,
    T: Serialize,
{
    scratch_buf.clear();
    // Pre-allocate length bytes at start of scratch buffer
    scratch_buf.extend_from_slice(&[0_u8; 4]);
    let max_len = frame.max_size();
    let mut bounded = BoundedWriter::new(scratch_buf, max_len);

    match rmp_serde::encode::write_named(&mut bounded, value) {
        Err(rmp_serde::encode::Error::InvalidValueWrite(_)) if bounded.is_overflowed() => {
            return Err(WriteError::FrameTooLarge(max_len));
        }
        Err(rmp_serde::encode::Error::InvalidValueWrite(error)) => {
            return Err(WriteError::Io(error.into()));
        }
        Err(
            rmp_serde::encode::Error::UnknownLength
            | rmp_serde::encode::Error::DepthLimitExceeded
            | rmp_serde::encode::Error::InvalidDataModel(_)
            | rmp_serde::encode::Error::Syntax(_)
        ) => panic!("Should not fail to serialize unless IO error occurs"),
        Ok(()) => {}
    }

    let payload_len = scratch_buf.len() - 4;
    if payload_len > frame.max_size() {
        return Err(WriteError::FrameTooLarge(payload_len));
    }

    let len_bytes = u32::try_from(payload_len).map_err(|_| WriteError::FrameTooLarge(max_len))?.to_le_bytes();
    scratch_buf[..4].copy_from_slice(&len_bytes);

    await_call([ writer.write_all(scratch_buf) ])
        .map_err(WriteError::Io)?;
    await_call([ writer.flush() ])
        .map_err(WriteError::Io)?;

    Ok(())
}
}
