use std::ops::ControlFlow;

use futures_lite::{AsyncBufRead, AsyncBufReadExt as _, AsyncWrite, AsyncWriteExt as _};

use crate::{
    Event, MAX_PARALLEL_REQUEST_LEN, MAX_REQUEST_BYTES, MAX_SEQUENTIAL_REQUEST_LEN, ProtocolError,
    RequestMessage, ResponseMessage, SingleRequest, requests::server::_handle_single,
};

pub use crate::requests::server::RequestHandler;

pub(super) fn serialize_part<R: SingleRequest>(response: &R::Response) -> String {
    serde_json::to_string::<R::Response>(response).expect("Responses should not fail to serialize")
}

#[derive(Debug, Clone, Default)]
enum IpcConnectionMode {
    #[default]
    RequestResponse,
    EventStream(async_broadcast::Receiver<Event>),
}

// Only call this in IpcConnectionMode::RequestResponse
async fn handle_request_internal<R: RequestHandler + Send + Sync>(
    request_data: &str,
    request_handler: &R,
) -> (ResponseMessage, IpcConnectionMode) {
    const CURRENT_MODE: IpcConnectionMode = IpcConnectionMode::RequestResponse;

    if request_data.len() > MAX_REQUEST_BYTES {
        return (
            vec![Err(ProtocolError::BadFormat(format!(
                "Max length of message payload exceeded (max {MAX_REQUEST_BYTES} bytes)"
            )))],
            CURRENT_MODE,
        );
    }

    let request = match serde_json::from_str::<RequestMessage>(request_data) {
        Ok(request) => request,
        Err(error) => {
            return (
                vec![Err(ProtocolError::BadFormat(error.to_string()))],
                CURRENT_MODE,
            );
        }
    };

    match request {
        RequestMessage::ConvertToEventStream => (
            Vec::new(),
            IpcConnectionMode::EventStream(request_handler.subscribe_events()),
        ),

        RequestMessage::Single(request) => (
            vec![_handle_single(request, request_handler).await],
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
                let response = _handle_single(request, request_handler).await;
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
                    .await,
                CURRENT_MODE,
            )
        }
    }
}

async fn handle_event_stream<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    mut event_rx: async_broadcast::Receiver<Event>,
    reader: &mut R,
    writer: &mut W,
) -> std::io::Result<()> {
    let mut client_sink = futures_lite::io::sink();

    loop {
        let recv_fut = async {
            loop {
                use async_broadcast::RecvError;
                match event_rx.recv().await {
                    Ok(event) => return ControlFlow::Continue(event),
                    Err(RecvError::Overflowed(_)) => (),
                    Err(RecvError::Closed) => std::future::pending::<_>().await,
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

        let mut event_data =
            serde_json::to_string(&event).expect("Events should not fail to serialize");
        event_data.push('\n');

        writer.write_all(event_data.as_bytes()).await?;
        writer.flush().await?;
    }
}

fn serialize_response(response: &ResponseMessage) -> String {
    let mut reply_data = serde_json::to_string::<ResponseMessage>(response)
        .expect("Responses should not fail to serialize");
    reply_data.push('\n');

    reply_data
}

pub async fn handle_single_request(
    handler: &(impl RequestHandler + Send + Sync),
    request: &str,
) -> String {
    let (response, new_mode) = handle_request_internal(request, handler).await;

    serialize_response(&vec![Err(ProtocolError::RequestNotPermitted(
        match new_mode {
            // If the mode wasn't changed return the response
            IpcConnectionMode::RequestResponse => return serialize_response(&response),

            // Else return error
            IpcConnectionMode::EventStream(_) => "Event stream mode is not available".into(),
        },
    ))])
}

pub async fn handle_connection<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    handler: &(impl RequestHandler + Send + Sync),
    reader: &mut R,
    writer: &mut W,
) -> std::io::Result<()> {
    let mut request_buf = String::new();
    let mut connection_mode = IpcConnectionMode::default();

    loop {
        match connection_mode {
            IpcConnectionMode::RequestResponse => {
                request_buf.clear();
                if reader.read_line(&mut request_buf).await? == 0 {
                    return Ok(());
                }

                let (response, new_mode) = handle_request_internal(&request_buf, handler).await;
                let reply_data = serialize_response(&response);

                writer.write_all(reply_data.as_bytes()).await?;
                writer.flush().await?;

                connection_mode = new_mode;
            }

            IpcConnectionMode::EventStream(event_rx) => {
                return handle_event_stream(event_rx, reader, writer).await;
            }
        }
    }
}
