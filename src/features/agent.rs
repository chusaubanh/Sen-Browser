use serde::Deserialize;
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

const MAX_REQUEST_BYTES: usize = 8192;
const IO_TIMEOUT: Duration = Duration::from_millis(800);
const ACTION_TIMEOUT: Duration = Duration::from_secs(3);

pub type Reply = Result<Value, String>;

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    ListTabs,
    FocusTab { id: u64 },
    OpenTab { url: String },
    ReadCurrentPage,
}

#[derive(Deserialize)]
struct Message {
    token: String,
    #[serde(flatten)]
    action: Action,
}

#[derive(Debug)]
pub struct Request {
    pub action: Action,
    pub reply: SyncSender<Reply>,
    permit: Arc<AtomicBool>,
    deadline: Instant,
}

pub struct Connection {
    pub workspace: String,
    pub token: String,
    pub port: u16,
    permit: Arc<AtomicBool>,
}

impl Connection {
    pub fn start(workspace: String, submit: impl Fn(Request) + Send + 'static) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let token = rand::random::<[u8; 32]>()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let worker_token = token.clone();
        let permit = Arc::new(AtomicBool::new(true));
        let worker_permit = Arc::clone(&permit);
        thread::Builder::new()
            .name("sen-agent".into())
            .spawn(move || {
                while worker_permit.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((mut socket, _)) => {
                            // Accepted sockets inherit non-blocking on Windows; timeouts need blocking mode.
                            if socket.set_nonblocking(false).is_err() {
                                continue;
                            }
                            let result =
                                handle(&mut socket, &worker_token, &worker_permit, &submit);
                            if socket.set_write_timeout(Some(IO_TIMEOUT)).is_ok() {
                                let _ = serde_json::to_writer(&mut socket, &result);
                                let _ = socket.write_all(b"\n");
                            }
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(50));
                        }
                        Err(_) => break,
                    }
                }
                worker_permit.store(false, Ordering::Release);
            })?;
        Ok(Self {
            workspace,
            token,
            port,
            permit,
        })
    }

    pub fn permits(&self, request: &Request, active_workspace: &str) -> bool {
        self.workspace == active_workspace
            && Arc::ptr_eq(&self.permit, &request.permit)
            && self.permit.load(Ordering::Acquire)
            && Instant::now() < request.deadline
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.permit.store(false, Ordering::Release);
    }
}

fn read_message(socket: &mut TcpStream) -> io::Result<Message> {
    let deadline = Instant::now() + IO_TIMEOUT;
    let mut input = Vec::new();
    let mut buffer = [0; 1024];
    while input.len() < MAX_REQUEST_BYTES {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        socket.set_read_timeout(Some(remaining))?;
        let count = socket.read(&mut buffer)?;
        if let Some(end) = buffer[..count].iter().position(|byte| *byte == b'\n') {
            input.extend_from_slice(&buffer[..end]);
            if input.len() <= MAX_REQUEST_BYTES {
                return serde_json::from_slice(&input).map_err(io::Error::other);
            }
            break;
        }
        if count == 0 {
            break;
        }
        input.extend_from_slice(&buffer[..count]);
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "Expected one JSON message within the size and time limits",
    ))
}

fn handle(
    socket: &mut TcpStream,
    token: &str,
    permit: &Arc<AtomicBool>,
    submit: &impl Fn(Request),
) -> Reply {
    let message = read_message(socket).map_err(|_| "Invalid agent request")?;
    let candidate = message.token.as_bytes();
    let token = token.as_bytes();
    let matches = candidate.len() == token.len()
        && candidate
            .iter()
            .zip(token)
            .fold(0, |diff, (a, b)| diff | (a ^ b))
            == 0;
    if !matches || !permit.load(Ordering::Acquire) {
        return Err("Agent access is disabled or the token is invalid".into());
    }
    let (reply, result) = mpsc::sync_channel(1);
    submit(Request {
        action: message.action,
        reply,
        permit: Arc::clone(permit),
        deadline: Instant::now() + ACTION_TIMEOUT,
    });
    result
        .recv_timeout(ACTION_TIMEOUT)
        .unwrap_or_else(|_| Err("Sen did not finish the action before it expired".into()))
}

pub fn shareable_url(raw: &str) -> Option<url::Url> {
    let mut url = url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    url.set_query(None);
    url.set_fragment(None);
    Some(url)
}

pub fn openable_url(raw: &str) -> Option<url::Url> {
    if raw.len() > 4096 {
        return None;
    }
    shareable_url(raw).filter(|url| url.scheme() == "https")?;
    url::Url::parse(raw).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    #[test]
    fn connection_checks_tokens_and_workspace_before_accepting_actions() {
        let (events, received) = mpsc::sync_channel(1);
        let connection = Connection::start("Work".into(), move |event| {
            events.send(event).unwrap();
        })
        .unwrap();
        let request = |token: &str| {
            let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, connection.port)).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            writeln!(
                stream,
                "{}",
                serde_json::json!({"token":token,"action":"list_tabs"})
            )
            .unwrap();
            BufReader::new(stream)
        };
        let mut line = String::new();
        request("invalid").read_line(&mut line).unwrap();
        assert!(serde_json::from_str::<Reply>(&line).unwrap().is_err());
        assert!(received.try_recv().is_err());
        let mut valid = request(&connection.token);
        let event = received.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(connection.permits(&event, "Work"));
        assert!(!connection.permits(&event, "Main"));
        event
            .reply
            .send(Ok(serde_json::json!(["test tab"])))
            .unwrap();
        line.clear();
        valid.read_line(&mut line).unwrap();
        assert_eq!(
            serde_json::from_str::<Reply>(&line).unwrap().unwrap(),
            serde_json::json!(["test tab"])
        );
        drop(connection);
        assert!(!event.permit.load(Ordering::Acquire));
    }

    #[test]
    fn agent_omits_url_secrets_and_rejects_privileged_navigation() {
        let shared = shareable_url("https://example.test/work?token=x#private").unwrap();
        assert_eq!(shared.as_str(), "https://example.test/work");
        assert!(openable_url("https://example.test/work?item=1").is_some());
        for invalid in [
            "file:///C:/secret",
            "sen://settings",
            "https://a:b@example.test",
            "http://example.test/",
        ] {
            assert!(openable_url(invalid).is_none());
        }
    }
}
