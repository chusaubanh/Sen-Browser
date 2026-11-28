#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod features;

use engine::webkit_ffi;
use features::{adblock, importer, ram_manager, settings, sync, vault};
use ram_manager::RamManager;
use settings::{BrowserSettings, SearchEngine};
use sync::SyncAccount;
use vault::{EncryptedBlob, VaultData};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, OnceLock,
};
use std::time::Instant;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::WindowExtWindows,
    window::{Window, WindowBuilder},
};
use webkit_ffi::{
    api, focus_hwnd, from_wk_string, from_wk_url, set_hwnd_bounds, set_hwnd_visible, to_wk_string,
    WKClientBase, WKContextRef, WKFramePolicyListenerRef, WKNavigationActionRef,
    WKPageNavigationClientV0, WKPageRef, WKScriptMessageHandlerClientV0, WKScriptMessageRef,
    WKTypeRef, WKUserContentControllerRef, WKViewRef,
    K_WK_USER_SCRIPT_INJECTION_TIME_AT_DOCUMENT_START,
};
use windows_sys::Win32::Foundation::{HWND, RECT};

const CHROME_HEIGHT: i32 = 82;
const COMPACT_CHROME_HEIGHT: i32 = 44;
const CHROME_HTML: &str = include_str!("ui/chrome.html");
const NEWTAB_HTML: &str = include_str!("ui/newtab.html");
const SETTINGS_HTML: &str = include_str!("ui/settings.html");
const PALETTE_HTML: &str = include_str!("ui/palette.html");
const NEWTAB_URL: &str = "sen://newtab";
const SETTINGS_URL: &str = "sen://settings";

static EVENT_PROXY: OnceLock<EventLoopProxy<UserEvent>> = OnceLock::new();
static ADBLOCK_GLOBAL: OnceLock<Arc<AtomicBool>> = OnceLock::new();

#[derive(Debug, Clone)]
enum UserEvent {
    Ipc(String),
    AdBlocked,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum IpcMessage {
    UiReady,
    Navigate { url: String },
    NewTab,
    CloseTab { id: u64 },
    CloseActiveTab,
    SwitchTab { id: u64 },
    SwitchWorkspace { name: String },
    Back,
    Forward,
    Reload,
    SleepInactive,
    ToggleAdblock,
    ToggleTheme,
    ToggleSplit,
    ToggleCompact,
    TogglePalette,
    ClosePalette,
    PaletteReady,
    OpenGlance { url: String },
    CloseOverlays,
    OpenSettings,
    RequestSettings,
    SaveSettings { settings: BrowserSettings },
    AutoImportBookmarks { passphrase: String },
    ImportPasswordsCsv { csv: String, passphrase: String },
    ImportBookmarksFile { content: String, passphrase: String },
    SyncRegister { server_url: String, email: String, password: String },
    SyncLogin { server_url: String, email: String, password: String },
    SyncLogout,
    SyncPush { passphrase: String },
    SyncPull { passphrase: String },
    ExportSyncFile { passphrase: String },
    ImportSyncFile { content: String, passphrase: String },
    RequestVaultView,
    OpenNewTab { url: String },
    PageMeta {
        tab_id: u64,
        url: String,
        title: String,
        #[serde(default)]
        favicon: String,
        loading: bool,
    },
    Shortcut { key: String },
    AdBlocked,
}

#[derive(Serialize)]
struct TabState {
    id: u64,
    title: String,
    url: String,
    favicon: String,
    loading: bool,
    sleeping: bool,
}

#[derive(Serialize)]
struct UiState {
    tabs: Vec<TabState>,
    active_id: u64,
    workspaces: Vec<String>,
    active_workspace: String,
    split_active: bool,
    compact_mode: bool,
    adblock_enabled: bool,
    blocked_count: u64,
    sleeping_count: usize,
    dark_mode: bool,
}

struct WebKitViewHandle {
    view: WKViewRef,
    page: WKPageRef,
    hwnd: HWND,
    _nav_client: Box<WKPageNavigationClientV0>,
    _msg_client: Box<WKScriptMessageHandlerClientV0>,
}

impl Drop for WebKitViewHandle {
    fn drop(&mut self) {
        if !self.view.is_null() {
            set_hwnd_visible(self.hwnd, false);
            unsafe {
                (api().wk_view_set_parent_window)(self.view, std::ptr::null_mut());
                if !self.page.is_null() {
                    (api().wk_page_close)(self.page);
                }
                (api().wk_release)(self.view);
            }
        }
    }
}

struct Tab {
    id: u64,
    workspace: String,
    title: String,
    url: String,
    favicon: String,
    loading: bool,
    sleeping: bool,
    last_active: Instant,
    wk: Option<WebKitViewHandle>,
}

struct BrowserState {
    shared_ctx: WKContextRef,
    tabs: HashMap<u64, Tab>,
    order: Vec<u64>,
    active_id: u64,
    workspaces: Vec<String>,
    active_workspace: String,
    split_tab_id: Option<u64>,
    compact_mode: bool,
    next_id: u64,
    adblock_enabled: Arc<AtomicBool>,
    blocked_count: u64,
    dark_mode: bool,
    ram_manager: RamManager,
    settings: BrowserSettings,
    vault: VaultData,
    account: Option<SyncAccount>,
    glance_view: Option<WebKitViewHandle>,
    palette_view: Option<WebKitViewHandle>,
}

impl BrowserState {
    fn new(shared_ctx: WKContextRef, adblock_enabled: Arc<AtomicBool>, settings: BrowserSettings) -> Self {
        let dark_mode = settings.dark_mode;
        let timeout = settings.sleep_timeout_secs;
        Self {
            shared_ctx,
            tabs: HashMap::new(),
            order: Vec::new(),
            active_id: 0,
            workspaces: vec!["Main".to_string(), "Work".to_string(), "Dev".to_string()],
            active_workspace: "Main".to_string(),
            split_tab_id: None,
            compact_mode: false,
            next_id: 1,
            adblock_enabled,
            blocked_count: 0,
            dark_mode,
            ram_manager: RamManager::new(timeout),
            settings,
            vault: VaultData::default(),
            account: SyncAccount::load(),
            glance_view: None,
            palette_view: None,
        }
    }

    fn is_adblock_enabled(&self) -> bool {
        self.adblock_enabled.load(Ordering::Relaxed)
    }

    fn sync_ui(&self, chrome: &WebKitViewHandle) {
        let mut sleeping_count = 0;
        let tabs: Vec<TabState> = self
            .order
            .iter()
            .filter_map(|id| self.tabs.get(id))
            .filter(|t| {
                if t.sleeping {
                    sleeping_count += 1;
                }
                t.workspace == self.active_workspace
            })
            .map(|t| TabState {
                id: t.id,
                title: t.title.clone(),
                url: t.url.clone(),
                favicon: t.favicon.clone(),
                loading: t.loading,
                sleeping: t.sleeping,
            })
            .collect();

        let state = UiState {
            tabs,
            active_id: self.active_id,
            workspaces: self.workspaces.clone(),
            active_workspace: self.active_workspace.clone(),
            split_active: self.split_tab_id.is_some(),
            compact_mode: self.compact_mode,
            adblock_enabled: self.is_adblock_enabled(),
            blocked_count: self.blocked_count,
            sleeping_count,
            dark_mode: self.dark_mode,
        };

        if let Ok(json) = serde_json::to_string(&state) {
            eval_js(chrome.page, &format!("window.__renderState({json});"));
        }
    }
}

unsafe extern "C" fn on_script_message(
    _controller: WKUserContentControllerRef,
    message: WKScriptMessageRef,
    _client_info: *const c_void,
) {
    eprintln!("[cb] on_script_message enter: {:?}", message);
    let body = (api().wk_script_message_get_body)(message);
    eprintln!("[cb] body={:?}", body);
    let text = from_wk_string(body);
    eprintln!("[cb] text={}", text);
    if !text.is_empty() {
        if let Some(proxy) = EVENT_PROXY.get() {
            let _ = proxy.send_event(UserEvent::Ipc(text));
        }
    }
}

unsafe extern "C" fn on_decide_policy(
    _page: WKPageRef,
    navigation_action: WKNavigationActionRef,
    listener: WKFramePolicyListenerRef,
    _user_data: WKTypeRef,
    _client_info: *const c_void,
) {
    if !navigation_action.is_null() {
        let req = (api().wk_navigation_action_copy_request)(navigation_action);
        if !req.is_null() {
            let wk_url = (api().wk_url_request_copy_url)(req);
            let url_str = from_wk_url(wk_url);
            if !wk_url.is_null() {
                (api().wk_release)(wk_url);
            }
            (api().wk_release)(req);

            if let Some(query) = url_str.strip_prefix("https://sen-ipc.local/?") {
                (api().wk_frame_policy_listener_ignore)(listener);
                for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
                    if k == "msg" {
                        if let Some(proxy) = EVENT_PROXY.get() {
                            let _ = proxy.send_event(UserEvent::Ipc(v.into_owned()));
                        }
                        break;
                    }
                }
                return;
            }

            let enabled = ADBLOCK_GLOBAL
                .get()
                .map(|f| f.load(Ordering::Relaxed))
                .unwrap_or(true);
            if enabled && adblock::is_blocked_url(&url_str) {
                (api().wk_frame_policy_listener_ignore)(listener);
                if let Some(proxy) = EVENT_PROXY.get() {
                    let _ = proxy.send_event(UserEvent::AdBlocked);
                }
                return;
            }
        }
    }
    (api().wk_frame_policy_listener_use)(listener);
}

fn eval_js(page: WKPageRef, script: &str) {
    if page.is_null() {
        return;
    }
    let wk_script = to_wk_string(script);
    unsafe {
        (api().wk_page_evaluate_js_in_main_frame)(
            page,
            wk_script,
            std::ptr::null(),
            std::ptr::null(),
        );
        (api().wk_release)(wk_script);
    }
}

fn load_url(page: WKPageRef, url: &str) {
    let wk_url = unsafe {
        let c = std::ffi::CString::new(url).unwrap_or_default();
        (api().wk_url_create_with_utf8_cstring)(c.as_ptr())
    };
    unsafe {
        (api().wk_page_load_url)(page, wk_url);
        (api().wk_release)(wk_url);
    }
}

fn load_html(page: WKPageRef, html: &str) {
    let wk_html = to_wk_string(html);
    let wk_base = unsafe {
        let c = std::ffi::CString::new("about:blank").unwrap();
        (api().wk_url_create_with_utf8_cstring)(c.as_ptr())
    };
    unsafe {
        (api().wk_page_load_html_string)(page, wk_html, wk_base);
        (api().wk_release)(wk_html);
        (api().wk_release)(wk_base);
    }
}

fn current_chrome_height(compact: bool) -> i32 {
    if compact { COMPACT_CHROME_HEIGHT } else { CHROME_HEIGHT }
}

fn chrome_bounds_for(window: &Window, compact: bool) -> RECT {
    let size = window.inner_size();
    let h = (current_chrome_height(compact) as f64 * window.scale_factor()).round() as i32;
    RECT {
        left: 0,
        top: 0,
        right: size.width as i32,
        bottom: h.max(1),
    }
}

fn content_bounds_for(window: &Window, compact: bool) -> RECT {
    let size = window.inner_size();
    let top = (current_chrome_height(compact) as f64 * window.scale_factor()).round() as i32;
    RECT {
        left: 0,
        top,
        right: size.width as i32,
        bottom: (size.height as i32).max(top + 1),
    }
}

fn chrome_bounds(window: &Window) -> RECT {
    chrome_bounds_for(window, false)
}

fn content_bounds(window: &Window) -> RECT {
    content_bounds_for(window, false)
}

#[derive(Serialize)]
struct PaletteItem {
    title: String,
    kind: String,
    action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    tab_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cmd: Option<String>,
}

#[derive(Serialize)]
struct PalettePayload {
    dark_mode: bool,
    items: Vec<PaletteItem>,
}

fn send_palette_data(state: &BrowserState) {
    let Some(pv) = &state.palette_view else { return };
    let mut items = Vec::new();
    for &id in &state.order {
        if let Some(t) = state.tabs.get(&id) {
            items.push(PaletteItem {
                title: t.title.clone(),
                kind: format!("Tab · {}", t.workspace),
                action: "tab".to_string(),
                tab_id: Some(id),
                url: None,
                cmd: None,
            });
        }
    }
    for b in &state.vault.bookmarks {
        items.push(PaletteItem {
            title: b.title.clone(),
            kind: "Bookmark".to_string(),
            action: "url".to_string(),
            tab_id: None,
            url: Some(b.url.clone()),
            cmd: None,
        });
    }
    let cmds = [
        ("Toggle Split View (Ctrl+Shift+V)", "toggle_split"),
        ("Toggle Compact Mode (Ctrl+Shift+C)", "toggle_compact"),
        ("Sleep Inactive Tabs (Ctrl+Shift+S)", "sleep_inactive"),
        ("Toggle Dark / Light Mode", "toggle_theme"),
        ("Open Settings (Ctrl+,)", "open_settings"),
    ];
    for (label, cmd) in cmds {
        items.push(PaletteItem {
            title: label.to_string(),
            kind: "Command".to_string(),
            action: "cmd".to_string(),
            tab_id: None,
            url: None,
            cmd: Some(cmd.to_string()),
        });
    }
    if let Ok(json) = serde_json::to_string(&PalettePayload {
        dark_mode: state.dark_mode,
        items,
    }) {
        eval_js(pv.page, &format!("window.__setPaletteData && window.__setPaletteData({json});"));
    }
}

fn open_palette(window: &Window, state: &mut BrowserState) {
    if state.palette_view.is_some() {
        state.palette_view = None;
        return;
    }
    let size = window.inner_size();
    let w = (560.0 * window.scale_factor()).round() as i32;
    let h = (340.0 * window.scale_factor()).round() as i32;
    let left = ((size.width as i32 - w) / 2).max(16);
    let top = (92.0 * window.scale_factor()).round() as i32;
    let bounds = RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    };
    let pv = create_webkit_view(
        window.hwnd() as HWND,
        state.shared_ctx,
        bounds,
        None,
        false,
        state.settings.background_cpu_limit,
    );
    load_html(pv.page, &themed_html(PALETTE_HTML, state.dark_mode));
    focus_hwnd(pv.hwnd);
    state.palette_view = Some(pv);
}

fn open_glance(window: &Window, state: &mut BrowserState, url: &str) {
    state.glance_view = None;
    let size = window.inner_size();
    let mx = (size.width as f64 * 0.12).round() as i32;
    let my = (size.height as f64 * 0.12).round() as i32;
    let bounds = RECT {
        left: mx,
        top: my.max(90),
        right: (size.width as i32 - mx).max(mx + 200),
        bottom: (size.height as i32 - my).max(my + 200),
    };
    let gv = create_webkit_view(
        window.hwnd() as HWND,
        state.shared_ctx,
        bounds,
        Some(adblock::TAB_INIT_SCRIPT),
        true,
        state.settings.background_cpu_limit,
    );
    load_url(gv.page, url);
    focus_hwnd(gv.hwnd);
    state.glance_view = Some(gv);
}

fn layout_views(window: &Window, chrome: &WebKitViewHandle, state: &mut BrowserState) {
    let cb = chrome_bounds_for(window, state.compact_mode);
    set_hwnd_bounds(chrome.hwnd, cb.left, cb.top, cb.right - cb.left, cb.bottom - cb.top);

    let full = content_bounds_for(window, state.compact_mode);
    let w = (full.right - full.left).max(2);
    let h = (full.bottom - full.top).max(1);

    let split_id = state.split_tab_id.filter(|id| *id != state.active_id && state.tabs.contains_key(id));
    if split_id.is_none() {
        state.split_tab_id = None;
    }

    for (&id, tab) in state.tabs.iter() {
        if let Some(wk) = &tab.wk {
            if id == state.active_id {
                let width = if split_id.is_some() { w / 2 } else { w };
                set_hwnd_bounds(wk.hwnd, full.left, full.top, width, h);
                set_hwnd_visible(wk.hwnd, true);
            } else if Some(id) == split_id {
                let half = w / 2;
                set_hwnd_bounds(wk.hwnd, full.left + half, full.top, w - half, h);
                set_hwnd_visible(wk.hwnd, true);
            } else {
                set_hwnd_visible(wk.hwnd, false);
            }
        }
    }
}

fn create_webkit_view(
    parent_hwnd: HWND,
    shared_ctx: WKContextRef,
    bounds: RECT,
    init_script: Option<&str>,
    is_content: bool,
    bg_cpu_limit: f64,
) -> WebKitViewHandle {
    let a = api();
    unsafe {
        let cfg = (a.wk_page_configuration_create)();
        (a.wk_page_configuration_set_context)(cfg, shared_ctx);
        (a.wk_page_configuration_set_background_cpu_limit)(cfg, bg_cpu_limit);

        let prefs = (a.wk_preferences_create)();
        (a.wk_page_configuration_set_preferences)(cfg, prefs);

        let ucc = (a.wk_user_content_controller_create)();
        let msg_client = Box::new(WKScriptMessageHandlerClientV0 {
            base: WKClientBase {
                version: 0,
                client_info: std::ptr::null(),
            },
            did_post_message: Some(on_script_message),
        });

        if let Some(script_src) = init_script {
            let wk_src = to_wk_string(script_src);
            let user_script = (a.wk_user_script_create_with_source)(
                wk_src,
                K_WK_USER_SCRIPT_INJECTION_TIME_AT_DOCUMENT_START,
                false,
            );
            (a.wk_user_content_controller_add_user_script)(ucc, user_script);
            (a.wk_release)(user_script);
            (a.wk_release)(wk_src);
        }

        (a.wk_page_configuration_set_user_content_controller)(cfg, ucc);

        let view = (a.wk_view_create)(bounds, cfg, parent_hwnd);
        let page = (a.wk_view_get_page)(view);
        let hwnd = (a.wk_view_get_window)(view);

        let nav_client = Box::new(WKPageNavigationClientV0 {
            base: WKClientBase {
                version: 0,
                client_info: std::ptr::null(),
            },
            decide_policy_for_navigation_action: Some(on_decide_policy),
            _reserved: [std::ptr::null(); 24],
        });
        let _ = is_content;
        (a.wk_page_set_page_navigation_client)(page, &*nav_client);

        (a.wk_release)(ucc);
        (a.wk_release)(prefs);
        (a.wk_release)(cfg);

        WebKitViewHandle {
            view,
            page,
            hwnd,
            _nav_client: nav_client,
            _msg_client: msg_client,
        }
    }
}

fn themed_html(template: &str, dark_mode: bool) -> String {
    if dark_mode {
        template.to_string()
    } else {
        template.replacen("<html lang=\"en\">", "<html lang=\"en\" class=\"light\">", 1)
    }
}

fn spawn_tab_webview(
    window: &Window,
    shared_ctx: WKContextRef,
    tab_id: u64,
    url: &str,
    bg_cpu_limit: f64,
    dark_mode: bool,
) -> WebKitViewHandle {
    let script = format!("window.__senTabId = {tab_id};\n{}", adblock::TAB_INIT_SCRIPT);
    let wk = create_webkit_view(
        window.hwnd() as HWND,
        shared_ctx,
        content_bounds(window),
        Some(&script),
        true,
        bg_cpu_limit,
    );
    if url == NEWTAB_URL {
        load_html(wk.page, &themed_html(NEWTAB_HTML, dark_mode));
    } else if url == SETTINGS_URL {
        load_html(wk.page, &themed_html(SETTINGS_HTML, dark_mode));
    } else {
        load_url(wk.page, url);
    }
    wk
}

fn normalize_url_with_engine(input: &str, engine: &SearchEngine) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed == NEWTAB_URL {
        return NEWTAB_URL.to_string();
    }
    if trimmed == SETTINGS_URL {
        return SETTINGS_URL.to_string();
    }
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("file://")
    {
        return trimmed.to_string();
    }
    if !trimmed.contains(' ') && trimmed.contains('.') {
        return format!("https://{trimmed}");
    }
    let encoded: String = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect();
    engine.search_url(&encoded)
}

#[cfg(test)]
fn normalize_url(input: &str) -> String {
    normalize_url_with_engine(input, &SearchEngine::DuckDuckGo)
}

fn create_tab(window: &Window, state: &mut BrowserState, target: Option<&str>) {
    let tab_id = state.next_id;
    state.next_id += 1;

    let initial_url = target
        .map(|t| normalize_url_with_engine(t, &state.settings.search_engine))
        .unwrap_or_else(|| {
            if state.settings.home_url.trim().is_empty() {
                NEWTAB_URL.to_string()
            } else {
                normalize_url_with_engine(&state.settings.home_url, &state.settings.search_engine)
            }
        });

    if let Some(prev) = state.tabs.get(&state.active_id) {
        if let Some(wk) = &prev.wk {
            set_hwnd_visible(wk.hwnd, false);
        }
    }

    let wk = spawn_tab_webview(
        window,
        state.shared_ctx,
        tab_id,
        &initial_url,
        state.settings.background_cpu_limit,
        state.dark_mode,
    );
    let title = if initial_url == NEWTAB_URL {
        "New Tab".to_string()
    } else if initial_url == SETTINGS_URL {
        "Settings".to_string()
    } else {
        initial_url.clone()
    };
    let tab = Tab {
        id: tab_id,
        workspace: state.active_workspace.clone(),
        title,
        url: initial_url,
        favicon: String::new(),
        loading: false,
        sleeping: false,
        last_active: Instant::now(),
        wk: Some(wk),
    };

    state.tabs.insert(tab_id, tab);
    state.order.push(tab_id);
    state.active_id = tab_id;
}

fn switch_tab(window: &Window, state: &mut BrowserState, target_id: u64) {
    if !state.tabs.contains_key(&target_id) || state.active_id == target_id {
        return;
    }
    if let Some(prev) = state.tabs.get_mut(&state.active_id) {
        prev.last_active = Instant::now();
        if let Some(wk) = &prev.wk {
            set_hwnd_visible(wk.hwnd, false);
        }
    }
    let shared_ctx = state.shared_ctx;
    let cpu_limit = state.settings.background_cpu_limit;
    let dark_mode = state.dark_mode;
    if let Some(next) = state.tabs.get_mut(&target_id) {
        next.last_active = Instant::now();
        if next.sleeping || next.wk.is_none() {
            next.wk = Some(spawn_tab_webview(window, shared_ctx, target_id, &next.url, cpu_limit, dark_mode));
            next.sleeping = false;
        }
        if let Some(wk) = &next.wk {
            set_hwnd_visible(wk.hwnd, true);
            focus_hwnd(wk.hwnd);
        }
    }
    state.active_id = target_id;
}

fn close_tab(window: &Window, state: &mut BrowserState, target_id: u64) {
    if state.order.len() <= 1 {
        let dark_mode = state.dark_mode;
        if let Some(tab) = state.tabs.get_mut(&target_id) {
            tab.url = NEWTAB_URL.to_string();
            tab.title = "New Tab".to_string();
            tab.favicon.clear();
            tab.loading = false;
            tab.sleeping = false;
            if let Some(wk) = &tab.wk {
                load_html(wk.page, &themed_html(NEWTAB_HTML, dark_mode));
            }
        }
        return;
    }

    let pos = state.order.iter().position(|&id| id == target_id);
    state.order.retain(|&id| id != target_id);

    if state.active_id == target_id {
        let next_idx = pos.unwrap_or(0).min(state.order.len().saturating_sub(1));
        if let Some(&next_id) = state.order.get(next_idx) {
            state.active_id = next_id;
            let shared_ctx = state.shared_ctx;
            let cpu_limit = state.settings.background_cpu_limit;
            let dark_mode = state.dark_mode;
            if let Some(tab) = state.tabs.get_mut(&next_id) {
                if tab.sleeping || tab.wk.is_none() {
                    tab.wk = Some(spawn_tab_webview(window, shared_ctx, next_id, &tab.url, cpu_limit, dark_mode));
                    tab.sleeping = false;
                }
                if let Some(wk) = &tab.wk {
                    set_hwnd_visible(wk.hwnd, true);
                    focus_hwnd(wk.hwnd);
                }
            }
        }
    }

    state.tabs.remove(&target_id);
}

fn sleep_inactive_tabs(state: &mut BrowserState, force_all_background: bool) {
    let now = Instant::now();
    for (&id, tab) in state.tabs.iter_mut() {
        let is_active = id == state.active_id || Some(id) == state.split_tab_id;
        let is_newtab = tab.url == NEWTAB_URL;
        let should_sleep = if force_all_background {
            !is_active && !tab.sleeping && !is_newtab
        } else {
            state
                .ram_manager
                .should_hibernate(is_active, tab.sleeping, is_newtab, tab.last_active, now)
        };
        if should_sleep {
            tab.wk = None; // Drops WKViewRef -> releases WebKit resources
            tab.sleeping = true;
            tab.loading = false;
        }
    }
}

fn navigate_active(window: &Window, state: &mut BrowserState, raw_url: &str) {
    let url = normalize_url_with_engine(raw_url, &state.settings.search_engine);
    let shared_ctx = state.shared_ctx;
    let cpu_limit = state.settings.background_cpu_limit;
    let dark_mode = state.dark_mode;
    if let Some(tab) = state.tabs.get_mut(&state.active_id) {
        tab.url = url.clone();
        tab.last_active = Instant::now();
        if tab.sleeping || tab.wk.is_none() {
            tab.wk = Some(spawn_tab_webview(window, shared_ctx, tab.id, &url, cpu_limit, dark_mode));
            tab.sleeping = false;
            return;
        }
        if let Some(wk) = &tab.wk {
            if url == NEWTAB_URL {
                tab.title = "New Tab".to_string();
                load_html(wk.page, &themed_html(NEWTAB_HTML, dark_mode));
            } else if url == SETTINGS_URL {
                tab.title = "Settings".to_string();
                load_html(wk.page, &themed_html(SETTINGS_HTML, dark_mode));
            } else {
                load_url(wk.page, &url);
            }
        }
    }
}

fn open_or_focus_settings(window: &Window, state: &mut BrowserState) {
    if let Some(&existing_id) = state
        .order
        .iter()
        .find(|&&id| state.tabs.get(&id).is_some_and(|t| t.url == SETTINGS_URL))
    {
        switch_tab(window, state, existing_id);
        return;
    }
    create_tab(window, state, Some(SETTINGS_URL));
}

#[derive(Serialize)]
struct SyncStatusPayload {
    cred_count: usize,
    bm_count: usize,
    account_email: String,
    server_url: String,
    device_name: String,
    toast: Option<String>,
    is_error: bool,
}

fn send_sync_status(state: &BrowserState, toast: Option<String>, is_error: bool) {
    let payload = SyncStatusPayload {
        cred_count: state.vault.credentials.len(),
        bm_count: state.vault.bookmarks.len(),
        account_email: state.account.as_ref().map(|a| a.email.clone()).unwrap_or_default(),
        server_url: state.account.as_ref().map(|a| a.server_url.clone()).unwrap_or_default(),
        device_name: state
            .account
            .as_ref()
            .map(|a| a.device_name.clone())
            .unwrap_or_else(sync::current_device_name),
        toast,
        is_error,
    };
    if let Ok(json) = serde_json::to_string(&payload) {
        let js = format!("window.__updateSyncStatus && window.__updateSyncStatus({json});");
        for tab in state.tabs.values() {
            if tab.url == SETTINGS_URL {
                if let Some(wk) = &tab.wk {
                    eval_js(wk.page, &js);
                }
            }
        }
    }
}

fn sync_settings_tabs(state: &BrowserState) {
    if let Ok(json) = serde_json::to_string(&state.settings) {
        let js = format!("window.__loadSettings && window.__loadSettings({json});");
        for tab in state.tabs.values() {
            if tab.url == SETTINGS_URL {
                if let Some(wk) = &tab.wk {
                    eval_js(wk.page, &js);
                }
            }
        }
    }
}

fn apply_theme_to_tabs(state: &BrowserState) {
    let js = if state.dark_mode {
        "document.documentElement.classList.remove('light');"
    } else {
        "document.documentElement.classList.add('light');"
    };
    for tab in state.tabs.values() {
        if tab.url == NEWTAB_URL || tab.url == SETTINGS_URL {
            if let Some(wk) = &tab.wk {
                eval_js(wk.page, js);
            }
        }
    }
    sync_settings_tabs(state);
}

fn build_lotus_window_icon() -> Option<tao::window::Icon> {
    let rgba = include_bytes!("../assets/sen_64.rgba").to_vec();
    tao::window::Icon::from_rgba(rgba, 64, 64).ok()
}

fn main() {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let _ = EVENT_PROXY.set(proxy.clone());

    let loaded_settings = BrowserSettings::load();
    let adblock_flag = Arc::new(AtomicBool::new(loaded_settings.adblock_enabled));
    let _ = ADBLOCK_GLOBAL.set(Arc::clone(&adblock_flag));

    let window = WindowBuilder::new()
        .with_title("Sen Browser")
        .with_window_icon(build_lotus_window_icon())
        .with_visible(true)
        .with_inner_size(LogicalSize::new(1240.0, 800.0))
        .with_min_inner_size(LogicalSize::new(640.0, 480.0))
        .build(&event_loop)
        .expect("Failed to create window");
    window.set_visible(true);
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
            window.hwnd() as HWND,
            windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
    window.set_focus();

    let shared_ctx = unsafe { (api().wk_context_create)() };

    let chrome = create_webkit_view(
        window.hwnd() as HWND,
        shared_ctx,
        chrome_bounds(&window),
        None,
        false,
        loaded_settings.background_cpu_limit,
    );
    load_html(chrome.page, CHROME_HTML);

    let mut state = BrowserState::new(shared_ctx, adblock_flag, loaded_settings);
    create_tab(&window, &mut state, None);
    apply_theme_to_tabs(&state);

    let mut last_ram_check = Instant::now();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(Instant::now() + std::time::Duration::from_secs(30));

        if last_ram_check.elapsed().as_secs() >= 30 {
            last_ram_check = Instant::now();
            if state.settings.auto_sleep_tabs {
                sleep_inactive_tabs(&mut state, false);
                state.sync_ui(&chrome);
            }
        }

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                layout_views(&window, &chrome, &mut state);
            }
            Event::UserEvent(user_event) => match user_event {
                UserEvent::Ipc(raw) => {
                    if let Ok(msg) = serde_json::from_str::<IpcMessage>(&raw) {
                        match msg {
                            IpcMessage::UiReady => {}
                            IpcMessage::Navigate { url } => navigate_active(&window, &mut state, &url),
                            IpcMessage::NewTab => {
                                create_tab(&window, &mut state, None);
                                apply_theme_to_tabs(&state);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::OpenNewTab { url } => {
                                create_tab(&window, &mut state, Some(&url));
                                apply_theme_to_tabs(&state);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::CloseTab { id } => {
                                close_tab(&window, &mut state, id);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::CloseActiveTab => {
                                let id = state.active_id;
                                close_tab(&window, &mut state, id);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::SwitchTab { id } => {
                                switch_tab(&window, &mut state, id);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::SwitchWorkspace { name } => {
                                if state.active_workspace != name {
                                    state.active_workspace = name.clone();
                                    state.split_tab_id = None;
                                    // Auto-hibernate tabs in other workspaces to save RAM
                                    for tab in state.tabs.values_mut() {
                                        if tab.workspace != name && tab.url != NEWTAB_URL && !tab.sleeping {
                                            tab.wk = None;
                                            tab.sleeping = true;
                                            tab.loading = false;
                                        }
                                    }
                                    let target = state
                                        .order
                                        .iter()
                                        .copied()
                                        .find(|id| state.tabs.get(id).is_some_and(|t| t.workspace == name));
                                    if let Some(tid) = target {
                                        switch_tab(&window, &mut state, tid);
                                    } else {
                                        create_tab(&window, &mut state, None);
                                        apply_theme_to_tabs(&state);
                                    }
                                    layout_views(&window, &chrome, &mut state);
                                }
                            }
                            IpcMessage::Back => {
                                if let Some(tab) = state.tabs.get(&state.active_id) {
                                    if let Some(wk) = &tab.wk {
                                        unsafe { (api().wk_page_go_back)(wk.page) };
                                    }
                                }
                            }
                            IpcMessage::Forward => {
                                if let Some(tab) = state.tabs.get(&state.active_id) {
                                    if let Some(wk) = &tab.wk {
                                        unsafe { (api().wk_page_go_forward)(wk.page) };
                                    }
                                }
                            }
                            IpcMessage::Reload => {
                                if let Some(tab) = state.tabs.get(&state.active_id) {
                                    if let Some(wk) = &tab.wk {
                                        unsafe { (api().wk_page_reload)(wk.page) };
                                    }
                                }
                            }
                            IpcMessage::SleepInactive => {
                                sleep_inactive_tabs(&mut state, true);
                            }
                            IpcMessage::ToggleAdblock => {
                                let next = !state.is_adblock_enabled();
                                state.adblock_enabled.store(next, Ordering::Relaxed);
                                state.settings.adblock_enabled = next;
                                state.settings.save();
                                let js = format!("window.__senAdblockEnabled = {next};");
                                for tab in state.tabs.values() {
                                    if let Some(wk) = &tab.wk {
                                        eval_js(wk.page, &js);
                                    }
                                }
                                sync_settings_tabs(&state);
                            }
                            IpcMessage::ToggleTheme => {
                                state.dark_mode = !state.dark_mode;
                                state.settings.dark_mode = state.dark_mode;
                                state.settings.save();
                                apply_theme_to_tabs(&state);
                            }
                            IpcMessage::ToggleSplit => {
                                if state.split_tab_id.is_some() {
                                    state.split_tab_id = None;
                                } else {
                                    let other = state
                                        .order
                                        .iter()
                                        .copied()
                                        .find(|&id| id != state.active_id);
                                    if let Some(oid) = other {
                                        if let Some(t) = state.tabs.get_mut(&oid) {
                                            if t.sleeping || t.wk.is_none() {
                                                t.wk = Some(spawn_tab_webview(
                                                    &window,
                                                    state.shared_ctx,
                                                    oid,
                                                    &t.url,
                                                    state.settings.background_cpu_limit,
                                                    state.dark_mode,
                                                ));
                                                t.sleeping = false;
                                            }
                                        }
                                        state.split_tab_id = Some(oid);
                                    } else {
                                        let left_id = state.active_id;
                                        create_tab(&window, &mut state, None);
                                        let right_id = state.active_id;
                                        state.active_id = left_id;
                                        state.split_tab_id = Some(right_id);
                                    }
                                }
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::ToggleCompact => {
                                state.compact_mode = !state.compact_mode;
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::TogglePalette => open_palette(&window, &mut state),
                            IpcMessage::ClosePalette => {
                                state.palette_view = None;
                            }
                            IpcMessage::PaletteReady => send_palette_data(&state),
                            IpcMessage::OpenGlance { url } => open_glance(&window, &mut state, &url),
                            IpcMessage::CloseOverlays => {
                                state.glance_view = None;
                                state.palette_view = None;
                            }
                            IpcMessage::OpenSettings => {
                                open_or_focus_settings(&window, &mut state);
                                apply_theme_to_tabs(&state);
                            }
                            IpcMessage::RequestSettings => {
                                if let Ok(json) = serde_json::to_string(&state.settings) {
                                    for tab in state.tabs.values() {
                                        if tab.url == SETTINGS_URL {
                                            if let Some(wk) = &tab.wk {
                                                eval_js(wk.page, &format!("window.__loadSettings({json});"));
                                            }
                                        }
                                    }
                                }
                                send_sync_status(&state, None, false);
                            }
                            IpcMessage::SaveSettings { settings: new_cfg } => {
                                state.dark_mode = new_cfg.dark_mode;
                                state.adblock_enabled.store(new_cfg.adblock_enabled, Ordering::Relaxed);
                                state.ram_manager.idle_timeout =
                                    std::time::Duration::from_secs(new_cfg.sleep_timeout_secs);
                                let js_ad = format!("window.__senAdblockEnabled = {};", new_cfg.adblock_enabled);
                                for tab in state.tabs.values() {
                                    if let Some(wk) = &tab.wk {
                                        eval_js(wk.page, &js_ad);
                                    }
                                }
                                state.settings = new_cfg;
                                state.settings.save();
                                apply_theme_to_tabs(&state);
                            }
                            IpcMessage::AutoImportBookmarks { passphrase } => {
                                let sources = importer::detect_local_chromium_bookmarks();
                                let mut total_bm = 0usize;
                                let mut names = Vec::new();
                                for (name, path) in sources {
                                    if let Ok(raw) = std::fs::read_to_string(&path) {
                                        let bms = importer::parse_chromium_bookmarks_json(&raw);
                                        let (_, added) = state.vault.merge(VaultData {
                                            bookmarks: bms,
                                            ..Default::default()
                                        });
                                        total_bm += added;
                                        names.push(name);
                                    }
                                }
                                if !passphrase.is_empty() {
                                    let _ = state.vault.save_encrypted(&passphrase);
                                }
                                let msg = if names.is_empty() {
                                    "No Chrome/Edge/Brave bookmarks found".to_string()
                                } else {
                                    format!("Imported {total_bm} bookmarks from {}", names.join(", "))
                                };
                                send_sync_status(&state, Some(msg), names.is_empty());
                            }
                            IpcMessage::ImportPasswordsCsv { csv, passphrase } => {
                                let creds = importer::parse_passwords_csv(&csv);
                                let (added, _) = state.vault.merge(VaultData {
                                    credentials: creds,
                                    ..Default::default()
                                });
                                if !passphrase.is_empty() {
                                    let _ = state.vault.save_encrypted(&passphrase);
                                }
                                send_sync_status(&state, Some(format!("Imported {added} passwords")), false);
                            }
                            IpcMessage::ImportBookmarksFile { content, passphrase } => {
                                let bms = if content.trim_start().starts_with('{') {
                                    importer::parse_chromium_bookmarks_json(&content)
                                } else {
                                    importer::parse_bookmarks_html(&content)
                                };
                                let (_, added) = state.vault.merge(VaultData {
                                    bookmarks: bms,
                                    ..Default::default()
                                });
                                if !passphrase.is_empty() {
                                    let _ = state.vault.save_encrypted(&passphrase);
                                }
                                send_sync_status(&state, Some(format!("Imported {added} bookmarks")), false);
                            }
                            IpcMessage::SyncRegister { server_url, email, password } => {
                                match sync::register_account(&server_url, &email, &password) {
                                    Ok(acct) => {
                                        state.account = Some(acct);
                                        send_sync_status(&state, Some("Account registered & signed in".to_string()), false);
                                    }
                                    Err(e) => send_sync_status(&state, Some(e), true),
                                }
                            }
                            IpcMessage::SyncLogin { server_url, email, password } => {
                                match sync::login_account(&server_url, &email, &password) {
                                    Ok(acct) => {
                                        state.account = Some(acct);
                                        send_sync_status(&state, Some("Signed in to Sen Account".to_string()), false);
                                    }
                                    Err(e) => send_sync_status(&state, Some(e), true),
                                }
                            }
                            IpcMessage::SyncLogout => {
                                SyncAccount::clear();
                                state.account = None;
                                send_sync_status(&state, Some("Signed out".to_string()), false);
                            }
                            IpcMessage::SyncPush { passphrase } => {
                                match &state.account {
                                    None => send_sync_status(&state, Some("Sign in first".to_string()), true),
                                    Some(acct) => {
                                        let mut data = state.vault.clone();
                                        data.settings = Some(state.settings.clone());
                                        match vault::encrypt_vault(&data, &passphrase)
                                            .and_then(|blob| sync::push_sync_blob(acct, &blob))
                                        {
                                            Ok(()) => {
                                                let _ = state.vault.save_encrypted(&passphrase);
                                                send_sync_status(&state, Some("Encrypted sync pushed to server".to_string()), false);
                                            }
                                            Err(e) => send_sync_status(&state, Some(e), true),
                                        }
                                    }
                                }
                            }
                            IpcMessage::SyncPull { passphrase } => {
                                match &state.account {
                                    None => send_sync_status(&state, Some("Sign in first".to_string()), true),
                                    Some(acct) => match sync::pull_sync_blob(acct)
                                        .and_then(|blob| vault::decrypt_vault(&blob, &passphrase))
                                    {
                                        Ok(pulled) => {
                                            if let Some(cfg) = pulled.settings.clone() {
                                                state.dark_mode = cfg.dark_mode;
                                                state.adblock_enabled.store(cfg.adblock_enabled, Ordering::Relaxed);
                                                state.settings = cfg;
                                                state.settings.save();
                                                apply_theme_to_tabs(&state);
                                            }
                                            let (c, b) = state.vault.merge(pulled);
                                            let _ = state.vault.save_encrypted(&passphrase);
                                            send_sync_status(&state, Some(format!("Pulled {c} passwords, {b} bookmarks")), false);
                                        }
                                        Err(e) => send_sync_status(&state, Some(e), true),
                                    },
                                }
                            }
                            IpcMessage::ExportSyncFile { passphrase } => {
                                let mut data = state.vault.clone();
                                data.settings = Some(state.settings.clone());
                                match vault::encrypt_vault(&data, &passphrase) {
                                    Ok(blob) => {
                                        let out_path = VaultData::vault_path()
                                            .parent()
                                            .unwrap_or_else(|| std::path::Path::new("."))
                                            .join("backup.sen-sync");
                                        match serde_json::to_string_pretty(&blob)
                                            .ok()
                                            .and_then(|s| std::fs::write(&out_path, s).ok())
                                        {
                                            Some(()) => send_sync_status(&state, Some(format!("Exported to {}", out_path.display())), false),
                                            None => send_sync_status(&state, Some("Failed to write .sen-sync file".to_string()), true),
                                        }
                                    }
                                    Err(e) => send_sync_status(&state, Some(e), true),
                                }
                            }
                            IpcMessage::ImportSyncFile { content, passphrase } => {
                                match serde_json::from_str::<EncryptedBlob>(&content)
                                    .map_err(|e| e.to_string())
                                    .and_then(|blob| vault::decrypt_vault(&blob, &passphrase))
                                {
                                    Ok(imported) => {
                                        let (c, b) = state.vault.merge(imported);
                                        let _ = state.vault.save_encrypted(&passphrase);
                                        send_sync_status(&state, Some(format!("Imported {c} passwords, {b} bookmarks")), false);
                                    }
                                    Err(e) => send_sync_status(&state, Some(e), true),
                                }
                            }
                            IpcMessage::RequestVaultView => {
                                if let Ok(json) = serde_json::to_string(&state.vault) {
                                    let js = format!("window.__renderVaultItems && window.__renderVaultItems({json});");
                                    for tab in state.tabs.values() {
                                        if tab.url == SETTINGS_URL {
                                            if let Some(wk) = &tab.wk {
                                                eval_js(wk.page, &js);
                                            }
                                        }
                                    }
                                }
                            }
                            IpcMessage::PageMeta {
                                tab_id,
                                url,
                                title,
                                favicon,
                                loading,
                            } => {
                                if let Some(tab) = state.tabs.get_mut(&tab_id) {
                                    tab.url = url;
                                    if !title.is_empty() {
                                        tab.title = title;
                                    }
                                    if !favicon.is_empty() {
                                        tab.favicon = favicon;
                                    }
                                    tab.loading = loading;
                                }
                            }
                            IpcMessage::AdBlocked => {
                                state.blocked_count += 1;
                            }
                            IpcMessage::Shortcut { key } => match key.as_str() {
                                "t" => {
                                    create_tab(&window, &mut state, None);
                                    apply_theme_to_tabs(&state);
                                }
                                "w" => {
                                    let id = state.active_id;
                                    close_tab(&window, &mut state, id);
                                }
                                "l" => {
                                    focus_hwnd(chrome.hwnd);
                                    eval_js(chrome.page, "window.__focusUrlBar();");
                                }
                                "r" => {
                                    if let Some(tab) = state.tabs.get(&state.active_id) {
                                        if let Some(wk) = &tab.wk {
                                            unsafe { (api().wk_page_reload)(wk.page) };
                                        }
                                    }
                                }
                                "sleep_tab" => sleep_inactive_tabs(&mut state, true),
                                "toggle_split" => {
                                    let _ = proxy.send_event(UserEvent::Ipc(
                                        r#"{"type":"toggle_split"}"#.to_string(),
                                    ));
                                }
                                "toggle_compact" => {
                                    let _ = proxy.send_event(UserEvent::Ipc(
                                        r#"{"type":"toggle_compact"}"#.to_string(),
                                    ));
                                }
                                "k" => {
                                    let _ = proxy.send_event(UserEvent::Ipc(
                                        r#"{"type":"toggle_palette"}"#.to_string(),
                                    ));
                                }
                                "ArrowLeft" => {
                                    if let Some(tab) = state.tabs.get(&state.active_id) {
                                        if let Some(wk) = &tab.wk {
                                            unsafe { (api().wk_page_go_back)(wk.page) };
                                        }
                                    }
                                }
                                "ArrowRight" => {
                                    if let Some(tab) = state.tabs.get(&state.active_id) {
                                        if let Some(wk) = &tab.wk {
                                            unsafe { (api().wk_page_go_forward)(wk.page) };
                                        }
                                    }
                                }
                                "next_tab" => {
                                    if state.order.len() > 1 {
                                        if let Some(idx) = state
                                            .order
                                            .iter()
                                            .position(|&id| id == state.active_id)
                                        {
                                            let next = state.order[(idx + 1) % state.order.len()];
                                            switch_tab(&window, &mut state, next);
                                        }
                                    }
                                }
                                _ => {}
                            },
                        }
                        state.sync_ui(&chrome);
                    }
                }
                UserEvent::AdBlocked => {
                    state.blocked_count += 1;
                    state.sync_ui(&chrome);
                }
            },
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_url() {
        assert_eq!(normalize_url(""), NEWTAB_URL);
        assert_eq!(normalize_url("https://github.com"), "https://github.com");
        assert_eq!(normalize_url("rust-lang.org"), "https://rust-lang.org");
        assert_eq!(
            normalize_url("rust webkit browser"),
            "https://duckduckgo.com/?q=rust+webkit+browser"
        );
    }

    #[test]
    fn test_adblock_domains() {
        assert!(adblock::is_blocked_url(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"
        ));
        assert!(adblock::is_blocked_url("https://doubleclick.net/pixel"));
        assert!(!adblock::is_blocked_url("https://github.com/webkit/webkit"));
        assert!(!adblock::is_blocked_url("not-a-url"));
    }
}
