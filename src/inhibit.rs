//! Keeps the screensaver away while something plays. The D-Bus work runs on
//! its own thread so a missing or slow service never stalls a frame.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use zbus::blocking::Connection;
use zbus::zvariant::OwnedFd;

pub struct Inhibitor {
    sender: Sender<bool>,
    active: bool,
}

impl Inhibitor {
    pub fn start() -> Self {
        let (sender, receiver) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("cerium-inhibit".into())
            .spawn(move || worker(receiver));
        if let Err(error) = spawned {
            log::warn!("screensaver inhibitor thread failed: {error}");
        }
        Self {
            sender,
            active: false,
        }
    }

    /// Called every frame; only transitions reach the worker.
    pub fn set(&mut self, active: bool) {
        if self.active == active {
            return;
        }
        self.active = active;
        let _ = self.sender.send(active);
    }
}

fn worker(receiver: Receiver<bool>) {
    let mut held: Option<Held> = None;
    while let Ok(active) = receiver.recv() {
        if active {
            if held.is_none() {
                held = acquire();
            }
        } else {
            held = None;
        }
    }
}

enum Held {
    ScreenSaver { connection: Connection, cookie: u32 },
    Logind { _fd: OwnedFd },
}

fn acquire() -> Option<Held> {
    if let Some(held) = screen_saver() {
        return Some(held);
    }
    logind()
}

fn screen_saver() -> Option<Held> {
    let connection = Connection::session().ok()?;
    let reply = connection
        .call_method(
            Some("org.freedesktop.ScreenSaver"),
            "/org/freedesktop/ScreenSaver",
            Some("org.freedesktop.ScreenSaver"),
            "Inhibit",
            &("Cerium", "Playing video"),
        )
        .ok()?;
    let cookie: u32 = reply.body().deserialize().ok()?;
    log::debug!("screensaver inhibited (cookie {cookie})");
    Some(Held::ScreenSaver { connection, cookie })
}

fn logind() -> Option<Held> {
    let connection = Connection::system().ok()?;
    let reply = connection
        .call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Inhibit",
            &("idle", "Cerium", "Playing video", "block"),
        )
        .ok()?;
    let fd: OwnedFd = reply.body().deserialize().ok()?;
    log::debug!("screensaver inhibited through logind");
    Some(Held::Logind { _fd: fd })
}

impl Drop for Held {
    fn drop(&mut self) {
        let Held::ScreenSaver { connection, cookie } = self else {
            return;
        };
        if let Err(error) = connection.call_method(
            Some("org.freedesktop.ScreenSaver"),
            "/org/freedesktop/ScreenSaver",
            Some("org.freedesktop.ScreenSaver"),
            "UnInhibit",
            &(*cookie,),
        ) {
            log::debug!("screensaver release failed: {error}");
        } else {
            log::debug!("screensaver released");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_transitions_reach_the_worker() {
        let (sender, receiver) = mpsc::channel();
        let mut inhibitor = Inhibitor {
            sender,
            active: false,
        };
        inhibitor.set(false);
        inhibitor.set(true);
        inhibitor.set(true);
        inhibitor.set(false);

        assert_eq!(receiver.try_recv(), Ok(true));
        assert_eq!(receiver.try_recv(), Ok(false));
        assert!(receiver.try_recv().is_err());
    }
}
