mod idle;

use hsm_ipc::client::nonblocking::Client;
use smol::channel;

pub struct ClientSession<R, W> {
    connection: Client<R, W>,
    notify_rx: channel::Receiver<()>,
}

impl<R, W> ClientSession<R, W> {}
