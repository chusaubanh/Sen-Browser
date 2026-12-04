use std::os::windows::process::CommandExt;
use std::process::Command;
use windows_sys::Win32::Foundation::{HWND, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateFontW, FW_BOLD, FW_NORMAL, HFONT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowTextLengthW, GetWindowTextW, MessageBoxW, SendMessageW,
    SetWindowTextW, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON,
    WS_CHILD, WS_TABSTOP, WS_VISIBLE,
};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const BST_CHECKED_VAL: usize = 1;
pub const SS_ICON: u32 = 3;

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn scale_dpi(val: i32, dpi: i32) -> i32 {
    (val * dpi + 48) / 96
}

pub fn show_msg(hwnd: HWND, title: &str, text: &str, flags: u32) -> i32 {
    let t = to_wide(title);
    let m = to_wide(text);
    unsafe { MessageBoxW(hwnd, m.as_ptr(), t.as_ptr(), flags) }
}

pub fn set_text(hwnd: isize, text: &str) {
    let w = to_wide(text);
    unsafe {
        SetWindowTextW(hwnd as HWND, w.as_ptr());
    }
}

pub fn get_text(hwnd: isize) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd as HWND);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd as HWND, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

pub fn is_checked(hwnd: isize) -> bool {
    unsafe { SendMessageW(hwnd as HWND, BM_GETCHECK, 0, 0) as usize == BST_CHECKED_VAL }
}

pub fn run_hidden(program: &str, args: &[&str]) -> Result<(), String> {
    let out = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("{program} failed: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}

pub fn reg_add_sz(key: &str, name: &str, value: &str) {
    let _ = run_hidden("reg", &["add", key, "/v", name, "/t", "REG_SZ", "/d", value, "/f"]);
}

pub fn reg_add_dword(key: &str, name: &str, value: &str) {
    let _ = run_hidden(
        "reg",
        &["add", key, "/v", name, "/t", "REG_DWORD", "/d", value, "/f"],
    );
}

pub unsafe fn make_font(dpi: i32, pt: i32, bold: bool) -> HFONT {
    let height = -((pt * dpi + 36) / 72);
    let face = to_wide("Segoe UI");
    CreateFontW(
        height,
        0,
        0,
        0,
        if bold { FW_BOLD as i32 } else { FW_NORMAL as i32 },
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        face.as_ptr(),
    )
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn create_child(
    class_name: &str,
    text: &str,
    style: u32,
    ex_style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    id: usize,
    hinstance: *mut core::ffi::c_void,
    font: HFONT,
) -> isize {
    let cls = to_wide(class_name);
    let txt = to_wide(text);
    let hwnd = CreateWindowExW(
        ex_style,
        cls.as_ptr(),
        txt.as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        x,
        y,
        w,
        h,
        parent,
        id as _,
        hinstance,
        std::ptr::null(),
    );
    if !font.is_null() {
        SendMessageW(hwnd, 0x0030 /* WM_SETFONT */, font as WPARAM, 1);
    }
    hwnd as isize
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn create_checkbox(
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    id: usize,
    hinstance: *mut core::ffi::c_void,
    font: HFONT,
    checked: bool,
) -> isize {
    let hwnd = create_child(
        "BUTTON",
        text,
        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        0,
        x,
        y,
        w,
        h,
        parent,
        id,
        hinstance,
        font,
    );
    if checked {
        SendMessageW(hwnd as HWND, BM_SETCHECK, BST_CHECKED_VAL, 0);
    }
    hwnd
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn create_button(
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    id: usize,
    hinstance: *mut core::ffi::c_void,
    font: HFONT,
    is_default: bool,
) -> isize {
    let style = WS_TABSTOP | if is_default { BS_DEFPUSHBUTTON } else { BS_PUSHBUTTON } as u32;
    create_child("BUTTON", text, style, 0, x, y, w, h, parent, id, hinstance, font)
}

pub fn browse_folder(initial: &str) -> Option<String> {
    let init_esc = initial.replace('\'', "''");
    let ps = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
         $d.Description = 'Select Sen Browser installation folder'; \
         if (Test-Path '{init_esc}') {{ $d.SelectedPath = '{init_esc}' }}; \
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.SelectedPath }}"
    );
    let out = Command::new("powershell")
        .args(["-Sta", "-NoProfile", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if chosen.is_empty() {
        None
    } else {
        Some(chosen)
    }
}
