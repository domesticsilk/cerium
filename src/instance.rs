//! Single instance through the session bus on Linux. The first process owns a
//! well-known name; later launches hand their paths over and exit.
//!
//! zbus runs the object server on its own executor thread. The UI thread only
//! drains a small request queue, so D-Bus latency never blocks a frame.
//!
//! Windows has no session bus, so there the first process listens on a
//! loopback socket and records its port plus a random token under
//! `%LOCALAPPDATA%\cerium`; later launches present the token, hand their
//! paths over and exit. The token keeps other local processes from
//! injecting file opens.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

#[cfg(unix)]
use std::sync::mpsc::Sender;
#[cfg(any(unix, windows))]
use std::sync::mpsc::{self};
#[cfg(unix)]
use zbus::blocking::Connection;
#[cfg(unix)]
use zbus::fdo::{RequestNameFlags, RequestNameReply};

pub const BUS_NAME: &str = "org.cerium.Cerium";
#[cfg(unix)]
const OBJECT_PATH: &str = "/org/cerium/Cerium";
#[cfg(unix)]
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

/// Called after a request is queued, so an idle UI wakes to drain it.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[cfg(any(unix, windows))]
type WakeSlot = Arc<Mutex<Option<Wake>>>;

pub struct Server {
    #[cfg(unix)]
    connection: Connection,
    requests: Mutex<Receiver<Request>>,
    #[cfg(any(unix, windows))]
    wake: WakeSlot,
    #[cfg(windows)]
    instance_file: PathBuf,
    #[cfg(windows)]
    token: String,
}

impl Server {
    pub fn try_recv(&self) -> Option<Request> {
        self.requests.lock().ok()?.try_recv().ok()
    }

    /// Attach (or replace) the UI wakeup callback after startup, when the
    /// egui context exists.
    pub fn set_wake(&self, callback: Wake) {
        #[cfg(any(unix, windows))]
        {
            *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(callback);
        }
        #[cfg(not(any(unix, windows)))]
        let _ = callback;
    }

    /// The restart path spawns a successor before this process exits; free the
    /// name first so the successor does not hand its files back to a dying app.
    pub fn release_name(&self) {
        #[cfg(unix)]
        if let Err(error) = self.connection.release_name(BUS_NAME) {
            log::warn!("single instance: cannot release {BUS_NAME}: {error}");
        }
        #[cfg(windows)]
        {
            // Only remove our own record; a successor may already own it.
            let ours = std::fs::read_to_string(&self.instance_file)
                .is_ok_and(|text| text.split_whitespace().nth(1) == Some(self.token.as_str()));
            if ours {
                let _ = std::fs::remove_file(&self.instance_file);
            }
        }
    }
}

#[cfg(unix)]
struct Control {
    requests: Sender<Request>,
    wake: WakeSlot,
}

#[cfg(unix)]
impl Control {
    fn deliver(&self, paths: Vec<PathBuf>) {
        if self.requests.send(Request::Open(paths)).is_ok() {
            let callback = self.wake.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(callback) = callback {
                callback();
            }
        }
    }
}

#[cfg(unix)]
#[zbus::interface(name = "org.cerium.Cerium")]
impl Control {
    fn open(&self, files: Vec<String>) {
        self.deliver(files.into_iter().map(PathBuf::from).collect());
    }

    /// Byte-exact paths (`aay`): non-UTF-8 Unix filenames survive the
    /// hand-off instead of being lossy-mangled into U+FFFD.
    fn open_bytes(&self, files: Vec<Vec<u8>>) {
        use std::os::unix::ffi::OsStringExt;
        self.deliver(
            files
                .into_iter()
                .map(|bytes| PathBuf::from(std::ffi::OsString::from_vec(bytes)))
                .collect(),
        );
    }
}

pub fn claim(paths: &[PathBuf]) -> Claim {
    claim_with_wake(paths, None)
}

pub fn claim_with_wake(paths: &[PathBuf], wake: Option<Wake>) -> Claim {
    #[cfg(unix)]
    {
        claim_unix(paths, wake)
    }
    #[cfg(windows)]
    {
        claim_windows(paths, wake)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (paths, wake);
        Claim::Unavailable
    }
}

#[cfg(unix)]
fn claim_unix(paths: &[PathBuf], wake: Option<Wake>) -> Claim {
    let connection = match Connection::session() {
        Ok(connection) => connection,
        Err(error) => {
            log::warn!("single instance: session bus unavailable: {error}");
            return Claim::Unavailable;
        }
    };
    let (sender, receiver) = mpsc::channel();
    let wake: WakeSlot = Arc::new(Mutex::new(wake));
    if let Err(error) = connection.object_server().at(
        OBJECT_PATH,
        Control {
            requests: sender,
            wake: Arc::clone(&wake),
        },
    ) {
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
        wake,
    })
}

#[cfg(unix)]
fn forward(connection: &Connection, paths: &[PathBuf]) -> Claim {
    use std::os::unix::ffi::OsStrExt;
    let files: Vec<Vec<u8>> = paths
        .iter()
        .map(|path| {
            std::path::absolute(path)
                .unwrap_or_else(|_| path.clone())
                .as_os_str()
                .as_bytes()
                .to_vec()
        })
        .collect();
    // A hung primary must not stall this launch for the D-Bus default
    // timeout (~25 s): run the call aside and give up after a few seconds,
    // falling back to a second window.
    let (sender, receiver) = mpsc::channel();
    let connection = connection.clone();
    let spawned = std::thread::Builder::new()
        .name("cerium-instance-forward".into())
        .spawn(move || {
            let result = connection.call_method(
                Some(BUS_NAME),
                OBJECT_PATH,
                Some(INTERFACE),
                "OpenBytes",
                &(files,),
            );
            let _ = sender.send(result.map(|_| ()).map_err(|error| error.to_string()));
        });
    if let Err(error) = spawned {
        log::warn!("single instance: hand-off thread failed: {error}");
        return Claim::Unavailable;
    }
    match receiver.recv_timeout(std::time::Duration::from_secs(3)) {
        Ok(Ok(())) => {
            log::info!("single instance: forwarded {} file(s)", paths.len());
            Claim::Forwarded
        }
        Ok(Err(error)) => {
            log::warn!("single instance: hand-off failed: {error}");
            Claim::Unavailable
        }
        Err(_) => {
            log::warn!("single instance: running window did not answer; opening a new one");
            Claim::Unavailable
        }
    }
}

// ---- Windows loopback hand-off -------------------------------------------

/// Wire format: `CERIUM1\n<token>\n`, then a u32 path count and, per path,
/// a u32 count of UTF-16 code units followed by the units little-endian.
/// Length-prefixed wide units carry any Windows path unchanged.
#[cfg(any(windows, test))]
fn encode_hand_off(token: &str, paths: &[Vec<u16>]) -> Vec<u8> {
    let mut out = format!("CERIUM1\n{token}\n").into_bytes();
    out.extend_from_slice(&(paths.len() as u32).to_le_bytes());
    for path in paths {
        out.extend_from_slice(&(path.len() as u32).to_le_bytes());
        for unit in path {
            out.extend_from_slice(&unit.to_le_bytes());
        }
    }
    out
}

#[cfg(any(windows, test))]
fn decode_hand_off(data: &[u8], expected_token: &str) -> Option<Vec<Vec<u16>>> {
    let header = format!("CERIUM1\n{expected_token}\n");
    let rest = data.strip_prefix(header.as_bytes())?;
    let (count, mut rest) = rest.split_at_checked(4)?;
    let count = u32::from_le_bytes(count.try_into().ok()?) as usize;
    if count > 4096 {
        return None;
    }
    let mut paths = Vec::with_capacity(count);
    for _ in 0..count {
        let (len, tail) = rest.split_at_checked(4)?;
        let len = u32::from_le_bytes(len.try_into().ok()?) as usize;
        if len > 32768 {
            return None;
        }
        let (units, tail) = tail.split_at_checked(len * 2)?;
        paths.push(
            units
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect(),
        );
        rest = tail;
    }
    Some(paths)
}

#[cfg(windows)]
fn instance_file() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let dir = PathBuf::from(local).join("cerium");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("instance.txt"))
}

#[cfg(windows)]
fn claim_windows(paths: &[PathBuf], wake: Option<Wake>) -> Claim {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::os::windows::ffi::OsStrExt;

    let Some(file) = instance_file() else {
        return Claim::Unavailable;
    };
    // Two attempts: forward to a live primary, or clear a stale record
    // left by a crashed one and claim the role ourselves.
    for _ in 0..2 {
        if let Ok(text) = std::fs::read_to_string(&file) {
            let mut fields = text.split_whitespace();
            let record = fields
                .next()
                .and_then(|port| port.parse::<u16>().ok())
                .zip(fields.next().map(str::to_string));
            if let Some((port, token)) = record {
                let wide: Vec<Vec<u16>> = paths
                    .iter()
                    .map(|path| {
                        std::path::absolute(path)
                            .unwrap_or_else(|_| path.clone())
                            .as_os_str()
                            .encode_wide()
                            .collect()
                    })
                    .collect();
                let forwarded = TcpStream::connect_timeout(
                    &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
                    std::time::Duration::from_millis(500),
                )
                .and_then(|mut stream| {
                    stream.set_read_timeout(Some(std::time::Duration::from_secs(3)))?;
                    stream.write_all(&encode_hand_off(&token, &wide))?;
                    let mut ack = [0u8; 1];
                    stream.read_exact(&mut ack)?;
                    Ok(ack[0] == b'K')
                })
                .unwrap_or(false);
                if forwarded {
                    log::info!("single instance: forwarded {} file(s)", paths.len());
                    return Claim::Forwarded;
                }
            }
            let _ = std::fs::remove_file(&file);
            continue;
        }
        let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else {
            return Claim::Unavailable;
        };
        let Ok(address) = listener.local_addr() else {
            return Claim::Unavailable;
        };
        let token = format!(
            "{:016x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos() as u64)
                .unwrap_or(0)
                ^ (u64::from(std::process::id()) << 32)
        );
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
            .and_then(|mut handle| writeln!(handle, "{} {token}", address.port()));
        if written.is_err() {
            // Another launch claimed first; loop round and forward to it.
            continue;
        }
        let (sender, receiver) = mpsc::channel();
        let wake: WakeSlot = Arc::new(Mutex::new(wake));
        let server_wake = Arc::clone(&wake);
        let server_token = token.clone();
        let spawned = std::thread::Builder::new()
            .name("cerium-instance".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { continue };
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
                    let mut data = Vec::new();
                    if std::io::Read::by_ref(&mut stream)
                        .take(4 * 1024 * 1024)
                        .read_to_end(&mut data)
                        .is_err()
                    {
                        continue;
                    }
                    let Some(wide_paths) = decode_hand_off(&data, &server_token) else {
                        continue;
                    };
                    use std::os::windows::ffi::OsStringExt;
                    let paths: Vec<PathBuf> = wide_paths
                        .iter()
                        .map(|units| PathBuf::from(std::ffi::OsString::from_wide(units)))
                        .collect();
                    if sender.send(Request::Open(paths)).is_ok() {
                        let callback = server_wake
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        if let Some(callback) = callback {
                            callback();
                        }
                    }
                    let _ = stream.write_all(b"K");
                }
            });
        if let Err(error) = spawned {
            log::warn!("single instance: listener thread failed: {error}");
            let _ = std::fs::remove_file(&file);
            return Claim::Unavailable;
        }
        log::info!("single instance: serving loopback hand-off");
        return Claim::Primary(Server {
            requests: Mutex::new(receiver),
            wake,
            instance_file: file,
            token,
        });
    }
    Claim::Unavailable
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn open_requests_reach_the_queue() {
        let (sender, receiver) = mpsc::channel();
        let control = Control {
            requests: sender,
            wake: Arc::new(Mutex::new(None)),
        };
        control.open(vec!["/tmp/a.mkv".to_string()]);
        assert_eq!(
            receiver.try_recv(),
            Ok(Request::Open(vec![PathBuf::from("/tmp/a.mkv")]))
        );
        // Non-UTF-8 bytes round-trip unchanged.
        control.open_bytes(vec![b"/tmp/bad-\xff.mkv".to_vec()]);
        match receiver.try_recv() {
            Ok(Request::Open(paths)) => {
                use std::os::unix::ffi::OsStrExt;
                assert_eq!(paths[0].as_os_str().as_bytes(), b"/tmp/bad-\xff.mkv");
            }
            other => panic!("expected an open request, got {other:?}"),
        }
    }
    #[test]
    fn windows_hand_off_round_trips_wide_paths() {
        let paths = vec![
            "C:\\media\\a.mkv".encode_utf16().collect::<Vec<_>>(),
            "D:\\فیلم\\b.mkv".encode_utf16().collect::<Vec<_>>(),
        ];
        let data = encode_hand_off("tok123", &paths);
        assert_eq!(decode_hand_off(&data, "tok123"), Some(paths));
        assert_eq!(decode_hand_off(&data, "wrong"), None);
        assert_eq!(decode_hand_off(&data[..data.len() - 3], "tok123"), None);
    }
}
