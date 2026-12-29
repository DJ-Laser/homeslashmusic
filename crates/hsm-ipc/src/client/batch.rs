use std::marker::PhantomData;

use crate::{
    ProtocolError, Request, RequestMessage, ResponseMessage, SingleRequest,
    client::{ClientError, deserialize_part},
    requests::sealed::QualifiedRequest,
    sealed::{EncodedRequest, EncodedResponse, SealedRequest},
};

/// Typed identifier for a request type and positioning in a `BatchRequest` and `BatchResponse`.
#[derive(Debug)]
pub struct BatchToken<R: Request> {
    index: usize,
    _marker: PhantomData<fn() -> R>,
}

/// Helper to build batched requests with proper response types.
#[derive(Debug, Default, Clone)]
pub struct BatchRequestBuilder {
    requests: Vec<QualifiedRequest>,
}

impl BatchRequestBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            requests: Vec::with_capacity(capacity),
        }
    }

    pub fn push<R: SingleRequest>(&mut self, request: R) -> BatchToken<R> {
        self.requests.push(request.into());
        BatchToken {
            index: self.requests.len() - 1,
            _marker: PhantomData,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    pub fn len(&self) -> usize {
        self.requests.len()
    }

    /// Serialize as a `Sequential` batch (aborts on first error).
    pub fn sequential(self) -> BatchRequest {
        BatchRequest {
            mode: BatchMode::Sequential,
            requests: self.requests,
        }
    }

    /// Serialize as a `Parallel` batch (executes all concurrently).
    pub fn parallel(self) -> BatchRequest {
        BatchRequest {
            mode: BatchMode::Parallel,
            requests: self.requests,
        }
    }
}

#[derive(Debug, Clone)]
enum BatchMode {
    Sequential,
    Parallel,
}

impl BatchMode {
    fn message(&self, requests: Vec<QualifiedRequest>) -> RequestMessage {
        match self {
            BatchMode::Sequential => RequestMessage::Sequential(requests),
            BatchMode::Parallel => RequestMessage::Parallel(requests),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BatchRequest {
    mode: BatchMode,
    requests: Vec<QualifiedRequest>,
}

impl SealedRequest for BatchRequest {
    fn into_message(
        self,
    ) -> (
        EncodedRequest,
        impl FnOnce(EncodedResponse) -> Result<<Self as Request>::Response, ClientError>,
    )
    where
        Self: Request,
    {
        let request_len = self.requests.len();
        let mode = self.mode;

        (
            EncodedRequest(mode.message(self.requests)),
            move |EncodedResponse(responses)| {
                match mode {
                    BatchMode::Sequential => Self::validate_sequential(&responses, request_len)?,
                    BatchMode::Parallel => Self::validate_parallel(&responses, request_len)?,
                }

                let sequential_abort_error = if matches!(mode, BatchMode::Sequential) {
                    responses.last().and_then(|res| res.as_ref().err().cloned())
                } else {
                    None
                };

                Ok(BatchResponse {
                    responses: responses.into_iter().map(Some).collect(),
                    request_len,
                    sequential_abort_error,
                })
            },
        )
    }
}

impl Request for BatchRequest {
    type Response = BatchResponse;
}

impl BatchRequest {
    fn validate_sequential(
        responses: &ResponseMessage,
        request_len: usize,
    ) -> Result<(), ClientError> {
        if responses.len() > request_len {
            return Err(ClientError::BadFormat(format!(
                "Expected at most {request_len} responses, but got {}",
                responses.len(),
            )));
        }

        // Last item must be an error if the batch was aborted
        if responses.len() < request_len && !matches!(responses.last(), Some(Err(_))) {
            return Err(ClientError::BadFormat(format!(
                "Sequential batch truncated at {}/{} responses without an error",
                responses.len(),
                request_len
            )));
        }

        Ok(())
    }

    fn validate_parallel(
        responses: &ResponseMessage,
        request_len: usize,
    ) -> Result<(), ClientError> {
        if responses.len() != request_len {
            return Err(ClientError::BadFormat(format!(
                "Expected exactly {request_len} responses, but got {}",
                responses.len(),
            )));
        }

        Ok(())
    }
}

#[derive(Debug)]
pub struct BatchResponse {
    request_len: usize,
    responses: Vec<Option<Result<serde_bytes::ByteBuf, ProtocolError>>>,
    sequential_abort_error: Option<ProtocolError>,
}

impl BatchResponse {
    /// Iterates over the untaken responses and returns the first error.
    pub fn remaining_ok(self) -> Result<(), ClientError> {
        if let Some(error) = self.responses.into_iter().flatten().find_map(Result::err) {
            return Err(error.into());
        }

        Ok(())
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "batch token must be consumed to maintain invariants"
    )]
    pub fn take<R: SingleRequest>(
        &mut self,
        token: BatchToken<R>,
    ) -> Result<R::Response, ClientError> {
        if token.index >= self.request_len {
            return Err(ClientError::BatchToken(format!(
                "Token index {} out of bounds for response of length {}. Do not mix tokens from different batches.",
                token.index, self.request_len
            )));
        }

        if let Some(slot) = self.responses.get_mut(token.index) {
            let response = slot.take().ok_or_else(|| ClientError::BatchToken(format!(
                "Slot at token index {} already taken. Do not mix tokens from different batches.",
                token.index
            )))?;

            return deserialize_part::<R>(response);
        }

        // Responses list aborted before the token index
        // Parallel batches must have all expected responses, so self must be sequential
        let error = self
            .sequential_abort_error
            .as_ref()
            .expect("Sequential BatchResponse without all responses cannot be constructed with no abort error");

        Err(error.clone().into())
    }
}
