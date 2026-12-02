//! Single instance through the session bus. The first process owns a
//! well-known name; later launches hand their paths over and exit.
//!
//! zbus runs the object server on its own executor thread. The UI thread only
//! drains a small request queue, so D-Bus latency never blocks a frame.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;

use zbus::blocking::Connection;
use zbus::fdo::{RequestNameFlags, RequestNameReply};

pub const BUS_NAME: &str = "org.cerium.Cerium";
const OBJECT_PATH: &str = "/org/cerium/Cerium";
const INTERFACE: &str = "org.cerium.Cerium";

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Files from a later launch; empty means "bring the window forward".
    Open(Vec<PathBuf>),
}

pub enum Claim {
    /// This process owns the name and must serve requests.
    Primary(Server),
    /// Another process owns the name and has been handed the paths.
    Forwarded,
    /// No session bus or the hand-off failed; run without single instance.
    Unavailable,
}

pub struct Server {
    connection: Connection,
    requests: Mutex<Receiver<Request>>,
}

impl Server {
    pub fn try_recv(&self) -> Option<Request> {
        self.requests.lock().ok()?.try_recv().ok()
    }

    /// The restart path spawns a successor before this process exits; free the
    /// name first so the successor does not hand its files back to a dying app.
    pub fn release_name(&self) {
        if let Err(error) = self.connection.release_name(BUS_NAME) {
            log::warn!("single instance: cannot release {BUS_NAME}: {error}");
        }
    }
}

struct Control {
    requests: Sender<Request>,
}

#[zbus::interface(name = "org.cerium.Cerium")]
impl Control {
    fn open(&self, files: Vec<String>) {
        let paths = files.into_iter().map(PathBuf::from).collect();
        let _ = self.requests.send(Request::Open(paths));
    }
}

pub fn claim(paths: &[PathBuf]) -> Claim {
    let connection = match Connection::session() {
        Ok(connection) => connection,
        Err(error) => {
            log::warn!("single instance: session bus unavailable: {error}");
            return Claim::Unavailable;
        }
    };
    let (sender, receiver) = mpsc::channel();
    if let Err(error) = connection
        .object_server()
        .at(OBJECT_PATH, Control { requests: sender })
    {
        log::warn!("single instance: cannot export the interface: {error}");
        return Claim::Unavailable;
    }
    match connection.request_name_with_flags(BUS_NAME, RequestNameFlags::DoNotQueue.into()) {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {}
        // With DoNotQueue an existing owner comes back as NameTaken rather
        // than a reply value.
        Err(zbus::Error::NameTaken) => return forward(&connection, paths),
        Ok(reply) => {
            log::debug!("single instance: {BUS_NAME} is taken ({reply})");
            return forward(&connection, paths);
        }
        Err(error) => {
            log::warn!("single instance: cannot take {BUS_NAME}: {error}");
            return Claim::Unavailable;
        }
    }
    log::info!("single instance: serving {BUS_NAME}");
    Claim::Primary(Server {
        connection,
        requests: Mutex::new(receiver),
    })
}

fn forward(connection: &Connection, paths: &[PathBuf]) -> Claim {
    let files: Vec<String> = paths
        .iter()
        .map(|path| {
            std::path::absolute(path)
                .unwrap_or_else(|_| path.clone())
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    if let Err(error) = connection.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(INTERFACE),
        "Open",
        &(files,),
    ) {
        log::warn!("single instance: hand-off failed: {error}");
        return Claim::Unavailable;
    }
    log::info!("single instance: forwarded {} file(s)", paths.len());
    Claim::Forwarded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_requests_reach_the_queue() {
        let (sender, receiver) = mpsc::channel();
        let control = Control { requests: sender };
        control.open(vec!["/tmp/a.mkv".to_string()]);
        assert_eq!(
            receiver.try_recv(),
            Ok(Request::Open(vec![PathBuf::from("/tmp/a.mkv")]))
        );
    }
}
