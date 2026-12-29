#[cfg(feature = "client")]
pub mod client;
mod events;
pub mod requests;
#[cfg(feature = "server")]
pub mod server;
pub mod socket;
mod types;
#[cfg(any(feature = "server", feature = "client"))]
mod wire;

use std::fmt::Debug;

use git_version::git_version;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::requests::sealed::QualifiedRequest;

pub use events::*;
pub use types::*;

pub fn version() -> Version {
    const fn parse_version_num(number_string: &str) -> u32 {
        match u32::from_str_radix(number_string, 10) {
            Ok(num) => num,
            Err(_) => panic!("Failed to parse version number"),
        }
    }

    const MAJOR: u32 = parse_version_num(env!("CARGO_PKG_VERSION_MAJOR"));
    const MINOR: u32 = parse_version_num(env!("CARGO_PKG_VERSION_MINOR"));
    const PATCH: u32 = parse_version_num(env!("CARGO_PKG_VERSION_PATCH"));
    const COMMIT: &str = git_version!(fallback = "unknown commit");

    Version {
        major: MAJOR,
        minor: MINOR,
        patch: PATCH,
        commit: COMMIT.into(),
    }
}

mod sealed {
    use std::fmt::Debug;

    #[cfg(feature = "client")]
    use serde::{Deserialize, Serialize};

    #[cfg(feature = "client")]
    use crate::{Request, RequestMessage, ResponseMessage, client::ClientError};

    #[cfg(feature = "client")]
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct EncodedRequest(pub(crate) RequestMessage);

    #[cfg(feature = "client")]
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct EncodedResponse(pub(crate) ResponseMessage);

    pub trait SealedRequest: Debug + Clone + Send + Sync {
        #[cfg(feature = "client")]
        #[doc(hidden)]
        fn into_message(
            self,
        ) -> (
            EncodedRequest,
            impl FnOnce(EncodedResponse) -> Result<Self::Response, ClientError>,
        )
        where
            Self: Request;
    }
}

/// Request to the hsm server.
pub trait Request: sealed::SealedRequest {
    type Response: Debug;
}

pub trait SingleRequest: Request<Response: Serialize + DeserializeOwned>
where
    Self: Into<QualifiedRequest>,
{
}

pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
pub const MAX_SEQUENTIAL_REQUEST_LEN: usize = 256;
pub const MAX_PARALLEL_REQUEST_LEN: usize = 16;

/// Serialized format for requests to the hsm server.
#[cfg(any(feature = "client", feature = "server"))]
#[derive(Debug, Clone, Serialize, Deserialize)]
enum RequestMessage {
    /// Run a single request.
    Single(QualifiedRequest),
    /// Run multiple requests in sequence, abort on the first failure.
    Sequential(Vec<QualifiedRequest>),
    /// Run multiple requests in parallel, wait for all to succeed or fail.
    Parallel(Vec<QualifiedRequest>),

    ConvertToEventStream,
}

/// Error from the hsm server.
#[derive(Debug, Error, Clone, Serialize, Deserialize)]
pub enum ProtocolError {
    /// The client sent a malformed request.
    #[error("Invalid request format: {0}")]
    BadFormat(String),

    /// The client sent a request that it is not permitted to send.
    #[error("Request not permitted: {0}")]
    RequestNotPermitted(String),

    /// The client sent a request with invalid arguments.
    #[error("Invalid request arguments: {0}")]
    Arguments(String),

    /// The client sent a request for an entity that was not found in the database.
    #[error("Entity not found: {0}")]
    NotFound(String),

    /// An unexpected error occured on the server.
    #[error("Server Error: {0}")]
    Server(String),
}

/// Serialized format for responses from the hsm server.
#[cfg(any(feature = "client", feature = "server"))]
type ResponseMessage = Vec<Result<serde_bytes::ByteBuf, ProtocolError>>;

macro_rules! define_requests {
(@doc $($doc:literal)* @def $name:ident ()) => {
    $(#[doc = $doc])*
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    pub struct $name;
};

(@doc $($doc:literal)* @def $name:ident ( $($field:ty),* )) => {
    $(#[doc = $doc])*
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    pub struct $name($(pub $field),*);
};

(@doc $($doc:literal)* @def $name:ident { $($t:tt)* } ) => {
    $(#[doc = $doc])*
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    pub struct $name{$($t)*}
};

(
    $($(#[doc = $doc:literal])* $name:ident $fields:tt -> $response:ty;)*
) => {
paste::paste! {
    pub(super) mod sealed {
        use super::*;

        /// Prefer using `Request.into()` or generics when writing requests.
        /// This type is only needed to distinguish between requests when sending them to the server.
        #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
        pub enum QualifiedRequest {
            $(
            $name($name),
            )*
        }
    }

    #[cfg(feature = "server")]
    pub(super) mod server {
        use super::*;

        pub async fn _handle_single(request: sealed::QualifiedRequest, handler: &(impl RequestHandler + ?Sized)) -> crate::server::ServerResponse {
        let reply_data = match request {
            $(
                sealed::QualifiedRequest::$name(request) => {
                    handler.[<handle_$name:snake>](request).await.map(|response| crate::server::serialize_part::<$name>(&response))
                }
            )*
            };

            crate::server::ServerResponse(reply_data)
        }

        pub trait RequestHandler {
            $(
            fn [<handle_$name:snake>](&self, request: $name) -> impl Future<Output = Result<$response, crate::ProtocolError>> + Send;
            )*

            fn handle_parallel(&self, requests: Vec<impl Future<Output = crate::server::ServerResponse> + Send>) -> impl Future<Output = Vec<crate::server::ServerResponse>> + Send;

            fn subscribe_events(&self) -> ::async_broadcast::Receiver<crate::Event>;
        }
    }

    $(
    define_requests!(@doc $($doc)* @def $name $fields);

    impl From<$name> for sealed::QualifiedRequest {
        fn from(value: $name) -> Self {
            sealed::QualifiedRequest::$name(value)
        }
    }

    impl crate::sealed::SealedRequest for $name {
        #[cfg(feature = "client")]
        fn into_message(
            self,
        ) -> (
            crate::sealed::EncodedRequest,
            impl FnOnce(crate::sealed::EncodedResponse) -> Result<<Self as crate::Request>::Response, crate::client::ClientError>,
        )
        where
            Self: crate::Request,
        {
            crate::client::into_single_message(self)
        }
    }

    impl crate::Request for $name {
        type Response = $response;
    }

    impl crate::SingleRequest for $name {

    }
    )*
}
};
}

pub(crate) use define_requests;
