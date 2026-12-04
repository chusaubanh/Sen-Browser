//! Native evidence of a real key press or mouse click, so page script cannot fake a user gesture.
//! A WH_GETMESSAGE hook on the UI thread stamps the window that received the input; a gated IPC
//! message from a web view is accepted only if that view got input shortly before, once per input.
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, IsChild, SetWindowsHookExW, MSG, PM_REMOVE, WH_GETMESSAGE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_XBUTTONDOWN,
};

/// How long a real input stays valid; page script runs a little after the input is dispatched.
pub const GESTURE_WINDOW: Duration = Duration::from_millis(1500);
const KEEP: usize = 8;

/// Recent real inputs as (window handle, time), newest last.
#[derive(Default)]
pub struct InputGate {
    inputs: Vec<(usize, Instant)>,
}

impl InputGate {
    pub fn record(&mut self, window: usize, now: Instant) {
        if self.inputs.len() == KEEP {
            self.inputs.remove(0);
        }
        self.inputs.push((window, now));
    }

    /// True once per fresh input whose window `belongs` to the view asking; the input is consumed.
    pub fn take(&mut self, belongs: impl Fn(usize) -> bool, now: Instant) -> bool {
        self.inputs.retain(|(_, at)| now.saturating_duration_since(*at) <= GESTURE_WINDOW);
        match self.inputs.iter().rposition(|(window, _)| belongs(*window)) {
            Some(index) => {
                self.inputs.remove(index);
                true
            }
            None => false,
        }
    }
}

thread_local! {
    static GATE: RefCell<InputGate> = RefCell::new(InputGate::default());
}

unsafe extern "system" fn on_get_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam == PM_REMOVE as WPARAM && lparam != 0 {
        let msg = &*(lparam as *const MSG);
        // Presses only: a click is one input, and its release (where `click` fires) follows within the window.
        if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN | WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_XBUTTONDOWN) {
            GATE.with(|gate| gate.borrow_mut().record(msg.hwnd as usize, Instant::now()));
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// Call once on the UI thread before the event loop runs.
pub fn install() {
    unsafe {
        SetWindowsHookExW(WH_GETMESSAGE, Some(on_get_message), std::ptr::null_mut(), GetCurrentThreadId());
    }
}

/// Consume one real input aimed at `view` (the WebKit view window or any child of it).
pub fn take_for_view(view: HWND) -> bool {
    GATE.with(|gate| {
        gate.borrow_mut().take(
            |window| window == view as usize || unsafe { IsChild(view, window as HWND) != 0 },
            Instant::now(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_input_means_no_gesture() {
        let mut gate = InputGate::default();
        assert!(!gate.take(|w| w == 1, Instant::now()));
    }

    #[test]
    fn one_input_authorizes_exactly_one_message() {
        let mut gate = InputGate::default();
        let t = Instant::now();
        gate.record(1, t);
        assert!(gate.take(|w| w == 1, t));
        assert!(!gate.take(|w| w == 1, t));
    }

    #[test]
    fn stale_input_is_rejected() {
        let mut gate = InputGate::default();
        let t = Instant::now();
        gate.record(1, t);
        assert!(!gate.take(|w| w == 1, t + GESTURE_WINDOW + Duration::from_millis(1)));
        gate.record(1, t);
        assert!(gate.take(|w| w == 1, t + GESTURE_WINDOW));
    }

    #[test]
    fn input_on_another_view_does_not_count() {
        let mut gate = InputGate::default();
        let t = Instant::now();
        gate.record(2, t);
        assert!(!gate.take(|w| w == 1, t));
        assert!(gate.take(|w| w == 2, t), "the other view's input is still unspent");
    }

    #[test]
    fn child_windows_count_for_their_view() {
        let mut gate = InputGate::default();
        let t = Instant::now();
        gate.record(11, t);
        assert!(gate.take(|w| w == 10 || w == 11, t));
    }

    #[test]
    fn old_inputs_do_not_pile_up() {
        let mut gate = InputGate::default();
        let t = Instant::now();
        for _ in 0..50 {
            gate.record(1, t);
        }
        assert_eq!(gate.inputs.len(), KEEP);
    }
}
