use std::io;

use smol::io::AsyncWrite;

pub trait IntoMpdResponse {
    fn write<W: AsyncWrite + Unpin>(self, writer: &mut W) -> impl Future<Output = io::Result<()>>;
}
