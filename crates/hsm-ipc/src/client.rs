mod batch;

use std::io;

use thiserror::Error;

use crate::{
    Event, ProtocolError, Request, RequestMessage, ResponseMessage, SingleRequest,
    sealed::{EncodedRequest, EncodedResponse},
};

pub use batch::*;

#[derive(Debug, Error)]
pub enum ClientError {
    #[error(transparent)]
    IoFailed(#[from] io::Error),

    #[error("Connection to server closed unexpectedly")]
    ConnectionClosed,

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

fn serialize_request(request: &RequestMessage) -> String {
    let mut request_data = serde_json::to_string::<RequestMessage>(request)
        .expect("Requests should not fail to serialize");
    request_data.push('\n');

    request_data
}

pub fn send_single_request<Req: Request>(
    request: Req,
) -> (
    String,
    impl FnOnce(&str) -> Result<Req::Response, ClientError>,
) {
    let (EncodedRequest(request), deserialize) = request.into_message();
    let request_data = serialize_request(&request);

    (request_data, |reply_data| {
        let responses = serde_json::from_str::<ResponseMessage>(reply_data)?;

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

    fn send_inner(&mut self, request: &RequestMessage) -> Result<ResponseMessage, ClientError> {
        let request_data = serialize_request(request);

        self.writer.write_all(request_data.as_bytes())?;
        self.writer.flush()?;

        self.reply_buf.clear();
        if self.reader.read_line(&mut self.reply_buf)? == 0 {
            return Err(ClientError::ConnectionClosed);
        }

        Ok(serde_json::from_str::<ResponseMessage>(&self.reply_buf)?)
    }

    pub fn send<Req: Request>(&mut self, request: Req) -> Result<Req::Response, ClientError> {
        let (EncodedRequest(request), deserialize) = request.into_message();
        let response = self.send_inner(&request)?;

        deserialize(EncodedResponse(response))
    }

    pub fn into_event_stream(mut self) -> Result<EventStream<R, W>, ClientError> {
        let responses = self.send_inner(&RequestMessage::ConvertToEventStream)?;
        if let Some(Err(error)) = responses.into_iter().next() {
            return Err(error.into());
        }

        Ok(EventStream {
            reader: self.reader,
            writer: self.writer,
            event_buf: self.reply_buf,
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
    event_buf: String,
}

impl<R: io::BufRead, W: io::Write> EventStream<R, W> {
    pub fn next_event(&mut self) -> Result<Event, ClientError> {
        self.event_buf.clear();
        if self.reader.read_line(&mut self.event_buf)? == 0 {
            return Err(ClientError::ConnectionClosed);
        }

        let event = serde_json::from_str::<Event>(&self.event_buf)?;
        Ok(event)
    }
}

impl<R, W> EventStream<R, W> {
    pub fn into_inner(self) -> (R, W) {
        (self.reader, self.writer)
    }
}
