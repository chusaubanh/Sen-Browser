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
pub type WKPreferencesRef = *const c_void;
pub type WKUserContentControllerRef = *const c_void;
pub type WKUserScriptRef = *const c_void;
pub type WKViewRef = *const c_void;
pub type WKPageRef = *const c_void;
pub type WKStringRef = *const c_void;
pub type WKURLRef = *const c_void;
pub type WKNavigationActionRef = *const c_void;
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

#[repr(C)]
pub struct WKScriptMessageHandlerClientV0 {
    pub base: WKClientBase,
    pub did_post_message: Option<
        unsafe extern "C" fn(
            user_content_controller: WKUserContentControllerRef,
            message: WKScriptMessageRef,
            client_info: *const c_void,
        ),
    >,
}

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
    // Padding for remaining optional function pointers in WKPageNavigationClientV0..V3
    pub _reserved: [*const c_void; 24],
}

pub struct WebKitApi {
    _lib: Library,
    pub wk_context_create: unsafe extern "C" fn() -> WKContextRef,
    pub wk_page_configuration_create: unsafe extern "C" fn() -> WKPageConfigurationRef,
    pub wk_page_configuration_set_context:
        unsafe extern "C" fn(WKPageConfigurationRef, WKContextRef),
    pub wk_page_configuration_set_preferences:
        unsafe extern "C" fn(WKPageConfigurationRef, WKPreferencesRef),
    pub wk_page_configuration_set_user_content_controller:
        unsafe extern "C" fn(WKPageConfigurationRef, WKUserContentControllerRef),
    pub wk_page_configuration_set_background_cpu_limit:
        unsafe extern "C" fn(WKPageConfigurationRef, c_double),
    pub wk_preferences_create: unsafe extern "C" fn() -> WKPreferencesRef,
    pub wk_user_content_controller_create: unsafe extern "C" fn() -> WKUserContentControllerRef,
    pub wk_user_content_controller_add_user_script:
        unsafe extern "C" fn(WKUserContentControllerRef, WKUserScriptRef),
    pub wk_user_content_controller_add_script_message_handler: unsafe extern "C" fn(
        WKUserContentControllerRef,
        WKStringRef,
        *const WKScriptMessageHandlerClientV0,
    ),
    pub wk_user_script_create_with_source: unsafe extern "C" fn(
        WKStringRef,
        WKUserScriptInjectionTime,
        bool,
    ) -> WKUserScriptRef,
    pub wk_script_message_get_body: unsafe extern "C" fn(WKScriptMessageRef) -> WKTypeRef,
    pub wk_view_create:
        unsafe extern "C" fn(RECT, WKPageConfigurationRef, HWND) -> WKViewRef,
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
    pub wk_page_evaluate_js_in_main_frame: unsafe extern "C" fn(
        WKPageRef,
        WKStringRef,
        *const c_void,
        *const c_void,
    ),
    pub wk_page_set_page_navigation_client:
        unsafe extern "C" fn(WKPageRef, *const WKPageNavigationClientV0),
    pub wk_navigation_action_copy_request:
        unsafe extern "C" fn(WKNavigationActionRef) -> WKURLRequestRef,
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
    pub wk_release: unsafe extern "C" fn(WKTypeRef),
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
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("runtime").join("webkit"));
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let pw_dir = PathBuf::from(local_app_data).join("ms-playwright");
        if let Ok(entries) = std::fs::read_dir(&pw_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("webkit-") {
                    candidates.push(entry.path());
                }
            }
        }
    }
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
            .expect("WebKit2.dll not found in runtime/webkit or ms-playwright cache");
        set_dll_search_dir(&runtime_dir);
        let dll_path = runtime_dir.join("WebKit2.dll");
        unsafe {
            let lib = Library::new(&dll_path)
                .unwrap_or_else(|e| panic!("Failed to load {}: {e}", dll_path.display()));
            WebKitApi {
                wk_context_create: load_sym(&lib, b"WKContextCreate\0"),
                wk_page_configuration_create: load_sym(&lib, b"WKPageConfigurationCreate\0"),
                wk_page_configuration_set_context: load_sym(
                    &lib,
                    b"WKPageConfigurationSetContext\0",
                ),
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
                wk_view_create: load_sym(&lib, b"WKViewCreate\0"),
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
                wk_page_evaluate_js_in_main_frame: load_sym(
                    &lib,
                    b"WKPageEvaluateJavaScriptInMainFrame\0",
                ),
                wk_page_set_page_navigation_client: load_sym(
                    &lib,
                    b"WKPageSetPageNavigationClient\0",
                ),
                wk_navigation_action_copy_request: load_sym(
                    &lib,
                    b"WKNavigationActionCopyRequest\0",
                ),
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
                wk_release: load_sym(&lib, b"WKRelease\0"),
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
