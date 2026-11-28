use super::webkit_ffi::set_hwnd_bounds;
use std::{ptr::null_mut, sync::OnceLock};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, EndPaint, FillRect, GetStockObject, RedrawWindow, SetDCBrushColor, DC_BRUSH,
        PAINTSTRUCT, RDW_INVALIDATE, RDW_UPDATENOW,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetParent, GetWindowLongPtrW, IsWindow,
        KillTimer, RegisterClassW, SetTimer, SetWindowLongPtrW, ShowWindow, GWLP_USERDATA, SW_HIDE,
        WM_ERASEBKGND, WM_PAINT, WM_TIMER, WNDCLASSW, WS_CHILD, WS_DISABLED, WS_VISIBLE,
    },
};

static COVER_CLASS: OnceLock<Vec<u16>> = OnceLock::new();
const COVER_TIMEOUT: usize = 1;

pub struct LoadingCover {
    hwnd: HWND,
    dark_background: isize,
}

impl LoadingCover {
    pub fn new(parent: HWND, width: i32, height: i32, dark: bool, settings: bool) -> Option<Self> {
        unsafe {
            let class = COVER_CLASS.get_or_init(|| {
                let name: Vec<u16> = "SenNewTabLoadingCover\0".encode_utf16().collect();
                let mut class: WNDCLASSW = std::mem::zeroed();
                class.lpfnWndProc = Some(cover_proc);
                class.hInstance = GetModuleHandleW(std::ptr::null());
                class.lpszClassName = name.as_ptr();
                RegisterClassW(&class);
                name
            });
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_DISABLED | WS_VISIBLE,
                0,
                0,
                width.max(1),
                height.max(1),
                parent,
                null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return None;
            }
            let cover = Self {
                hwnd,
                dark_background: if settings { 0x1e_1c_1c } else { 0x19_16_16 },
            };
            cover.set_theme(dark);
            // A lost paint notification must not keep the new tab covered.
            if SetTimer(hwnd, COVER_TIMEOUT, 1_200, None) == 0 {
                return None;
            }
            Some(cover)
        }
    }

    pub fn resize(&self, width: i32, height: i32) {
        set_hwnd_bounds(self.hwnd, 0, 0, width, height);
    }

    pub fn reveal(self) {
        unsafe {
            let view = GetParent(self.hwnd);
            ShowWindow(self.hwnd, SW_HIDE);
            if !view.is_null() {
                RedrawWindow(
                    view,
                    std::ptr::null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_UPDATENOW,
                );
            }
        }
    }

    pub fn set_theme(&self, dark: bool) {
        // Win32 COLORREF stores the red byte first. Match the internal page's CSS.
        let color = if dark {
            self.dark_background
        } else {
            0xf7_f5_f5
        };
        unsafe {
            if GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) != color {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, color);
                RedrawWindow(
                    self.hwnd,
                    std::ptr::null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_UPDATENOW,
                );
            }
        }
    }
}

impl Drop for LoadingCover {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.hwnd) != 0 {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn cover_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut paint);
            let color = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as COLORREF;
            SetDCBrushColor(dc, if color == 0 { 0xf7_f5_f5 } else { color });
            FillRect(dc, &paint.rcPaint, GetStockObject(DC_BRUSH));
            EndPaint(hwnd, &paint);
            0
        }
        WM_TIMER if wparam == COVER_TIMEOUT => {
            KillTimer(hwnd, COVER_TIMEOUT);
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
