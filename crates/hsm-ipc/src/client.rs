mod batch;
pub mod blocking;
#[cfg(feature = "async-client")]
pub mod nonblocking;

use std::io;

use thiserror::Error;

use crate::{
    ProtocolError, Request, RequestMessage, SingleRequest,
    sealed::{EncodedRequest, EncodedResponse},
};

pub use batch::*;

#[derive(Debug, Error)]
pub enum ClientError {
    #[error(transparent)]
    IoFailed(#[from] io::Error),

    #[error("Connection to server closed unexpectedly")]
    ConnectionClosed,

    /// Server response could not be parsed.
    #[error(transparent)]
    ParseFailed(#[from] serde_json::Error),

    /// Server response could be parsed, but server's response structure was invalid.
    #[error("Invalid response format from server: {0}")]
    BadFormat(String),

    /// Client code used `BatchToken`s improperly.
    #[error("Invalid batch token usage: {0}")]
    BatchToken(String),

    #[error(transparent)]
    Protocol(#[from] ProtocolError),
}

fn deserialize_part<R: SingleRequest>(
    response: Result<String, ProtocolError>,
) -> Result<R::Response, ClientError> {
    let parsed: <R as Request>::Response = serde_json::from_str::<R::Response>(&response?)?;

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

fn serialize_request(request: &RequestMessage) -> String {
    let mut request_data = serde_json::to_string::<RequestMessage>(request)
        .expect("Requests should not fail to serialize");
    request_data.push('\n');

    request_data
}
