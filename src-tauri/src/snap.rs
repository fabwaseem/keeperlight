// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Windows 11 shows its snap layouts only over a real maximise button. The title bar is drawn
//! by the web view, so a small invisible child window sits on that button and answers for it.
#![cfg(windows)]
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static CHILD: AtomicIsize = AtomicIsize::new(0);
static HOVER: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<AppHandle> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn hover(on: bool) {
    if HOVER.swap(on, Ordering::Relaxed) != on
        && let Some(a) = APP.get() {
            let _ = a.emit("max-hover", on);
        }
}

/// Must run on the thread that owns `parent`.
pub fn attach(app: &AppHandle, parent: isize) {
    if APP.set(app.clone()).is_err() {
        return;
    }
    let class = wide("KEEPERLIGHT_MAX_BUTTON");
    // SAFETY: called on the window's own thread; `class` outlives both calls and the
    // procedure below has the signature Windows expects.
    let child = unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        // Alpha 1 of 255: invisible, yet it still receives the mouse. Needs app.manifest.
        let c = CreateWindowExW(WS_EX_LAYERED, class.as_ptr(), class.as_ptr(), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, 0, 0, 0, 0, parent as HWND, std::ptr::null_mut(), inst, std::ptr::null());
        if c.is_null() || SetLayeredWindowAttributes(c, 0, 1, LWA_ALPHA) == 0 {
            tracing::warn!("snap layouts are off: the button window could not be made invisible");
            if !c.is_null() {
                DestroyWindow(c);
            }
            return;
        }
        c
    };
    CHILD.store(child as isize, Ordering::SeqCst);
}

pub fn place(x: i32, y: i32, w: i32, h: i32) {
    let c = CHILD.load(Ordering::SeqCst);
    if c != 0 {
        // SAFETY: the handle was created above; Windows rejects it safely if already destroyed.
        unsafe { SetWindowPos(c as HWND, HWND_TOP, x, y, w, h, SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
    }
}

unsafe extern "system" fn proc(win: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => return HTMAXBUTTON as LRESULT,
        WM_NCMOUSEMOVE => {
            hover(true);
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: win, dwHoverTime: 0 };
            // SAFETY: `t` is a valid, fully initialised structure.
            unsafe { TrackMouseEvent(&mut t) };
        }
        WM_NCMOUSELEAVE => hover(false),
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => return 0,
        WM_NCLBUTTONUP => {
            // SAFETY: the parent is the app's main window and lives longer than this child.
            unsafe {
                let p = GetParent(win);
                let cmd = if IsZoomed(p) != 0 { SC_RESTORE } else { SC_MAXIMIZE };
                PostMessageW(p, WM_SYSCOMMAND, cmd as WPARAM, 0);
            }
            return 0;
        }
        _ => {}
    }
    // SAFETY: arguments are passed through unchanged.
    unsafe { DefWindowProcW(win, msg, w, l) }
}
