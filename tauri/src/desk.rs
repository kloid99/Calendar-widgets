//! 창 위치 모드: 바탕화면에 고정 / 보통 창 / 항상 위.
//! '바탕화면에 고정'은 위젯이 앞으로 나오지 않게, 포커스를 잃을 때마다 창을 맨 아래(HWND_BOTTOM)로 보낸다.
//! '바탕화면 보기'(Win+D) 등으로 최소화되면 다시 띄운다.

use crate::state::AppState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// 크게 보기(작업 영역 가득) 중이면 바탕화면 고정 동작을 잠시 멈춘다.
pub static FULL: AtomicBool = AtomicBool::new(false);
pub fn is_full() -> bool {
    FULL.load(Ordering::Relaxed)
}
use tauri::{AppHandle, Manager, WebviewWindow};

#[cfg(windows)]
mod win {
    #[link(name = "user32")]
    extern "system" {
        pub fn SetWindowPos(h: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        pub fn GetForegroundWindow() -> isize;
        pub fn IsIconic(h: isize) -> i32;
        pub fn IsWindowVisible(h: isize) -> i32;
        pub fn ShowWindow(h: isize, cmd: i32) -> i32;
        pub fn MonitorFromWindow(h: isize, flags: u32) -> isize;
    }
    pub const MONITOR_DEFAULTTONEAREST: u32 = 2;

    /// 전면 창이 위젯과 같은 모니터에 있고 위젯이 아닐 때만 true.
    /// 다른 모니터의 창을 눌렀을 때는 위젯을 뒤로 보내지 않는다 (듀얼 모니터).
    pub unsafe fn other_window_in_front(h: isize) -> bool {
        let fg = GetForegroundWindow();
        fg != 0 && fg != h && MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)
    }
    pub const HWND_BOTTOM: isize = 1;
    pub const SWP_NOSIZE_NOMOVE_NOACTIVATE: u32 = 0x0001 | 0x0002 | 0x0010;
    pub const SW_SHOWNOACTIVATE: i32 = 4;
}

#[cfg(windows)]
fn hwnd(w: &WebviewWindow) -> Option<isize> {
    w.hwnd().ok().map(|h| h.0 as isize)
}

/// 같은 모니터의 다른 창이 앞에 있을 때만 위젯을 뒤로 보낸다.
pub fn to_bottom_if_covered(w: &WebviewWindow) {
    if is_full() {
        return;
    }
    #[cfg(windows)]
    if let Some(h) = hwnd(w) {
        unsafe {
            if win::other_window_in_front(h) {
                win::SetWindowPos(h, win::HWND_BOTTOM, 0, 0, 0, 0, win::SWP_NOSIZE_NOMOVE_NOACTIVATE);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = w;
}

/// 창을 다른 창들 뒤로 보낸다.
pub fn to_bottom(w: &WebviewWindow) {
    #[cfg(windows)]
    if let Some(h) = hwnd(w) {
        unsafe {
            win::SetWindowPos(h, win::HWND_BOTTOM, 0, 0, 0, 0, win::SWP_NOSIZE_NOMOVE_NOACTIVATE);
        }
    }
    #[cfg(not(windows))]
    let _ = w;
}

/// 모드를 창에 적용한다.
pub fn apply(w: &WebviewWindow, mode: &str) {
    let _ = w.set_always_on_top(mode == "top");
    let _ = w.set_skip_taskbar(mode == "desk");
    if mode == "desk" {
        to_bottom(w);
    }
}

/// 바탕화면 고정 모드를 지켜 주는 감시 스레드. 0.4초마다 가볍게 확인한다.
pub fn start_keeper(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(400));
        let mode = app.state::<AppState>().cfg.lock().map(|c| c.mode.clone()).unwrap_or_default();
        if mode != "desk" || is_full() {
            continue;
        }
        let Some(w) = app.get_webview_window("main") else { continue };
        #[cfg(windows)]
        if let Some(h) = hwnd(&w) {
            unsafe {
                // 숨김(트레이로 닫음) 상태면 건드리지 않는다.
                if win::IsWindowVisible(h) == 0 && win::IsIconic(h) == 0 {
                    continue;
                }
                if win::IsIconic(h) != 0 {
                    win::ShowWindow(h, win::SW_SHOWNOACTIVATE);
                }
                if win::other_window_in_front(h) {
                    win::SetWindowPos(h, win::HWND_BOTTOM, 0, 0, 0, 0, win::SWP_NOSIZE_NOMOVE_NOACTIVATE);
                }
            }
        }
        #[cfg(not(windows))]
        let _ = w;
    });
}
