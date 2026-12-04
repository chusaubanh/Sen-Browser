//! One browser process per install: later launches hand their URL to the running one over a named pipe.
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, ReadFile, WriteFile, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, WaitNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

const GENERIC_READ_WRITE: u32 = 0xC000_0000;
const MAX_PAYLOAD: usize = 16 * 1024;

pub enum Role {
    /// First process; keep the guard alive for the whole run.
    Primary(#[allow(dead_code)] Guard),
    /// Another process owns the lock; hand off with `send`.
    Secondary,
    /// Single-instance disabled or unavailable: just run.
    Standalone,
}

pub struct Guard(#[allow(dead_code)] HANDLE);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Stable per user and per exe location, so a preview build never blocks the installed app.
pub fn instance_key(exe: &str, user: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in exe.to_lowercase().bytes().chain([0]).chain(user.to_lowercase().bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn key() -> String {
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    instance_key(&exe, &std::env::var("USERNAME").unwrap_or_default())
}

fn pipe_name(key: &str) -> Vec<u16> {
    wide(&format!(r"\\.\pipe\SenBrowser-{key}"))
}

unsafe fn create_instance(name: &[u16]) -> HANDLE {
    CreateNamedPipeW(
        name.as_ptr(),
        PIPE_ACCESS_DUPLEX,
        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_UNLIMITED_INSTANCES,
        4096,
        4096,
        0,
        std::ptr::null(),
    )
}

/// Take the lock or report who has it. On success `on_open` runs on a worker thread per request.
pub fn acquire(on_open: impl Fn(String) + Send + Sync + 'static) -> Role {
    if std::env::var_os("SEN_NO_SINGLE_INSTANCE").is_some() {
        return Role::Standalone;
    }
    let key = key();
    unsafe {
        let mutex = CreateMutexW(std::ptr::null(), 0, wide(&format!("Local\\SenBrowser-{key}")).as_ptr());
        if mutex.is_null() {
            return Role::Standalone;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(mutex);
            return Role::Secondary;
        }
        let name = pipe_name(&key);
        let first = create_instance(&name);
        if first == INVALID_HANDLE_VALUE {
            return Role::Primary(Guard(mutex)); // lock held; handoff will time out and start normally
        }
        let on_open = std::sync::Arc::new(on_open);
        let first = first as usize;
        std::thread::spawn(move || {
            let mut pipe = first as HANDLE;
            loop {
                if ConnectNamedPipe(pipe, std::ptr::null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED {
                    let (conn, on_open) = (pipe as usize, on_open.clone());
                    std::thread::spawn(move || serve(conn as HANDLE, &*on_open));
                } else {
                    CloseHandle(pipe);
                }
                pipe = create_instance(&name);
                if pipe == INVALID_HANDLE_VALUE {
                    return;
                }
            }
        });
        Role::Primary(Guard(mutex))
    }
}

unsafe fn serve(pipe: HANDLE, on_open: &dyn Fn(String)) {
    let pid = GetCurrentProcessId().to_le_bytes();
    let mut done = 0u32;
    // The client needs our PID to call AllowSetForegroundWindow before we raise the window.
    if WriteFile(pipe, pid.as_ptr(), 4, &mut done, std::ptr::null_mut()) != 0 {
        let mut data = Vec::new();
        let mut buf = [0u8; 2048];
        while data.len() < MAX_PAYLOAD
            && ReadFile(pipe, buf.as_mut_ptr(), buf.len() as u32, &mut done, std::ptr::null_mut()) != 0
            && done > 0
        {
            data.extend_from_slice(&buf[..done as usize]);
        }
        on_open(String::from_utf8_lossy(&data).into_owned());
    }
    DisconnectNamedPipe(pipe);
    CloseHandle(pipe);
}

/// Send `payload` (URL, or empty to just raise the window) to the running instance. False = could not reach it.
pub fn send(payload: &str) -> bool {
    let name = pipe_name(&key());
    let deadline = Instant::now() + Duration::from_secs(2);
    unsafe {
        let pipe = loop {
            let handle = CreateFileW(
                name.as_ptr(), GENERIC_READ_WRITE, 0, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut(),
            );
            if handle != INVALID_HANDLE_VALUE {
                break handle;
            }
            if Instant::now() >= deadline {
                return false;
            }
            if GetLastError() == ERROR_PIPE_BUSY {
                WaitNamedPipeW(name.as_ptr(), 200);
            } else {
                std::thread::sleep(Duration::from_millis(50)); // primary is still starting its pipe
            }
        };
        let mut pid = [0u8; 4];
        let mut done = 0u32;
        let ok = ReadFile(pipe, pid.as_mut_ptr(), 4, &mut done, std::ptr::null_mut()) != 0 && done == 4 && {
            AllowSetForegroundWindow(u32::from_le_bytes(pid));
            let bytes = &payload.as_bytes()[..payload.len().min(MAX_PAYLOAD)];
            WriteFile(pipe, bytes.as_ptr(), bytes.len() as u32, &mut done, std::ptr::null_mut()) != 0
                && FlushFileBuffers(pipe) != 0
        };
        CloseHandle(pipe);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_stable_and_separates_installs_and_users() {
        let a = instance_key(r"C:\Sen\sen-browser.exe", "Ann");
        assert_eq!(a, instance_key(r"c:\sen\SEN-BROWSER.exe", "ann"));
        assert_ne!(a, instance_key(r"C:\Sen\target\preview\sen-browser.exe", "Ann"));
        assert_ne!(a, instance_key(r"C:\Sen\sen-browser.exe", "Bob"));
    }

    #[test]
    fn second_launch_hands_payload_to_first() {
        std::env::remove_var("SEN_NO_SINGLE_INSTANCE");
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let Role::Primary(_guard) = acquire(move |url| { let _ = tx.lock().unwrap().send(url); }) else {
            panic!("expected to be the first instance");
        };
        assert!(matches!(acquire(|_| {}), Role::Secondary));
        assert!(send("https://example.com/a"));
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), "https://example.com/a");
        assert!(send(""));
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), "");
    }
}
