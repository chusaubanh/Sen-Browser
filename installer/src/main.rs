#![windows_subsystem = "windows"]

mod ops;
mod win32;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, GetDC, GetDeviceCaps, ReleaseDC, SetBkMode, SetTextColor,
    COLOR_BTNFACE, HBRUSH, HDC, LOGPIXELSX, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_PROGRESS_CLASS, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX,
    PBM_SETPOS, PBM_SETRANGE32,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetSystemMetrics, LoadCursorW, LoadIconW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SendMessageW, SetProcessDPIAware, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    ES_AUTOHSCROLL, HICON, IDC_ARROW, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK,
    MB_YESNO, MSG, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_CTLCOLORSTATIC, WM_DESTROY, WNDCLASSEXW, WS_BORDER, WS_CAPTION, WS_MINIMIZEBOX,
    WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP,
};

use ops::{default_install_dir, is_installed_at, normalize_install_dir, perform_install, perform_uninstall};
use win32::{
    browse_folder, create_button, create_checkbox, create_child, get_text, is_checked, make_font,
    scale_dpi, set_text, show_msg, to_wide, SS_ICON,
};

const ID_PATH_EDIT: usize = 101;
const ID_BROWSE_BTN: usize = 102;
const ID_CHK_DESKTOP: usize = 103;
const ID_CHK_STARTMENU: usize = 104;
const ID_CHK_LAUNCH: usize = 105;
const ID_UNINSTALL_BTN: usize = 106;
const ID_INSTALL_BTN: usize = 107;
const ID_CLOSE_BTN: usize = 108;

const WM_APP_PROGRESS: u32 = WM_APP + 1;
const WM_APP_DONE: u32 = WM_APP + 2;
const WM_APP_BROWSED: u32 = WM_APP + 3;

struct UiHandles {
    hwnd_main: isize,
    hwnd_header_title: isize,
    hwnd_header_sub: isize,
    hwnd_path: isize,
    hwnd_browse: isize,
    hwnd_chk_desktop: isize,
    hwnd_chk_start: isize,
    hwnd_chk_launch: isize,
    hwnd_status: isize,
    hwnd_progress: isize,
    hwnd_uninstall: isize,
    hwnd_install: isize,
    hwnd_close: isize,
    font_title: isize,
    font_body: isize,
    font_small: isize,
    brush_header: isize,
}

static UI: OnceLock<UiHandles> = OnceLock::new();
static BUSY: AtomicBool = AtomicBool::new(false);
static STATUS_TEXT: OnceLock<Mutex<String>> = OnceLock::new();
static BROWSED_PATH: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static DONE_RESULT: OnceLock<Mutex<Option<Result<String, String>>>> = OnceLock::new();

fn refresh_installed_buttons() {
    let Some(ui) = UI.get() else {
        return;
    };
    if BUSY.load(Ordering::Relaxed) {
        return;
    }
    let path_str = get_text(ui.hwnd_path);
    let installed = is_installed_at(&normalize_install_dir(Path::new(path_str.trim())));
    unsafe {
        EnableWindow(ui.hwnd_uninstall as HWND, if installed { 1 } else { 0 });
    }
    if installed {
        set_text(ui.hwnd_install, "Update / Reinstall");
        set_text(
            ui.hwnd_status,
            "Sen Browser is already installed. Ready to update or uninstall.",
        );
    } else {
        set_text(ui.hwnd_install, "Install");
        set_text(ui.hwnd_status, "Ready to install Sen Browser.");
    }
}

fn post_progress(hwnd_main: isize, pct: usize, msg: &str) {
    if let Ok(mut guard) = STATUS_TEXT.get_or_init(|| Mutex::new(String::new())).lock() {
        *guard = msg.to_string();
    }
    unsafe {
        PostMessageW(hwnd_main as HWND, WM_APP_PROGRESS, pct, 0);
    }
}

fn post_done(hwnd_main: isize, res: Result<String, String>) {
    if let Ok(mut guard) = DONE_RESULT.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(res);
    }
    unsafe {
        PostMessageW(hwnd_main as HWND, WM_APP_DONE, 0, 0);
    }
}

fn set_controls_busy(busy: bool) {
    BUSY.store(busy, Ordering::Relaxed);
    let Some(ui) = UI.get() else {
        return;
    };
    let en = if busy { 0 } else { 1 };
    unsafe {
        for h in [
            ui.hwnd_path,
            ui.hwnd_browse,
            ui.hwnd_chk_desktop,
            ui.hwnd_chk_start,
            ui.hwnd_chk_launch,
            ui.hwnd_install,
            ui.hwnd_uninstall,
            ui.hwnd_close,
        ] {
            EnableWindow(h as HWND, en);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let hdc = GetDC(hwnd);
            let dpi = GetDeviceCaps(hdc, LOGPIXELSX as i32).max(96);
            ReleaseDC(hwnd, hdc);

            let hinst = GetModuleHandleW(std::ptr::null());
            let font_title = make_font(dpi, 14, true);
            let font_body = make_font(dpi, 9, false);
            let font_small = make_font(dpi, 8, false);
            let brush_header = CreateSolidBrush(0x00F6EFF9);

            create_child(
                "STATIC",
                "",
                0,
                0,
                0,
                0,
                scale_dpi(520, dpi),
                scale_dpi(78, dpi),
                hwnd,
                0,
                hinst,
                std::ptr::null_mut(),
            );

            let hicon = LoadIconW(hinst, 1 as *const u16);
            let icon_ctrl = create_child(
                "STATIC",
                "",
                SS_ICON,
                0,
                scale_dpi(20, dpi),
                scale_dpi(16, dpi),
                scale_dpi(44, dpi),
                scale_dpi(44, dpi),
                hwnd,
                0,
                hinst,
                std::ptr::null_mut(),
            );
            if !hicon.is_null() {
                SendMessageW(icon_ctrl as HWND, 0x0170, hicon as WPARAM, 0);
            }

            let hwnd_header_title = create_child(
                "STATIC",
                "Sen Browser Setup",
                0,
                0,
                scale_dpi(78, dpi),
                scale_dpi(16, dpi),
                scale_dpi(410, dpi),
                scale_dpi(26, dpi),
                hwnd,
                0,
                hinst,
                font_title,
            );
            let hwnd_header_sub = create_child(
                "STATIC",
                "Lightweight WebKit Browser for Windows  •  v0.1.0",
                0,
                0,
                scale_dpi(78, dpi),
                scale_dpi(44, dpi),
                scale_dpi(410, dpi),
                scale_dpi(20, dpi),
                hwnd,
                0,
                hinst,
                font_body,
            );
            create_child(
                "STATIC",
                "Install Location:",
                0,
                0,
                scale_dpi(20, dpi),
                scale_dpi(96, dpi),
                scale_dpi(200, dpi),
                scale_dpi(18, dpi),
                hwnd,
                0,
                hinst,
                font_body,
            );

            let hwnd_path = create_child(
                "EDIT",
                &default_install_dir().to_string_lossy(),
                WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                scale_dpi(20, dpi),
                scale_dpi(118, dpi),
                scale_dpi(376, dpi),
                scale_dpi(26, dpi),
                hwnd,
                ID_PATH_EDIT,
                hinst,
                font_body,
            );
            let hwnd_browse = create_button(
                "Browse...",
                scale_dpi(404, dpi),
                scale_dpi(117, dpi),
                scale_dpi(94, dpi),
                scale_dpi(28, dpi),
                hwnd,
                ID_BROWSE_BTN,
                hinst,
                font_body,
                false,
            );
            let hwnd_chk_desktop = create_checkbox(
                "Create Desktop shortcut",
                scale_dpi(20, dpi),
                scale_dpi(160, dpi),
                scale_dpi(250, dpi),
                scale_dpi(22, dpi),
                hwnd,
                ID_CHK_DESKTOP,
                hinst,
                font_body,
                true,
            );
            let hwnd_chk_start = create_checkbox(
                "Create Start Menu shortcut",
                scale_dpi(20, dpi),
                scale_dpi(186, dpi),
                scale_dpi(250, dpi),
                scale_dpi(22, dpi),
                hwnd,
                ID_CHK_STARTMENU,
                hinst,
                font_body,
                true,
            );
            let hwnd_chk_launch = create_checkbox(
                "Launch Sen Browser after installation",
                scale_dpi(20, dpi),
                scale_dpi(212, dpi),
                scale_dpi(300, dpi),
                scale_dpi(22, dpi),
                hwnd,
                ID_CHK_LAUNCH,
                hinst,
                font_body,
                true,
            );
            let hwnd_status = create_child(
                "STATIC",
                "Ready to install Sen Browser.",
                0,
                0,
                scale_dpi(20, dpi),
                scale_dpi(250, dpi),
                scale_dpi(478, dpi),
                scale_dpi(18, dpi),
                hwnd,
                0,
                hinst,
                font_small,
            );
            let hwnd_progress = create_child(
                "msctls_progress32",
                "",
                0,
                0,
                scale_dpi(20, dpi),
                scale_dpi(272, dpi),
                scale_dpi(478, dpi),
                scale_dpi(18, dpi),
                hwnd,
                0,
                hinst,
                std::ptr::null_mut(),
            );
            SendMessageW(hwnd_progress as HWND, PBM_SETRANGE32, 0, 100);

            let hwnd_uninstall = create_button(
                "Uninstall",
                scale_dpi(20, dpi),
                scale_dpi(310, dpi),
                scale_dpi(98, dpi),
                scale_dpi(30, dpi),
                hwnd,
                ID_UNINSTALL_BTN,
                hinst,
                font_body,
                false,
            );
            let hwnd_install = create_button(
                "Install",
                scale_dpi(266, dpi),
                scale_dpi(310, dpi),
                scale_dpi(134, dpi),
                scale_dpi(30, dpi),
                hwnd,
                ID_INSTALL_BTN,
                hinst,
                font_body,
                true,
            );
            let hwnd_close = create_button(
                "Close",
                scale_dpi(408, dpi),
                scale_dpi(310, dpi),
                scale_dpi(90, dpi),
                scale_dpi(30, dpi),
                hwnd,
                ID_CLOSE_BTN,
                hinst,
                font_body,
                false,
            );

            let _ = UI.set(UiHandles {
                hwnd_main: hwnd as isize,
                hwnd_header_title,
                hwnd_header_sub,
                hwnd_path,
                hwnd_browse,
                hwnd_chk_desktop,
                hwnd_chk_start,
                hwnd_chk_launch,
                hwnd_status,
                hwnd_progress,
                hwnd_uninstall,
                hwnd_install,
                hwnd_close,
                font_title: font_title as isize,
                font_body: font_body as isize,
                font_small: font_small as isize,
                brush_header: brush_header as isize,
            });

            refresh_installed_buttons();
            0
        }
        WM_CTLCOLORSTATIC => {
            if let Some(ui) = UI.get() {
                let ctrl = lparam as isize;
                if ctrl == ui.hwnd_header_title || ctrl == ui.hwnd_header_sub {
                    SetBkMode(wparam as HDC, TRANSPARENT as i32);
                    SetTextColor(
                        wparam as HDC,
                        if ctrl == ui.hwnd_header_title { 0x005B189D } else { 0x00665566 },
                    );
                    return ui.brush_header as LRESULT;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as usize;
            let code = ((wparam >> 16) & 0xFFFF) as u16;
            if id == ID_PATH_EDIT && code == 0x0300 {
                refresh_installed_buttons();
                return 0;
            }
            let Some(ui) = UI.get() else {
                return 0;
            };
            match id {
                ID_BROWSE_BTN => {
                    if BUSY.load(Ordering::Relaxed) {
                        return 0;
                    }
                    let cur = get_text(ui.hwnd_path);
                    let hwnd_main = ui.hwnd_main;
                    set_controls_busy(true);
                    std::thread::spawn(move || {
                        let chosen = browse_folder(&cur);
                        if let Ok(mut guard) = BROWSED_PATH.get_or_init(|| Mutex::new(None)).lock() {
                            *guard = chosen;
                        }
                        PostMessageW(hwnd_main as HWND, WM_APP_BROWSED, 0, 0);
                    });
                }
                ID_INSTALL_BTN => {
                    if BUSY.load(Ordering::Relaxed) {
                        return 0;
                    }
                    let dir = PathBuf::from(get_text(ui.hwnd_path).trim());
                    if dir.as_os_str().is_empty() {
                        show_msg(
                            hwnd,
                            "Sen Browser Setup",
                            "Please choose an install folder.",
                            MB_OK | MB_ICONERROR,
                        );
                        return 0;
                    }
                    let dir = normalize_install_dir(&dir);
                    set_text(ui.hwnd_path, &dir.to_string_lossy());
                    let hwnd_main = ui.hwnd_main;
                    let make_desk = is_checked(ui.hwnd_chk_desktop);
                    let make_start = is_checked(ui.hwnd_chk_start);
                    let launch = is_checked(ui.hwnd_chk_launch);
                    set_controls_busy(true);
                    SendMessageW(ui.hwnd_progress as HWND, PBM_SETPOS, 5, 0);
                    std::thread::spawn(move || {
                        let res = perform_install(dir, make_desk, make_start, launch, |pct, m| {
                            post_progress(hwnd_main, pct, m);
                        });
                        post_done(hwnd_main, res);
                    });
                }
                ID_UNINSTALL_BTN => {
                    if BUSY.load(Ordering::Relaxed) {
                        return 0;
                    }
                    let ans = show_msg(
                        hwnd,
                        "Uninstall Sen Browser",
                        "Are you sure you want to uninstall Sen Browser?\n(Your saved passwords and history in %APPDATA%\\SenBrowser will be preserved.)",
                        MB_YESNO | MB_ICONQUESTION,
                    );
                    if ans != 6 {
                        return 0;
                    }
                    let hwnd_main = ui.hwnd_main;
                    let dir = normalize_install_dir(Path::new(get_text(ui.hwnd_path).trim()));
                    set_controls_busy(true);
                    SendMessageW(ui.hwnd_progress as HWND, PBM_SETPOS, 10, 0);
                    std::thread::spawn(move || {
                        let res = perform_uninstall(dir, |pct, m| {
                            post_progress(hwnd_main, pct, m);
                        });
                        post_done(hwnd_main, res);
                    });
                }
                ID_CLOSE_BTN => {
                    if !BUSY.load(Ordering::Relaxed) {
                        DestroyWindow(hwnd);
                    }
                }
                _ => {}
            }
            0
        }
        WM_APP_BROWSED => {
            set_controls_busy(false);
            if let Some(chosen) = BROWSED_PATH
                .get()
                .and_then(|m| m.lock().ok())
                .and_then(|mut g| g.take())
            {
                if let Some(ui) = UI.get() {
                    let target = normalize_install_dir(Path::new(&chosen))
                        .to_string_lossy()
                        .to_string();
                    set_text(ui.hwnd_path, &target);
                }
            }
            refresh_installed_buttons();
            0
        }
        WM_APP_PROGRESS => {
            if let Some(ui) = UI.get() {
                SendMessageW(ui.hwnd_progress as HWND, PBM_SETPOS, wparam, 0);
                if let Some(txt) = STATUS_TEXT.get().and_then(|m| m.lock().ok()) {
                    set_text(ui.hwnd_status, &txt);
                }
            }
            0
        }
        WM_APP_DONE => {
            set_controls_busy(false);
            let res = DONE_RESULT
                .get()
                .and_then(|m| m.lock().ok())
                .and_then(|mut g| g.take());
            refresh_installed_buttons();
            if let Some(r) = res {
                match r {
                    Ok(msg_txt) => {
                        show_msg(hwnd, "Sen Browser Setup", &msg_txt, MB_OK | MB_ICONINFORMATION);
                    }
                    Err(err_txt) => {
                        if let Some(ui) = UI.get() {
                            set_text(ui.hwnd_status, &format!("Error: {err_txt}"));
                        }
                        show_msg(hwnd, "Sen Browser Setup Error", &err_txt, MB_OK | MB_ICONERROR);
                    }
                }
            }
            0
        }
        WM_CLOSE => {
            if !BUSY.load(Ordering::Relaxed) {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            if let Some(ui) = UI.get() {
                for obj in [ui.font_title, ui.font_body, ui.font_small, ui.brush_header] {
                    DeleteObject(obj as _);
                }
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        show_msg(
            std::ptr::null_mut(),
            "Sen Browser Setup Error",
            &format!("{info}"),
            MB_OK | MB_ICONERROR,
        );
    }));
    unsafe {
        SetProcessDPIAware();
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_PROGRESS_CLASS,
        };
        InitCommonControlsEx(&icc);

        let hinst = GetModuleHandleW(std::ptr::null());
        let cls_name = to_wide("SenBrowserSetupWindow");
        let hicon: HICON = LoadIconW(hinst, 1 as *const u16);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: hicon,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as HBRUSH,
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls_name.as_ptr(),
            hIconSm: hicon,
        };
        RegisterClassExW(&wc);

        let hdc = GetDC(std::ptr::null_mut());
        let dpi = GetDeviceCaps(hdc, LOGPIXELSX as i32).max(96);
        ReleaseDC(std::ptr::null_mut(), hdc);

        let win_w = scale_dpi(536, dpi);
        let win_h = scale_dpi(392, dpi);
        let x = ((GetSystemMetrics(SM_CXSCREEN) - win_w) / 2).max(0);
        let y = ((GetSystemMetrics(SM_CYSCREEN) - win_h) / 2).max(0);

        let title = to_wide("Sen Browser Setup");
        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            x,
            y,
            win_w,
            win_h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        ShowWindow(hwnd, SW_SHOW);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
