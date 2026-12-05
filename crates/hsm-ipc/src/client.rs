mod batch;

use std::io;

use thiserror::Error;

use crate::{
    ProtocolError, Request, RequestMessage, ResponseMessage, SingleRequest,
    sealed::{EncodedRequest, EncodedResponse},
};

pub use batch::*;

#[derive(Debug, Error)]
pub enum ClientError {
    #[error(transparent)]
    IoFailed(#[from] io::Error),

    /// Server response could not be parsed
    #[error(transparent)]
    ParseFailed(#[from] serde_json::Error),

    /// Server response could be parsed, but server's response structure was invalid
    #[error("Invalid response format from server: {0}")]
    BadFormat(String),

    /// Client code used `BatchToken`s improperly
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

pub fn send_single_request<Req: Request>(
    request: Req,
) -> (
    String,
    impl FnOnce(&str) -> Result<Req::Response, ClientError>,
) {
    let (EncodedRequest(request), deserialize) = request.into_message();

    let mut request_data = serde_json::to_string::<RequestMessage>(&request)
        .expect("Requests should not fail to serialize");
    request_data.push('\n');

    (request_data, |reply_data| {
        let responses: Vec<Result<String, ProtocolError>> =
            serde_json::from_str::<ResponseMessage>(reply_data)?;

        deserialize(EncodedResponse(responses))
    })
}

pub struct Client<R, W> {
    reader: R,
    writer: W,
    reply_buf: String,
}

impl<R: io::BufRead, W: io::Write> Client<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader,
            writer,
            reply_buf: String::new(),
        }
    }

    pub fn send<Req: Request>(&mut self, request: Req) -> Result<Req::Response, ClientError> {
        let (request_data, deserialize) = send_single_request(request);

        self.writer.write_all(request_data.as_bytes())?;
        self.writer.flush()?;

        self.reply_buf.clear();
        self.reader.read_line(&mut self.reply_buf)?;

        deserialize(&self.reply_buf)
    }

    pub fn into_inner(self) -> (R, W) {
        (self.reader, self.writer)
    }
}
