use futures_lite::{
    AsyncBufReadExt as _, AsyncWriteExt as _,
    io::{AsyncBufRead, AsyncWrite},
};

use crate::{
    Event, Request, RequestMessage, ResponseMessage,
    client::{ClientError, serialize_request},
    sealed::{EncodedRequest, EncodedResponse},
};

pub fn serialize_single_request<Req: Request>(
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

impl<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin> Client<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader,
            writer,
            reply_buf: String::new(),
        }
    }

    async fn send_inner(
        &mut self,
        request: &RequestMessage,
    ) -> Result<ResponseMessage, ClientError> {
        let request_data = serialize_request(request);

        self.writer.write_all(request_data.as_bytes()).await?;
        self.writer.flush().await?;

        self.reply_buf.clear();
        if self.reader.read_line(&mut self.reply_buf).await? == 0 {
            return Err(ClientError::ConnectionClosed);
        }

        Ok(serde_json::from_str::<ResponseMessage>(&self.reply_buf)?)
    }

    pub async fn send<Req: Request>(&mut self, request: Req) -> Result<Req::Response, ClientError> {
        let (EncodedRequest(request), deserialize) = request.into_message();
        let response = self.send_inner(&request).await?;

        deserialize(EncodedResponse(response))
    }

    pub async fn into_event_stream(mut self) -> Result<EventStream<R, W>, ClientError> {
        let responses = self
            .send_inner(&RequestMessage::ConvertToEventStream)
            .await?;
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

impl<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin> EventStream<R, W> {
    pub async fn next_event(&mut self) -> Result<Event, ClientError> {
        self.event_buf.clear();
        if self.reader.read_line(&mut self.event_buf).await? == 0 {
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
