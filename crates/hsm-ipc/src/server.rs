use std::ops::ControlFlow;

use futures_lite::{AsyncRead, AsyncWrite};

use crate::{
    Event, MAX_PARALLEL_REQUEST_LEN, MAX_SEQUENTIAL_REQUEST_LEN, ProtocolError, RequestMessage,
    ResponseMessage, SingleRequest, requests::server::_handle_single, wire,
};

pub use crate::requests::server::RequestHandler;

#[derive(Debug)]
#[repr(transparent)]
pub struct ServerResponse(pub(crate) Result<serde_bytes::ByteBuf, ProtocolError>);

pub(super) fn serialize_part<R: SingleRequest>(response: &R::Response) -> serde_bytes::ByteBuf {
    wire::to_bytes::<R::Response>(response)
}

#[derive(Debug, Clone, Default)]
enum IpcConnectionMode {
    #[default]
    RequestResponse,
    EventStream(async_broadcast::Receiver<Event>),
}

async fn read_request<R: AsyncRead + Unpin>(
    reader: &mut R,
    scratch_buf: &mut Vec<u8>,
) -> std::io::Result<Option<RequestMessage>> {
    match wire::read_frame_nonblocking::<_, RequestMessage>(
        reader,
        scratch_buf,
        wire::FrameKind::ClientRequest,
    )
    .await
    {
        Ok(request) => Ok(Some(request)),
        Err(wire::ReadError::Eof) => Ok(None),
        Err(wire::ReadError::Io(error)) => Err(error),
        Err(wire::ReadError::FrameTooLarge { got, max }) => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Client request exceeded max frame size. max: {max} bytes, got: {got} bytes"),
        )),
        Err(wire::ReadError::Decode) => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Failed to decode client request",
        )),
    }
}

async fn send_response<W: AsyncWrite + Unpin>(
    writer: &mut W,
    response: &ResponseMessage,
    scratch_buf: &mut Vec<u8>,
) -> std::io::Result<()> {
    match wire::write_frame_nonblocking::<_, ResponseMessage>(
        writer,
        response,
        scratch_buf,
        wire::FrameKind::ServerResponse,
    )
    .await
    {
        Ok(()) => Ok(()),
        Err(wire::WriteError::Io(error)) => Err(error),
        Err(wire::WriteError::FrameTooLarge(max_len)) => {
            let fallback: ResponseMessage = vec![Err(ProtocolError::BadFormat(format!(
                "Server response exceeded max frame size. max: {max_len} bytes"
            )))];

            wire::write_frame_nonblocking::<_, ResponseMessage>(
                writer,
                &fallback,
                scratch_buf,
                wire::FrameKind::ServerResponse,
            )
            .await
            .map_err(|err| match err {
                wire::WriteError::Io(error) => error,
                wire::WriteError::FrameTooLarge(_) => {
                    unreachable!("Fallback error response cannot exceed max frame size")
                }
            })
        }
    }
}

async fn send_event<W: AsyncWrite + Unpin>(
    writer: &mut W,
    event: &Event,
    scratch_buf: &mut Vec<u8>,
) -> std::io::Result<bool> {
    match wire::write_frame_nonblocking::<_, Event>(
        writer,
        event,
        scratch_buf,
        wire::FrameKind::ServerResponse,
    )
    .await
    {
        Ok(()) => Ok(true),
        Err(wire::WriteError::Io(error)) => Err(error),
        Err(wire::WriteError::FrameTooLarge(_)) => Ok(false),
    }
}

/// Only call this in `IpcConnectionMode::RequestResponse`.
async fn handle_request_internal<R: RequestHandler + Send + Sync>(
    request: RequestMessage,
    request_handler: &R,
) -> (ResponseMessage, IpcConnectionMode) {
    const CURRENT_MODE: IpcConnectionMode = IpcConnectionMode::RequestResponse;

    match request {
        RequestMessage::ConvertToEventStream => (
            Vec::new(),
            IpcConnectionMode::EventStream(request_handler.subscribe_events()),
        ),

        RequestMessage::Single(request) => (
            vec![_handle_single(request, request_handler).await.0],
            CURRENT_MODE,
        ),
        RequestMessage::Sequential(requests) => {
            if requests.len() > MAX_SEQUENTIAL_REQUEST_LEN {
                return (
                    vec![Err(ProtocolError::BadFormat(format!(
                        "Max length for sequential request exceeded (max {MAX_SEQUENTIAL_REQUEST_LEN} requests)"
                    )))],
                    CURRENT_MODE,
                );
            }

            let mut responses = Vec::with_capacity(requests.len());

            for request in requests {
                let response = _handle_single(request, request_handler).await.0;
                let is_error = response.is_err();
                responses.push(response);
                if is_error {
                    break;
                }
            }

            (responses, CURRENT_MODE)
        }
        RequestMessage::Parallel(requests) => {
            if requests.len() > MAX_PARALLEL_REQUEST_LEN {
                return (
                    vec![Err(ProtocolError::BadFormat(format!(
                        "Max length for parallel request exceeded: (max {MAX_PARALLEL_REQUEST_LEN} requests)"
                    )))],
                    CURRENT_MODE,
                );
            }

            (
                request_handler
                    .handle_parallel(
                        requests
                            .into_iter()
                            .map(|request| _handle_single(request, request_handler))
                            .collect(),
                    )
                    .await
                    .into_iter()
                    .map(|v| v.0)
                    .collect(),
                CURRENT_MODE,
            )
        }
    }
}

async fn handle_event_stream<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    mut event_rx: async_broadcast::Receiver<Event>,
    reader: &mut R,
    writer: &mut W,
    scratch_buf: &mut Vec<u8>,
) -> std::io::Result<()> {
    let mut client_sink = futures_lite::io::sink();

    loop {
        let recv_fut = async {
            loop {
                use async_broadcast::RecvError;
                match event_rx.recv().await {
                    Ok(event) => return ControlFlow::Continue(event),
                    Err(RecvError::Overflowed(_)) => (),
                    Err(RecvError::Closed) => return ControlFlow::Break(Ok(())),
                }
            }
        };

        let step = futures_lite::future::or(recv_fut, async {
            match futures_lite::io::copy(&mut *reader, &mut client_sink).await {
                Err(error) => ControlFlow::Break(Err(error)),
                Ok(_) => ControlFlow::Break(Ok(())),
            }
        })
        .await;

        let event = match step {
            ControlFlow::Continue(event) => event,
            ControlFlow::Break(res) => return res,
        };

        let true = send_event(writer, &event, scratch_buf).await? else {
            break Ok(());
        };
    }
}

pub async fn handle_connection<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    handler: &(impl RequestHandler + Send + Sync),
    reader: &mut R,
    writer: &mut W,
) -> std::io::Result<()> {
    let mut scratch_buf = Vec::new();
    let mut connection_mode = IpcConnectionMode::default();

    loop {
        match connection_mode {
            IpcConnectionMode::RequestResponse => {
                let Some(request) = read_request(reader, &mut scratch_buf).await? else {
                    break Ok(());
                };

                let (response, new_mode) = handle_request_internal(request, handler).await;
                send_response(writer, &response, &mut scratch_buf).await?;

                connection_mode = new_mode;
            }

            IpcConnectionMode::EventStream(event_rx) => {
                return handle_event_stream(event_rx, reader, writer, &mut scratch_buf).await;
            }
        }
    }
}
