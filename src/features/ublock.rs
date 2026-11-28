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
    time::Duration,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DECISION_TIMEOUT: Duration = Duration::from_millis(25);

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
    reply: SyncSender<bool>,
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
    let (requests, receiver) = mpsc::sync_channel::<Work>(1);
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
                        "block" => {
                            let _ = work.reply.send(true);
                        }
                        "allow" => {
                            let _ = work.reply.send(false);
                        }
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

pub fn match_navigation(url: &str, origin_url: &str, main_frame: bool) -> Option<bool> {
    let worker = WORKER.get()?.as_ref()?;
    if !worker.ready.load(Ordering::Acquire) {
        return None;
    }
    let raw = serde_json::to_string(&Request {
        url,
        origin_url,
        request_type: if main_frame {
            "main_frame"
        } else {
            "sub_frame"
        },
    })
    .ok()?;
    let (reply, result) = mpsc::sync_channel(1);
    worker.requests.try_send(Work { json: raw, reply }).ok()?;
    result.recv_timeout(DECISION_TIMEOUT).ok()
}
