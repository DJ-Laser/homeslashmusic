use directories::ProjectDirs;
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

fn read_socket_path() -> PathBuf {
    let runtime_path = ProjectDirs::from("", "", "homeslashmusic")
        .and_then(|dirs| dirs.runtime_dir().map(PathBuf::from))
        .unwrap_or_else(|| {
            let uid = rustix::process::getuid();
            PathBuf::from(format!("/run/user/{}/homeslashmusic", uid.as_raw()))
        });

    if cfg!(debug_assertions) {
        runtime_path.join("homeslashmusic-debug.sock")
    } else {
        runtime_path.join("homeslashmusic.sock")
    }
}

pub fn socket_path() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(read_socket_path)
}
