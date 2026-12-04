#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod downloads;
mod features;
mod agent_ui;
mod single_instance;
mod input_gate;
#[path = "ui/file_dialog.rs"]
mod file_dialog;

use engine::{loading_cover::LoadingCover, webkit_ffi, workspace_store::WorkspaceStores};
use features::{adblock, agent, default_browser, history, importer, ram_manager, session, settings, sync, ublock, vault};
use history::HistoryStore;
use ram_manager::RamManager;
use settings::{BrowserSettings, SearchEngine};
use session::{DeviceSession, LocalSession, Session, SessionTab, Workspace};
use sync::SyncAccount;
use vault::{EncryptedBlob, VaultData};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, OnceLock,
};
use std::time::Instant;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::{Theme, Window, WindowBuilder},
};
use webkit_ffi::{
    api, apply_view_placements, focus_hwnd, from_wk_url, to_wk_string, ViewPlacement,
    WKClientBase, WKContextRef, WKFramePolicyListenerRef, WKNavigationActionRef,
    WKPageNavigationClientV0, WKPageConfigurationRef, WKPageRef, WKPageUIClientV6, WKScriptMessageRef, WKTypeRef, WKUserContentControllerRef, WKViewRef, WKWebsiteDataStoreRef,
    K_WK_USER_SCRIPT_INJECTION_TIME_AT_DOCUMENT_START,
};
use windows_sys::Win32::Foundation::{HWND, RECT};

const CHROME_HEIGHT: i32 = 82;
const COMPACT_CHROME_HEIGHT: i32 = 44;
const CHROME_HTML: &str = include_str!("ui/chrome.html");
const NEWTAB_HTML: &str = include_str!("ui/newtab.html");
const SETTINGS_HTML: &str = include_str!("ui/settings.html");
const PASSWORDS_HTML: &str = include_str!("ui/passwords.html");
const HISTORY_HTML: &str = include_str!("ui/history.html");
const PALETTE_HTML: &str = include_str!("ui/palette.html");
const NEWTAB_URL: &str = "sen://newtab";
const SETTINGS_URL: &str = "sen://settings";
const PASSWORDS_URL: &str = "sen://passwords";
const HISTORY_URL: &str = "sen://history";

static EVENT_PROXY: OnceLock<EventLoopProxy<UserEvent>> = OnceLock::new();
static ADBLOCK_GLOBAL: OnceLock<Arc<AtomicBool>> = OnceLock::new();
static NEXT_VIEW_ID: AtomicU64 = AtomicU64::new(1);
static WINDOW_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
const CLOSED_TABS_MAX: usize = 20;

thread_local! {
    /// Pages WebKit asked us to create (window.open); the event loop turns them into tabs.
    static POPUP_VIEWS: std::cell::RefCell<Vec<(u64, WebKitViewHandle)>> = const { std::cell::RefCell::new(Vec::new()) };
}
thread_local! {
    /// Navigation policy decisions waiting for the uBlock worker (UI thread only).
    static PENDING_NAV: std::cell::RefCell<ublock::Pending<PendingNav>> = const { std::cell::RefCell::new(ublock::Pending::new()) };
}
const NAV_DECISION_DEADLINE: std::time::Duration = std::time::Duration::from_millis(250);

struct PendingNav {
    listener: WKFramePolicyListenerRef,
    download: bool,
}

/// Answer a retained listener once and release it. A late or timed-out answer allows the navigation.
unsafe fn finish_nav(nav: PendingNav, blocked: bool) {
    let a = api();
    if blocked {
        (a.wk_frame_policy_listener_ignore)(nav.listener);
    } else if nav.download {
        (a.download)(nav.listener);
    } else {
        (a.wk_frame_policy_listener_use)(nav.listener);
    }
    (a.wk_release)(nav.listener);
}

fn sweep_pending_navs() {
    let late = PENDING_NAV.with(|p| p.borrow_mut().expire(Instant::now()));
    for nav in late {
        unsafe { finish_nav(nav, false) };
    }
}

const IPC_TOKEN_PLACEHOLDER: &str = "__SEN_IPC_TOKEN__";

#[derive(Debug)]
enum UserEvent {
    RendererStopped(u64),
    DownloadsChanged,
    Ipc { view_id: u64, message: IpcMessage, page_url: String },
    AdBlocked,
    /// uBlock worker answered a navigation policy decision.
    PolicyVerdict { id: u64, blocked: bool },
    ImportFinished(Result<CompletedImport, String>),
    AgentAction(agent::Request),
    AgentPage(agent_ui::PageRead, Result<String, String>),
    /// A URL (or empty = just raise the window) handed over by a later launch of Sen.
    OpenExternal(String),
    PopupCreated,
    ClosePage(u64),
}

#[derive(Debug, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum ImportKind {
    LocalBookmarks,
    Passwords,
    Bookmarks,
    SafariZip,
    Backup,
}

impl ImportKind {
    fn filter(self) -> Option<&'static str> {
        match self {
            Self::LocalBookmarks => None,
            Self::Passwords => Some("Password CSV\0*.csv\0\0"),
            Self::Bookmarks => Some("Bookmarks HTML or JSON\0*.html;*.htm;*.json\0\0"),
            Self::SafariZip => Some("Safari export ZIP\0*.zip\0\0"),
            Self::Backup => Some("Encrypted Sen backup\0*.sen-sync;*.json\0\0"),
        }
    }
}

#[derive(Debug)]
struct CompletedImport {
    vault: VaultData,
    settings: Option<BrowserSettings>,
    message: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum IpcMessage {
    UiReady,
    ContentReady,
    WindowDrag,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    Navigate { url: String },
    NewTab,
    CloseTab { id: u64 },
    CloseActiveTab,
    SwitchTab { id: u64 },
    SwitchWorkspace { name: String },
    OpenWorkspaces,
    CreateWorkspace { name: String },
    OpenDeviceSession { device_id: String },
    EnableAgent,
    DisableAgent,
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
    OpenPasswords,
    OpenHistory,
    HistoryReady,
    DeleteHistory { url: String },
    ClearHistory,
    QuerySuggestions { query: String },
    PasswordsReady,
    UnlockVault { passphrase: String },
    LockVault,
    SaveCredential { name: String, url: String, username: String, password: String },
    UpdateCredential { index: usize, name: String, url: String, username: String, password: String },
    DeleteCredential { index: usize },
    ImportPasswordsCsv,
    ExportPasswordsCsv,
    AutofillActive,
    RequestAutofill { #[serde(default)] action: Option<String> },
    AutofillPick { id: String },
    SetDefaultBrowser,
    DismissDefaultPrompt,
    RequestSettings,
    CancelDownload { id: u64 },
    SaveSettings { settings: BrowserSettings },
    ImportBrowserData { kind: ImportKind, passphrase: String },
    SyncRegister { server_url: String, email: String, password: String },
    SyncLogin { server_url: String, email: String, password: String },
    SyncLogout,
    SyncPush { passphrase: String },
    SyncPull { passphrase: String },
    ExportSyncFile { passphrase: String },
    RequestVaultView { passphrase: String },
    OpenNewTab { url: String, #[serde(default)] background: bool },
    /// Unsaved typed input on the page: protects the tab from auto-sleep.
    FormDirty { dirty: bool },
    PageMeta {
        title: String,
        #[serde(default)]
        favicon: String,
        loading: bool,
    },
    Shortcut { key: String },
    AdBlocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewRole {
    Chrome,
    NewTab,
    Settings,
    Passwords,
    History,
    Palette,
    Web,
    Glance,
}

impl ViewRole {
    fn allows(self, msg: &IpcMessage, user_gesture: bool) -> bool {
        use IpcMessage::*;
        match self {
            Self::Chrome => matches!(msg, UiReady | Navigate { .. } | NewTab | CloseTab { .. }
                | CloseActiveTab | SwitchTab { .. } | SwitchWorkspace { .. } | Back | Forward
                | Reload | SleepInactive | ToggleAdblock | ToggleTheme | ToggleSplit
                | ToggleCompact | TogglePalette | CloseOverlays | OpenSettings | OpenPasswords
                | AutofillActive | OpenHistory | Shortcut { .. }
                | WindowDrag | WindowMinimize | WindowToggleMaximize | WindowClose | OpenWorkspaces),
            Self::NewTab => matches!(msg, ContentReady | Navigate { .. } | QuerySuggestions { .. } | SetDefaultBrowser | DismissDefaultPrompt | Shortcut { .. } | CloseOverlays),
            Self::Settings => matches!(msg, ContentReady | RequestSettings | SaveSettings { .. }
                | ImportBrowserData { .. }
                | SyncRegister { .. } | SyncLogin { .. } | SyncLogout | SyncPush { .. } | SyncPull { .. }
                | ExportSyncFile { .. } | RequestVaultView { .. }
                | OpenNewTab { .. } | OpenPasswords | SetDefaultBrowser | Shortcut { .. } | CloseOverlays
                | CreateWorkspace { .. } | SwitchWorkspace { .. } | OpenDeviceSession { .. }
                | EnableAgent | DisableAgent | CancelDownload { .. }),
            Self::Passwords => matches!(msg, ContentReady | PasswordsReady | UnlockVault { .. }
                | LockVault | SaveCredential { .. } | UpdateCredential { .. } | DeleteCredential { .. }
                | ImportPasswordsCsv | ExportPasswordsCsv
                | OpenSettings | Shortcut { .. } | CloseOverlays),
            Self::History => matches!(msg, ContentReady | HistoryReady | Navigate { .. }
                | DeleteHistory { .. } | ClearHistory | Shortcut { .. } | CloseOverlays),
            Self::Palette => matches!(msg, ClosePalette | PaletteReady | SwitchTab { .. } | OpenNewTab { .. }
                | ToggleSplit | ToggleCompact | SleepInactive | ToggleTheme | OpenSettings
                | OpenPasswords | OpenHistory | AutofillActive),
            Self::Web => matches!(msg, PageMeta { .. } | AdBlocked | FormDirty { .. } | RequestAutofill { action: None })
                || (user_gesture && matches!(msg, RequestAutofill { .. } | AutofillPick { .. } | OpenNewTab { .. } | OpenGlance { .. } | Shortcut { .. } | CloseOverlays)),
            Self::Glance => matches!(msg, CloseOverlays),
        }
    }

    fn is_internal(self) -> bool {
        !matches!(self, Self::Web | Self::Glance)
    }
}

struct ViewClient {
    id: u64,
    /// True while the page presents the Safari-on-macOS UA (Google sign-in hosts).
    safari_ua: Cell<bool>,
    /// Filled in once the view exists; the script-message callback needs both.
    page: Cell<WKPageRef>,
    hwnd: Cell<HWND>,
    scope: usize,
    role: ViewRole,
    token: String,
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
    window_maximized: bool,
}

struct WebKitViewHandle {
    scope: usize,
    crashed: Cell<bool>,
    view: WKViewRef,
    page: WKPageRef,
    hwnd: HWND,
    layout_bounds: Cell<Option<(i32, i32, i32, i32)>>,
    loading_cover: Option<LoadingCover>,
    _nav_client: Box<WKPageNavigationClientV0>,
    _ui_client: Option<Box<WKPageUIClientV6>>,
    ucc: WKUserContentControllerRef,
    client: Box<ViewClient>,
}

impl WebKitViewHandle {
    fn plan_placement(&self, bounds: Option<(i32, i32, i32, i32)>) -> Option<ViewPlacement> {
        let changed = bounds.filter(|bounds| self.layout_bounds.get() != Some(*bounds));
        if let Some((_, _, width, height)) = changed {
            if let Some(cover) = &self.loading_cover {
                cover.resize(width, height);
            }
            self.layout_bounds.set(changed);
        }
        ViewPlacement::new(self.hwnd, changed, bounds.is_some())
    }
}

impl Drop for WebKitViewHandle {
    fn drop(&mut self) {
        downloads::unregister(self.page);
        // The page is going away: release its undecided listeners without answering them.
        let gone = PENDING_NAV.with(|p| p.borrow_mut().drop_view(self.client.id));
        for nav in gone {
            unsafe { (api().wk_release)(nav.listener) };
        }
        self.loading_cover = None;
        if !self.ucc.is_null() {
            // The callback context points into `client`; stop late messages before it is freed.
            unsafe {
                (api().wk_user_content_controller_remove_all_message_handlers)(self.ucc);
                (api().wk_release)(self.ucc);
            }
        }
        if !self.view.is_null() {
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, IsWindow};
                // WinCairo closes the page and unregisters the parent listener in WM_DESTROY.
                // Keep the native view and its client info alive until that handler completes.
                if IsWindow(self.hwnd) != 0 {
                    DestroyWindow(self.hwnd);
                }
                (api().wk_release)(self.view);
            }
        }
    }
}

/// Recently closed tabs, newest last, for Ctrl+Shift+T.
#[derive(Default)]
struct ClosedTabs(Vec<(String, String)>);

impl ClosedTabs {
    fn push(&mut self, url: &str, workspace: &str) {
        if url.is_empty() || url == NEWTAB_URL {
            return;
        }
        if self.0.len() == CLOSED_TABS_MAX {
            self.0.remove(0);
        }
        self.0.push((url.to_string(), workspace.to_string()));
    }

    fn pop(&mut self) -> Option<(String, String)> {
        self.0.pop()
    }
}

/// Tab after/before `active` in `ids` (wrapping); `ids` is the active workspace's tabs in strip order.
fn adjacent_tab(ids: &[u64], active: u64, forward: bool) -> Option<u64> {
    let pos = ids.iter().position(|&id| id == active);
    let len = ids.len();
    match (pos, forward) {
        (_, _) if len == 0 => None,
        (Some(p), true) => Some(ids[(p + 1) % len]),
        (Some(p), false) => Some(ids[(p + len - 1) % len]),
        (None, true) => Some(ids[0]),
        (None, false) => Some(ids[len - 1]),
    }
}

/// Ctrl+1..8 pick that tab, Ctrl+9 the last one (Chrome behaviour).
fn tab_index_for_digit(digit: usize, len: usize) -> Option<usize> {
    match digit {
        1..=8 if digit <= len => Some(digit - 1),
        9 if len > 0 => Some(len - 1),
        _ => None,
    }
}

/// URL to open for a launch argument: http(s)/file URLs as given, an existing path as a file URL.
fn launch_url(arg: &str) -> Option<String> {
    let trimmed = arg.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.starts_with("file://") {
        return Some(trimmed.to_string());
    }
    let path = std::path::Path::new(trimmed);
    if trimmed.is_empty() || !path.exists() {
        return None;
    }
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    Some(format!("file:///{}", path.to_string_lossy().replace('\\', "/")))
}

struct Tab {
    id: u64,
    workspace: String,
    title: String,
    url: String,
    favicon: String,
    loading: bool,
    sleeping: bool,
    /// Page reported typed-but-unsaved input (see TAB_INIT_SCRIPT); such tabs are never slept.
    form_dirty: bool,
    last_active: Instant,
    wk: Option<WebKitViewHandle>,
}

struct BrowserState {
    shared_ctx: WKContextRef,
    workspace_stores: WorkspaceStores,
    agent_connection: Option<agent::Connection>,
    tabs: HashMap<u64, Tab>,
    order: Vec<u64>,
    active_id: u64,
    focus_after_layout: bool,
    retiring_views: Vec<WebKitViewHandle>,
    import_pending: bool,
    workspaces: Vec<String>,
    active_workspace: String,
    local_session: LocalSession,
    remote_sessions: Vec<DeviceSession>,
    session_save_due: Option<Instant>,
    show_workspace_settings: bool,
    split_tab_id: Option<u64>,
    compact_mode: bool,
    window_maximized: bool,
    next_id: u64,
    adblock_enabled: Arc<AtomicBool>,
    autofill_last: HashMap<u64, Instant>,
    /// (web tab that asked to unlock, whether the passwords tab was created just for it)
    autofill_return: Option<(u64, bool)>,
    blocked_count: u64,
    dark_mode: bool,
    ram_manager: RamManager,
    settings: BrowserSettings,
    vault_bookmarks: Vec<vault::Bookmark>,
    vault_credential_count: usize,
    history: HistoryStore,
    unlocked_passphrase: Option<String>,
    failed_unlock_attempts: u32,
    unlock_locked_until: Option<Instant>,
    account: Option<SyncAccount>,
    glance_view: Option<WebKitViewHandle>,
    palette_view: Option<WebKitViewHandle>,
    closed_tabs: ClosedTabs,
}

impl BrowserState {
    fn new(shared_ctx: WKContextRef, adblock_enabled: Arc<AtomicBool>, settings: BrowserSettings) -> Self {
        let dark_mode = settings.dark_mode;
        let timeout = settings.sleep_timeout_secs;
        Self {
            shared_ctx,
            workspace_stores: WorkspaceStores::new(SyncAccount::app_dir().join("workspace-profiles")),
            agent_connection: None,
            tabs: HashMap::new(),
            order: Vec::new(),
            active_id: 0,
            focus_after_layout: false,
            retiring_views: Vec::new(),
            import_pending: false,
            workspaces: vec!["Main".to_string(), "Work".to_string(), "Dev".to_string()],
            active_workspace: "Main".to_string(),
            local_session: LocalSession::load(),
            remote_sessions: Vec::new(),
            session_save_due: None,
            show_workspace_settings: false,
            split_tab_id: None,
            compact_mode: false,
            window_maximized: false,
            next_id: 1,
            adblock_enabled,
            autofill_last: HashMap::new(),
            autofill_return: None,
            blocked_count: 0,
            dark_mode,
            ram_manager: RamManager::new(timeout),
            settings,
            vault_bookmarks: Vec::new(),
            vault_credential_count: 0,
            history: HistoryStore::load(),
            unlocked_passphrase: None,
            failed_unlock_attempts: 0,
            unlock_locked_until: None,
            account: SyncAccount::load(),
            glance_view: None,
            palette_view: None,
            closed_tabs: ClosedTabs::default(),
        }
    }

    fn is_adblock_enabled(&self) -> bool {
        self.adblock_enabled.load(Ordering::Relaxed)
    }

    fn schedule_session_save(&mut self) {
        self.session_save_due.get_or_insert_with(|| Instant::now() + std::time::Duration::from_millis(350));
    }

    fn snapshot_session(&self, include_restored: bool) -> Session {
        let workspaces = self.workspaces.iter()
            .filter(|name| include_restored || !self.local_session.is_restored(name))
            .map(|name| {
                let tabs: Vec<_> = self.order.iter().filter_map(|id| self.tabs.get(id))
                    .filter(|tab| &tab.workspace == name && session::allowed_tab_url(&tab.url))
                    .collect();
                let active = tabs.iter().position(|tab| tab.id == self.active_id)
                    .or_else(|| tabs.iter().enumerate().max_by_key(|(index, tab)| (tab.last_active, *index)).map(|(index, _)| index));
                Workspace {
                    name: name.clone(),
                    tabs: tabs.iter().map(|tab| SessionTab { url: tab.url.clone(), title: tab.title.clone() }).collect(),
                    active_tab: active,
                    split_tab: tabs.iter().position(|tab| Some(tab.id) == self.split_tab_id),
                }
            }).collect();
        let mut data = Session { workspaces, active_workspace: self.active_workspace.clone() };
        data.clean();
        data
    }

    fn save_local_session(&mut self) {
        let _p = part("save_session");
        self.session_save_due = None;
        let current = self.snapshot_session(true);
        if self.local_session.session == current {
            return;
        }
        let previous = std::mem::replace(&mut self.local_session.session, current);
        if let Err(error) = self.local_session.save() {
            self.local_session.session = previous;
            self.session_save_due = Some(Instant::now() + std::time::Duration::from_secs(3));
            eprintln!("Could not save the browser session: {error}");
        }
    }

    fn ipc_source(&self, chrome: &WebKitViewHandle, id: u64) -> Option<(ViewRole, Option<u64>)> {
        if chrome.client.id == id {
            return Some((ViewRole::Chrome, None));
        }
        for view in [&self.palette_view, &self.glance_view].into_iter().flatten() {
            if view.client.id == id {
                return Some((view.client.role, None));
            }
        }
        self.tabs.values().find_map(|tab| {
            let view = tab.wk.as_ref()?;
            (view.client.id == id).then_some((view.client.role, Some(tab.id)))
        })
    }

    fn remember_vault(&mut self, data: &VaultData) {
        self.vault_bookmarks.clone_from(&data.bookmarks);
        self.vault_credential_count = data.credentials.len();
    }

    fn merge_vault(&mut self, passphrase: &str, incoming: VaultData) -> Result<(VaultData, (usize, usize)), String> {
        let (data, counts) = VaultData::merge_encrypted(passphrase, incoming)?;
        self.remember_vault(&data);
        Ok((data, counts))
    }

    fn sync_ui(&self, chrome: &WebKitViewHandle) {
        let _p = part("sync_ui");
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
                title: if t.wk.as_ref().is_some_and(|view| view.crashed.get()) {
                    "Tab stopped · Click Reload".into()
                } else { t.title.clone() },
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
            window_maximized: self.window_maximized,
        };

        if let Ok(json) = serde_json::to_string(&state) {
            eval_js(chrome.page, &format!("window.__renderState({json});"));
        }
    }
}

unsafe fn active_page_url(page: WKPageRef) -> String {
    let url = (api().wk_page_copy_active_url)(page);
    let value = from_wk_url(url);
    if !url.is_null() {
        (api().wk_release)(url);
    }
    value
}

unsafe fn navigation_is_main_frame(action: WKNavigationActionRef) -> bool {
    let (Some(copy_frame), Some(is_main_frame)) = (
        api().wk_navigation_action_copy_target_frame_info,
        api().wk_frame_info_get_is_main_frame,
    ) else {
        return true;
    };
    let frame = copy_frame(action);
    if frame.is_null() {
        return true;
    }
    let main = is_main_frame(frame);
    (api().wk_release)(frame);
    main
}

thread_local! {
    static PERF_PARTS: std::cell::RefCell<Vec<(&'static str, f64)>> = const { std::cell::RefCell::new(Vec::new()) };
    static PERF_STATS: std::cell::RefCell<HashMap<String, (u64, f64, f64)>> = std::cell::RefCell::new(HashMap::new());
}

/// Times a section of the UI thread under SEN_PERF; the sections are listed when an event runs long.
struct Part(&'static str, Option<Instant>);

fn part(label: &'static str) -> Part {
    Part(label, perf().then(Instant::now))
}

impl Drop for Part {
    fn drop(&mut self) {
        if let Some(start) = self.1 {
            PERF_PARTS.with(|parts| parts.borrow_mut().push((self.0, start.elapsed().as_secs_f64() * 1000.0)));
        }
    }
}

/// One event-loop iteration: counts it per kind, and logs it with its sections when slower than 8 ms.
struct EventTimer(String, Instant);

impl Drop for EventTimer {
    fn drop(&mut self) {
        let ms = self.1.elapsed().as_secs_f64() * 1000.0;
        let parts = PERF_PARTS.with(|parts| std::mem::take(&mut *parts.borrow_mut()));
        if ms > 8.0 {
            let detail: Vec<String> = parts.iter().map(|(label, ms)| format!("{label}={ms:.1}")).collect();
            eprintln!("[perf {}ms] SLOW event {} {ms:.1}ms [{}]", uptime_ms(), self.0, detail.join(" "));
        }
        PERF_STATS.with(|stats| {
            let mut stats = stats.borrow_mut();
            let entry = stats.entry(std::mem::take(&mut self.0)).or_default();
            entry.0 += 1;
            entry.1 += ms;
            entry.2 = entry.2.max(ms);
        });
    }
}

fn perf_kind(event: &Event<UserEvent>) -> String {
    let text = format!("{event:?}");
    let name = |from: &str| text.find(from).map(|at| {
        text[at + from.len()..].chars().take_while(|c| c.is_alphanumeric()).collect::<String>()
    });
    match text.split(['(', ' ', '{']).next().unwrap_or("") {
        "UserEvent" => match name("message: ") {
            Some(variant) if text.contains("Ipc") => format!("Ipc::{variant}"),
            _ => name("UserEvent(").map(|v| format!("User::{v}")).unwrap_or_default(),
        },
        other => other.to_string(),
    }
}

fn print_perf_stats() {
    PERF_STATS.with(|stats| {
        let mut rows: Vec<_> = stats.borrow().iter().map(|(k, v)| (k.clone(), *v)).collect();
        rows.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1));
        eprintln!("[perf {}ms] ---- event totals (count, total ms, max ms) ----", uptime_ms());
        for (kind, (count, total, max)) in rows.into_iter().take(12) {
            eprintln!("[perf] {kind:<28} n={count:<6} total={total:8.1} max={max:6.1}");
        }
    });
}

/// SEN_PERF=1 prints timings to stderr; used to chase page-load stalls.
fn perf() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SEN_PERF").is_some())
}

fn uptime_ms() -> u128 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis()
}

unsafe fn set_user_agent(page: WKPageRef, ua: &str) {
    let wk = to_wk_string(ua);
    (api().wk_page_set_custom_user_agent)(page, wk);
    (api().wk_release)(wk);
}

/// Switch the page UA before a main-frame request leaves, and back afterwards.
unsafe fn apply_user_agent(client: &ViewClient, page: WKPageRef, action: WKNavigationActionRef, url: &str) {
    if client.role.is_internal() {
        return;
    }
    let want_safari = features::user_agent::for_url(url) == features::user_agent::MACOS_UA;
    if want_safari != client.safari_ua.get() && navigation_is_main_frame(action) {
        set_user_agent(page, features::user_agent::for_url(url));
        client.safari_ua.set(want_safari);
        if perf() {
            eprintln!("[perf {}ms] UA now {}", uptime_ms(), from_wk_string_owned((api().wk_page_copy_user_agent)(page)));
        }
    }
}

unsafe extern "C" fn on_decide_policy(
    page: WKPageRef,
    navigation_action: WKNavigationActionRef,
    listener: WKFramePolicyListenerRef,
    user_data: WKTypeRef,
    client_info: *const std::ffi::c_void,
) {
    let started = perf().then(Instant::now);
    decide_policy(page, navigation_action, listener, user_data, client_info);
    if let Some(started) = started {
        eprintln!("[perf {}ms] decide_policy took {:.2}ms", uptime_ms(), started.elapsed().as_secs_f64() * 1000.0);
    }
}

/// Parse one page message, apply the role whitelist and forward it to the event loop.
/// Messages that need a user gesture must be backed by a real native input on this view.
unsafe fn dispatch_ipc(client: &ViewClient, page: WKPageRef, raw: &str) {
    let Ok(message) = serde_json::from_str::<IpcMessage>(raw) else { return };
    let allowed = client.role.allows(&message, false)
        || (client.role.allows(&message, true) && input_gate::take_for_view(client.hwnd.get()));
    if !allowed {
        if perf() {
            eprintln!("[perf {}ms] ipc rejected (no real input) view={} {:.60}", uptime_ms(), client.id, format!("{message:?}"));
        }
        return;
    }
    let page_url = if matches!(&message, IpcMessage::PageMeta { .. }) {
        active_page_url(page)
    } else {
        String::new()
    };
    if let Some(proxy) = EVENT_PROXY.get() {
        let _ = proxy.send_event(UserEvent::Ipc { view_id: client.id, message, page_url });
    }
}

/// `window.webkit.messageHandlers.sen.postMessage(json)` from a web page (WKScriptMessageHandlerCallback).
/// `context` is the sending view's own ViewClient: every view has its own user content controller.
unsafe extern "C" fn on_script_message(message: WKScriptMessageRef, reply: WKTypeRef, context: *const std::ffi::c_void) {
    let client = &*context.cast::<ViewClient>();
    let a = api();
    // Settle the page's promise so WebKit does not hold the reply open.
    let done = to_wk_string("");
    (a.wk_completion_listener_complete)(reply, done);
    (a.wk_release)(done);

    // Our script only runs in the main frame, so anything else is a foreign frame calling the handler.
    let frame = (a.wk_script_message_get_frame_info)(message);
    let main_frame = match (frame.is_null(), a.wk_frame_info_get_is_main_frame) {
        (false, Some(is_main)) => is_main(frame),
        _ => false,
    };
    if !main_frame || client.role.is_internal() {
        return;
    }
    let body = (a.wk_script_message_get_body)(message);
    if body.is_null() || (a.wk_get_type_id)(body) != (a.wk_string_get_type_id)() {
        return;
    }
    let raw = webkit_ffi::from_wk_string(body);
    if raw.len() <= 16 * 1024 {
        dispatch_ipc(client, client.page.get(), &raw);
    }
}

unsafe fn decide_policy(
    page: WKPageRef,
    navigation_action: WKNavigationActionRef,
    listener: WKFramePolicyListenerRef,
    _user_data: WKTypeRef,
    client_info: *const std::ffi::c_void,
) {
    let client = &*client_info.cast::<ViewClient>();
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
                // Web pages use the script message handler plus native input evidence; the iframe route
                // is only for our own sen:// pages, which prove themselves with the per-view token.
                if !client.role.is_internal() {
                    return;
                }
                let mut raw = None;
                let mut token = None;
                for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
                    match k.as_ref() {
                        "msg" => raw = Some(v),
                        "token" => token = Some(v),
                        _ => {}
                    }
                }
                if token.as_deref() != Some(client.token.as_str()) {
                    return;
                }
                if let Some(raw) = raw {
                    dispatch_ipc(client, page, &raw);
                }
                return;
            }

            let t_ua = perf().then(Instant::now);
            apply_user_agent(client, page, navigation_action, &url_str);
            if let Some(t) = t_ua { eprintln!("[perf] ua step {:.2}ms", t.elapsed().as_secs_f64()*1000.0); }
            // WebKit may use an empty or synthetic URL for its in-memory HTML loads.
            let local_document = url_str.is_empty() || url_str == "about:blank" || url_str.starts_with("applewebdata:");
            if client.role.is_internal() && !local_document {
                (api().wk_frame_policy_listener_ignore)(listener);
                return;
            }
            if !client.role.is_internal() && url_str.starts_with("sen:") {
                (api().wk_frame_policy_listener_ignore)(listener);
                return;
            }
            let enabled = ADBLOCK_GLOBAL
                .get()
                .map(|f| f.load(Ordering::Relaxed))
                .unwrap_or(true);
            if enabled && web_url(&url_str) {
                let main_frame = navigation_is_main_frame(navigation_action);
                let page_url = if main_frame { String::new() } else { active_page_url(page) };
                let origin_url = if web_url(&page_url) { &page_url } else { &url_str };
                // The download decision does not depend on the verdict; blocking still wins over it.
                let download = client.role == ViewRole::Web && (api().should_download)(navigation_action);
                (api().wk_retain)(listener);
                let id = PENDING_NAV.with(|p| {
                    p.borrow_mut().insert(client.id, Instant::now() + NAV_DECISION_DEADLINE, PendingNav { listener, download })
                });
                let queued = ublock::match_navigation_async(
                    &url_str,
                    origin_url,
                    main_frame,
                    Box::new(move |blocked| {
                        if let Some(proxy) = EVENT_PROXY.get() {
                            let _ = proxy.send_event(UserEvent::PolicyVerdict { id, blocked });
                        }
                    }),
                );
                if queued {
                    return;
                }
                // Worker missing, not ready or busy: built-in list, decided right here.
                PENDING_NAV.with(|p| p.borrow_mut().answer(id));
                (api().wk_release)(listener);
                let blocked = adblock::is_blocked_url(&url_str);
                if blocked {
                    (api().wk_frame_policy_listener_ignore)(listener);
                    if let Some(proxy) = EVENT_PROXY.get() {
                        let _ = proxy.send_event(UserEvent::AdBlocked);
                    }
                    return;
                }
            }
            let t_dl = perf().then(Instant::now);
            let want_dl = client.role == ViewRole::Web && (api().should_download)(navigation_action);
            if let Some(t) = t_dl { eprintln!("[perf] should_download {:.2}ms", t.elapsed().as_secs_f64()*1000.0); }
            if want_dl {
                (api().download)(listener);
                return;
            }
        }
    }
    (api().wk_frame_policy_listener_use)(listener);
}

unsafe extern "C" fn decide_response(_: WKPageRef, response: WKTypeRef, listener: WKFramePolicyListenerRef, _: WKTypeRef, info: *const std::ffi::c_void) {
    let client = &*info.cast::<ViewClient>();
    if client.role == ViewRole::Web && !response.is_null() {
        let http = (api().copy_response)(response);
        let attachment = !http.is_null() && (api().attachment)(http);
        if !http.is_null() { (api().wk_release)(http); }
        if attachment || !(api().can_show)(response) {
            (api().download)(listener);
            return;
        }
    }
    (api().wk_frame_policy_listener_use)(listener);
}

unsafe extern "C" fn process_crashed(_: WKPageRef, info: *const std::ffi::c_void) {
    let client = &*info.cast::<ViewClient>();
    if let Some(proxy) = EVENT_PROXY.get() {
        let _ = proxy.send_event(UserEvent::RendererStopped(client.id));
    }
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

fn from_wk_string_owned(s: webkit_ffi::WKStringRef) -> String {
    let out = webkit_ffi::from_wk_string(s);
    if !s.is_null() {
        unsafe { (api().wk_release)(s) };
    }
    out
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

fn web_url(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
}

fn load_html(view: &WebKitViewHandle, html: &str) {
    let html = if matches!(view.client.role, ViewRole::NewTab | ViewRole::Settings | ViewRole::Passwords | ViewRole::History) {
        let script = format!("<script>{}</script>\n</body>", adblock::TAB_INIT_SCRIPT);
        html.replacen("</body>", &script, 1)
    } else {
        html.to_string()
    };
    let wk_html = to_wk_string(&html.replace(IPC_TOKEN_PLACEHOLDER, &view.client.token));
    let wk_base = unsafe {
        let c = std::ffi::CString::new("about:blank").unwrap();
        (api().wk_url_create_with_utf8_cstring)(c.as_ptr())
    };
    unsafe {
        (api().wk_page_load_html_string)(view.page, wk_html, wk_base);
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
        if let Some(t) = state.tabs.get(&id).filter(|tab| tab.workspace == state.active_workspace) {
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
    for b in &state.vault_bookmarks {
        items.push(PaletteItem {
            title: b.title.clone(),
            kind: "Bookmark".to_string(),
            action: "url".to_string(),
            tab_id: None,
            url: Some(b.url.clone()),
            cmd: None,
        });
    }
    for h in state.history.entries.iter().take(25) {
        items.push(PaletteItem {
            title: h.title.clone(),
            kind: "History".to_string(),
            action: "url".to_string(),
            tab_id: None,
            url: Some(h.url.clone()),
            cmd: None,
        });
    }
    let cmds = [
        ("Open History (Ctrl+H)", "open_history"),
        ("Open Password Manager (sen://passwords)", "open_passwords"),
        ("Autofill Saved Password (Ctrl+Shift+F)", "autofill_active"),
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
        focus_active_tab(state);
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
        std::ptr::null(),
        bounds,
        None,
        ViewRole::Palette,
        state.settings.background_cpu_limit,
        std::ptr::null(),
    );
    load_html(&pv, &themed_html(PALETTE_HTML, state.dark_mode));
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
        state.workspace_stores.store(&state.active_workspace),
        bounds,
        Some(adblock::TAB_INIT_SCRIPT),
        ViewRole::Glance,
        state.settings.background_cpu_limit,
        std::ptr::null(),
    );
    load_url(gv.page, url);
    focus_hwnd(gv.hwnd);
    state.glance_view = Some(gv);
}

fn layout_views(window: &Window, chrome: &WebKitViewHandle, state: &mut BrowserState) {
    let _p = part("layout_views");
    let cb = chrome_bounds_for(window, state.compact_mode);
    let mut placements = Vec::with_capacity(state.tabs.len() + state.retiring_views.len() + 1);
    placements.extend(chrome.plan_placement(Some((cb.left, cb.top, cb.right - cb.left, cb.bottom - cb.top))));

    let full = content_bounds_for(window, state.compact_mode);
    let w = (full.right - full.left).max(2);
    let h = (full.bottom - full.top).max(1);
    let split_id = state.split_tab_id.filter(|id| {
        *id != state.active_id
            && state.tabs.get(id).is_some_and(|tab| tab.workspace == state.active_workspace)
    });
    state.split_tab_id = split_id;

    for (&id, tab) in &state.tabs {
        let Some(view) = &tab.wk else { continue };
        let bounds = if id == state.active_id {
            let width = if split_id.is_some() { w / 2 } else { w };
            Some((full.left, full.top, width, h))
        } else if Some(id) == split_id {
            let half = w / 2;
            Some((full.left + half, full.top, w - half, h))
        } else {
            None
        };
        placements.extend(view.plan_placement(bounds));
    }
    placements.extend(state.retiring_views.iter().filter_map(|view| view.plan_placement(None)));
    apply_view_placements(&placements);
    state.retiring_views.clear();
    if std::mem::take(&mut state.focus_after_layout) {
        focus_active_tab(state);
    }
}

/// Builds a view. `related` is the configuration WebKit hands to createNewPage (window.open); null builds a fresh one.
fn create_webkit_view(
    parent_hwnd: HWND,
    shared_ctx: WKContextRef,
    store: WKWebsiteDataStoreRef,
    bounds: RECT,
    init_script: Option<&str>,
    role: ViewRole,
    bg_cpu_limit: f64,
    related: WKPageConfigurationRef,
) -> WebKitViewHandle {
    let a = api();
    unsafe {
        let client = Box::new(ViewClient {
            id: NEXT_VIEW_ID.fetch_add(1, Ordering::Relaxed),
            safari_ua: Cell::new(false),
            page: Cell::new(std::ptr::null()),
            hwnd: Cell::new(std::ptr::null_mut()),
            scope: store as usize,
            role,
            token: role.is_internal().then(|| format!("{:032x}", rand::random::<u128>())).unwrap_or_default(),
        });
        let owned = related.is_null();
        let (cfg, prefs) = if owned {
            let cfg = (a.wk_page_configuration_create)();
            (a.wk_page_configuration_set_context)(cfg, shared_ctx);
            if !store.is_null() {
                (a.wk_page_configuration_set_website_data_store)(cfg, store);
            }
            (a.wk_page_configuration_set_background_cpu_limit)(cfg, bg_cpu_limit);
            let prefs = (a.wk_preferences_create)();
            if perf() {
                // SEN_PERF_PREFS="MediaSource=1,Autoplay=0": experiment with media preferences.
                for pair in std::env::var("SEN_PERF_PREFS").unwrap_or_default().split(',') {
                    if let Some((name, value)) = pair.split_once('=') {
                        if let Some((_, Some(set))) = a.wk_preferences_set_bool.iter().find(|(n, _)| *n == name) {
                            set(prefs, value == "1");
                            eprintln!("[perf] pref {name}={value}");
                        }
                    }
                }
            }
            (a.wk_page_configuration_set_preferences)(cfg, prefs);
            (cfg, prefs)
        } else {
            // Borrowed from the opener: same data store and opener link.
            (related, std::ptr::null())
        };

        // Always a controller of its own, so the message handler context identifies this view.
        let ucc = (a.wk_user_content_controller_create)();
        if let Some(script_src) = init_script {
            let wk_src = to_wk_string(&script_src.replace(IPC_TOKEN_PLACEHOLDER, &client.token));
            let user_script = (a.wk_user_script_create_with_source)(
                wk_src,
                K_WK_USER_SCRIPT_INJECTION_TIME_AT_DOCUMENT_START,
                true,
            );
            (a.wk_user_content_controller_add_user_script)(ucc, user_script);
            (a.wk_release)(user_script);
            (a.wk_release)(wk_src);
        }
        if role == ViewRole::Web && perf() {
            let probe = include_str!("features/perf_probe.js")
                .replace("__SEN_H264__", if std::env::var_os("SEN_PERF_H264").is_some() { "true" } else { "false" });
            let wk_src = to_wk_string(&probe);
            let user_script = (a.wk_user_script_create_with_source)(wk_src, K_WK_USER_SCRIPT_INJECTION_TIME_AT_DOCUMENT_START, true);
            (a.wk_user_content_controller_add_user_script)(ucc, user_script);
            (a.wk_release)(user_script);
            (a.wk_release)(wk_src);
        }
        if !role.is_internal() {
            let name = to_wk_string("sen");
            (a.wk_user_content_controller_add_script_message_handler)(
                ucc, name, on_script_message, (&*client as *const ViewClient).cast(),
            );
            (a.wk_release)(name);
        }
        (a.wk_page_configuration_set_user_content_controller)(cfg, ucc);

        let view = (a.wk_view_create)(bounds, cfg, parent_hwnd);
        // Without this WebKit never treats the view as in a window, so media (YouTube video) cannot start loading.
        (a.wk_view_set_is_in_window)(view, true);
        let page = (a.wk_view_get_page)(view);
        let hwnd = (a.wk_view_get_window)(view);
        client.page.set(page);
        client.hwnd.set(hwnd);

        let nav_client = Box::new(WKPageNavigationClientV0 {
            base: WKClientBase {
                version: 0,
                client_info: (&*client as *const ViewClient).cast(),
            },
            decide_policy_for_navigation_action: Some(on_decide_policy),
            response: Some(decide_response),
            before_crash: [std::ptr::null(); 13],
            process_crashed: Some(process_crashed),
            _reserved: [std::ptr::null(); 9],
        });
        (a.wk_page_set_page_navigation_client)(page, &*nav_client);
        let ui_client = (role == ViewRole::Web).then(|| {
            let ui = Box::new(WKPageUIClientV6::new((&*client as *const ViewClient).cast(), on_page_close, on_create_new_page));
            (a.wk_page_set_page_ui_client)(page, &*ui);
            ui
        });

        if owned {
            (a.wk_release)(prefs);
            (a.wk_release)(cfg);
        }

        if !role.is_internal() {
            if perf() {
                eprintln!("[perf {}ms] default UA: {}", uptime_ms(), from_wk_string_owned((a.wk_page_copy_user_agent)(page)));
            }
            set_user_agent(page, features::user_agent::WINDOWS_UA);
        }
        if role == ViewRole::Web { downloads::register(page, store as usize); }
        WebKitViewHandle {
            scope: store as usize,
            crashed: Cell::new(false),
            view,
            page,
            hwnd,
            layout_bounds: Cell::new(None),
            loading_cover: None,
            _nav_client: nav_client,
            _ui_client: ui_client,
            ucc,
            client,
        }
    }
}

/// window.open / form target=_blank: becomes a tab sharing the opener's configuration.
unsafe extern "C" fn on_create_new_page(
    _page: WKPageRef,
    configuration: WKPageConfigurationRef,
    _action: WKNavigationActionRef,
    _features: *const std::ffi::c_void,
    client_info: *const std::ffi::c_void,
) -> WKPageRef {
    let opener = &*client_info.cast::<ViewClient>();
    let hwnd = WINDOW_HWND.load(Ordering::Relaxed) as HWND;
    if opener.role != ViewRole::Web || configuration.is_null() || hwnd.is_null() {
        return std::ptr::null();
    }
    let offscreen = RECT { left: -800, top: 0, right: 0, bottom: 600 };
    let view = create_webkit_view(hwnd, std::ptr::null(), opener.scope as WKWebsiteDataStoreRef, offscreen, Some(adblock::TAB_INIT_SCRIPT), ViewRole::Web, 0.0, configuration);
    let page = view.page;
    POPUP_VIEWS.with(|list| list.borrow_mut().push((opener.id, view)));
    if let Some(proxy) = EVENT_PROXY.get() {
        let _ = proxy.send_event(UserEvent::PopupCreated);
    }
    (api().retain)(page) // WebKit adopts this reference
}

unsafe extern "C" fn on_page_close(_page: WKPageRef, client_info: *const std::ffi::c_void) {
    let client = &*client_info.cast::<ViewClient>();
    if let Some(proxy) = EVENT_PROXY.get() {
        let _ = proxy.send_event(UserEvent::ClosePage(client.id));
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
    store: WKWebsiteDataStoreRef,
    url: &str,
    bg_cpu_limit: f64,
    dark_mode: bool,
) -> WebKitViewHandle {
    let _p = part("spawn_tab_webview");
    let role = match url {
        NEWTAB_URL => ViewRole::NewTab,
        SETTINGS_URL => ViewRole::Settings,
        PASSWORDS_URL => ViewRole::Passwords,
        HISTORY_URL => ViewRole::History,
        _ => ViewRole::Web,
    };
    let bounds = content_bounds(window);
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    // Keep each new view outside the client area until the layout commits.
    let initial_bounds = RECT { left: -width.max(1), right: 0, ..bounds };
    let mut wk = create_webkit_view(
        window.hwnd() as HWND,
        shared_ctx,
        store,
        initial_bounds,
        (role == ViewRole::Web).then_some(adblock::TAB_INIT_SCRIPT),
        role,
        bg_cpu_limit,
        std::ptr::null(),
    );
    match role {
        ViewRole::NewTab | ViewRole::Settings | ViewRole::Passwords | ViewRole::History => {
            let settings = role == ViewRole::Settings;
            wk.loading_cover = LoadingCover::new(wk.hwnd, width, height, dark_mode, settings);
            let template = match role {
                ViewRole::Settings => SETTINGS_HTML,
                ViewRole::Passwords => PASSWORDS_HTML,
                ViewRole::History => HISTORY_HTML,
                _ => NEWTAB_HTML,
            };
            load_html(&wk, &themed_html(template, dark_mode));
        }
        _ => load_url(wk.page, url),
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
    if trimmed == PASSWORDS_URL {
        return PASSWORDS_URL.to_string();
    }
    if trimmed == HISTORY_URL {
        return HISTORY_URL.to_string();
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
    open_tab(window, state, target, true);
}

/// Host-only title for a tab that has not loaded yet.
fn sleeping_tab_title(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_else(|| url.to_string())
}

/// `activate = false` adds a sleeping tab to the strip; it loads when the user switches to it.
fn open_tab(window: &Window, state: &mut BrowserState, target: Option<&str>, activate: bool) {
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

    // Background tabs stay asleep (no view) until switch_tab wakes them, like restored tabs.
    let wk = activate.then(|| spawn_tab_webview(
        window,
        state.shared_ctx,
        state.workspace_stores.store(&state.active_workspace),
        &initial_url,
        state.settings.background_cpu_limit,
        state.dark_mode,
    ));
    let title = if initial_url == NEWTAB_URL {
        "New Tab".to_string()
    } else if initial_url == SETTINGS_URL {
        "Settings".to_string()
    } else if initial_url == PASSWORDS_URL {
        "Passwords".to_string()
    } else if initial_url == HISTORY_URL {
        "History".to_string()
    } else if !activate {
        sleeping_tab_title(&initial_url)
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
        sleeping: wk.is_none(),
        form_dirty: false,
        last_active: Instant::now(),
        wk,
    };

    state.tabs.insert(tab_id, tab);
    state.order.push(tab_id);
    if activate {
        state.active_id = tab_id;
        state.focus_after_layout = true;
    }
}

/// Register a window.open page as a foreground tab in the opener's workspace.
fn adopt_popup(state: &mut BrowserState, opener_view: u64, wk: WebKitViewHandle) {
    let workspace = state.tabs.values()
        .find(|tab| tab.wk.as_ref().is_some_and(|view| view.client.id == opener_view))
        .map_or_else(|| state.active_workspace.clone(), |tab| tab.workspace.clone());
    let id = state.next_id;
    state.next_id += 1;
    state.tabs.insert(id, Tab {
        id,
        workspace: workspace.clone(),
        title: "New Tab".to_string(),
        url: "about:blank".to_string(),
        favicon: String::new(),
        loading: true,
        sleeping: false,
        form_dirty: false,
        last_active: Instant::now(),
        wk: Some(wk),
    });
    state.order.push(id);
    if workspace == state.active_workspace {
        state.active_id = id;
        state.focus_after_layout = true;
    }
}

fn workspace_tab_ids(state: &BrowserState) -> Vec<u64> {
    state.order.iter().copied().filter(|id| state.tabs[id].workspace == state.active_workspace).collect()
}

fn reopen_closed_tab(window: &Window, state: &mut BrowserState) {
    let Some((url, workspace)) = state.closed_tabs.pop() else { return };
    if workspace != state.active_workspace && state.workspaces.contains(&workspace) {
        select_workspace(window, state, workspace);
    }
    create_tab(window, state, Some(&url));
}

fn switch_tab(window: &Window, state: &mut BrowserState, target_id: u64) {
    if !state.tabs.contains_key(&target_id) || state.active_id == target_id {
        return;
    }
    if let Some(prev) = state.tabs.get_mut(&state.active_id) {
        prev.last_active = Instant::now();
    }
    let shared_ctx = state.shared_ctx;
    let cpu_limit = state.settings.background_cpu_limit;
    let dark_mode = state.dark_mode;
    if let Some(next) = state.tabs.get_mut(&target_id) {
        next.last_active = Instant::now();
        if next.sleeping || next.wk.is_none() {
            let store = state.workspace_stores.store(&next.workspace);
            next.wk = Some(spawn_tab_webview(window, shared_ctx, store, &next.url, cpu_limit, dark_mode));
            next.sleeping = false;
        }
    }
    let previous_id = state.active_id;
    state.active_id = target_id;
    state.focus_after_layout = true;
    let target_workspace = &state.tabs[&target_id].workspace;
    if state.active_workspace != *target_workspace {
        state.active_workspace.clone_from(target_workspace);
        state.split_tab_id = None;
        state.glance_view = None;
        hibernate_other_workspaces(state);
    } else if state.split_tab_id == Some(target_id) {
        state.split_tab_id = state.tabs.contains_key(&previous_id).then_some(previous_id);
    }
}

fn focus_active_tab(state: &BrowserState) {
    if let Some(view) = state.tabs.get(&state.active_id).and_then(|tab| tab.wk.as_ref()) {
        focus_hwnd(view.hwnd);
    }
}

fn close_tab(window: &Window, state: &mut BrowserState, target_id: u64) {
    let Some(pos) = state.order.iter().position(|&id| id == target_id) else {
        return;
    };
    state.order.remove(pos);
    if state.autofill_return.is_some_and(|(id, _)| id == target_id) {
        state.autofill_return = None;
    }
    if let Some(tab) = state.tabs.get(&target_id) {
        state.closed_tabs.push(&tab.url, &tab.workspace);
    }
    if state.split_tab_id == Some(target_id) {
        state.split_tab_id = None;
    }
    state.retiring_views.extend(state.tabs.remove(&target_id).and_then(|tab| tab.wk));
    if state.active_id == target_id {
        let (before, after) = state.order.split_at(pos);
        let next = after.iter().chain(before.iter().rev()).copied()
            .find(|id| state.tabs[id].workspace == state.active_workspace);
        if let Some(next_id) = next {
            switch_tab(window, state, next_id);
        } else {
            create_tab(window, state, Some(NEWTAB_URL));
        }
    }
}

fn hibernate_other_workspaces(state: &mut BrowserState) {
    for tab in state.tabs.values_mut() {
        // Switching workspace must not stop music or drop typed text; those tabs stay alive (hidden).
        if tab.workspace != state.active_workspace && tab.url != NEWTAB_URL && !tab.sleeping && !tab_is_busy(tab) {
            state.retiring_views.extend(tab.wk.take());
            tab.sleeping = true;
            tab.loading = false;
        }
    }
}

/// Playing audio / in a call, or holding unsaved typed input.
fn tab_is_busy(tab: &Tab) -> bool {
    tab.form_dirty || tab.wk.as_ref().is_some_and(|view| webkit_ffi::page_is_playing_or_capturing(view.page))
}

/// `force_all_background` is the user's "sleep all": it ignores the idle timeout but, like the
/// timer, never touches busy tabs (silent data loss is worse than a few MB of RAM).
fn sleep_inactive_tabs(state: &mut BrowserState, force_all_background: bool, memory_load: Option<u32>) {
    let now = Instant::now();
    let facts: Vec<ram_manager::TabFacts> = state.tabs.iter().map(|(&id, tab)| ram_manager::TabFacts {
        id,
        is_active: id == state.active_id || Some(id) == state.split_tab_id,
        is_sleeping: tab.sleeping,
        is_newtab: tab.url == NEWTAB_URL,
        busy: tab_is_busy(tab),
        idle: now.saturating_duration_since(tab.last_active),
    }).collect();
    let ids: Vec<u64> = if force_all_background {
        facts.iter().filter(|t| t.evictable()).map(|t| t.id).collect()
    } else {
        state.ram_manager.tabs_to_sleep(memory_load, &facts)
    };
    for id in ids {
        if let Some(tab) = state.tabs.get_mut(&id) {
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
        let role = match url.as_str() {
            NEWTAB_URL => ViewRole::NewTab,
            SETTINGS_URL => ViewRole::Settings,
            PASSWORDS_URL => ViewRole::Passwords,
            HISTORY_URL => ViewRole::History,
            _ => ViewRole::Web,
        };
        let reuse_view = role == ViewRole::Web
            && tab.wk.as_ref().is_some_and(|view| view.client.role == ViewRole::Web);
        tab.url = url.clone();
        tab.form_dirty = false; // user navigated away on purpose; PageMeta would see the same URL
        tab.last_active = Instant::now();
        tab.title = match role {
            ViewRole::NewTab => "New Tab".to_string(),
            ViewRole::Settings => "Settings".to_string(),
            ViewRole::Passwords => "Passwords".to_string(),
            ViewRole::History => "History".to_string(),
            _ => url.clone(),
        };
        tab.favicon.clear();
        if !reuse_view {
            let store = state.workspace_stores.store(&tab.workspace);
            let view = spawn_tab_webview(window, shared_ctx, store, &url, cpu_limit, dark_mode);
            state.retiring_views.extend(tab.wk.replace(view));
            state.focus_after_layout = true;
            tab.sleeping = false;
        } else if let Some(wk) = &tab.wk {
            load_url(wk.page, &url);
        }
    }
}

fn open_or_focus_internal(window: &Window, state: &mut BrowserState, url: &str) {
    if let Some(&existing_id) = state
        .order
        .iter()
        .find(|&&id| state.tabs.get(&id).is_some_and(|t| t.url == url && t.workspace == state.active_workspace))
    {
        switch_tab(window, state, existing_id);
        return;
    }
    create_tab(window, state, Some(url));
}

fn open_or_focus_settings(window: &Window, state: &mut BrowserState) {
    open_or_focus_internal(window, state, SETTINGS_URL);
}

fn open_or_focus_passwords(window: &Window, state: &mut BrowserState) {
    open_or_focus_internal(window, state, PASSWORDS_URL);
}

fn open_or_focus_history(window: &Window, state: &mut BrowserState) {
    open_or_focus_internal(window, state, HISTORY_URL);
}

fn send_history_state(state: &BrowserState) {
    let json = serde_json::json!({
        "dark_mode": state.dark_mode,
        "entries": state.history.entries,
    });
    let js = format!("window.__renderHistory && window.__renderHistory({json});");
    for tab in state.tabs.values() {
        if tab.url == HISTORY_URL {
            if let Some(wk) = &tab.wk {
                eval_js(wk.page, &js);
            }
        }
    }
}

fn try_auto_pull_on_unlock(state: &mut BrowserState, passphrase: &str) {
    let Some(account) = state.account.clone() else {
        return;
    };
    if account.server_url == "local" || account.server_url.is_empty() {
        return;
    }
    if let Ok((version, Some(pulled))) = pull_remote_vault(&account, passphrase) {
        let mut devices = pulled.tab_sessions.clone();
        session::clean_devices(&mut devices);
        if state.merge_vault(passphrase, pulled).is_ok() {
            state.remote_sessions = devices;
            if let Some(acct) = &mut state.account {
                acct.settings_version = Some(version);
                acct.save();
            }
        }
    }
}

/// Merge remote into local for a credentials-only push while keeping the server's settings and device sessions.
fn prepare_auto_push(mut local: VaultData, remote: Option<VaultData>, fallback_settings: BrowserSettings) -> VaultData {
    let (settings, tab_sessions) = match remote {
        Some(remote) => {
            let (settings, tab_sessions) = (remote.settings.clone(), remote.tab_sessions.clone());
            local.merge(remote);
            (settings, tab_sessions)
        }
        None => (None, Vec::new()),
    };
    local.settings = Some(settings.unwrap_or(fallback_settings));
    local.tab_sessions = tab_sessions;
    local
}

fn spawn_auto_push_vault(state: &BrowserState, passphrase: &str) {
    let Some(account) = state.account.clone() else {
        return;
    };
    if account.server_url == "local" || account.server_url.is_empty() {
        return;
    }
    let pass = passphrase.to_string();
    let fallback_settings = state.settings.clone();
    std::thread::spawn(move || {
        let Ok(local) = VaultData::open(&pass) else {
            return;
        };
        let Ok((version, remote)) = pull_remote_vault(&account, &pass) else {
            return;
        };
        let local = prepare_auto_push(local, remote, fallback_settings);
        if let Ok(blob) = vault::encrypt_vault(&local, &pass) {
            let _ = sync::push_sync_blob(&account, &blob, version);
        }
    });
}

fn mutate_unlocked_vault<F: FnOnce(&mut VaultData) -> bool>(state: &mut BrowserState, f: F) {
    let Some(pass) = state.unlocked_passphrase.clone() else {
        send_passwords_state(state, Some("Vault is locked."));
        return;
    };
    if let Ok(mut data) = VaultData::open(&pass) {
        if f(&mut data) && data.save_with_passphrase(&pass).is_ok() {
            state.remember_vault(&data);
            send_passwords_state(state, None);
            spawn_auto_push_vault(state, &pass);
        }
    }
}

fn send_passwords_state(state: &BrowserState, lock_error: Option<&str>) {
    let payload_js = if let Some(pass) = state.unlocked_passphrase.as_deref() {
        match VaultData::open(pass) {
            Ok(data) => {
                let json = serde_json::json!({
                    "dark_mode": state.dark_mode,
                    "credentials": data.credentials,
                });
                format!("window.__renderPasswords && window.__renderPasswords({json});")
            }
            Err(err) => {
                let err_json = serde_json::to_string(&err).unwrap_or_else(|_| "\"Locked\"".into());
                format!("window.__setVaultLocked && window.__setVaultLocked({err_json});")
            }
        }
    } else {
        let err_json = serde_json::to_string(lock_error.unwrap_or("")).unwrap_or_else(|_| "\"\"".into());
        format!("window.__setVaultLocked && window.__setVaultLocked({err_json});")
    };

    for tab in state.tabs.values() {
        if tab.url == PASSWORDS_URL {
            if let Some(wk) = &tab.wk {
                eval_js(wk.page, &payload_js);
            }
        }
    }
}

fn show_autofill_popup(state: &BrowserState, tab_id: u64) {
    let Some(tab) = state.tabs.get(&tab_id) else {
        return;
    };
    let Some(wk) = &tab.wk else {
        return;
    };
    if wk.client.role != ViewRole::Web {
        return;
    }
    if let Some(script) =
        features::autofill::build_popup_script(&tab.url, state.unlocked_passphrase.as_deref())
    {
        eval_js(wk.page, &script);
    }
}

fn autofill_tab(state: &BrowserState, tab_id: u64, cred_id: Option<&str>) {
    let Some(pass) = state.unlocked_passphrase.as_deref() else {
        return;
    };
    let Some(tab) = state.tabs.get(&tab_id) else {
        return;
    };
    let Some(wk) = &tab.wk else {
        return;
    };
    if wk.client.role != ViewRole::Web {
        return;
    }
    if let Some(script) = features::autofill::build_direct_fill_script(&tab.url, pass, cred_id) {
        eval_js(wk.page, &script);
    }
}

fn autofill_active_tab(window: &Window, state: &mut BrowserState) {
    if state.unlocked_passphrase.is_none() {
        open_or_focus_passwords(window, state);
        return;
    }
    autofill_tab(state, state.active_id, None);
}

fn select_workspace(window: &Window, state: &mut BrowserState, name: String) {
    if state.active_workspace == name || !state.workspaces.contains(&name) {
        return;
    }
    state.active_workspace = name;
    state.split_tab_id = None;
    state.glance_view = None;
    hibernate_other_workspaces(state);
    let target = state.order.iter().copied()
        .filter(|id| state.tabs[id].workspace == state.active_workspace)
        .max_by_key(|id| (state.tabs[id].last_active, *id));
    if let Some(id) = target {
        switch_tab(window, state, id);
    } else {
        create_tab(window, state, Some(NEWTAB_URL));
    }
}

fn insert_session_workspace(state: &mut BrowserState, name: &str, workspace: Workspace)
    -> (Option<u64>, Option<u64>)
{
    let first = state.next_id;
    let count = workspace.tabs.len();
    let active = workspace.active_tab.filter(|index| *index < count);
    let split = workspace.split_tab.filter(|index| *index < count);
    let now = Instant::now();
    let inactive = now.checked_sub(std::time::Duration::from_secs(1)).unwrap_or(now);
    for (index, tab) in workspace.tabs.into_iter().enumerate() {
        let id = state.next_id;
        state.next_id += 1;
        state.order.push(id);
        state.tabs.insert(id, Tab {
            id,
            workspace: name.to_string(),
            title: if tab.title.is_empty() { tab.url.clone() } else { tab.title },
            url: tab.url,
            favicon: String::new(),
            loading: false,
            sleeping: true,
            form_dirty: false,
            last_active: if Some(index) == active { now } else { inactive },
            wk: None,
        });
    }
    (active.map(|index| first + index as u64), split.map(|index| first + index as u64))
}

fn activate_session_tabs(window: &Window, state: &mut BrowserState, active: Option<u64>, split: Option<u64>) {
    if let Some(id) = active {
        switch_tab(window, state, id);
    } else {
        create_tab(window, state, Some(NEWTAB_URL));
    }
    if let Some(tab) = split.and_then(|id| state.tabs.get_mut(&id)) {
        tab.wk = Some(spawn_tab_webview(
            window, state.shared_ctx, state.workspace_stores.store(&tab.workspace), &tab.url,
            state.settings.background_cpu_limit, state.dark_mode,
        ));
        tab.sleeping = false;
        state.split_tab_id = Some(tab.id);
    }
}

fn restore_local_session(window: &Window, state: &mut BrowserState) {
    let saved = state.local_session.session.clone();
    if saved.workspaces.is_empty() {
        create_tab(window, state, None);
        state.schedule_session_save();
        return;
    }
    state.workspaces = saved.workspaces.iter().map(|ws| ws.name.clone()).collect();
    state.active_workspace = saved.active_workspace;
    let mut active_tabs = (None, None);
    for workspace in saved.workspaces {
        let name = workspace.name.clone();
        let tabs = insert_session_workspace(state, &name, workspace);
        if name == state.active_workspace {
            active_tabs = tabs;
        }
    }
    activate_session_tabs(window, state, active_tabs.0, active_tabs.1);
}

fn open_device_session(window: &Window, state: &mut BrowserState, id: &str) -> Result<String, String> {
    let device = state.remote_sessions.iter().find(|device| device.id == id)
        .cloned().ok_or("Pull Sync to load this device's current tabs")?;
    let device_name = if device.name.is_empty() { "Other device" } else { &device.name };
    let copies = device.session.workspaces.into_iter().map(|workspace| {
        let base = format!("{} · {device_name}", workspace.name);
        let existing = state.local_session.source_copy(id, &workspace.name).map(str::to_owned);
        (workspace, base, existing)
    }).collect::<Vec<_>>();
    let additions = copies.iter().filter(|(_, _, existing)| existing.is_none()).count();
    if state.workspaces.len() + additions > session::MAX_WORKSPACES {
        return Err("This copy would exceed the workspace limit".into());
    }
    let mut destination = None;
    for (mut workspace, base, existing) in copies {
        let is_active = workspace.name == device.session.active_workspace;
        let source = session::WorkspaceSource { device_id: id.to_owned(), workspace: workspace.name.clone() };
        if let Some(name) = existing {
            let present = state.tabs.values().filter(|tab| tab.workspace == name)
                .map(|tab| tab.url.clone()).collect::<std::collections::HashSet<_>>();
            workspace.retain_new_web_tabs(present);
            insert_session_workspace(state, &name, workspace);
            if is_active || destination.is_none() {
                destination = Some((name, None));
            }
            continue;
        }
        let mut suffix = 1;
        let name = loop {
            let tail = if suffix == 1 { String::new() } else { format!(" ({suffix})") };
            let prefix: String = base.chars().take(session::MAX_WORKSPACE_NAME - tail.len()).collect();
            let candidate = format!("{prefix}{tail}");
            if !state.workspaces.iter().any(|name| name.to_lowercase() == candidate.to_lowercase()) {
                break candidate;
            }
            suffix += 1;
        };
        let tabs = insert_session_workspace(state, &name, workspace);
        state.workspaces.push(name.clone());
        state.local_session.workspace_sources.insert(name.clone(), source);
        if is_active || destination.is_none() {
            destination = Some((name, Some(tabs)));
        }
    }
    let (name, tabs) = destination.ok_or("This device has no saved workspaces")?;
    if let Some((active, split)) = tabs {
        state.active_workspace = name;
        state.split_tab_id = None;
        state.glance_view = None;
        hibernate_other_workspaces(state);
        activate_session_tabs(window, state, active, split);
    } else {
        select_workspace(window, state, name);
    }
    Ok(format!("Opened workspaces from {device_name}"))
}

#[derive(Serialize)]
struct DeviceSessionInfo<'a> {
    id: &'a str,
    name: &'a str,
    workspaces: usize,
    tabs: usize,
}

#[derive(Serialize)]
struct SyncStatusPayload<'a> {
    cred_count: usize,
    bm_count: usize,
    account_email: String,
    server_url: String,
    default_server_url: Option<String>,
    device_name: String,
    toast: Option<String>,
    is_error: bool,
    workspaces: &'a [String],
    active_workspace: &'a str,
    tab_devices: Vec<DeviceSessionInfo<'a>>,
}

fn send_sync_status(state: &BrowserState, toast: Option<String>, is_error: bool) {
    let payload = SyncStatusPayload {
        cred_count: state.vault_credential_count,
        bm_count: state.vault_bookmarks.len(),
        account_email: state.account.as_ref().map(|a| a.email.clone()).unwrap_or_default(),
        server_url: state.account.as_ref().map(|a| a.server_url.clone()).unwrap_or_default(),
        default_server_url: sync::default_server_url(),
        device_name: state
            .account
            .as_ref()
            .map(|a| a.device_name.clone())
            .unwrap_or_else(sync::current_device_name),
        toast,
        is_error,
        workspaces: &state.workspaces,
        active_workspace: &state.active_workspace,
        tab_devices: state.remote_sessions.iter().filter(|device| device.id != state.local_session.device_id)
            .map(|device| DeviceSessionInfo {
                id: &device.id,
                name: &device.name,
                workspaces: device.session.workspaces.len(),
                tabs: device.session.workspaces.iter().map(|workspace| workspace.tabs.len()).sum(),
            }).collect(),
    };
    if let Ok(json) = serde_json::to_string(&payload) {
        let js = format!("window.__updateSyncStatus && window.__updateSyncStatus({json});");
        for tab in state.tabs.values() {
            if let Some(wk) = tab.wk.as_ref().filter(|wk| wk.client.role == ViewRole::Settings) {
                eval_js(wk.page, &js);
                let connection = state.agent_connection.as_ref();
                let applies = connection.filter(|grant| {
                    grant.workspace == tab.workspace && tab.workspace == state.active_workspace
                });
                let agent = serde_json::json!({
                    "activeWorkspace": state.active_workspace,
                    "sharedWorkspace": connection.map(|grant| grant.workspace.as_str()),
                    "port": applies.map(|grant| grant.port),
                    "token": applies.map(|grant| grant.token.as_str()),
                    "scriptPath": applies.map(|_| agent_ui::adapter_path()),
                    "temporaryStore": state.workspace_stores.is_ephemeral(&tab.workspace),
                });
                eval_js(wk.page, &format!("window.__updateAgentStatus?.({agent});"));
            }
        }
    }
}

fn update_download_views(state: &BrowserState) {
    for view in state.tabs.values().filter_map(|tab| tab.wk.as_ref()).filter(|v| v.client.role == ViewRole::Settings) {
        let rows = downloads::rows(view.scope);
        eval_js(view.page, &format!("window.__downloads?.({rows});"));
    }
}

fn sync_settings_tabs(state: &BrowserState) {
    if let Ok(json) = serde_json::to_string(&state.settings) {
        let js = format!("window.__loadSettings && window.__loadSettings({json});");
        for tab in state.tabs.values() {
            if let Some(wk) = tab.wk.as_ref().filter(|wk| wk.client.role == ViewRole::Settings) {
                eval_js(wk.page, &js);
            }
        }
    }
}

fn apply_settings(state: &mut BrowserState, config: BrowserSettings) -> Result<(), String> {
    config.save()?;
    state.dark_mode = config.dark_mode;
    state.adblock_enabled.store(config.adblock_enabled, Ordering::Relaxed);
    state.ram_manager.idle_timeout = std::time::Duration::from_secs(config.sleep_timeout_secs);
    let script = format!("window.__senAdblockEnabled = {};", config.adblock_enabled);
    for wk in state.tabs.values().filter_map(|tab| tab.wk.as_ref()).chain(state.glance_view.as_ref()) {
        eval_js(wk.page, &script);
    }
    state.settings = config;
    apply_theme_to_tabs(state);
    Ok(())
}

fn report_sync_result(state: &BrowserState, result: Result<String, String>) {
    match result {
        Ok(message) => send_sync_status(state, Some(message), false),
        Err(error) => send_sync_status(state, Some(error), true),
    }
}

fn report_import(state: &BrowserState, result: Result<String, String>) {
    let (message, failed) = match result {
        Ok(message) => (message, false),
        Err(message) => (message, true),
    };
    if let Ok(message) = serde_json::to_string(&message) {
        let script = format!("window.__setImportStatus?.({message}, {failed});");
        for view in state.tabs.values().filter_map(|tab| tab.wk.as_ref())
            .filter(|view| view.client.role == ViewRole::Settings)
        {
            eval_js(view.page, &script);
        }
    }
    send_sync_status(state, None, false);
}

fn run_browser_import(
    kind: ImportKind,
    file: Option<&std::path::Path>,
    passphrase: &str,
) -> Result<CompletedImport, String> {
    let imported = if let Some(path) = file {
        match kind {
            ImportKind::Passwords => VaultData {
                credentials: importer::parse_passwords_csv(&importer::read_export(path)?)?,
                ..Default::default()
            },
            ImportKind::Bookmarks => {
                let content = importer::read_export(path)?;
                let bookmarks = if content.trim_start().starts_with('{')
                    || path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                {
                    importer::parse_chromium_bookmarks_json(&content)?
                } else {
                    importer::parse_bookmarks_html(&content)
                };
                VaultData { bookmarks, ..Default::default() }
            }
            ImportKind::SafariZip => importer::read_safari_export(path)?,
            ImportKind::Backup => {
                let content = importer::read_export(path)?;
                let blob: EncryptedBlob = serde_json::from_str(&content)
                    .map_err(|_| "Invalid encrypted Sen backup".to_string())?;
                vault::decrypt_vault(&blob, passphrase)?
            }
            ImportKind::LocalBookmarks => return Err("Unexpected file for auto-import".into()),
        }
    } else {
        let sources = importer::detect_local_chromium_bookmarks();
        if sources.is_empty() {
            return Err("No Chrome, Edge or Brave bookmark profiles were found".into());
        }
        let mut bookmarks = Vec::new();
        let mut files_read = 0;
        for (_, path) in sources {
            if let Ok(items) = importer::read_export(&path)
                .and_then(|text| importer::parse_chromium_bookmarks_json(&text))
            {
                files_read += 1;
                bookmarks.extend(items);
            }
        }
        if files_read == 0 {
            return Err("Could not read bookmarks from the detected profiles".into());
        }
        VaultData { bookmarks, ..Default::default() }
    };
    if imported.credentials.is_empty() && imported.bookmarks.is_empty() && imported.settings.is_none() {
        return Err(match kind {
            ImportKind::Passwords => "No passwords with a URL were found in the CSV",
            ImportKind::Bookmarks | ImportKind::LocalBookmarks => "No HTTP or HTTPS bookmarks were found",
            ImportKind::SafariZip => "No supported bookmarks or passwords were found in the Safari export",
            ImportKind::Backup => "The backup is empty",
        }.into());
    }
    let settings = imported.settings.clone();
    let (vault, (passwords, bookmarks)) = VaultData::merge_encrypted(passphrase, imported)?;
    Ok(CompletedImport {
        vault,
        settings,
        message: if passwords == 0 && bookmarks == 0 && !matches!(kind, ImportKind::Backup) {
            "The selected items are already in your vault".to_string()
        } else {
            format!("Imported {passwords} passwords and {bookmarks} bookmarks")
        },
    })
}

fn pull_remote_vault(account: &SyncAccount, passphrase: &str) -> Result<(i64, Option<VaultData>), String> {
    let (version, blob) = sync::pull_sync_blob(account)?;
    let data = blob.as_ref().map(|blob| vault::decrypt_vault(blob, passphrase)).transpose()?;
    Ok((version, data))
}

fn apply_theme_to_tabs(state: &BrowserState) {
    let _p = part("apply_theme");
    let js = if state.dark_mode {
        "document.documentElement.classList.remove('light');"
    } else {
        "document.documentElement.classList.add('light');"
    };
    for tab in state.tabs.values() {
        if tab.url == NEWTAB_URL || tab.url == SETTINGS_URL || tab.url == PASSWORDS_URL || tab.url == HISTORY_URL {
            if let Some(wk) = &tab.wk {
                if let Some(cover) = &wk.loading_cover {
                    cover.set_theme(state.dark_mode);
                }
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

/// WebKit prints verbose media/renderer logs to stderr, which is slow on a console and useless to users.
/// Point stderr (inherited by the WebKit child processes) at NUL unless SEN_PERF or SEN_LOG is set.
fn silence_stderr() {
    use windows_sys::Win32::Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Console::{SetStdHandle, STD_ERROR_HANDLE};
    if std::env::var_os("SEN_PERF").is_some() || std::env::var_os("SEN_LOG").is_some() {
        return;
    }
    let name: Vec<u16> = "NUL".encode_utf16().chain(std::iter::once(0)).collect();
    let inherit = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: std::ptr::null_mut(), bInheritHandle: 1 };
    unsafe {
        let nul = CreateFileW(name.as_ptr(), GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, &inherit, OPEN_EXISTING, 0, std::ptr::null_mut());
        if nul != INVALID_HANDLE_VALUE {
            SetStdHandle(STD_ERROR_HANDLE, nul);
        }
    }
}

fn main() {
    silence_stderr();
    let launch = std::env::args().nth(1).and_then(|arg| launch_url(&arg));
    let _single_instance = match single_instance::acquire(|url| {
        // The proxy exists a moment after the lock is taken.
        for _ in 0..100 {
            if let Some(proxy) = EVENT_PROXY.get() {
                let _ = proxy.send_event(UserEvent::OpenExternal(url));
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }) {
        single_instance::Role::Secondary => {
            if single_instance::send(launch.as_deref().unwrap_or("")) {
                return;
            }
            None // the running instance did not answer: start normally
        }
        role => Some(role),
    };
    ublock::start();
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    input_gate::install();
    let _ = EVENT_PROXY.set(proxy.clone());

    let loaded_settings = BrowserSettings::load();
    let adblock_flag = Arc::new(AtomicBool::new(loaded_settings.adblock_enabled));
    let _ = ADBLOCK_GLOBAL.set(Arc::clone(&adblock_flag));

    let window = WindowBuilder::new()
        .with_title("Sen Browser")
        .with_window_icon(build_lotus_window_icon())
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_theme(Some(if loaded_settings.dark_mode { Theme::Dark } else { Theme::Light }))
        .with_visible(false)
        .with_inner_size(LogicalSize::new(1240.0, 800.0))
        .with_min_inner_size(LogicalSize::new(640.0, 480.0))
        .build(&event_loop)
        .expect("Failed to create window");
    WINDOW_HWND.store(window.hwnd() as isize, Ordering::Relaxed);
    let shared_ctx = unsafe { (api().wk_context_create)() };
    webkit_ffi::tune_context(shared_ctx);
    downloads::install(shared_ctx, window.hwnd() as HWND);

    let chrome = create_webkit_view(
        window.hwnd() as HWND,
        shared_ctx,
        std::ptr::null(),
        chrome_bounds(&window),
        None,
        ViewRole::Chrome,
        loaded_settings.background_cpu_limit,
        std::ptr::null(),
    );
    load_html(&chrome, CHROME_HTML);

    let mut state = BrowserState::new(shared_ctx, adblock_flag, loaded_settings);
    restore_local_session(&window, &mut state);
    if let Some(url) = &launch {
        create_tab(&window, &mut state, Some(url));
    }
    apply_theme_to_tabs(&state);
    layout_views(&window, &chrome, &mut state);
    window.set_visible(true);
    window.set_focus();
    focus_active_tab(&state);

    let mut last_ram_check = Instant::now();
    let mut last_gc: Option<Instant> = None;
    let mut last_perf_print = Instant::now();

    event_loop.run(move |event, _, control_flow| {
        sweep_pending_navs();
        *control_flow = ControlFlow::WaitUntil(Instant::now() + std::time::Duration::from_secs(30));
        if let (Some(due), ControlFlow::WaitUntil(wake)) = (PENDING_NAV.with(|p| p.borrow().next_deadline()), &mut *control_flow) {
            *wake = (*wake).min(due);
        }
        let _timer = perf().then(|| EventTimer(perf_kind(&event), Instant::now()));
        if perf() && last_perf_print.elapsed().as_secs() >= 10 {
            last_perf_print = Instant::now();
            print_perf_stats();
        }

        if state.session_save_due.is_some_and(|due| Instant::now() >= due) {
            state.save_local_session();
        }

        if last_ram_check.elapsed().as_secs() >= 30 {
            last_ram_check = Instant::now();
            let memory_load = ram_manager::memory_load_percent();
            if state.settings.auto_sleep_tabs {
                sleep_inactive_tabs(&mut state, false, memory_load);
                state.sync_ui(&chrome);
            }
            if memory_load.is_some_and(|load| load >= ram_manager::PRESSURE_LOAD_PCT)
                && ram_manager::gc_due(&mut last_gc, Instant::now())
            {
                webkit_ffi::collect_garbage(state.shared_ctx);
            }
        }

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                state.save_local_session();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                layout_views(&window, &chrome, &mut state);
                let maximized = window.is_maximized();
                if maximized != state.window_maximized {
                    state.window_maximized = maximized;
                    state.sync_ui(&chrome);
                }
            }
            Event::UserEvent(user_event) => match user_event {
                UserEvent::Ipc { view_id, message, page_url } => {
                    if perf() {
                        eprintln!("[perf {}ms] ipc view={view_id} {:.110}", uptime_ms(), format!("{message:?}"));
                    }
                    if let Some((role, tab_id)) = state.ipc_source(&chrome, view_id) {
                        let inactive_source = tab_id.and_then(|id| state.tabs.get(&id))
                            .is_some_and(|tab| tab.workspace != state.active_workspace);
                        if inactive_source && matches!(&message, IpcMessage::Navigate { .. }
                            | IpcMessage::OpenNewTab { .. } | IpcMessage::OpenGlance { .. }
                            | IpcMessage::Shortcut { .. } | IpcMessage::CreateWorkspace { .. }
                            | IpcMessage::SwitchWorkspace { .. } | IpcMessage::OpenDeviceSession { .. })
                        {
                            return;
                        }
                        if role == ViewRole::Palette && !matches!(&message, IpcMessage::PaletteReady) {
                            state.palette_view = None;
                            focus_active_tab(&state);
                        }
                        let msg = match message {
                            IpcMessage::Shortcut { key } => match key.as_str() {
                                "t" | "n" => IpcMessage::NewTab,
                                "w" => IpcMessage::CloseActiveTab,
                                "r" => IpcMessage::Reload,
                                "sleep_tab" => IpcMessage::SleepInactive,
                                "toggle_split" => IpcMessage::ToggleSplit,
                                "toggle_compact" => IpcMessage::ToggleCompact,
                                "k" => IpcMessage::TogglePalette,
                                "ArrowLeft" => IpcMessage::Back,
                                "ArrowRight" => IpcMessage::Forward,
                                _ => IpcMessage::Shortcut { key },
                            },
                            other => other,
                        };
                        let previous_theme = state.dark_mode;
                        let updates_session = matches!(&msg,
                            IpcMessage::Navigate { .. } | IpcMessage::NewTab | IpcMessage::OpenNewTab { .. }
                            | IpcMessage::CloseTab { .. } | IpcMessage::CloseActiveTab
                            | IpcMessage::SwitchTab { .. } | IpcMessage::SwitchWorkspace { .. }
                            | IpcMessage::CreateWorkspace { .. } | IpcMessage::OpenDeviceSession { .. }
                            | IpcMessage::ToggleSplit);
                        match msg {
                            IpcMessage::UiReady => {}
                            IpcMessage::ContentReady => {
                                if let Some(tab) = tab_id.and_then(|id| state.tabs.get_mut(&id)) {
                                    if let Some(view) = tab.wk.as_mut() {
                                        if let Some(cover) = view.loading_cover.take() {
                                            cover.reveal();
                                        }
                                        if view.client.role == ViewRole::NewTab {
                                            let show = !state.settings.dismiss_default_prompt
                                                && !default_browser::is_default_browser();
                                            let js = format!("window.__setDefaultPrompt && window.__setDefaultPrompt({{\"show\":{show}}});");
                                            eval_js(view.page, &js);
                                        }
                                    }
                                }
                            }
                            IpcMessage::WindowDrag => {
                                use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
                                if unsafe { GetAsyncKeyState(VK_LBUTTON.into()) } < 0 {
                                    let _ = window.drag_window();
                                }
                            }
                            IpcMessage::WindowMinimize => window.set_minimized(true),
                            IpcMessage::WindowToggleMaximize => window.set_maximized(!window.is_maximized()),
                            IpcMessage::WindowClose => {
                                state.save_local_session();
                                *control_flow = ControlFlow::Exit;
                                return;
                            }
                            IpcMessage::Navigate { url } => {
                                if let Some(id) = tab_id {
                                    switch_tab(&window, &mut state, id);
                                }
                                navigate_active(&window, &mut state, &url);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::NewTab => {
                                create_tab(&window, &mut state, None);
                                apply_theme_to_tabs(&state);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::OpenNewTab { url, background } => {
                                if !web_url(&url) { return; }
                                open_tab(&window, &mut state, Some(&url), !background);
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
                                select_workspace(&window, &mut state, name);
                                layout_views(&window, &chrome, &mut state);
                                send_sync_status(&state, None, false);
                            }
                            IpcMessage::OpenWorkspaces => {
                                state.show_workspace_settings = true;
                                open_or_focus_settings(&window, &mut state);
                                layout_views(&window, &chrome, &mut state);
                                send_sync_status(&state, None, false);
                                if let Some(view) = state.tabs.get(&state.active_id).and_then(|tab| tab.wk.as_ref()) {
                                    eval_js(view.page, "window.__openWorkspaceManager?.();");
                                }
                            }
                            IpcMessage::CreateWorkspace { name } => {
                                let name = name.trim().to_string();
                                let result = if !session::valid_workspace_name(&name) {
                                    Err("Enter a workspace name of 1 to 64 characters".to_string())
                                } else if state.workspaces.iter().any(|ws| ws.to_lowercase() == name.to_lowercase()) {
                                    Err("A workspace with this name already exists".to_string())
                                } else if state.workspaces.len() >= session::MAX_WORKSPACES {
                                    Err("Workspace limit reached".to_string())
                                } else {
                                    state.workspaces.push(name.clone());
                                    select_workspace(&window, &mut state, name.clone());
                                    layout_views(&window, &chrome, &mut state);
                                    Ok(format!("Opened workspace {name}"))
                                };
                                report_sync_result(&state, result);
                            }
                            IpcMessage::OpenDeviceSession { device_id } => {
                                let result = open_device_session(&window, &mut state, &device_id);
                                layout_views(&window, &chrome, &mut state);
                                report_sync_result(&state, result);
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
                                if let Some(tab) = state.tabs.get_mut(&state.active_id) {
                                    if tab.wk.as_ref().is_some_and(|view| view.crashed.get()) {
                                        let store = state.workspace_stores.store(&tab.workspace);
                                        let replacement = spawn_tab_webview(&window, state.shared_ctx, store, &tab.url,
                                            state.settings.background_cpu_limit, state.dark_mode);
                                        state.retiring_views.extend(tab.wk.replace(replacement));
                                        state.focus_after_layout = true;
                                        layout_views(&window, &chrome, &mut state);
                                    } else if let Some(wk) = &tab.wk {
                                        unsafe { (api().wk_page_reload)(wk.page) };
                                    }
                                }
                            }
                            IpcMessage::SleepInactive => {
                                sleep_inactive_tabs(&mut state, true, None);
                            }
                            IpcMessage::ToggleAdblock => {
                                let mut config = state.settings.clone();
                                config.adblock_enabled = !state.is_adblock_enabled();
                                if let Err(error) = apply_settings(&mut state, config) {
                                    report_sync_result(&state, Err(error));
                                }
                            }
                            IpcMessage::ToggleTheme => {
                                let mut config = state.settings.clone();
                                config.dark_mode = !state.dark_mode;
                                if let Err(error) = apply_settings(&mut state, config) {
                                    report_sync_result(&state, Err(error));
                                }
                            }
                            IpcMessage::ToggleSplit => {
                                if state.split_tab_id.is_some() {
                                    state.split_tab_id = None;
                                } else {
                                    let other = state
                                        .order
                                        .iter()
                                        .copied()
                                        .find(|id| *id != state.active_id && state.tabs[id].workspace == state.active_workspace);
                                    if let Some(oid) = other {
                                        if let Some(t) = state.tabs.get_mut(&oid) {
                                            if t.sleeping || t.wk.is_none() {
                                                t.wk = Some(spawn_tab_webview(
                                                    &window,
                                                    state.shared_ctx,
                                                    state.workspace_stores.store(&t.workspace),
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
                            IpcMessage::OpenGlance { url } => {
                                if web_url(&url) { open_glance(&window, &mut state, &url); }
                            }
                            IpcMessage::CloseOverlays => {
                                let had_overlay = state.glance_view.is_some() || state.palette_view.is_some();
                                state.glance_view = None;
                                if role != ViewRole::Glance {
                                    state.palette_view = None;
                                }
                                if had_overlay && state.palette_view.is_none() {
                                    focus_active_tab(&state);
                                }
                            }
                            IpcMessage::OpenSettings => {
                                open_or_focus_settings(&window, &mut state);
                                apply_theme_to_tabs(&state);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::OpenPasswords => {
                                open_or_focus_passwords(&window, &mut state);
                                apply_theme_to_tabs(&state);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::OpenHistory => {
                                open_or_focus_history(&window, &mut state);
                                apply_theme_to_tabs(&state);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::HistoryReady => {
                                send_history_state(&state);
                            }
                            IpcMessage::DeleteHistory { url } => {
                                state.history.entries.retain(|e| e.url != url);
                                state.history.save();
                                send_history_state(&state);
                            }
                            IpcMessage::ClearHistory => {
                                state.history.entries.clear();
                                state.history.save();
                                send_history_state(&state);
                            }
                            IpcMessage::QuerySuggestions { query } => {
                                let mut items: Vec<serde_json::Value> = state
                                    .history
                                    .search(&query, 6)
                                    .into_iter()
                                    .map(|e| serde_json::json!({ "title": e.title, "url": e.url, "kind": "History" }))
                                    .collect();
                                let q = query.trim().to_ascii_lowercase();
                                for b in &state.vault_bookmarks {
                                    if items.len() >= 8 {
                                        break;
                                    }
                                    if (q.is_empty()
                                        || b.title.to_ascii_lowercase().contains(&q)
                                        || b.url.to_ascii_lowercase().contains(&q))
                                        && !items.iter().any(|it| it["url"].as_str() == Some(&b.url))
                                    {
                                        items.push(serde_json::json!({ "title": b.title, "url": b.url, "kind": "Bookmark" }));
                                    }
                                }
                                let payload = serde_json::json!({ "items": items });
                                let js = format!("window.__renderSuggestions && window.__renderSuggestions({payload});");
                                if let Some(view) = tab_id.and_then(|id| state.tabs.get(&id)).and_then(|t| t.wk.as_ref()) {
                                    eval_js(view.page, &js);
                                }
                            }
                            IpcMessage::PasswordsReady => {
                                send_passwords_state(&state, None);
                            }
                            IpcMessage::UnlockVault { passphrase } => {
                                let now = Instant::now();
                                if let Some(secs) = state
                                    .unlock_locked_until
                                    .filter(|&until| now < until)
                                    .map(|until| (until - now).as_secs().max(1))
                                {
                                    send_passwords_state(&state, Some(&format!("Too many failed attempts. Wait {secs}s.")));
                                } else {
                                    state.unlock_locked_until = None;
                                    match VaultData::open(&passphrase) {
                                        Ok(mut data) => {
                                            state.failed_unlock_attempts = 0;
                                            state.unlocked_passphrase = Some(passphrase.clone());
                                            if data.backfill_ids() {
                                                let _ = data.save_with_passphrase(&passphrase);
                                            }
                                            state.remember_vault(&data);
                                            try_auto_pull_on_unlock(&mut state, &passphrase);
                                            send_passwords_state(&state, None);
                                            // Return to the page that asked for the unlock and show the picker.
                                            if let Some((web_id, close_pw)) = state.autofill_return.take() {
                                                if state.tabs.contains_key(&web_id) {
                                                    switch_tab(&window, &mut state, web_id);
                                                    if close_pw {
                                                        if let Some(pw_id) = tab_id {
                                                            close_tab(&window, &mut state, pw_id);
                                                        }
                                                    }
                                                    layout_views(&window, &chrome, &mut state);
                                                    state.autofill_last.insert(web_id, Instant::now());
                                                    show_autofill_popup(&state, web_id);
                                                }
                                            }
                                        }
                                        Err(err) => {
                                            state.failed_unlock_attempts += 1;
                                            if state.failed_unlock_attempts >= 5 {
                                                state.unlock_locked_until = Some(now + std::time::Duration::from_secs(30));
                                                send_passwords_state(&state, Some("Too many failed attempts. Locked for 30s."));
                                            } else {
                                                send_passwords_state(&state, Some(&err));
                                            }
                                        }
                                    }
                                }
                            }
                            IpcMessage::LockVault => {
                                state.unlocked_passphrase = None;
                                send_passwords_state(&state, None);
                            }
                            IpcMessage::SaveCredential { name, url, username, password } => {
                                mutate_unlocked_vault(&mut state, |data| {
                                    data.credentials.push(vault::SavedCredential::new(
                                        name,
                                        url,
                                        username,
                                        password,
                                    ));
                                    true
                                });
                            }
                            IpcMessage::UpdateCredential { index, name, url, username, password } => {
                                mutate_unlocked_vault(&mut state, |data| {
                                    if let Some(existing) = data.credentials.get_mut(index) {
                                        if existing.id.is_empty() {
                                            existing.id = format!("{:032x}", rand::random::<u128>());
                                        }
                                        existing.name = name;
                                        existing.url = url;
                                        existing.username = username;
                                        existing.password = password;
                                        existing.updated_at = vault::now_unix_secs();
                                        existing.deleted = false;
                                        true
                                    } else {
                                        false
                                    }
                                });
                            }
                            IpcMessage::DeleteCredential { index } => {
                                mutate_unlocked_vault(&mut state, |data| {
                                    data.soft_delete_credential(index)
                                });
                            }
                            IpcMessage::ImportPasswordsCsv => {
                                if let Some(pass) = state.unlocked_passphrase.clone() {
                                    let result: Result<Option<String>, String> = (|| {
                                        let Some(path) = file_dialog::open_file(window.hwnd() as HWND, "CSV files (*.csv)\0*.csv\0\0")? else {
                                            return Ok(None);
                                        };
                                        let text = importer::read_export(&path)?;
                                        let mut creds = importer::parse_passwords_csv(&text)?;
                                        // updated_at 0 loses to any existing entry in merge(), so imports never overwrite.
                                        for c in &mut creds { c.updated_at = 0; }
                                        let count = creds.len();
                                        let imported = VaultData { credentials: creds, ..Default::default() };
                                        let (_, (added, _)) = state.merge_vault(&pass, imported)?;
                                        send_passwords_state(&state, None);
                                        spawn_auto_push_vault(&state, &pass);
                                        Ok(Some(format!("Imported {added} new passwords ({count} rows parsed). Remember to delete the CSV file.")))
                                    })();
                                    let notice = match result {
                                        Ok(Some(m)) => Some((m, false)),
                                        Ok(None) => None,
                                        Err(e) => Some((e, true)),
                                    };
                                    if let Some((msg, err)) = notice {
                                        if let Ok(msg_js) = serde_json::to_string(&msg) {
                                            let script = format!("window.__setPasswordsNotice?.({msg_js}, {err});");
                                            for tab in state.tabs.values().filter(|t| t.url == PASSWORDS_URL) {
                                                if let Some(wk) = &tab.wk { eval_js(wk.page, &script); }
                                            }
                                        }
                                    }
                                } else {
                                    send_passwords_state(&state, Some("Vault is locked."));
                                }
                            }
                            IpcMessage::ExportPasswordsCsv => {
                                if let Some(pass) = state.unlocked_passphrase.clone() {
                                    let result: Result<Option<String>, String> = (|| {
                                        let data = VaultData::open(&pass)?;
                                        let Some(path) = file_dialog::save_csv(window.hwnd() as HWND)? else {
                                            return Ok(None);
                                        };
                                        let csv = importer::export_passwords_csv(&data.credentials);
                                        std::fs::write(&path, csv).map_err(|e| format!("Cannot write CSV: {e}"))?;
                                        let active_count = data.credentials.iter().filter(|c| !c.deleted).count();
                                        Ok(Some(format!("Exported {active_count} passwords to {}", path.display())))
                                    })();
                                    let notice = match result {
                                        Ok(Some(m)) => Some((m, false)),
                                        Ok(None) => None,
                                        Err(e) => Some((e, true)),
                                    };
                                    if let Some((msg, err)) = notice {
                                        if let Ok(msg_js) = serde_json::to_string(&msg) {
                                            let script = format!("window.__setPasswordsNotice?.({msg_js}, {err});");
                                            for tab in state.tabs.values().filter(|t| t.url == PASSWORDS_URL) {
                                                if let Some(wk) = &tab.wk { eval_js(wk.page, &script); }
                                            }
                                        }
                                    }
                                } else {
                                    send_passwords_state(&state, Some("Vault is locked."));
                                }
                            }
                            IpcMessage::AutofillActive => {
                                autofill_active_tab(&window, &mut state);
                                layout_views(&window, &chrome, &mut state);
                            }
                            IpcMessage::RequestAutofill { action } => {
                                match action.as_deref() {
                                    Some(action) => {
                                        if action == "unlock" {
                                            let existed = state.tabs.values().any(|t| t.url == PASSWORDS_URL && t.workspace == state.active_workspace);
                                            state.autofill_return = tab_id.map(|id| (id, !existed));
                                        }
                                        open_or_focus_passwords(&window, &mut state);
                                        layout_views(&window, &chrome, &mut state);
                                    }
                                    None => {
                                        // Throttle: each popup request runs PBKDF2 on the UI thread.
                                        if let Some(id) = tab_id {
                                            let recent = state.autofill_last.get(&id)
                                                .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1));
                                            if !recent {
                                                state.autofill_last.insert(id, Instant::now());
                                                show_autofill_popup(&state, id);
                                            }
                                        }
                                    }
                                }
                            }
                            IpcMessage::AutofillPick { id } => {
                                if let Some(tab_id) = tab_id {
                                    autofill_tab(&state, tab_id, Some(&id));
                                }
                            }
                            IpcMessage::RequestSettings => {
                                update_download_views(&state);
                                sync_settings_tabs(&state);
                                send_sync_status(&state, None, false);
                                let is_def = default_browser::is_default_browser();
                                let def_js = format!("window.__setDefaultStatus && window.__setDefaultStatus({{\"is_default\":{is_def}}});");
                                for tab in state.tabs.values() {
                                    if tab.url == SETTINGS_URL {
                                        if let Some(wk) = &tab.wk {
                                            eval_js(wk.page, &def_js);
                                        }
                                    }
                                }
                                if std::mem::take(&mut state.show_workspace_settings) {
                                    if let Some(view) = tab_id.and_then(|id| state.tabs.get(&id)).and_then(|tab| tab.wk.as_ref()) {
                                        eval_js(view.page, "window.__openWorkspaceManager?.();");
                                    }
                                }
                            }
                            IpcMessage::SetDefaultBrowser => {
                                match default_browser::request_set_default_browser() {
                                    Ok(()) => {
                                        let is_def = default_browser::is_default_browser();
                                        let def_js = format!("window.__setDefaultStatus && window.__setDefaultStatus({{\"is_default\":{is_def}}});");
                                        for tab in state.tabs.values() {
                                            if tab.url == SETTINGS_URL {
                                                if let Some(wk) = &tab.wk {
                                                    eval_js(wk.page, &def_js);
                                                }
                                            }
                                        }
                                    }
                                    Err(err) => report_sync_result(&state, Err(err)),
                                }
                            }
                            IpcMessage::DismissDefaultPrompt => {
                                state.settings.dismiss_default_prompt = true;
                                let _ = state.settings.save();
                                for tab in state.tabs.values() {
                                    if tab.url == NEWTAB_URL {
                                        if let Some(wk) = &tab.wk {
                                            eval_js(wk.page, "window.__setDefaultPrompt && window.__setDefaultPrompt({\"show\":false});");
                                        }
                                    }
                                }
                            }
                            IpcMessage::EnableAgent => {
                                if tab_id == Some(state.active_id) {
                                    match agent_ui::start(state.active_workspace.clone(), proxy.clone()) {
                                        Ok(connection) => {
                                            state.agent_connection = Some(connection);
                                            send_sync_status(&state, None, false);
                                        }
                                        Err(error) => send_sync_status(&state, Some(format!("Cannot start local agent access: {error}")), true),
                                    }
                                }
                            }
                            IpcMessage::CancelDownload { id } => {
                                if tab_id == Some(state.active_id) {
                                    if let Some(view) = state.tabs.get(&state.active_id).and_then(|tab| tab.wk.as_ref()) {
                                        downloads::cancel(view.scope, id);
                                    }
                                }
                            }
                            IpcMessage::DisableAgent => {
                                if tab_id == Some(state.active_id) {
                                    state.agent_connection = None;
                                    send_sync_status(&state, None, false);
                                }
                            }
                            IpcMessage::SaveSettings { settings: new_cfg } => {
                                if let Err(error) = apply_settings(&mut state, new_cfg) {
                                    report_sync_result(&state, Err(error));
                                    sync_settings_tabs(&state);
                                }
                            }
                            IpcMessage::ImportBrowserData { kind, passphrase } => {
                                if state.import_pending {
                                    report_import(&state, Err("An import is already running".into()));
                                    return;
                                }
                                if passphrase.is_empty() {
                                    report_import(&state, Err("Enter your vault passphrase before importing".into()));
                                    return;
                                }
                                let file = match kind.filter() {
                                    Some(filter) => match file_dialog::open_file(window.hwnd() as HWND, filter) {
                                        Ok(Some(path)) => Some(path),
                                        Ok(None) => return,
                                        Err(error) => {
                                            report_import(&state, Err(error));
                                            return;
                                        }
                                    },
                                    None => None,
                                };
                                state.import_pending = true;
                                report_import(&state, Ok("Importing and encrypting locally…".into()));
                                let started = std::thread::Builder::new().name("sen-import".into()).spawn(move || {
                                    let result = run_browser_import(kind, file.as_deref(), &passphrase);
                                    if let Some(proxy) = EVENT_PROXY.get() {
                                        let _ = proxy.send_event(UserEvent::ImportFinished(result));
                                    }
                                });
                                if let Err(error) = started {
                                    state.import_pending = false;
                                    report_import(&state, Err(format!("Cannot start import: {error}")));
                                }
                            }
                            IpcMessage::SyncRegister { server_url, email, password } => {
                                match sync::register_account(&server_url, &email, &password) {
                                    Ok(acct) => {
                                        state.account = Some(acct);
                                        state.remote_sessions.clear();
                                        send_sync_status(&state, Some("Account registered & signed in".to_string()), false);
                                    }
                                    Err(e) => send_sync_status(&state, Some(e), true),
                                }
                            }
                            IpcMessage::SyncLogin { server_url, email, password } => {
                                match sync::login_account(&server_url, &email, &password) {
                                    Ok(acct) => {
                                        state.account = Some(acct);
                                        state.remote_sessions.clear();
                                        if let Some(pass) = state.unlocked_passphrase.clone() {
                                            try_auto_pull_on_unlock(&mut state, &pass);
                                            send_passwords_state(&state, None);
                                        }
                                        send_sync_status(&state, Some("Signed in to Sen Account".to_string()), false);
                                    }
                                    Err(e) => send_sync_status(&state, Some(e), true),
                                }
                            }
                            IpcMessage::SyncLogout => {
                                SyncAccount::clear();
                                state.account = None;
                                state.remote_sessions.clear();
                                send_sync_status(&state, Some("Signed out".to_string()), false);
                            }
                            IpcMessage::SyncPush { passphrase } => {
                                let result = (|| {
                                    let account = state.account.clone().ok_or("Sign in first".to_string())?;
                                    // Check the local vault before contacting the server.
                                    let local = VaultData::open(&passphrase)?;
                                    let (version, remote) = pull_remote_vault(&account, &passphrase)?;
                                    let mut device_sessions = remote.as_ref().map(|data| data.tab_sessions.clone()).unwrap_or_default();
                                    session::publish_device(&mut device_sessions, DeviceSession {
                                        id: state.local_session.device_id.clone(),
                                        name: account.device_name.clone(),
                                        saved_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                                            .map(|elapsed| elapsed.as_secs()).unwrap_or_default(),
                                        session: state.snapshot_session(false),
                                    });
                                    let remote_settings = remote.as_ref().and_then(|data| data.settings.clone());
                                    let preserve_settings = remote_settings.as_ref().is_some_and(|remote| {
                                        remote != &state.settings && account.settings_version != Some(version)
                                    });
                                    let mut data = match remote {
                                        Some(remote) => state.merge_vault(&passphrase, remote)?.0,
                                        None => {
                                            state.remember_vault(&local);
                                            local
                                        }
                                    };
                                    data.settings = if preserve_settings { remote_settings } else { Some(state.settings.clone()) };
                                    data.tab_sessions = device_sessions;

                                    let blob = vault::encrypt_vault(&data, &passphrase)?;
                                    sync::push_sync_blob(&account, &blob, version)?;
                                    state.remote_sessions = data.tab_sessions;
                                    if preserve_settings {
                                        return Ok("Vault synced. Newer server settings were kept; pull before publishing local settings.".to_string());
                                    }
                                    if let Some(account) = &mut state.account {
                                        account.settings_version = version.checked_add(1);
                                        account.save();
                                    }
                                    Ok("Encrypted vault, tabs and workspaces uploaded".to_string())
                                })();
                                report_sync_result(&state, result);
                            }
                            IpcMessage::SyncPull { passphrase } => {
                                let result = (|| {
                                    let account = state.account.as_ref().ok_or("Sign in first".to_string())?;
                                    let (version, pulled) = pull_remote_vault(account, &passphrase)?;
                                    let pulled = pulled.ok_or("No sync data yet".to_string())?;
                                    let config = pulled.settings.clone();
                                    let mut devices = pulled.tab_sessions.clone();
                                    session::clean_devices(&mut devices);
                                    let (_, (c, b)) = state.merge_vault(&passphrase, pulled)?;
                                    if let Some(config) = config {
                                        apply_settings(&mut state, config)?;
                                    }
                                    if let Some(account) = &mut state.account {
                                        account.settings_version = Some(version);
                                        account.save();
                                    }
                                    state.remote_sessions = devices;
                                    Ok(format!("Pulled {c} passwords, {b} bookmarks. Open other devices’ tabs in Workspaces."))
                                })();
                                report_sync_result(&state, result);
                            }
                            IpcMessage::ExportSyncFile { passphrase } => {
                                let result = (|| {
                                    let mut data = VaultData::open(&passphrase)?;
                                    state.remember_vault(&data);
                                    let Some(path) = file_dialog::save_backup(window.hwnd() as HWND)? else {
                                        return Ok(None);
                                    };
                                    data.settings = Some(state.settings.clone());
                                    let blob = vault::encrypt_vault(&data, &passphrase)?;
                                    vault::write_encrypted_file(&path, &blob)?;
                                    Ok(Some(format!("Exported to {}", path.display())))
                                })();
                                match result {
                                    Ok(Some(message)) => report_sync_result(&state, Ok(message)),
                                    Ok(None) => {}
                                    Err(error) => report_sync_result(&state, Err(error)),
                                }
                            }
                            IpcMessage::RequestVaultView { passphrase } => {
                                match VaultData::open(&passphrase) {
                                    Ok(data) => {
                                        state.unlocked_passphrase = Some(passphrase);
                                        state.remember_vault(&data);
                                        if let Some(view) = tab_id.and_then(|id| state.tabs.get(&id)).and_then(|tab| tab.wk.as_ref()) {
                                            if let Ok(json) = serde_json::to_string(&data) {
                                                eval_js(view.page, &format!("window.__renderVaultItems({json});"));
                                            }
                                        }
                                        send_sync_status(&state, None, false);
                                    }
                                    Err(error) => report_sync_result(&state, Err(error)),
                                }
                            }
                            IpcMessage::PageMeta { title, favicon, loading } => {
                                if let Some(tab) = tab_id.and_then(|id| state.tabs.get_mut(&id)) {
                                    if web_url(&page_url) || page_url.starts_with("file://") {
                                        let new_document = tab.url != page_url;
                                        let changed = new_document || (!title.is_empty() && tab.title != title);
                                        tab.url = page_url.clone();
                                        if !title.is_empty() {
                                            tab.title = title.clone();
                                        }
                                        tab.favicon = if web_url(&favicon) { favicon } else { String::new() };
                                        tab.loading = loading;
                                        if loading {
                                            // Cleared only for a different URL: beforeunload sends loading=true on the same URL too (cancelled navigation, download).
                                            // Same-URL reloads rely on the pagehide message; if that is lost the flag errs on the protective side.
                                            if new_document {
                                                tab.form_dirty = false;
                                            }
                                            // New documents start with the script default (true); push the live setting.
                                            if let Some(wk) = &tab.wk {
                                                eval_js(wk.page, &format!("window.__senAdblockEnabled = {};", state.adblock_enabled.load(Ordering::Relaxed)));
                                            }
                                        }
                                        if !loading && web_url(&page_url) {
                                            let _p = part("history_record_save");
                                            state.history.record(&page_url, &tab.title);
                                            state.history.save();
                                        }
                                        if changed {
                                            state.schedule_session_save();
                                        }
                                    }
                                }
                            }
                            IpcMessage::FormDirty { dirty } => {
                                if let Some(tab) = tab_id.and_then(|id| state.tabs.get_mut(&id)) {
                                    tab.form_dirty = dirty;
                                }
                            }
                            IpcMessage::AdBlocked => {
                                state.blocked_count += 1;
                            }
                            IpcMessage::Shortcut { key } => match key.as_str() {
                                "l" => {
                                    focus_hwnd(chrome.hwnd);
                                    eval_js(chrome.page, "window.__focusUrlBar();");
                                }
                                "," => {
                                    open_or_focus_settings(&window, &mut state);
                                    layout_views(&window, &chrome, &mut state);
                                }
                                "autofill" => {
                                    autofill_active_tab(&window, &mut state);
                                    layout_views(&window, &chrome, &mut state);
                                }
                                "h" => {
                                    open_or_focus_history(&window, &mut state);
                                    apply_theme_to_tabs(&state);
                                    layout_views(&window, &chrome, &mut state);
                                }
                                "next_tab" | "prev_tab" => {
                                    let ids = workspace_tab_ids(&state);
                                    if let Some(id) = adjacent_tab(&ids, state.active_id, key == "next_tab") {
                                        switch_tab(&window, &mut state, id);
                                        layout_views(&window, &chrome, &mut state);
                                        state.schedule_session_save();
                                    }
                                }
                                "reopen_tab" => {
                                    reopen_closed_tab(&window, &mut state);
                                    apply_theme_to_tabs(&state);
                                    layout_views(&window, &chrome, &mut state);
                                    state.schedule_session_save();
                                }
                                digit if digit.strip_prefix("tab_").is_some() => {
                                    let ids = workspace_tab_ids(&state);
                                    let n = digit[4..].parse().unwrap_or(0);
                                    if let Some(index) = tab_index_for_digit(n, ids.len()) {
                                        switch_tab(&window, &mut state, ids[index]);
                                        layout_views(&window, &chrome, &mut state);
                                        state.schedule_session_save();
                                    }
                                }
                                _ => {}
                            },
                        }
                        if state.dark_mode != previous_theme {
                            window.set_theme(Some(if state.dark_mode { Theme::Dark } else { Theme::Light }));
                        }
                        if updates_session {
                            state.schedule_session_save();
                        }
                        state.sync_ui(&chrome);
                    }
                }
                UserEvent::ImportFinished(result) => {
                    state.import_pending = false;
                    let result = result.and_then(|imported| {
                        state.remember_vault(&imported.vault);
                        if let Some(config) = imported.settings {
                            apply_settings(&mut state, config)
                                .map_err(|error| format!("Vault saved. {error}"))?;
                            window.set_theme(Some(if state.dark_mode { Theme::Dark } else { Theme::Light }));
                        }
                        Ok(imported.message)
                    });
                    report_import(&state, result);
                    state.sync_ui(&chrome);
                }
                UserEvent::AgentAction(request) => {
                    if agent_ui::handle(&window, &mut state, request) {
                        apply_theme_to_tabs(&state);
                        layout_views(&window, &chrome, &mut state);
                        state.schedule_session_save();
                        state.sync_ui(&chrome);
                    }
                }
                UserEvent::AgentPage(read, text) => agent_ui::finish_read(&state, read, text),
                UserEvent::OpenExternal(raw) => {
                    window.set_visible(true);
                    window.set_minimized(false);
                    window.set_focus();
                    if let Some(url) = launch_url(&raw) {
                        create_tab(&window, &mut state, Some(&url));
                        apply_theme_to_tabs(&state);
                        layout_views(&window, &chrome, &mut state);
                        state.schedule_session_save();
                    }
                    focus_active_tab(&state);
                    state.sync_ui(&chrome);
                }
                UserEvent::PopupCreated => {
                    let popups = POPUP_VIEWS.with(|list| std::mem::take(&mut *list.borrow_mut()));
                    for (opener, view) in popups {
                        adopt_popup(&mut state, opener, view);
                    }
                    layout_views(&window, &chrome, &mut state);
                    state.sync_ui(&chrome);
                }
                UserEvent::ClosePage(view_id) => {
                    let tab = state.tabs.values()
                        .find(|tab| tab.wk.as_ref().is_some_and(|view| view.client.id == view_id)).map(|tab| tab.id);
                    if let Some(id) = tab {
                        close_tab(&window, &mut state, id);
                        layout_views(&window, &chrome, &mut state);
                        state.schedule_session_save();
                        state.sync_ui(&chrome);
                    }
                }
                UserEvent::DownloadsChanged => update_download_views(&state),
                UserEvent::RendererStopped(id) => {
                    if chrome.client.id == id {
                        load_html(&chrome, CHROME_HTML);
                    } else {
                        for tab in state.tabs.values_mut() {
                            if let Some(view) = tab.wk.as_ref().filter(|view| view.client.id == id) {
                                view.crashed.set(true);
                                tab.loading = false;
                            }
                        }
                    }
                    state.save_local_session();
                    state.sync_ui(&chrome);
                }
                UserEvent::AdBlocked => {
                    state.blocked_count += 1;
                    state.sync_ui(&chrome);
                }
                UserEvent::PolicyVerdict { id, blocked } => {
                    if let Some(nav) = PENDING_NAV.with(|p| p.borrow_mut().answer(id)) {
                        unsafe { finish_nav(nav, blocked) };
                        if perf() {
                            eprintln!("[perf {}ms] policy verdict blocked={blocked}", uptime_ms());
                        }
                        if blocked {
                            state.blocked_count += 1;
                            state.sync_ui(&chrome);
                        }
                    }
                }
            },
            _ => {}
        }
        if let (Some(due), ControlFlow::WaitUntil(wake)) = (state.session_save_due, &mut *control_flow) {
            *wake = (*wake).min(due);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_push_keeps_remote_settings_and_sessions() {
        let mut remote_settings = BrowserSettings::default();
        remote_settings.dark_mode = !remote_settings.dark_mode;
        let device = DeviceSession {
            id: "d1".into(),
            name: "Phone".into(),
            saved_at: 1,
            session: Session::default(),
        };
        let remote = VaultData {
            settings: Some(remote_settings.clone()),
            tab_sessions: vec![device.clone()],
            ..Default::default()
        };
        let mut fallback = BrowserSettings::default();
        fallback.adblock_enabled = !fallback.adblock_enabled;
        let out = prepare_auto_push(VaultData::default(), Some(remote), fallback.clone());
        assert_eq!(out.settings, Some(remote_settings));
        assert_eq!(out.tab_sessions, vec![device]);

        let out = prepare_auto_push(VaultData::default(), None, fallback.clone());
        assert_eq!(out.settings, Some(fallback));
        assert!(out.tab_sessions.is_empty());
    }

    #[test]
    fn launch_url_accepts_urls_and_existing_paths_only() {
        assert_eq!(launch_url("  https://example.com/a?b=1 ").as_deref(), Some("https://example.com/a?b=1"));
        assert_eq!(launch_url("file:///C:/x.html").as_deref(), Some("file:///C:/x.html"));
        assert_eq!(launch_url(""), None);
        assert_eq!(launch_url("javascript:alert(1)"), None);
        assert_eq!(launch_url("no-such-file-xyz.html"), None);
        let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        let url = launch_url(manifest).unwrap();
        assert!(url.starts_with("file:///") && url.ends_with("/Cargo.toml") && !url.contains('\\'));
    }

    #[test]
    fn closed_tabs_are_a_capped_stack_without_blank_tabs() {
        let mut stack = ClosedTabs::default();
        stack.push(NEWTAB_URL, "Main");
        stack.push("", "Main");
        assert!(stack.pop().is_none());
        for n in 0..CLOSED_TABS_MAX + 5 {
            stack.push(&format!("https://example.com/{n}"), "Work");
        }
        assert_eq!(stack.0.len(), CLOSED_TABS_MAX);
        let last = format!("https://example.com/{}", CLOSED_TABS_MAX + 4);
        assert_eq!(stack.pop(), Some((last, "Work".to_string())));
        assert_eq!(stack.0[0].0, "https://example.com/5");
    }

    #[test]
    fn sleeping_tab_title_is_the_host() {
        assert_eq!(sleeping_tab_title("https://www.example.com/a?b=1"), "www.example.com");
        assert_eq!(sleeping_tab_title("sen://newtab"), "newtab");
        assert_eq!(sleeping_tab_title("not a url"), "not a url");
    }

    #[test]
    fn tab_selection_helpers() {
        let ids = [10, 20, 30];
        assert_eq!(adjacent_tab(&ids, 10, true), Some(20));
        assert_eq!(adjacent_tab(&ids, 30, true), Some(10));
        assert_eq!(adjacent_tab(&ids, 10, false), Some(30));
        assert_eq!(adjacent_tab(&ids, 99, true), Some(10));
        assert_eq!(adjacent_tab(&ids, 99, false), Some(30));
        assert_eq!(adjacent_tab(&[], 1, true), None);
        assert_eq!(tab_index_for_digit(1, 3), Some(0));
        assert_eq!(tab_index_for_digit(4, 3), None);
        assert_eq!(tab_index_for_digit(8, 12), Some(7));
        assert_eq!(tab_index_for_digit(9, 12), Some(11));
        assert_eq!(tab_index_for_digit(9, 0), None);
        assert_eq!(tab_index_for_digit(0, 3), None);
    }

    #[test]
    fn open_new_tab_background_flag_is_optional() {
        let old: IpcMessage = serde_json::from_str(r#"{"type":"open_new_tab","url":"https://a.b/"}"#).unwrap();
        assert!(matches!(old, IpcMessage::OpenNewTab { background: false, .. }));
        let bg: IpcMessage = serde_json::from_str(r#"{"type":"open_new_tab","url":"https://a.b/","background":true}"#).unwrap();
        assert!(matches!(bg, IpcMessage::OpenNewTab { background: true, .. }));
    }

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

    #[test]
    fn ipc_roles_keep_vault_and_sync_out_of_web_content() {
        let vault = IpcMessage::RequestVaultView { passphrase: String::new() };
        let push = IpcMessage::SyncPush { passphrase: String::new() };
        for role in [ViewRole::Web, ViewRole::Glance, ViewRole::NewTab, ViewRole::Chrome, ViewRole::Palette] {
            assert!(!role.allows(&vault, true));
            assert!(!role.allows(&push, true));
        }
        assert!(ViewRole::Settings.allows(&vault, false));
        assert!(ViewRole::Settings.allows(&push, false));
        let preview = IpcMessage::OpenGlance { url: "https://example.com".into() };
        assert!(!ViewRole::Web.allows(&preview, false));
        assert!(ViewRole::Web.allows(&preview, true));
        assert!(!ViewRole::Web.allows(&IpcMessage::PaletteReady, true));
        let dirty: IpcMessage = serde_json::from_str(r#"{"type":"form_dirty","dirty":true}"#).unwrap();
        assert!(ViewRole::Web.allows(&dirty, false) && !ViewRole::Chrome.allows(&dirty, true));
        assert!(ViewRole::Chrome.allows(&IpcMessage::WindowClose, false));
        assert!(!ViewRole::Web.allows(&IpcMessage::WindowClose, true));
        assert!(ViewRole::Glance.allows(&IpcMessage::CloseOverlays, false));
        assert!(!web_url(SETTINGS_URL));
        assert!(!web_url("file:///vault.sen"));
    }
}
