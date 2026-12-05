use futures_lite::{AsyncBufRead, AsyncBufReadExt as _, AsyncWrite, AsyncWriteExt as _};

use crate::{
    MAX_PARALLEL_REQUEST_LEN, MAX_REQUEST_BYTES, MAX_SEQUENTIAL_REQUEST_LEN, ProtocolError,
    RequestMessage, ResponseMessage, SingleRequest, requests::server::_handle_single,
};

pub use crate::requests::server::RequestHandler;

pub(super) fn serialize_part<R: SingleRequest>(response: &R::Response) -> String {
    serde_json::to_string::<R::Response>(response).expect("Responses should not fail to serialize")
}

async fn handle_request_internal<R: RequestHandler + Send + Sync>(
    request_data: &str,
    request_handler: &R,
) -> ResponseMessage {
    if request_data.len() > MAX_REQUEST_BYTES {
        return vec![Err(ProtocolError::BadFormat(format!(
            "Max length of message payload exceeded (max {MAX_REQUEST_BYTES} bytes)"
        )))];
    }

    let request = match serde_json::from_str::<RequestMessage>(request_data) {
        Ok(request) => request,
        Err(error) => {
            return vec![Err(ProtocolError::BadFormat(error.to_string()))];
        }
    };

    match request {
        RequestMessage::Single(request) => vec![_handle_single(request, request_handler).await],
        RequestMessage::Sequential(requests) => {
            if requests.len() > MAX_SEQUENTIAL_REQUEST_LEN {
                return vec![Err(ProtocolError::BadFormat(format!(
                    "Max length for sequential request exceeded (max {MAX_SEQUENTIAL_REQUEST_LEN} requests)"
                )))];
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

            responses
        }
        RequestMessage::Parallel(requests) => {
            if requests.len() > MAX_PARALLEL_REQUEST_LEN {
                return vec![Err(ProtocolError::BadFormat(format!(
                    "Max length for parallel request exceeded: (max {MAX_PARALLEL_REQUEST_LEN} requests)"
                )))];
            }

            request_handler
                .handle_parallel(
                    requests
                        .into_iter()
                        .map(|request| _handle_single(request, request_handler))
                        .collect(),
                )
                .await
        }
    }
}

pub async fn handle_connection<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    handler: &(impl RequestHandler + Send + Sync),
    reader: &mut R,
    writer: &mut W,
) -> std::io::Result<()> {
    let mut request_buf = String::new();

    loop {
        request_buf.clear();
        if reader.read_line(&mut request_buf).await? == 0 {
            return Ok(());
        }

        let response = handle_request_internal(&request_buf, handler).await;
        let mut reply_data = serde_json::to_string::<ResponseMessage>(&response)
            .expect("Responses should not fail to serialize");
        reply_data.push('\n');

        writer.write_all(reply_data.as_bytes()).await?;
    }
}
