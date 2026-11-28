use crate::webkit_ffi::{
    api, from_wk_string, to_wk_string, WKClientBase, WKContextRef, WKPageRef, WKStringRef,
    WKTypeRef,
};
use crate::{file_dialog, UserEvent, EVENT_PROXY};
use serde::Serialize;
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows_sys::Win32::Foundation::HWND;

type Callback = unsafe extern "C" fn(WKContextRef, WKTypeRef, *const c_void);

#[repr(C)]
pub struct DownloadClient {
    base: WKClientBase,
    start: Option<Callback>,
    authentication: *const c_void,
    response: *const c_void,
    data: unsafe extern "C" fn(WKContextRef, WKTypeRef, u64, *const c_void),
    decode: *const c_void,
    destination: unsafe extern "C" fn(
        WKContextRef,
        WKTypeRef,
        WKStringRef,
        *mut bool,
        *const c_void,
    ) -> WKStringRef,
    created: *const c_void,
    finish: Callback,
    fail: unsafe extern "C" fn(WKContextRef, WKTypeRef, WKTypeRef, *const c_void),
    cancel: Callback,
    crash: Callback,
}

#[derive(Serialize)]
struct Transfer {
    id: u64,
    name: String,
    bytes: u64,
    status: &'static str,
    #[serde(skip)]
    scope: usize,
    #[serde(skip)]
    download: Option<WKTypeRef>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

#[derive(Default)]
struct Manager {
    pages: HashMap<usize, usize>,
    transfers: Vec<Transfer>,
    next: u64,
    last_update: Option<Instant>,
}

thread_local! { static MANAGER: RefCell<Manager> = RefCell::default(); }

pub fn register(page: WKPageRef, scope: usize) {
    MANAGER.with_borrow_mut(|m| m.pages.insert(page as usize, scope));
}
pub fn unregister(page: WKPageRef) {
    MANAGER.with_borrow_mut(|m| m.pages.remove(&(page as usize)));
}

pub fn rows(scope: usize) -> String {
    MANAGER.with_borrow(|m| {
        serde_json::to_string(
            &m.transfers
                .iter()
                .rev()
                .filter(|t| t.scope == scope)
                .collect::<Vec<_>>(),
        )
        .unwrap_or_else(|_| "[]".into())
    })
}

fn notify() {
    if let Some(proxy) = EVENT_PROXY.get() {
        let _ = proxy.send_event(UserEvent::DownloadsChanged);
    }
}

fn suggested_name(raw: &str) -> String {
    let leaf = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = leaf.chars().filter(|c| !c.is_control()
        && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    name = name.trim_matches([' ', '.']).to_owned();
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    if name.is_empty()
        || name.encode_utf16().count() > 200
        || matches!(
            stem.as_str(),
            "CON" | "AUX" | "NUL" | "PRN" | "CONIN$" | "CONOUT$"
        )
        || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|s| s.chars().count() == 1 && s.chars().all(char::is_numeric))
    {
        return "download".into();
    }
    name
}

unsafe extern "C" fn destination(
    _: WKContextRef,
    download: WKTypeRef,
    suggestion: WKStringRef,
    overwrite: *mut bool,
    owner: *const c_void,
) -> WKStringRef {
    let page = (api().download_page)(download);
    let scope = MANAGER.with_borrow(|m| m.pages.get(&(page as usize)).copied());
    let Some(scope) = scope else {
        return to_wk_string("");
    };
    let name = suggested_name(&from_wk_string(suggestion));
    let chosen = file_dialog::save_download(owner as HWND, &name);
    let (path, status) = match chosen {
        Ok(Some(path)) => (Some(path), "Downloading"),
        Ok(None) => (None, "Cancelled"),
        Err(_) => (None, "Save dialog failed"),
    };
    let destination = path.as_ref().and_then(|p| p.to_str()).unwrap_or("");
    *overwrite = !destination.is_empty();
    let result = to_wk_string(destination);
    let active = !destination.is_empty();
    MANAGER.with_borrow_mut(|m| {
        m.next += 1;
        m.transfers.push(Transfer {
            id: m.next,
            bytes: 0,
            scope,
            status,
            name: path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or(name),
            download: active.then(|| (api().retain)(download)),
            path,
        });
        if m.transfers.len() > 200 {
            if let Some(i) = m.transfers.iter().position(|t| t.download.is_none()) {
                m.transfers.remove(i);
            }
        }
    });
    notify();
    result
}

unsafe extern "C" fn data(_: WKContextRef, download: WKTypeRef, bytes: u64, _: *const c_void) {
    let changed = MANAGER.with_borrow_mut(|m| {
        let Some(t) = m
            .transfers
            .iter_mut()
            .find(|t| t.download == Some(download))
        else {
            return false;
        };
        t.bytes = t.bytes.saturating_add(bytes);
        if m.last_update
            .is_some_and(|at| at.elapsed() < Duration::from_millis(250))
        {
            return false;
        }
        m.last_update = Some(Instant::now());
        true
    });
    if changed {
        notify();
    }
}

fn end(download: WKTypeRef, status: &'static str) {
    let retained = MANAGER.with_borrow_mut(|m| {
        let t = m
            .transfers
            .iter_mut()
            .find(|t| t.download == Some(download))?;
        t.status = status;
        if status == "Complete" {
            if let Some(path) = &t.path {
                let mut stream = path.as_os_str().to_owned();
                stream.push(":Zone.Identifier");
                let _ = std::fs::write(stream, b"[ZoneTransfer]\r\nZoneId=3\r\n");
            }
        }
        t.download.take()
    });
    if let Some(value) = retained {
        unsafe { (api().wk_release)(value) };
        notify();
    }
}
unsafe extern "C" fn finish(_: WKContextRef, d: WKTypeRef, _: *const c_void) {
    end(d, "Complete");
}
unsafe extern "C" fn cancelled(_: WKContextRef, d: WKTypeRef, _: *const c_void) {
    end(d, "Cancelled");
}
unsafe extern "C" fn crashed(_: WKContextRef, d: WKTypeRef, _: *const c_void) {
    end(d, "Interrupted");
}
unsafe extern "C" fn failed(_: WKContextRef, d: WKTypeRef, _: WKTypeRef, _: *const c_void) {
    end(d, "Failed");
}
unsafe extern "C" fn cancel_done(_: WKTypeRef, _: *const c_void) {}

pub fn cancel(scope: usize, id: u64) {
    let d = MANAGER.with_borrow(|m| {
        m.transfers
            .iter()
            .find(|t| t.id == id && t.scope == scope)
            .and_then(|t| t.download)
    });
    if let Some(d) = d {
        unsafe { (api().cancel_download)(d, std::ptr::null(), cancel_done) };
        end(d, "Cancelled");
    }
}

pub fn install(context: WKContextRef, owner: HWND) {
    let client = DownloadClient {
        base: WKClientBase {
            version: 0,
            client_info: owner.cast(),
        },
        start: None,
        authentication: std::ptr::null(),
        response: std::ptr::null(),
        data,
        decode: std::ptr::null(),
        destination,
        created: std::ptr::null(),
        finish,
        fail: failed,
        cancel: cancelled,
        crash: crashed,
    };
    unsafe { (api().set_download_client)(context, &client) };
}

#[cfg(test)]
mod tests {
    use super::suggested_name;

    #[test]
    fn suggests_only_a_windows_filename() {
        assert_eq!(suggested_name(r"..\folder/report.pdf"), "report.pdf");
        assert_eq!(suggested_name("NUL.txt"), "download");
        assert_eq!(suggested_name("com1"), "download");
        assert_eq!(suggested_name(" . "), "download");
        assert_eq!(suggested_name("báo cáo.pdf"), "báo cáo.pdf");
    }
}
