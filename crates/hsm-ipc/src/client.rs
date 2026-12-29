mod batch;

use std::io;

use duplicate::duplicate_item;
use paste::paste;
use thiserror::Error;

use crate::{
    ProtocolError, Request, RequestMessage, SingleRequest,
    sealed::{EncodedRequest, EncodedResponse},
    wire,
};

pub use batch::*;

#[derive(Debug, Error)]
pub enum ClientError {
    #[error(transparent)]
    Io(#[from] io::Error),

    #[error("Connection to server closed unexpectedly")]
    ConnectionClosed,

    /// Server returned an invalid response.
    #[error("{0}")]
    BadFormat(String),

    /// Client code used `BatchToken`s improperly.
    #[error("Invalid batch token usage: {0}")]
    BatchToken(String),

    #[error(transparent)]
    Protocol(#[from] ProtocolError),
}

impl From<wire::ReadError> for ClientError {
    fn from(value: wire::ReadError) -> Self {
        match value {
            wire::ReadError::Io(error) => Self::Io(error),
            wire::ReadError::FrameTooLarge { got, max } => Self::BadFormat(format!(
                "Server response too large. max: {max} bytes, got: {got} bytes"
            )),
            wire::ReadError::Decode => Self::BadFormat("Failed to parse server response".into()),
            wire::ReadError::Eof => Self::ConnectionClosed,
        }
    }
}

impl From<wire::WriteError> for ClientError {
    fn from(value: wire::WriteError) -> Self {
        match value {
            wire::WriteError::Io(error) => Self::Io(error),
            wire::WriteError::FrameTooLarge(size) => {
                Self::BadFormat(format!("Client request too large. max: {size} bytes"))
            }
        }
    }
}

fn deserialize_part<R: SingleRequest>(
    response: Result<serde_bytes::ByteBuf, ProtocolError>,
) -> Result<R::Response, ClientError> {
    let parsed: <R as Request>::Response = wire::from_bytes::<R::Response>(&response?).ok_or(
        ClientError::BadFormat("Failed to parse server response".into()),
    )?;

    Ok(parsed)
}

pub(super) fn into_single_message<R: SingleRequest>(
    request: R,
) -> (
    EncodedRequest,
    impl FnOnce(EncodedResponse) -> Result<R::Response, ClientError>,
) {
    (
        EncodedRequest(RequestMessage::Single(request.into())),
        |EncodedResponse(mut responses)| {
            if responses.len() != 1 {
                return Err(ClientError::BadFormat(format!(
                    "Expected 1 response for single request, got {}",
                    responses.len()
                )));
            }

            let response = responses.pop().expect("Checked responses.len == 1");
            deserialize_part::<R>(response)
        },
    )
}

#[duplicate_item(
    [
        suffix [ nonblocking ]
        cfg_attr [ #[cfg(feature = "async-client")] ]
        async_kw [ async ]
        await_call(expr) [ expr.await ]
        ReadTrait [ futures_lite::io::AsyncRead + Unpin ]
        WriteTrait [ futures_lite::io::AsyncWrite + Unpin ]
    ]
    [
        suffix [ blocking ]
        cfg_attr []
        async_kw []
        await_call(expr) [ expr ]
        ReadTrait [ std::io::Read ]
        WriteTrait [ std::io::Write ]
    ]
)]
paste! {
cfg_attr
pub mod suffix {
    use crate::{
        Event, Request, RequestMessage, ResponseMessage,
        client::ClientError,
        sealed::{EncodedRequest, EncodedResponse},
        wire,
    };

    pub struct Client<R, W> {
        reader: R,
        writer: W,
        scratch_buf: Vec<u8>,
    }

    impl<R: ReadTrait, W: WriteTrait> Client<R, W> {
        pub fn new(reader: R, writer: W) -> Self {
            Self {
                reader,
                writer,
                scratch_buf: Vec::new(),
            }
        }

        async_kw fn send_inner(&mut self, request: &RequestMessage) -> Result<ResponseMessage, ClientError> {
            await_call([ wire::[<write_frame_ suffix>]::<_, RequestMessage>(
                &mut self.writer,
                request,
                &mut self.scratch_buf,
                wire::FrameKind::ClientRequest,
            ) ])?;

            let response = await_call([ wire::[<read_frame_ suffix>]::<_, ResponseMessage>(
                &mut self.reader,
                &mut self.scratch_buf,
                wire::FrameKind::ServerResponse,
            ) ])?;

            Ok(response)
        }

        pub async_kw fn send<Req: Request>(&mut self, request: Req) -> Result<Req::Response, ClientError> {
            let (EncodedRequest(request), deserialize) = request.into_message();
            let response = await_call([ self.send_inner(&request) ])?;

            deserialize(EncodedResponse(response))
        }

        pub async_kw fn into_event_stream(mut self) -> Result<EventStream<R, W>, ClientError> {
            let responses = await_call([ self.send_inner(&RequestMessage::ConvertToEventStream) ])?;
            if let Some(Err(error)) = responses.into_iter().next() {
                return Err(error.into());
            }

            Ok(EventStream {
                reader: self.reader,
                writer: self.writer,
                scratch_buf: self.scratch_buf,
            })
        }
    }

    impl<R, W> Client<R, W> {
        pub fn into_inner(self) -> (R, W) {
            (self.reader, self.writer)
        }
    }

    pub struct EventStream<R, W> {
        reader: R,
        writer: W,
        scratch_buf: Vec<u8>,
    }

    impl<R: ReadTrait, W: WriteTrait> EventStream<R, W> {
        pub async_kw fn next_event(&mut self) -> Result<Event, ClientError> {
            let event = await_call([ wire::[<read_frame_ suffix>]::<_, Event>(
                &mut self.reader,
                &mut self.scratch_buf,
                wire::FrameKind::ServerResponse,
            ) ])?;

            Ok(event)
        }
    }

    impl<R, W> EventStream<R, W> {
        pub fn into_inner(self) -> (R, W) {
            (self.reader, self.writer)
        }
    }
}
}
