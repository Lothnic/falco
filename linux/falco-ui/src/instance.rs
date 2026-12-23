//! One dashboard per login session; opening it again brings that window forward.
use crate::VERSION;
use futures::channel::mpsc::UnboundedSender;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

/// Where to open: a page name and, for settings, a section.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Route {
    pub page: String,
    pub section: String,
}

impl Route {
    pub fn from_args(args: &[String]) -> Self {
        let get = |key: &str| {
            args.windows(2)
                .find(|pair| pair[0] == key)
                .map(|pair| pair[1].clone())
                .unwrap_or_default()
        };
        Self {
            page: get("--page"),
            section: get("--section"),
        }
    }
}

pub struct Instance {
    _lock: File,
    listener: UnixListener,
    path: PathBuf,
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn directory() -> std::io::Result<PathBuf> {
    // The fallback is private to the kernel's actual uid, not an environment value.
    let uid = unsafe { libc::geteuid() };
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map_or_else(|| PathBuf::from(format!("/tmp/falco-{uid}")), PathBuf::from);
    let directory = base.join(format!("falco-dashboard-{VERSION}"));
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&directory)?;
    let found = fs::symlink_metadata(&directory)?;
    if !found.is_dir() || found.uid() != uid {
        return Err(std::io::Error::other("it belongs to another user"));
    }
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    Ok(directory)
}

/// Become the session's window, or hand *route* to the one already open (None).
pub fn claim(route: &Route) -> std::io::Result<Option<Instance>> {
    let directory = directory()?;
    let path = directory.join("window.sock");
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(directory.join("window.lock"))?;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        for _ in 0..100 {
            if let Ok(mut stream) = UnixStream::connect(&path) {
                writeln!(stream, "{}", serde_json::to_string(route)?)?;
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        eprintln!("The Falco window is still starting. Try again shortly.");
        return Ok(None);
    }
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    Ok(Some(Instance {
        _lock: lock,
        listener,
        path,
    }))
}

impl Instance {
    pub fn listen(&self, routes: UnboundedSender<Route>) -> std::io::Result<()> {
        let listener = self.listener.try_clone()?;
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut line = String::new();
                if BufReader::new(stream.take(4096))
                    .read_line(&mut line)
                    .is_ok()
                    && let Ok(route) = serde_json::from_str(&line)
                    && routes.unbounded_send(route).is_err()
                {
                    return;
                }
            }
        });
        Ok(())
    }
}
