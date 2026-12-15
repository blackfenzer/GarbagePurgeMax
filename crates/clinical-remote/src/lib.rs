//! The running Clinical app's local remote, used by the `clinical-mcp` server so an AI can
//! show things in the app and act through it.
//!
//! The app listens on a loopback TCP port and writes a ticket (`remote.json`: port, a
//! random token and its process id) into its data folder, readable only by the user. A
//! client sends one JSON request per line with that token and reads one JSON reply per
//! line. Nothing listens beyond 127.0.0.1, and a request without the token is refused.

use std::fs;
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Overrides the app data folder, as the app itself honours it.
pub const DATA_DIR_OVERRIDE: &str = "STORAGE_CLINIC_DATA_DIR";
const TICKET_FILE: &str = "remote.json";
/// How long a connection waits for the app to answer one request.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(20);
/// The longest request line read; anything longer closes the connection.
const MAX_REQUEST: u64 = 1 << 20;
/// A connection idle this long is closed once it has shown the token.
const IDLE_TIMEOUT: Duration = Duration::from_secs(120);
/// A new connection must send a request with the token within this time.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// How many clients may be connected at once.
const MAX_CLIENTS: usize = 8;

/// A tab of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    Space,
    CleanUp,
    History,
}

/// A Clean up finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finding {
    ExactDuplicates,
    SimilarImages,
    CleanupCandidates,
    EmptyFolders,
}

/// One item to queue. Exact duplicates name the copy that stays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueItem {
    pub path: PathBuf,
    #[serde(default)]
    pub keeper: Option<PathBuf>,
}

/// What the app is asked to do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// The open tab, scan, activity and queue.
    Status,
    ShowTab {
        tab: Tab,
    },
    /// Opens the Space tab at `path`: its folder in the map, the file selected and ringed,
    /// with `note` beside it.
    ShowPath {
        path: PathBuf,
        #[serde(default)]
        note: Option<String>,
    },
    ShowFinding {
        finding: Finding,
    },
    /// Types `query` into `tab`'s search.
    Search {
        tab: Tab,
        query: String,
    },
    StartScan {
        path: PathBuf,
    },
    /// The duplicate and look-alike check on the open scan.
    RunImageCheck,
    /// Checks and queues items, each shown with `reason` as Claude's suggestion.
    QueueItems {
        items: Vec<QueueItem>,
        reason: String,
    },
    /// Moves the queue to the Trash. `approval` is the user's own words agreeing to it.
    MoveQueuedToTrash {
        approval: String,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Request {
    pub token: String,
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl Reply {
    pub fn ok(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: message.into(),
            data: None,
        }
    }

    pub fn refused(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(mut self, data: serde_json::Value) -> Self {
        self.data = Some(data);
        self
    }
}

/// Where a running app can be reached.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

/// The app's data folder, as the app chooses it.
pub fn data_dir() -> io::Result<PathBuf> {
    if let Some(data) = std::env::var_os(DATA_DIR_OVERRIDE).filter(|data| !data.is_empty()) {
        return Ok(PathBuf::from(data));
    }
    // The app's former name, kept so existing data stays put; see the desktop app's storage.
    dirs::data_local_dir()
        .map(|dir| dir.join("Storage Clinic"))
        .ok_or_else(|| io::Error::other("could not find the app data directory"))
}

/// A command from a client, with the channel its reply goes back on.
pub struct Incoming {
    pub command: Command,
    pub reply: mpsc::Sender<Reply>,
}

/// A listening remote. Dropping it stops listening, closes nothing already answered, and
/// removes the ticket so clients see the app as unreachable.
pub struct Remote {
    /// Commands from clients; the app answers each on its `reply` sender.
    pub incoming: mpsc::Receiver<Incoming>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ticket: PathBuf,
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = fs::remove_file(&self.ticket);
    }
}

/// How often the listener checks whether it should stop.
const STOP_POLL: Duration = Duration::from_millis(100);

/// Starts listening and writes the ticket into `data_dir`.
pub fn serve(data_dir: &Path) -> io::Result<Remote> {
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
    // Non-blocking accepts let the listener notice `stop` without a connection arriving.
    listener.set_nonblocking(true)?;
    let ticket = Ticket {
        port: listener.local_addr()?.port(),
        token: new_token()?,
        pid: std::process::id(),
    };
    write_ticket(data_dir, &ticket)?;
    let (send, receive) = mpsc::channel();
    let token = ticket.token;
    let clients = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stopping = std::sync::Arc::clone(&stop);
    std::thread::Builder::new()
        .name("clinical-remote".into())
        .spawn(move || {
            use std::sync::atomic::Ordering;
            while !stopping.load(Ordering::SeqCst) {
                let stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(STOP_POLL);
                        continue;
                    }
                    Err(_) => continue,
                };
                if stream.set_nonblocking(false).is_err() {
                    continue;
                }
                if clients.fetch_add(1, Ordering::SeqCst) >= MAX_CLIENTS {
                    clients.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let send = send.clone();
                let token = token.clone();
                let connected = std::sync::Arc::clone(&clients);
                let spawned = std::thread::Builder::new()
                    .name("clinical-remote-client".into())
                    .spawn(move || {
                        serve_client(stream, &token, &send);
                        connected.fetch_sub(1, Ordering::SeqCst);
                    });
                if spawned.is_err() {
                    clients.fetch_sub(1, Ordering::SeqCst);
                }
            }
        })?;
    Ok(Remote {
        incoming: receive,
        stop,
        ticket: data_dir.join(TICKET_FILE),
    })
}

fn serve_client(stream: TcpStream, token: &str, send: &mpsc::Sender<Incoming>) {
    // Until the token is shown, the connection gets only a short wait, so a client that
    // never authenticates cannot hold one of the few slots for long.
    if stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT)).is_err() {
        return;
    }
    let mut authenticated = false;
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    loop {
        // Reads at most `MAX_REQUEST` bytes, so an oversized line cannot grow memory
        // before the token is checked.
        let mut line = String::new();
        match (&mut reader).take(MAX_REQUEST).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) if !line.ends_with('\n') => return,
            Ok(_) => {}
        }
        // A bad request or token ends the connection after one refusal.
        let (reply, close) = match serde_json::from_str::<Request>(&line) {
            Err(error) => (Reply::refused(format!("Unreadable request: {error}")), true),
            Ok(request) if !same_token(&request.token, token) => (
                Reply::refused("Wrong token: read the current remote.json"),
                true,
            ),
            Ok(request) => {
                if !authenticated {
                    authenticated = true;
                    if writer.set_read_timeout(Some(IDLE_TIMEOUT)).is_err() {
                        return;
                    }
                }
                let (reply, answer) = mpsc::channel();
                if send
                    .send(Incoming {
                        command: request.command,
                        reply,
                    })
                    .is_err()
                {
                    return;
                }
                let reply = answer
                    .recv_timeout(REPLY_TIMEOUT)
                    .unwrap_or_else(|_| Reply::refused("The app did not answer in time"));
                (reply, false)
            }
        };
        let Ok(mut text) = serde_json::to_string(&reply) else {
            return;
        };
        text.push('\n');
        if writer.write_all(text.as_bytes()).is_err() || close {
            return;
        }
    }
}

/// Compares tokens in time independent of where they differ.
fn same_token(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

fn new_token() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Writes the ticket atomically, readable only by its owner on Unix.
fn write_ticket(data_dir: &Path, ticket: &Ticket) -> io::Result<()> {
    fs::create_dir_all(data_dir)?;
    let temporary = data_dir.join(format!("{TICKET_FILE}.{}.tmp", ticket.pid));
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        file.write_all(serde_json::to_string(ticket)?.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&temporary, data_dir.join(TICKET_FILE))
}

/// Reads the ticket a running app left in `data_dir`.
pub fn read_ticket(data_dir: &Path) -> io::Result<Ticket> {
    let text = fs::read_to_string(data_dir.join(TICKET_FILE)).map_err(|error| {
        io::Error::new(
            error.kind(),
            "Clinical is not reachable. Open the app and turn on Settings > Claude (MCP) > Let Claude connect.",
        )
    })?;
    serde_json::from_str(&text).map_err(io::Error::other)
}

/// Sends one command to the running app and waits for its reply.
pub fn send(data_dir: &Path, command: Command) -> io::Result<Reply> {
    let ticket = read_ticket(data_dir)?;
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, ticket.port)).map_err(|error| {
        io::Error::new(
            error.kind(),
            "Clinical is not reachable. Open the app and turn on Settings > Claude (MCP) > Let Claude connect.",
        )
    })?;
    stream.set_read_timeout(Some(REPLY_TIMEOUT + Duration::from_secs(5)))?;
    let mut writer = stream.try_clone()?;
    let mut line = serde_json::to_string(&Request {
        token: ticket.token,
        command,
    })?;
    line.push('\n');
    writer.write_all(line.as_bytes())?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    serde_json::from_str(&answer).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_reaches_the_app_only_with_the_ticket() -> io::Result<()> {
        let data = tempfile::tempdir()?;
        let remote = serve(data.path())?;
        let stop = std::sync::Arc::clone(&remote.stop);
        let ticket_file = remote.ticket.clone();
        std::thread::spawn(move || {
            for request in remote.incoming.iter() {
                let answer = match request.command {
                    Command::Status => {
                        Reply::ok("ready").with_data(serde_json::json!({"tab": "space"}))
                    }
                    other => Reply::refused(format!("unexpected {other:?}")),
                };
                let _ = request.reply.send(answer);
            }
        });
        let reply = send(data.path(), Command::Status)?;
        assert!(reply.ok, "{reply:?}");
        assert_eq!(reply.data, Some(serde_json::json!({"tab": "space"})));

        // A wrong token is refused before the app sees the command.
        let mut ticket = read_ticket(data.path())?;
        ticket.token = "0".repeat(ticket.token.len());
        write_ticket(data.path(), &ticket)?;
        let refused = send(data.path(), Command::Status)?;
        assert!(!refused.ok);
        assert!(refused.message.contains("Wrong token"));

        // Stopping removes the ticket, so clients find the app unreachable.
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        std::fs::remove_file(&ticket_file)?;
        assert!(send(data.path(), Command::Status).is_err());
        Ok(())
    }

    #[test]
    fn dropping_the_remote_removes_its_ticket() -> io::Result<()> {
        let data = tempfile::tempdir()?;
        let remote = serve(data.path())?;
        assert!(read_ticket(data.path()).is_ok());
        drop(remote);
        assert!(read_ticket(data.path()).is_err());
        Ok(())
    }

    #[test]
    fn commands_read_as_plain_json() {
        let command: Command = serde_json::from_str(
            r#"{"type":"queue_items","items":[{"path":"/a"}],"reason":"old installer"}"#,
        )
        .expect("parses");
        assert_eq!(
            command,
            Command::QueueItems {
                items: vec![QueueItem {
                    path: "/a".into(),
                    keeper: None
                }],
                reason: "old installer".into()
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_ticket_is_private_to_its_owner() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        let data = tempfile::tempdir()?;
        let _remote = serve(data.path())?;
        let mode = fs::metadata(data.path().join(TICKET_FILE))?
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
        Ok(())
    }
}
