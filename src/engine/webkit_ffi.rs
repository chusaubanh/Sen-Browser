#![allow(non_camel_case_types, non_snake_case, dead_code)]

use libloading::{Library, Symbol};
use std::ffi::{c_char, c_double, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::System::LibraryLoader::SetDllDirectoryW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, GetWindowLongPtrW, SetWindowPos,
    GWL_STYLE, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, WS_VISIBLE,
};

pub type WKTypeRef = *const c_void;
pub type WKContextRef = *const c_void;
pub type WKPageConfigurationRef = *const c_void;
pub type WKWebsiteDataStoreRef = *const c_void;
type WKWebsiteDataStoreConfigurationRef = *const c_void;
type WebsiteDataPathSetter = unsafe extern "C" fn(WKWebsiteDataStoreConfigurationRef, WKStringRef);
pub type WKPreferencesRef = *const c_void;
pub type WKUserContentControllerRef = *const c_void;
pub type WKUserScriptRef = *const c_void;
pub type WKViewRef = *const c_void;
pub type WKPageRef = *const c_void;
pub type WKStringRef = *const c_void;
pub type WKURLRef = *const c_void;
pub type WKNavigationActionRef = *const c_void;
pub type WKFrameInfoRef = *const c_void;
pub type WKFramePolicyListenerRef = *const c_void;
pub type WKURLRequestRef = *const c_void;
pub type WKScriptMessageRef = *const c_void;

pub type WKUserScriptInjectionTime = c_int;
pub const K_WK_USER_SCRIPT_INJECTION_TIME_AT_DOCUMENT_START: WKUserScriptInjectionTime = 0;

#[repr(C)]
pub struct WKClientBase {
    pub version: c_int,
    pub client_info: *const c_void,
}

/// WKScriptMessageHandlerCallback (WKUserContentControllerRef.h): message, reply listener, context.
pub type WKScriptMessageHandlerCallback =
    unsafe extern "C" fn(WKScriptMessageRef, WKTypeRef, *const c_void);

#[repr(C)]
pub struct WKPageNavigationClientV0 {
    pub base: WKClientBase,
    pub decide_policy_for_navigation_action: Option<
        unsafe extern "C" fn(
            page: WKPageRef,
            navigation_action: WKNavigationActionRef,
            listener: WKFramePolicyListenerRef,
            user_data: WKTypeRef,
            client_info: *const c_void,
        ),
    >,
    pub response: Option<unsafe extern "C" fn(WKPageRef, WKTypeRef, WKFramePolicyListenerRef, WKTypeRef, *const c_void)>,
    pub before_crash: [*const c_void; 13],
    pub process_crashed: Option<unsafe extern "C" fn(WKPageRef, *const c_void)>,
    pub _reserved: [*const c_void; 9],
}

/// WKPageUIClientV6 from WebKit's WKPageUIClient.h; every callback except `close` and `createNewPage` stays null.
#[repr(C)]
pub struct WKPageUIClientV6 {
    pub base: WKClientBase,
    pub create_new_page_v0: *const c_void,
    pub show_page: *const c_void,
    pub close: Option<unsafe extern "C" fn(WKPageRef, *const c_void)>,
    pub _v0_to_v5: [*const c_void; 54],
    /// Returns a page retained for the caller (WebKit adopts it), or null to refuse.
    pub create_new_page: Option<
        unsafe extern "C" fn(WKPageRef, WKPageConfigurationRef, WKNavigationActionRef, *const c_void, *const c_void) -> WKPageRef,
    >,
    pub _v6_rest: [*const c_void; 4],
}

impl WKPageUIClientV6 {
    pub fn new(
        client_info: *const c_void,
        close: unsafe extern "C" fn(WKPageRef, *const c_void),
        create_new_page: unsafe extern "C" fn(WKPageRef, WKPageConfigurationRef, WKNavigationActionRef, *const c_void, *const c_void) -> WKPageRef,
    ) -> Self {
        Self {
            base: WKClientBase { version: 6, client_info },
            create_new_page_v0: std::ptr::null(),
            show_page: std::ptr::null(),
            close: Some(close),
            _v0_to_v5: [std::ptr::null(); 54],
            create_new_page: Some(create_new_page),
            _v6_rest: [std::ptr::null(); 4],
        }
    }
}

pub struct WebKitApi {
    pub set_download_client: unsafe extern "C" fn(WKContextRef, *const crate::downloads::DownloadClient),
    pub download_page: unsafe extern "C" fn(WKTypeRef) -> WKPageRef,
    pub cancel_download: unsafe extern "C" fn(WKTypeRef, *const c_void, unsafe extern "C" fn(WKTypeRef, *const c_void)),
    pub retain: unsafe extern "C" fn(WKTypeRef) -> WKTypeRef,
    pub should_download: unsafe extern "C" fn(WKNavigationActionRef) -> bool,
    pub copy_response: unsafe extern "C" fn(WKTypeRef) -> WKTypeRef,
    pub attachment: unsafe extern "C" fn(WKTypeRef) -> bool,
    pub can_show: unsafe extern "C" fn(WKTypeRef) -> bool,
    pub download: unsafe extern "C" fn(WKFramePolicyListenerRef),
    _lib: Library,
    pub wk_context_create: unsafe extern "C" fn() -> WKContextRef,
    pub wk_page_configuration_create: unsafe extern "C" fn() -> WKPageConfigurationRef,
    pub wk_page_configuration_set_context:
        unsafe extern "C" fn(WKPageConfigurationRef, WKContextRef),
    pub wk_page_configuration_set_website_data_store:
        unsafe extern "C" fn(WKPageConfigurationRef, WKWebsiteDataStoreRef),
    pub wk_website_data_store_create:
        unsafe extern "C" fn(WKWebsiteDataStoreConfigurationRef) -> WKWebsiteDataStoreRef,
    pub wk_website_data_store_create_ephemeral: unsafe extern "C" fn() -> WKWebsiteDataStoreRef,
    pub wk_website_data_store_configuration_create:
        unsafe extern "C" fn() -> WKWebsiteDataStoreConfigurationRef,
    pub website_data_paths: [(WebsiteDataPathSetter, &'static str); 11],
    pub wk_page_configuration_set_preferences:
        unsafe extern "C" fn(WKPageConfigurationRef, WKPreferencesRef),
    pub wk_page_configuration_set_user_content_controller:
        unsafe extern "C" fn(WKPageConfigurationRef, WKUserContentControllerRef),
    pub wk_page_configuration_set_background_cpu_limit:
        unsafe extern "C" fn(WKPageConfigurationRef, c_double),
    pub wk_preferences_create: unsafe extern "C" fn() -> WKPreferencesRef,
    /// Optional toggles used by SEN_PERF experiments.
    pub wk_preferences_set_bool: [(&'static str, Option<unsafe extern "C" fn(WKPreferencesRef, bool)>); 7],
    pub wk_user_content_controller_create: unsafe extern "C" fn() -> WKUserContentControllerRef,
    pub wk_user_content_controller_add_user_script:
        unsafe extern "C" fn(WKUserContentControllerRef, WKUserScriptRef),
    pub wk_user_content_controller_add_script_message_handler: unsafe extern "C" fn(
        WKUserContentControllerRef,
        WKStringRef,
        WKScriptMessageHandlerCallback,
        *const c_void,
    ),
    pub wk_user_content_controller_remove_all_message_handlers: unsafe extern "C" fn(WKUserContentControllerRef),
    pub wk_script_message_get_frame_info: unsafe extern "C" fn(WKScriptMessageRef) -> WKFrameInfoRef,
    pub wk_get_type_id: unsafe extern "C" fn(WKTypeRef) -> u32,
    pub wk_string_get_type_id: unsafe extern "C" fn() -> u32,
    pub wk_completion_listener_complete: unsafe extern "C" fn(WKTypeRef, WKTypeRef),
    pub wk_user_script_create_with_source: unsafe extern "C" fn(
        WKStringRef,
        WKUserScriptInjectionTime,
        bool,
    ) -> WKUserScriptRef,
    pub wk_script_message_get_body: unsafe extern "C" fn(WKScriptMessageRef) -> WKTypeRef,
    pub wk_view_create:
        unsafe extern "C" fn(RECT, WKPageConfigurationRef, HWND) -> WKViewRef,
    pub wk_view_set_is_in_window: unsafe extern "C" fn(WKViewRef, bool),
    pub wk_view_get_page: unsafe extern "C" fn(WKViewRef) -> WKPageRef,
    pub wk_view_get_window: unsafe extern "C" fn(WKViewRef) -> HWND,
    pub wk_page_load_url: unsafe extern "C" fn(WKPageRef, WKURLRef),
    pub wk_page_load_html_string:
        unsafe extern "C" fn(WKPageRef, WKStringRef, WKURLRef),
    pub wk_page_go_back: unsafe extern "C" fn(WKPageRef),
    pub wk_page_go_forward: unsafe extern "C" fn(WKPageRef),
    pub wk_page_reload: unsafe extern "C" fn(WKPageRef),
    pub wk_page_stop_loading: unsafe extern "C" fn(WKPageRef),
    pub wk_page_copy_title: unsafe extern "C" fn(WKPageRef) -> WKStringRef,
    pub wk_page_copy_active_url: unsafe extern "C" fn(WKPageRef) -> WKURLRef,
    pub wk_page_copy_committed_url: unsafe extern "C" fn(WKPageRef) -> WKURLRef,
    pub wk_page_get_contents_as_string: unsafe extern "C" fn(
        WKPageRef,
        *mut c_void,
        unsafe extern "C" fn(WKStringRef, WKTypeRef, *mut c_void),
    ),
    pub wk_page_evaluate_js_in_main_frame: unsafe extern "C" fn(
        WKPageRef,
        WKStringRef,
        *const c_void,
        *const c_void,
    ),
    pub wk_page_set_page_navigation_client:
        unsafe extern "C" fn(WKPageRef, *const WKPageNavigationClientV0),
    pub wk_page_set_custom_user_agent: unsafe extern "C" fn(WKPageRef, WKStringRef),
    pub wk_page_copy_user_agent: unsafe extern "C" fn(WKPageRef) -> WKStringRef,
    pub wk_page_set_page_ui_client: unsafe extern "C" fn(WKPageRef, *const WKPageUIClientV6),
    pub wk_navigation_action_copy_request:
        unsafe extern "C" fn(WKNavigationActionRef) -> WKURLRequestRef,
    pub wk_navigation_action_copy_target_frame_info:
        Option<unsafe extern "C" fn(WKNavigationActionRef) -> WKFrameInfoRef>,
    pub wk_frame_info_get_is_main_frame: Option<unsafe extern "C" fn(WKFrameInfoRef) -> bool>,
    pub wk_navigation_action_has_unconsumed_user_gesture:
        unsafe extern "C" fn(WKNavigationActionRef) -> bool,
    pub wk_url_request_copy_url: unsafe extern "C" fn(WKURLRequestRef) -> WKURLRef,
    pub wk_frame_policy_listener_use: unsafe extern "C" fn(WKFramePolicyListenerRef),
    pub wk_frame_policy_listener_ignore: unsafe extern "C" fn(WKFramePolicyListenerRef),
    pub wk_string_create_with_utf8_cstring:
        unsafe extern "C" fn(*const c_char) -> WKStringRef,
    pub wk_string_get_maximum_utf8_cstring_size: unsafe extern "C" fn(WKStringRef) -> usize,
    pub wk_string_get_utf8_cstring:
        unsafe extern "C" fn(WKStringRef, *mut c_char, usize) -> usize,
    pub wk_url_create_with_utf8_cstring: unsafe extern "C" fn(*const c_char) -> WKURLRef,
    pub wk_url_copy_string: unsafe extern "C" fn(WKURLRef) -> WKStringRef,
    pub wk_retain: unsafe extern "C" fn(WKTypeRef),
    pub wk_release: unsafe extern "C" fn(WKTypeRef),
    /// Smart Memory (all optional, a missing export just disables that feature).
    /// WKPagePrivate.h: `WKMediaState WKPageGetMediaState(WKPageRef)`.
    pub wk_page_get_media_state: Option<unsafe extern "C" fn(WKPageRef) -> u32>,
    /// WKContext.h: `WKCacheModel WKContextGetCacheModel(WKContextRef)`.
    pub wk_context_get_cache_model: Option<unsafe extern "C" fn(WKContextRef) -> u32>,
    /// WKContext.h: `void WKContextSetCacheModel(WKContextRef, WKCacheModel)`.
    pub wk_context_set_cache_model: Option<unsafe extern "C" fn(WKContextRef, u32)>,
    /// WKContext.h: `void WKContextGarbageCollectJavaScriptObjects(WKContextRef)`.
    pub wk_context_gc: Option<unsafe extern "C" fn(WKContextRef)>,
}

/// WKMediaState flags (WKPagePrivate.h): playing audio, active mic, active camera.
const MEDIA_PLAYING_AUDIO: u32 = 1 << 0;
const MEDIA_ACTIVE_AUDIO_CAPTURE: u32 = 1 << 2;
const MEDIA_ACTIVE_VIDEO_CAPTURE: u32 = 1 << 3;
/// WKContext.h: kWKCacheModelPrimaryWebBrowser.
const CACHE_MODEL_PRIMARY_WEB_BROWSER: u32 = 2;

/// True while the page plays sound or is in a call (mic/camera capture). False if WebKit cannot say.
pub fn page_is_playing_or_capturing(page: WKPageRef) -> bool {
    let Some(get_state) = api().wk_page_get_media_state else { return false };
    let state: u32 = unsafe { get_state(page) };
    state & (MEDIA_PLAYING_AUDIO | MEDIA_ACTIVE_AUDIO_CAPTURE | MEDIA_ACTIVE_VIDEO_CAPTURE) != 0
}

/// One-time engine tuning at context creation: browser cache model (turning prewarm off was measured: no RAM saving, so not applied).
pub fn tune_context(ctx: WKContextRef) {
    let a = api();
    unsafe {
        if let (Some(get), Some(set)) = (a.wk_context_get_cache_model, a.wk_context_set_cache_model) {
            if get(ctx) != CACHE_MODEL_PRIMARY_WEB_BROWSER {
                set(ctx, CACHE_MODEL_PRIMARY_WEB_BROWSER);
            }
        }
    }
}

/// Ask the engine to collect JS garbage now (WebProcesses release unreachable objects).
pub fn collect_garbage(ctx: WKContextRef) {
    if let Some(gc) = api().wk_context_gc {
        unsafe { gc(ctx) };
    }
}

unsafe impl Send for WebKitApi {}
unsafe impl Sync for WebKitApi {}

static API: OnceLock<WebKitApi> = OnceLock::new();

pub fn find_webkit_runtime_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("runtime").join("webkit"));
            candidates.push(dir.to_path_buf());
        }
    }
    #[cfg(debug_assertions)]
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("runtime").join("webkit"));
    candidates
        .into_iter()
        .find(|p| p.join("WebKit2.dll").exists())
}

fn set_dll_search_dir(dir: &Path) {
    let wide: Vec<u16> = dir
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        SetDllDirectoryW(wide.as_ptr());
    }
}

unsafe fn load_sym<T: Copy>(lib: &Library, name: &[u8]) -> T {
    let sym: Symbol<T> = lib
        .get(name)
        .unwrap_or_else(|e| panic!("Missing WebKit2 symbol {:?}: {e}", String::from_utf8_lossy(name)));
    *sym
}

pub fn api() -> &'static WebKitApi {
    API.get_or_init(|| {
        let runtime_dir = find_webkit_runtime_dir()
            .expect("WebKit2.dll not found. Install the pinned runtime in runtime/webkit.");
        set_dll_search_dir(&runtime_dir);
        let dll_path = runtime_dir.join("WebKit2.dll");
        unsafe {
            let lib = Library::new(&dll_path)
                .unwrap_or_else(|e| panic!("Failed to load {}: {e}", dll_path.display()));
            WebKitApi {
                set_download_client: load_sym(&lib, b"WKContextSetDownloadClient\0"),
                download_page: load_sym(&lib, b"WKDownloadGetOriginatingPage\0"),
                cancel_download: load_sym(&lib, b"WKDownloadCancel\0"),
                retain: load_sym(&lib, b"WKRetain\0"),
                should_download: load_sym(&lib, b"WKNavigationActionShouldPerformDownload\0"),
                copy_response: load_sym(&lib, b"WKNavigationResponseCopyResponse\0"),
                attachment: load_sym(&lib, b"WKURLResponseIsAttachment\0"),
                can_show: load_sym(&lib, b"WKNavigationResponseCanShowMIMEType\0"),
                download: load_sym(&lib, b"WKFramePolicyListenerDownload\0"),
                wk_context_create: load_sym(&lib, b"WKContextCreate\0"),
                wk_page_configuration_create: load_sym(&lib, b"WKPageConfigurationCreate\0"),
                wk_page_configuration_set_context: load_sym(
                    &lib,
                    b"WKPageConfigurationSetContext\0",
                ),
                wk_page_configuration_set_website_data_store: load_sym(
                    &lib,
                    b"WKPageConfigurationSetWebsiteDataStore\0",
                ),
                wk_website_data_store_create: load_sym(
                    &lib,
                    b"WKWebsiteDataStoreCreateWithConfiguration\0",
                ),
                wk_website_data_store_create_ephemeral: load_sym(
                    &lib,
                    b"WKWebsiteDataStoreCreateNonPersistentDataStore\0",
                ),
                wk_website_data_store_configuration_create: load_sym(
                    &lib,
                    b"WKWebsiteDataStoreConfigurationCreate\0",
                ),
                website_data_paths: [
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetNetworkCacheDirectory\0"), "network-cache"),
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetIndexedDBDatabaseDirectory\0"), "indexed-db"),
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetLocalStorageDirectory\0"), "local-storage"),
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetWebSQLDatabaseDirectory\0"), "web-sql"),
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetCacheStorageDirectory\0"), "cache-storage"),
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetGeneralStorageDirectory\0"), "storage"),
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetMediaKeysStorageDirectory\0"), "media-keys"),
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetResourceLoadStatisticsDirectory\0"), "tracking-prevention"),
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetServiceWorkerRegistrationDirectory\0"), "service-workers"),
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetIsolatedSitesDirectory\0"), "isolated-sites"),
                    (load_sym(&lib, b"WKWebsiteDataStoreConfigurationSetCookieStorageFile\0"), "cookies.db"),
                ],
                wk_page_configuration_set_preferences: load_sym(
                    &lib,
                    b"WKPageConfigurationSetPreferences\0",
                ),
                wk_page_configuration_set_user_content_controller: load_sym(
                    &lib,
                    b"WKPageConfigurationSetUserContentController\0",
                ),
                wk_page_configuration_set_background_cpu_limit: load_sym(
                    &lib,
                    b"WKPageConfigurationSetBackgroundCPULimit\0",
                ),
                wk_preferences_create: load_sym(&lib, b"WKPreferencesCreate\0"),
                wk_preferences_set_bool: [
                    ("MediaSource", lib.get(b"WKPreferencesSetMediaSourceEnabled\0").ok().map(|s| *s)),
                    ("Autoplay", lib.get(b"WKPreferencesSetMediaPlaybackRequiresUserGesture\0").ok().map(|s| *s)),
                    ("WebM", lib.get(b"WKPreferencesSetWebMParserEnabled\0").ok().map(|s| *s)),
                    ("MediaCapabilities", lib.get(b"WKPreferencesSetMediaCapabilitiesEnabled\0").ok().map(|s| *s)),
                    ("AccelComp", lib.get(b"WKPreferencesSetAcceleratedCompositingEnabled\0").ok().map(|s| *s)),
                    ("Accel2D", lib.get(b"WKPreferencesSetAccelerated2DCanvasEnabled\0").ok().map(|s| *s)),
                    ("ThreadScroll", lib.get(b"WKPreferencesSetThreadedScrollingEnabled\0").ok().map(|s| *s)),
                ],
                wk_user_content_controller_create: load_sym(
                    &lib,
                    b"WKUserContentControllerCreate\0",
                ),
                wk_user_content_controller_add_user_script: load_sym(
                    &lib,
                    b"WKUserContentControllerAddUserScript\0",
                ),
                wk_user_content_controller_add_script_message_handler: load_sym(
                    &lib,
                    b"WKUserContentControllerAddScriptMessageHandler\0",
                ),
                wk_user_script_create_with_source: load_sym(
                    &lib,
                    b"WKUserScriptCreateWithSource\0",
                ),
                wk_script_message_get_body: load_sym(&lib, b"WKScriptMessageGetBody\0"),
                wk_user_content_controller_remove_all_message_handlers: load_sym(&lib, b"WKUserContentControllerRemoveAllUserMessageHandlers\0"),
                wk_script_message_get_frame_info: load_sym(&lib, b"WKScriptMessageGetFrameInfo\0"),
                wk_get_type_id: load_sym(&lib, b"WKGetTypeID\0"),
                wk_string_get_type_id: load_sym(&lib, b"WKStringGetTypeID\0"),
                wk_completion_listener_complete: load_sym(&lib, b"WKCompletionListenerComplete\0"),
                wk_view_create: load_sym(&lib, b"WKViewCreate\0"),
                wk_view_set_is_in_window: load_sym(&lib, b"WKViewSetIsInWindow\0"),
                wk_view_get_page: load_sym(&lib, b"WKViewGetPage\0"),
                wk_view_get_window: load_sym(&lib, b"WKViewGetWindow\0"),
                wk_page_load_url: load_sym(&lib, b"WKPageLoadURL\0"),
                wk_page_load_html_string: load_sym(&lib, b"WKPageLoadHTMLString\0"),
                wk_page_go_back: load_sym(&lib, b"WKPageGoBack\0"),
                wk_page_go_forward: load_sym(&lib, b"WKPageGoForward\0"),
                wk_page_reload: load_sym(&lib, b"WKPageReload\0"),
                wk_page_stop_loading: load_sym(&lib, b"WKPageStopLoading\0"),
                wk_page_copy_title: load_sym(&lib, b"WKPageCopyTitle\0"),
                wk_page_copy_active_url: load_sym(&lib, b"WKPageCopyActiveURL\0"),
                wk_page_copy_committed_url: load_sym(&lib, b"WKPageCopyCommittedURL\0"),
                wk_page_get_contents_as_string: load_sym(&lib, b"WKPageGetContentsAsString\0"),
                wk_page_evaluate_js_in_main_frame: load_sym(
                    &lib,
                    b"WKPageEvaluateJavaScriptInMainFrame\0",
                ),
                wk_page_set_page_navigation_client: load_sym(
                    &lib,
                    b"WKPageSetPageNavigationClient\0",
                ),
                wk_page_set_custom_user_agent: load_sym(&lib, b"WKPageSetCustomUserAgent\0"),
                wk_page_copy_user_agent: load_sym(&lib, b"WKPageCopyUserAgent\0"),
                wk_page_set_page_ui_client: load_sym(&lib, b"WKPageSetPageUIClient\0"),
                wk_navigation_action_copy_request: load_sym(
                    &lib,
                    b"WKNavigationActionCopyRequest\0",
                ),
                wk_navigation_action_copy_target_frame_info: lib
                    .get(b"WKNavigationActionCopyTargetFrameInfo\0")
                    .ok()
                    .map(|symbol| *symbol),
                wk_frame_info_get_is_main_frame: lib
                    .get(b"WKFrameInfoGetIsMainFrame\0")
                    .ok()
                    .map(|symbol| *symbol),
                wk_navigation_action_has_unconsumed_user_gesture: load_sym(
                    &lib,
                    b"WKNavigationActionHasUnconsumedUserGesture\0",
                ),
                wk_url_request_copy_url: load_sym(&lib, b"WKURLRequestCopyURL\0"),
                wk_frame_policy_listener_use: load_sym(&lib, b"WKFramePolicyListenerUse\0"),
                wk_frame_policy_listener_ignore: load_sym(&lib, b"WKFramePolicyListenerIgnore\0"),
                wk_string_create_with_utf8_cstring: load_sym(
                    &lib,
                    b"WKStringCreateWithUTF8CString\0",
                ),
                wk_string_get_maximum_utf8_cstring_size: load_sym(
                    &lib,
                    b"WKStringGetMaximumUTF8CStringSize\0",
                ),
                wk_string_get_utf8_cstring: load_sym(&lib, b"WKStringGetUTF8CString\0"),
                wk_url_create_with_utf8_cstring: load_sym(&lib, b"WKURLCreateWithUTF8CString\0"),
                wk_url_copy_string: load_sym(&lib, b"WKURLCopyString\0"),
                wk_retain: load_sym(&lib, b"WKRetain\0"),
                wk_release: load_sym(&lib, b"WKRelease\0"),
                wk_page_get_media_state: lib.get(b"WKPageGetMediaState\0").ok().map(|s| *s),
                wk_context_get_cache_model: lib.get(b"WKContextGetCacheModel\0").ok().map(|s| *s),
                wk_context_set_cache_model: lib.get(b"WKContextSetCacheModel\0").ok().map(|s| *s),
                wk_context_gc: lib.get(b"WKContextGarbageCollectJavaScriptObjects\0").ok().map(|s| *s),
                _lib: lib,
            }
        }
    })
}

pub fn to_wk_string(s: &str) -> WKStringRef {
    let c = CString::new(s).unwrap_or_else(|_| CString::new("").unwrap());
    unsafe { (api().wk_string_create_with_utf8_cstring)(c.as_ptr()) }
}

pub fn from_wk_string(wk_str: WKStringRef) -> String {
    if wk_str.is_null() {
        return String::new();
    }
    unsafe {
        let max_len = (api().wk_string_get_maximum_utf8_cstring_size)(wk_str);
        if max_len == 0 {
            return String::new();
        }
        let mut buf = vec![0u8; max_len];
        (api().wk_string_get_utf8_cstring)(wk_str, buf.as_mut_ptr() as *mut c_char, max_len);
        CStr::from_ptr(buf.as_ptr() as *const c_char)
            .to_string_lossy()
            .into_owned()
    }
}

pub fn from_wk_url(wk_url: WKURLRef) -> String {
    if wk_url.is_null() {
        return String::new();
    }
    unsafe {
        let wk_str = (api().wk_url_copy_string)(wk_url);
        let s = from_wk_string(wk_str);
        if !wk_str.is_null() {
            (api().wk_release)(wk_str);
        }
        s
    }
}

pub fn set_hwnd_bounds(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            w.max(1),
            h.max(1),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub struct ViewPlacement {
    hwnd: HWND,
    bounds: (i32, i32, i32, i32),
    flags: u32,
}

impl ViewPlacement {
    pub fn new(hwnd: HWND, bounds: Option<(i32, i32, i32, i32)>, visible: bool) -> Option<Self> {
        let shown = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE != 0 };
        if bounds.is_none() && shown == visible {
            return None;
        }
        let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
        if bounds.is_none() {
            flags |= SWP_NOMOVE | SWP_NOSIZE;
        }
        if shown != visible {
            flags |= if visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        }
        Some(Self { hwnd, bounds: bounds.unwrap_or_default(), flags })
    }
}

pub fn apply_view_placements(placements: &[ViewPlacement]) {
    if placements.is_empty() {
        return;
    }
    unsafe {
        let mut batch = BeginDeferWindowPos(placements.len() as i32);
        for placement in placements {
            if batch.is_null() {
                break;
            }
            let (x, y, w, h) = placement.bounds;
            batch = DeferWindowPos(batch, placement.hwnd, std::ptr::null_mut(), x, y, w, h, placement.flags);
        }
        if !batch.is_null() && EndDeferWindowPos(batch) != 0 {
            return;
        }
        // Keep the outgoing view visible until the incoming views are in place.
        for hide in [false, true] {
            for placement in placements.iter().filter(|item| (item.flags & SWP_HIDEWINDOW != 0) == hide) {
                let (x, y, w, h) = placement.bounds;
                SetWindowPos(placement.hwnd, std::ptr::null_mut(), x, y, w, h, placement.flags);
            }
        }
    }
}

pub fn focus_hwnd(hwnd: HWND) {
    unsafe {
        SetFocus(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_client_layout_matches_header() {
        // 62 pointer slots after the base; createNewPage is slot 57, close is slot 2 (WKPageUIClientV6).
        let word = std::mem::size_of::<usize>();
        assert_eq!(std::mem::size_of::<WKPageUIClientV6>(), 2 * word + 62 * word);
        let c = WKPageUIClientV6::new(std::ptr::null(), tests_close, tests_create);
        let base = &c as *const _ as usize;
        assert_eq!(&c.close as *const _ as usize - base, 2 * word + 2 * word);
        assert_eq!(&c.create_new_page as *const _ as usize - base, 2 * word + 57 * word);
    }

    unsafe extern "C" fn tests_close(_: WKPageRef, _: *const c_void) {}
    unsafe extern "C" fn tests_create(_: WKPageRef, _: WKPageConfigurationRef, _: WKNavigationActionRef, _: *const c_void, _: *const c_void) -> WKPageRef {
        std::ptr::null()
    }
}
