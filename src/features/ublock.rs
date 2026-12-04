use serde::Serialize;
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
        Arc, OnceLock,
    },
    time::Instant,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Request<'a> {
    url: &'a str,
    #[serde(rename = "originURL")]
    origin_url: &'a str,
    #[serde(rename = "type")]
    request_type: &'a str,
}

struct Work {
    json: String,
    reply: Box<dyn FnOnce(bool) + Send>,
}

struct Worker {
    requests: SyncSender<Work>,
    ready: Arc<AtomicBool>,
}

static WORKER: OnceLock<Option<Worker>> = OnceLock::new();

fn runtime_directory() -> Option<PathBuf> {
    let above_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|parent| parent.join("runtime/ubo")));
    let workspace =
        cfg!(debug_assertions).then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime/ubo"));
    above_exe.into_iter().chain(workspace).find(|dir| {
        ["node.exe", "worker.mjs", "easylist.txt", "easyprivacy.txt"]
            .iter()
            .all(|name| dir.join(name).is_file())
    })
}

fn launch(directory: &Path) -> Option<Worker> {
    let mut child = Command::new(directory.join("node.exe"))
        .current_dir(directory)
        .args(["worker.mjs", "easylist.txt", "easyprivacy.txt"])
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let mut input = child.stdin.take()?;
    let mut output = BufReader::new(child.stdout.take()?);
    let (requests, receiver) = mpsc::sync_channel::<Work>(64);
    let ready = Arc::new(AtomicBool::new(false));
    let worker_ready = Arc::clone(&ready);
    std::thread::Builder::new()
        .name("sen-ubo-core".into())
        .spawn(move || {
            let mut line = String::new();
            if output.read_line(&mut line).is_ok() && line.trim() == "ready" {
                worker_ready.store(true, Ordering::Release);
                while let Ok(work) = receiver.recv() {
                    line.clear();
                    if writeln!(input, "{}", work.json).is_err()
                        || output.read_line(&mut line).is_err()
                    {
                        break;
                    }
                    match line.trim() {
                        "block" => (work.reply)(true),
                        "allow" => (work.reply)(false),
                        _ => break,
                    }
                }
            }
            worker_ready.store(false, Ordering::Release);
            let _ = child.kill();
            let _ = child.wait();
        })
        .ok()?;
    Some(Worker { requests, ready })
}

pub fn start() {
    WORKER.get_or_init(|| runtime_directory().and_then(|dir| launch(&dir)));
}

/// Queue a verdict request; `reply` runs on the worker thread. `false` means not queued
/// (worker missing, not ready or busy) and `reply` is dropped uncalled.
pub fn match_navigation_async(
    url: &str,
    origin_url: &str,
    main_frame: bool,
    reply: Box<dyn FnOnce(bool) + Send>,
) -> bool {
    let Some(Some(worker)) = WORKER.get() else {
        return false;
    };
    if !worker.ready.load(Ordering::Acquire) {
        return false;
    }
    let request_type = if main_frame { "main_frame" } else { "sub_frame" };
    let Ok(json) = serde_json::to_string(&Request { url, origin_url, request_type }) else {
        return false;
    };
    worker.requests.try_send(Work { json, reply }).is_ok()
}

/// Policy decisions waiting for the worker. Each entry is answered at most once: by a verdict,
/// by its deadline (the caller then allows), or dropped when its view closes.
pub struct Pending<T> {
    next: u64,
    entries: Vec<(u64, u64, Instant, T)>,
}

impl<T> Pending<T> {
    pub const fn new() -> Self {
        Self { next: 1, entries: Vec::new() }
    }

    pub fn insert(&mut self, view: u64, deadline: Instant, item: T) -> u64 {
        let id = self.next;
        self.next += 1;
        self.entries.push((id, view, deadline, item));
        id
    }

    pub fn answer(&mut self, id: u64) -> Option<T> {
        let at = self.entries.iter().position(|e| e.0 == id)?;
        Some(self.entries.remove(at).3)
    }

    pub fn expire(&mut self, now: Instant) -> Vec<T> {
        let (late, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.entries).into_iter().partition(|e| e.2 <= now);
        self.entries = kept;
        late.into_iter().map(|e| e.3).collect()
    }

    pub fn drop_view(&mut self, view: u64) -> Vec<T> {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.entries).into_iter().partition(|e| e.1 == view);
        self.entries = kept;
        gone.into_iter().map(|e| e.3).collect()
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.entries.iter().map(|e| e.2).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn pending_answers_once_expires_and_drops_by_view() {
        let now = Instant::now();
        let mut p = Pending::new();
        let a = p.insert(1, now + Duration::from_millis(250), "a");
        let b = p.insert(2, now + Duration::from_millis(10), "b");
        let c = p.insert(1, now + Duration::from_millis(250), "c");
        assert_eq!(p.answer(a), Some("a"));
        assert_eq!(p.answer(a), None);
        assert_eq!(p.next_deadline(), Some(now + Duration::from_millis(10)));
        assert!(p.expire(now).is_empty());
        assert_eq!(p.expire(now + Duration::from_millis(11)), vec!["b"]);
        assert_eq!(p.answer(b), None);
        assert_eq!(p.drop_view(1), vec!["c"]);
        assert_eq!(p.answer(c), None);
        assert_eq!(p.next_deadline(), None);
    }
}
