//! Keeps the screensaver away while something plays. On Linux the D-Bus work
//! runs on its own thread so a missing or slow service never stalls a frame.

#[cfg(unix)]
mod unix {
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
        let mut wanted = false;
        loop {
            // While playing but unheld (the ScreenSaver service was not up
            // yet, or D-Bus hiccuped), retry on a slow timer instead of
            // giving up until the next play/pause transition.
            let received = if wanted && held.is_none() {
                receiver.recv_timeout(std::time::Duration::from_secs(5))
            } else {
                receiver
                    .recv()
                    .map_err(|_| mpsc::RecvTimeoutError::Disconnected)
            };
            match received {
                Ok(active) => {
                    // Coalesce a burst of toggles: only the latest state
                    // is worth a D-Bus round trip.
                    wanted = active;
                    while let Ok(next) = receiver.try_recv() {
                        wanted = next;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if wanted {
                if held.is_none() {
                    held = acquire();
                    if held.is_none() {
                        log::debug!("screensaver inhibit failed; will retry");
                    }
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
}

#[cfg(unix)]
pub use unix::Inhibitor;

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
    };

    pub struct Inhibitor {
        active: bool,
    }

    impl Inhibitor {
        pub fn start() -> Self {
            Self { active: false }
        }

        /// Called every frame; only transitions call the system.
        pub fn set(&mut self, active: bool) {
            if self.active == active {
                return;
            }
            self.active = active;
            let flags = if active {
                ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
            } else {
                ES_CONTINUOUS
            };
            // SAFETY: SetThreadExecutionState takes flags only and changes the
            // calling thread's power request.
            unsafe {
                SetThreadExecutionState(flags);
            }
        }
    }
}

#[cfg(windows)]
pub use windows::Inhibitor;
