//! Windows: the focused text field through UI Automation (its TextPattern and ValuePattern).
//!
//! Coordinates are logical pixels, so the rest of the app sizes things as on a Mac: on each monitor, a physical point
//! is `origin + (p - origin) / scale`, with the monitor's own origin kept. `to_physical` goes back, for placing our
//! windows. Offsets are UTF-16 code units of the text the TextPattern reads; providers count "characters" their own
//! way (a `\r\n`, an emoji), so a position is found by moving and then checked against the text before it.
#![allow(non_upper_case_globals)]
use super::{Field, Focus, Page, Rect, Secure};
use std::cell::RefCell;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{Interface, BOOL, BSTR, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Globalization::{
    ISpellChecker, ISpellCheckerFactory, ISpellingError, SpellCheckerFactory, CORRECTIVE_ACTION_GET_SUGGESTIONS, CORRECTIVE_ACTION_REPLACE,
};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, SAFEARRAY};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::EM_REPLACESEL;
use windows::Win32::UI::HiDpi::{GetAwarenessFromDpiAwarenessContext, GetThreadDpiAwarenessContext, GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_CONTROL,
    VK_DELETE, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

// ---- COM and UI Automation, one client per thread ----

thread_local! {
    static UIA: RefCell<Option<IUIAutomation>> = const { RefCell::new(None) };
    static AWARE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Every coordinate this module reads or writes is in physical pixels: the calling thread says it is per-monitor DPI
/// aware (a thread doesn't always inherit it from the process, and UI Automation, the cursor and window positions
/// would otherwise answer in a scaled space of their own).
fn aware() {
    AWARE.with(|a| {
        if !a.get() {
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            a.set(true);
        }
    });
}

/// This thread's UI Automation client (COM started on it, multithreaded where the thread allows).
fn uia() -> Option<IUIAutomation> {
    aware();
    UIA.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            unsafe {
                // The main thread is already single-threaded (the window's); that is fine for creating a client.
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let a: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                    .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))
                    .ok()?;
                // A hung app answers nothing for a while: don't wait on it for long.
                if let Ok(a2) = a.cast::<IUIAutomation2>() {
                    let _ = a2.SetConnectionTimeout(800);
                    let _ = a2.SetTransactionTimeout(800);
                }
                *slot = Some(a);
            }
        }
        slot.clone()
    })
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn u16len(s: &str) -> usize {
    s.encode_utf16().count()
}

// ---- Monitors and coordinates ----

#[derive(Clone, Copy, Debug)]
struct Monitor {
    /// Physical pixels.
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    /// Without the taskbar, physical.
    work: (f64, f64, f64, f64),
}

impl Monitor {
    fn logical(&self) -> Rect {
        Rect { x: self.x, y: self.y, w: self.w / self.scale, h: self.h / self.scale }
    }
    fn physical(&self) -> Rect {
        Rect { x: self.x, y: self.y, w: self.w, h: self.h }
    }
}

static MONITORS: Mutex<Option<(Instant, Vec<Monitor>)>> = Mutex::new(None);

fn monitors() -> Vec<Monitor> {
    aware();
    let mut g = MONITORS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, m)) = g.as_ref() {
        if at.elapsed() < Duration::from_secs(2) && !m.is_empty() {
            return m.clone();
        }
    }
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let out = unsafe { &mut *(data.0 as *mut Vec<Monitor>) };
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(h, &mut info) }.as_bool() {
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = unsafe { GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
            let (r, wk) = (info.rcMonitor, info.rcWork);
            out.push(Monitor {
                x: r.left as f64,
                y: r.top as f64,
                w: (r.right - r.left) as f64,
                h: (r.bottom - r.top) as f64,
                scale: (dx.max(96) as f64) / 96.0,
                work: (wk.left as f64, wk.top as f64, (wk.right - wk.left) as f64, (wk.bottom - wk.top) as f64),
            });
        }
        BOOL(1)
    }
    let mut v: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut Vec<Monitor> as isize));
    }
    *g = Some((Instant::now(), v.clone()));
    v
}

/// The monitor a rect (in one of the two spaces) is on: the one holding its point, else the nearest.
fn monitor_for(x: f64, y: f64, space: fn(&Monitor) -> Rect) -> Option<Monitor> {
    let ms = monitors();
    ms.iter().find(|m| space(m).contains(x, y)).copied().or_else(|| {
        ms.iter()
            .min_by(|a, b| {
                let d = |m: &Monitor| {
                    let r = space(m);
                    let dx = (r.x - x).max(0.0).max(x - (r.x + r.w));
                    let dy = (r.y - y).max(0.0).max(y - (r.y + r.h));
                    dx * dx + dy * dy
                };
                d(a).total_cmp(&d(b))
            })
            .copied()
    })
}

fn logical_point(x: f64, y: f64) -> (f64, f64) {
    match monitor_for(x, y, Monitor::physical) {
        Some(m) => (m.x + (x - m.x) / m.scale, m.y + (y - m.y) / m.scale),
        None => (x, y),
    }
}

fn logical_rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    match monitor_for(x, y, Monitor::physical) {
        Some(m) => Rect { x: m.x + (x - m.x) / m.scale, y: m.y + (y - m.y) / m.scale, w: w / m.scale, h: h / m.scale },
        None => Rect { x, y, w, h },
    }
}

fn from_rect(r: RECT) -> Rect {
    logical_rect(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64)
}

/// A logical rect (this module's coordinates) in physical pixels, for placing a window.
pub fn to_physical(r: Rect) -> Rect {
    match monitor_for(r.x, r.y, Monitor::logical) {
        Some(m) => Rect { x: m.x + (r.x - m.x) * m.scale, y: m.y + (r.y - m.y) * m.scale, w: r.w * m.scale, h: r.h * m.scale },
        None => r,
    }
}

fn physical_point(x: f64, y: f64) -> POINT {
    let p = to_physical(Rect { x, y, w: 0.0, h: 0.0 });
    POINT { x: p.x.round() as i32, y: p.y.round() as i32 }
}

/// Every display, in logical pixels, without the taskbar (cards stay above it).
pub fn screens() -> Vec<Rect> {
    monitors()
        .iter()
        .map(|m| { let (x, y, w, h) = m.work; logical_rect(x, y, w, h) })
        .collect()
}

// ---- Our own windows (the overlay, badge and card) ----

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut core::ffi::c_void)
}

/// Puts a window exactly on a logical rect without activating it or changing its place in the stack (the card,
/// shown last, stays above the badge that moves on every redraw; both are topmost windows).
pub fn place_window(h: isize, r: Rect) {
    aware();
    let p = to_physical(r);
    unsafe {
        let _ = SetWindowPos(
            hwnd(h),
            None,
            p.x.round() as i32,
            p.y.round() as i32,
            p.w.max(1.0).round() as i32,
            p.h.max(1.0).round() as i32,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Where a window is, in logical pixels.
pub fn window_frame(h: isize) -> Option<Rect> {
    aware();
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd(h), &mut r) }.ok()?;
    Some(from_rect(r))
}

/// Clicks on the window don't activate it (the app being written in keeps the keyboard), and it stays out of
/// Alt+Tab.
pub fn no_activate(h: isize) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize);
    }
}

/// Hides a window `show_no_activate` showed: Tauri's own hide() does nothing, since it never saw it shown.
pub fn hide(h: isize) {
    unsafe {
        let _ = ShowWindow(hwnd(h), SW_HIDE);
    }
}

/// Shows a window without taking the keyboard.
pub fn show_no_activate(h: isize) {
    unsafe {
        let _ = ShowWindow(hwnd(h), SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(hwnd(h), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS);
    }
}

// ---- Processes ----

pub(crate) fn exe_path(pid: i32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid as u32).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// An app's identity, as excluded-app lists name it: its executable, lowercase ("slack.exe").
pub fn bundle_of(pid: i32) -> String {
    exe_path(pid).map(|p| exe_name(&p)).unwrap_or_default()
}

pub(crate) fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase()
}

/// An app's name as people see it: its file description ("Slack"), else the executable's name.
pub fn name_of(pid: i32) -> String {
    exe_path(pid).map(|p| name_at(&p)).unwrap_or_default()
}

pub(crate) fn name_at(path: &str) -> String {
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    let stem = path.rsplit(['\\', '/']).next().unwrap_or("").trim_end_matches(".exe").trim_end_matches(".EXE").to_string();
    let w = wide(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(w.as_ptr()), None);
        if size == 0 {
            return stem;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(PCWSTR(w.as_ptr()), None, size, data.as_mut_ptr() as *mut _).is_err() {
            return stem;
        }
        let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let q = wide("\\VarFileInfo\\Translation");
        if !VerQueryValueW(data.as_ptr() as *const _, PCWSTR(q.as_ptr()), &mut p, &mut len).as_bool() || len < 4 {
            return stem;
        }
        let lang = *(p as *const u16);
        let cp = *((p as *const u16).add(1));
        let q = wide(&format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\FileDescription"));
        if VerQueryValueW(data.as_ptr() as *const _, PCWSTR(q.as_ptr()), &mut p, &mut len).as_bool() && len > 1 {
            let s = std::slice::from_raw_parts(p as *const u16, len as usize);
            let s = String::from_utf16_lossy(s).trim_end_matches('\0').trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
        stem
    }
}

pub(crate) fn pid_of_window(h: HWND) -> i32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid as i32
}

pub fn frontmost_pid() -> Option<i32> {
    let h = unsafe { GetForegroundWindow() };
    (!h.is_invalid()).then(|| pid_of_window(h)).filter(|&p| p != 0)
}

pub fn frontmost_bundle() -> Option<String> {
    frontmost_pid().map(bundle_of)
}

/// A process's main window: visible, top level, not owned, with a title.
pub(crate) fn main_window(pid: i32) -> Option<HWND> {
    struct Find {
        pid: i32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        let f = unsafe { &mut *(data.0 as *mut Find) };
        unsafe {
            if pid_of_window(h) == f.pid
                && IsWindowVisible(h).as_bool()
                && GetWindow(h, GW_OWNER).map(|o| o.is_invalid()).unwrap_or(true)
                && GetWindowTextLengthW(h) > 0
            {
                f.found = Some(h);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut f = Find { pid, found: None };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut f as *mut Find as isize));
    }
    f.found
}

/// Brings a window to the front. Windows lets only the app in front do that, so for a moment this thread shares
/// input with the app in front.
fn force_front(h: HWND) -> bool {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
        let _ = BringWindowToTop(h);
        let _ = SetForegroundWindow(h);
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        GetForegroundWindow() == h
    }
}

/// Gives the keyboard back to an app (after a click in our card took it).
pub fn activate(pid: i32) {
    if let Some(h) = main_window(pid) {
        force_front(h);
    }
}

pub fn bring_pid_to_front(pid: i32) -> bool {
    let Some(h) = main_window(pid) else { return false };
    for _ in 0..3 {
        force_front(h);
        for _ in 0..10 {
            if frontmost_pid() == Some(pid) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    false
}

/// A running app's process, by executable name ("notepad.exe"): the one with a window when there are several.
pub fn pid_of(bundle: &str) -> Option<i32> {
    let want = bundle.to_lowercase();
    let mut pids = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                if String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase() == want {
                    pids.push(e.th32ProcessID as i32);
                }
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    pids.iter().copied().find(|&p| main_window(p).is_some()).or(pids.first().copied())
}

pub fn bring_to_front(bundle: &str) -> bool {
    pid_of(bundle).is_some_and(bring_pid_to_front)
}

// ---- Keyboard and mouse ----

/// The languages the person prefers, best first ("pt-BR", "en-US").
pub fn languages() -> Vec<String> {
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut n, mut len) = (0u32, 0u32);
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, None, &mut len) }.is_err() {
        return Vec::new();
    }
    let mut buf = vec![0u16; len as usize];
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, Some(PWSTR(buf.as_mut_ptr())), &mut len) }.is_err() {
        return Vec::new();
    }
    String::from_utf16_lossy(&buf).split('\0').filter(|s| !s.is_empty()).map(String::from).collect()
}

pub fn is_trusted() -> bool {
    // No permission to ask for: UI Automation is open to any app at the same integrity level.
    true
}

pub fn prompt_trust() {}

pub fn can_post() -> bool {
    true
}

pub fn request_post() -> bool {
    true
}

/// Whose window is at this point. A window that lets clicks through (the overlay) isn't seen.
pub fn window_owner_at(x: f64, y: f64) -> Option<i32> {
    aware();
    // The page inside one of our windows is WebView2's own: its top window says whose it is. Our floating ones don't count.
    let h = unsafe { GetAncestor(WindowFromPoint(physical_point(x, y)), GA_ROOT) };
    let floats = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32 & WS_EX_NOACTIVATE.0 != 0;
    (!h.is_invalid() && !floats).then(|| pid_of_window(h))
}

/// How long since a key or the mouse was last used.
pub fn idle() -> Duration {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if !unsafe { GetLastInputInfo(&mut i) }.as_bool() {
        return Duration::ZERO;
    }
    Duration::from_millis(unsafe { windows::Win32::System::SystemInformation::GetTickCount() }.wrapping_sub(i.dwTime) as u64)
}

/// The mouse, in logical pixels.
pub fn mouse() -> (f64, f64) {
    aware();
    let mut p = POINT::default();
    if unsafe { GetCursorPos(&mut p) }.is_err() {
        return (0.0, 0.0);
    }
    logical_point(p.x as f64, p.y as f64)
}

fn down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000 != 0 }
}

/// Whether the primary mouse button is down now.
pub fn mouse_down() -> bool {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    down(if swapped { VK_RBUTTON } else { VK_LBUTTON })
}

/// The Mac's key codes the app speaks (36 Return, 76 keypad Enter, 51 Delete, 53 Escape, 0 A), as Windows keys.
fn vk_of(code: u16) -> Option<VIRTUAL_KEY> {
    Some(match code {
        36 | 76 => VK_RETURN,
        51 => VK_BACK,
        117 => VK_DELETE,
        53 => VK_ESCAPE,
        0 => VIRTUAL_KEY(b'A' as u16),
        _ => return None,
    })
}

/// Whether a key (a Mac key code, see `vk_of`) is down now.
pub fn key_down(code: u16) -> bool {
    vk_of(code).is_some_and(down)
}

/// Where synthetic keys go: the app that has the keyboard, or one process's focused window directly (tests: posted to
/// that window, never into the system's input stream).
#[derive(Clone, Copy)]
pub enum Target {
    Focused,
    Pid(i32),
}

/// The window that has the keyboard inside a process (its GUI thread's focus), else its main window.
fn focus_window(pid: i32) -> Option<HWND> {
    let main = main_window(pid)?;
    let tid = unsafe { GetWindowThreadProcessId(main, None) };
    let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    if unsafe { GetGUIThreadInfo(tid, &mut info) }.is_ok() && !info.hwndFocus.is_invalid() {
        return Some(info.hwndFocus);
    }
    Some(main)
}

fn send(inputs: &[INPUT]) {
    unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
}

fn key_input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

/// Types text into the app that has the keyboard as Unicode key events; a line break is Shift+Enter (a new line in a
/// chat box, not a send).
fn type_focused(text: &str) {
    for unit in text.replace("\r\n", "\n").encode_utf16() {
        if unit == 10 {
            send(&[
                key_input(VK_SHIFT, 0, KEYBD_EVENT_FLAGS(0)),
                key_input(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)),
                key_input(VK_RETURN, 0, KEYEVENTF_KEYUP),
                key_input(VK_SHIFT, 0, KEYEVENTF_KEYUP),
            ]);
        } else {
            send(&[key_input(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE), key_input(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
        }
    }
}

fn post_key(h: HWND, vk: VIRTUAL_KEY) {
    unsafe {
        let _ = PostMessageW(Some(h), WM_KEYDOWN, WPARAM(vk.0 as usize), LPARAM(1));
        if vk == VK_RETURN {
            let _ = PostMessageW(Some(h), WM_CHAR, WPARAM(13), LPARAM(1));
        }
        let _ = PostMessageW(Some(h), WM_KEYUP, WPARAM(vk.0 as usize), LPARAM((1 | (1 << 30) | (1u32 << 31)) as isize));
    }
}

/// Types text one character at a time (tests).
pub fn type_text(text: &str, delay: Duration, to: Target) {
    let h = match to {
        Target::Pid(pid) => match focus_window(pid) {
            Some(h) => Some(h),
            None => return,
        },
        Target::Focused => None,
    };
    for unit in text.encode_utf16() {
        match h {
            Some(h) if unit == 10 => post_key(h, VK_RETURN),
            Some(h) => unsafe {
                let _ = PostMessageW(Some(h), WM_CHAR, WPARAM(unit as usize), LPARAM(1));
            },
            None => type_focused(&String::from_utf16_lossy(&[unit])),
        }
        std::thread::sleep(delay);
    }
}

/// Presses a key (a Mac key code, see `vk_of`); flags `1 << 20` (⌘) is Ctrl here.
pub fn key(code: u16, flags: u64, to: Target) {
    let Some(vk) = vk_of(code) else { return };
    let ctrl = flags & (1 << 20) != 0;
    match to {
        Target::Pid(pid) => {
            if let Some(h) = focus_window(pid) {
                post_key(h, vk);
            }
        }
        Target::Focused => {
            let mut v = Vec::new();
            if ctrl {
                v.push(key_input(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0)));
            }
            v.push(key_input(vk, 0, KEYBD_EVENT_FLAGS(0)));
            v.push(key_input(vk, 0, KEYEVENTF_KEYUP));
            if ctrl {
                v.push(key_input(VK_CONTROL, 0, KEYEVENTF_KEYUP));
            }
            send(&v);
        }
    }
}

// ---- Elements ----

fn control_type_name(ct: UIA_CONTROLTYPE_ID) -> String {
    match ct {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "AXButton",
        UIA_EditControlTypeId => "AXTextField",
        UIA_DocumentControlTypeId => "AXDocument",
        UIA_TextControlTypeId => "AXStaticText",
        UIA_GroupControlTypeId => "AXGroup",
        UIA_PaneControlTypeId => "AXPane",
        UIA_WindowControlTypeId => "AXWindow",
        UIA_HyperlinkControlTypeId => "AXLink",
        UIA_ImageControlTypeId => "AXImage",
        UIA_ListItemControlTypeId => "AXListItem",
        UIA_MenuItemControlTypeId => "AXMenuItem",
        UIA_CheckBoxControlTypeId => "AXCheckBox",
        UIA_ComboBoxControlTypeId => "AXComboBox",
        UIA_CustomControlTypeId => "AXCustom",
        _ => return format!("UIA{}", ct.0),
    }
    .to_string()
}

fn safearray_i32(sa: *mut SAFEARRAY) -> Vec<i32> {
    if sa.is_null() {
        return Vec::new();
    }
    unsafe {
        let (lo, hi) = (SafeArrayGetLBound(sa, 1).unwrap_or(0), SafeArrayGetUBound(sa, 1).unwrap_or(-1));
        let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut out = Vec::new();
        if hi >= lo && SafeArrayAccessData(sa, &mut p).is_ok() {
            out = std::slice::from_raw_parts(p as *const i32, (hi - lo + 1) as usize).to_vec();
            let _ = SafeArrayUnaccessData(sa);
        }
        let _ = SafeArrayDestroy(sa);
        out
    }
}

fn safearray_f64(sa: *mut SAFEARRAY) -> Vec<f64> {
    if sa.is_null() {
        return Vec::new();
    }
    unsafe {
        let (lo, hi) = (SafeArrayGetLBound(sa, 1).unwrap_or(0), SafeArrayGetUBound(sa, 1).unwrap_or(-1));
        let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut out = Vec::new();
        if hi >= lo && SafeArrayAccessData(sa, &mut p).is_ok() {
            out = std::slice::from_raw_parts(p as *const f64, (hi - lo + 1) as usize).to_vec();
            let _ = SafeArrayUnaccessData(sa);
        }
        let _ = SafeArrayDestroy(sa);
        out
    }
}

fn read(r: &IUIAutomationTextRange) -> String {
    unsafe { r.GetText(-1) }.map(|b| b.to_string()).unwrap_or_default()
}

/// The space an element's rects come in. UI Automation should answer a per-monitor aware client in physical pixels,
/// but some apps' elements come scaled (Notepad on a 200% screen answers in its own 100% space): measured against the
/// element's window, whose real rect Windows gives. physical = b + (v - a) * s.
#[derive(Clone, Copy, Debug)]
struct Space {
    a: (f64, f64),
    b: (f64, f64),
    s: f64,
}

impl Space {
    const SAME: Space = Space { a: (0.0, 0.0), b: (0.0, 0.0), s: 1.0 };

    fn of(el: &IUIAutomationElement) -> Space {
        let Some(a) = uia() else { return Space::SAME };
        let Ok(w) = (unsafe { a.RawViewWalker() }) else { return Space::SAME };
        let mut cur = Some(el.clone());
        for _ in 0..25 {
            let Some(e) = cur else { break };
            if let Ok(h) = unsafe { e.CurrentNativeWindowHandle() } {
                if !h.is_invalid() {
                    let u = unsafe { e.CurrentBoundingRectangle() }.unwrap_or_default();
                    let mut real = RECT::default();
                    if unsafe { GetWindowRect(h, &mut real) }.is_ok() && u.right > u.left {
                        let s = (real.right - real.left) as f64 / (u.right - u.left) as f64;
                        if (s - 1.0).abs() < 0.03 || !(0.2..=5.0).contains(&s) {
                            return Space::SAME;
                        }
                        return Space { a: (u.left as f64, u.top as f64), b: (real.left as f64, real.top as f64), s };
                    }
                }
            }
            cur = unsafe { w.GetParentElement(&e) }.ok();
        }
        Space::SAME
    }

    /// A rect as the element gave it, in logical pixels.
    fn rect(&self, x: f64, y: f64, w: f64, h: f64) -> Rect {
        logical_rect(self.b.0 + (x - self.a.0) * self.s, self.b.1 + (y - self.a.1) * self.s, w * self.s, h * self.s)
    }

    fn rect_of(&self, r: RECT) -> Rect {
        self.rect(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64)
    }

    /// A logical point in the element's space.
    fn point(&self, x: f64, y: f64) -> POINT {
        let p = physical_point(x, y);
        POINT { x: (self.a.0 + (p.x as f64 - self.b.0) / self.s).round() as i32, y: (self.a.1 + (p.y as f64 - self.b.1) / self.s).round() as i32 }
    }
}

/// The focused element of the app in front.
#[derive(Clone)]
pub struct Element {
    el: IUIAutomationElement,
    pid: i32,
    space: Space,
}
// UI Automation's objects are free-threaded: every thread that touches one has COM started (`uia()`).
unsafe impl Send for Element {}
unsafe impl Sync for Element {}

/// The focused element, if it belongs to `pid`, identified without reading its value.
pub fn field(pid: i32) -> Option<(Field, Element)> {
    let a = uia()?;
    let el = unsafe { a.GetFocusedElement() }.ok()?;
    if unsafe { el.CurrentProcessId() }.ok()? != pid {
        return None;   // the focus moved to another app since `pid` was judged
    }
    let ct = unsafe { el.CurrentControlType() }.unwrap_or_default();
    // A failed question is not a "no": then it may be a password field.
    let secure = match unsafe { el.CurrentIsPassword() } {
        Ok(b) if b.as_bool() => Secure::Yes,
        Ok(_) => Secure::No,
        Err(_) => Secure::Unknown,
    };
    let space = Space::of(&el);
    let e = Element { el, pid, space };
    let tp = e.text_pattern();
    let vp = e.value_pattern();
    // Editable: a value that can be set, or an edit control that reads as text. A web page's document has a text
    // pattern too, but is read only.
    let editable = match &vp {
        Some(v) => !unsafe { v.CurrentIsReadOnly() }.map(|b| b.as_bool()).unwrap_or(true),
        None => ct == UIA_EditControlTypeId && tp.is_some(),
    };
    let is_text = editable && (tp.is_some() || vp.is_some()) && (ct == UIA_EditControlTypeId || ct == UIA_DocumentControlTypeId || tp.is_some());
    let frame = unsafe { e.el.CurrentBoundingRectangle() }.ok().map(|r| e.space.rect_of(r)).filter(|r| r.w > 0.0 && r.h > 0.0);
    // A text field's one-line or multi-line role is settled by `read`, which may look at its text.
    let role = if is_text { "AXTextField".into() } else { control_type_name(ct) };
    let rid = safearray_i32(unsafe { e.el.GetRuntimeId() }.unwrap_or(std::ptr::null_mut()));
    let id = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        rid.hash(&mut h);
        h.finish() ^ ((pid as u64) << 40)
    };
    Some((Field { pid, bundle: bundle_of(pid), role, is_text, secure, frame, id }, e))
}

impl Element {
    /// Reads the field identified as `f`: its text and selection (a text field's only). The caller has decided it may.
    pub fn read(&self, f: &Field) -> Focus {
        let readable = f.is_text && f.secure == Secure::No;
        let text = if readable { self.text() } else { None };
        let selection = if readable { self.selection() } else { None };
        let role = if readable {
            let ct = unsafe { self.el.CurrentControlType() }.unwrap_or_default();
            if self.multiline(ct, text.as_deref(), f.frame) { "AXTextArea".into() } else { "AXTextField".into() }
        } else {
            f.role.clone()
        };
        Focus { pid: f.pid, bundle: f.bundle.clone(), role, secure: f.secure != Secure::No, text, selection, frame: f.frame, id: f.id }
    }
}

impl Element {
    fn text_pattern(&self) -> Option<IUIAutomationTextPattern> {
        uia()?;
        unsafe { self.el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }.ok()
    }

    fn value_pattern(&self) -> Option<IUIAutomationValuePattern> {
        uia()?;
        unsafe { self.el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }.ok()
    }

    fn doc(&self) -> Option<IUIAutomationTextRange> {
        unsafe { self.text_pattern()?.DocumentRange() }.ok()
    }

    /// The element's own window, when it is a classic edit control (Notepad's, a dialog's): written to with its own
    /// messages, which the app records for undo.
    fn native_edit(&self) -> Option<HWND> {
        let h = unsafe { self.el.CurrentNativeWindowHandle() }.ok()?;
        if h.is_invalid() {
            return None;
        }
        let mut buf = [0u16; 128];
        let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
        String::from_utf16_lossy(&buf[..n]).to_lowercase().contains("edit").then_some(h)
    }

    /// Several lines (a message box, a document) or one (a search, an address bar).
    fn multiline(&self, ct: UIA_CONTROLTYPE_ID, text: Option<&str>, frame: Option<Rect>) -> bool {
        if ct == UIA_DocumentControlTypeId {
            return true;
        }
        if let Some(h) = self.native_edit() {
            return unsafe { GetWindowLongPtrW(h, GWL_STYLE) } & (ES_MULTILINE as isize) != 0;
        }
        // Web views and Electron say so in ARIA terms (a textarea, a contenteditable box).
        let aria = unsafe { self.el.CurrentAriaProperties() }.map(|b| b.to_string().to_lowercase()).unwrap_or_default();
        if aria.contains("multiline=true") {
            return true;
        }
        if aria.contains("multiline=false") {
            return false;
        }
        text.is_some_and(|t| t.contains(['\n', '\r'])) || frame.is_some_and(|f| f.h > 48.0)
    }

    pub fn text(&self) -> Option<String> {
        if let Some(d) = self.doc() {
            // A rich edit's document ends with its last paragraph's mark, which isn't text anyone typed.
            let mut t = read(&d);
            let rich = || unsafe { self.el.CurrentClassName() }.is_ok_and(|c| c.to_string().to_lowercase().contains("rich"));
            if t.ends_with('\r') && !t.ends_with("\r\r") && rich() {
                t.pop();
            }
            // An emptied web field can read as a lone object placeholder (Chromium's, for the <br> it keeps).
            if t.chars().all(|c| c == '\u{FFFC}' || c.is_whitespace()) && t.contains('\u{FFFC}') {
                t.clear();
            }
            return Some(t);
        }
        unsafe { self.value_pattern()?.CurrentValue() }.ok().map(|b| b.to_string())
    }

    /// How far into the text a range's endpoint is (UTF-16 units of the text before it).
    fn offset(doc: &IUIAutomationTextRange, r: &IUIAutomationTextRange, end: TextPatternRangeEndpoint) -> Option<usize> {
        let p = unsafe { doc.Clone() }.ok()?;
        unsafe { p.MoveEndpointByRange(TextPatternRangeEndpoint_End, r, end) }.ok()?;
        Some(u16len(&read(&p)))
    }

    /// The caret or selection, in UTF-16 units.
    /// The selected text, as the provider reads it.
    fn selected_text(&self) -> Option<String> {
        let tp = self.text_pattern()?;
        let sel = unsafe { tp.GetSelection() }.ok()?;
        if unsafe { sel.Length() }.unwrap_or(0) < 1 {
            return None;
        }
        Some(read(&unsafe { sel.GetElement(0) }.ok()?))
    }

    fn selection(&self) -> Option<(usize, usize)> {
        let tp = self.text_pattern()?;
        let doc = unsafe { tp.DocumentRange() }.ok()?;
        let sel = unsafe { tp.GetSelection() }.ok()?;
        if unsafe { sel.Length() }.unwrap_or(0) < 1 {
            return None;
        }
        let r = unsafe { sel.GetElement(0) }.ok()?;
        let start = Self::offset(&doc, &r, TextPatternRangeEndpoint_Start)?;
        Some((start, start + u16len(&read(&r))))
    }

    /// A collapsed range at a UTF-16 offset. Providers move by their own characters: guess the count (a `\r\n` or a
    /// surrogate pair as one), then correct by what the text before it measures.
    fn at(doc: &IUIAutomationTextRange, text: &[u16], target: usize) -> Option<IUIAutomationTextRange> {
        let target = target.min(text.len());
        let r = unsafe { doc.Clone() }.ok()?;
        unsafe { r.MoveEndpointByRange(TextPatternRangeEndpoint_End, &r, TextPatternRangeEndpoint_Start) }.ok()?;
        let mut guess = 0i32;
        let mut i = 0;
        while i < target {
            let pair = (text[i] == 13 && text.get(i + 1) == Some(&10)) || (0xD800..0xDC00).contains(&text[i]);
            i += if pair && i + 1 < target { 2 } else { 1 };
            guess += 1;
        }
        let mut at = 0usize;
        let mut step = guess;
        for _ in 0..4 {
            if step != 0 {
                unsafe { r.Move(TextUnit_Character, step) }.ok()?;
            }
            at = Self::offset(doc, &r, TextPatternRangeEndpoint_Start)?;
            if at == target {
                return Some(r);
            }
            step = target as i32 - at as i32;
        }
        (at == target).then_some(r)
    }

    fn range(&self, start: usize, end: usize) -> Option<IUIAutomationTextRange> {
        let doc = self.doc()?;
        let text: Vec<u16> = read(&doc).encode_utf16().collect();
        let a = Self::at(&doc, &text, start)?;
        if end <= start {
            return Some(a);
        }
        let b = Self::at(&doc, &text, end)?;
        unsafe { a.MoveEndpointByRange(TextPatternRangeEndpoint_End, &b, TextPatternRangeEndpoint_Start) }.ok()?;
        Some(a)
    }

    /// Where a range is on screen: one rect per line, logical pixels.
    /// Where each range of `text` is; None when the field holds another text by now.
    pub fn bounds_all(&self, text: &str, ranges: &[(usize, usize)]) -> Option<Vec<Vec<Rect>>> {
        let out = ranges.iter().map(|&(a, b)| self.bounds(a, b)).collect();
        self.text().is_some_and(|t| Self::same(&t, text)).then_some(out)
    }

    /// The runs of plain text that can be written over at once: not told apart here.
    pub fn pieces(&self) -> Vec<(usize, usize)> {
        Vec::new()
    }

    /// The caret, or the selection's end.
    pub fn caret(&self) -> Option<usize> {
        self.selection().map(|(_, end)| end)
    }

    pub fn bounds(&self, start: usize, end: usize) -> Vec<Rect> {
        let Some(r) = self.range(start, end) else { return self.edit_bounds(start, end) };
        let v = safearray_f64(unsafe { r.GetBoundingRectangles() }.unwrap_or(std::ptr::null_mut()));
        let field = unsafe { self.el.CurrentBoundingRectangle() }.ok().map(|r| self.space.rect_of(r));
        v.chunks_exact(4)
            .map(|c| self.space.rect(c[0], c[1], c[2], c[3]))
            .filter(|r| r.w > 0.0 && r.h > 0.0)
            // A provider answering with the whole window (or more than the field) gives no answer.
            .filter(|r| field.is_none_or(|f| r.w <= f.w + 40.0 && r.h <= f.h + 40.0))
            .collect()
    }

    /// A classic Edit control without a text pattern (WinForms' TextBox): the control places its characters itself
    /// (EM_POSFROMCHAR, in its own client pixels, which Windows scales when the app isn't DPI aware) and its font gives
    /// the widths and the line height. Only plain Edit controls: a RichEdit takes a pointer in that message.
    fn edit_bounds(&self, start: usize, end: usize) -> Vec<Rect> {
        use windows::Win32::Graphics::Gdi::{ClientToScreen, CreateCompatibleDC, DeleteDC, GetTextExtentPoint32W, GetTextMetricsW, SelectObject, HFONT, HGDIOBJ, TEXTMETRICW};
        use windows::Win32::UI::Controls::EM_POSFROMCHAR;
        use windows::Win32::UI::HiDpi::GetDpiForWindow;
        let Some(h) = self.native_edit() else { return Vec::new() };
        let mut buf = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
        if String::from_utf16_lossy(&buf[..n]).to_lowercase().contains("rich") || end <= start {
            return Vec::new();
        }
        let Some(text) = self.text() else { return Vec::new() };
        let units: Vec<u16> = text.encode_utf16().collect();
        let end = end.min(units.len());
        // The control's pixels → physical: its window's DPI against its monitor's.
        let mut origin = POINT::default();
        if !unsafe { ClientToScreen(h, &mut origin) }.as_bool() {
            return Vec::new();
        }
        let own = unsafe { GetDpiForWindow(h) }.max(96) as f64 / 96.0;
        let monitor = monitor_for(origin.x as f64, origin.y as f64, Monitor::physical).map(|m| m.scale).unwrap_or(1.0);
        let k = monitor / own;
        let pos = |i: usize| -> Option<(f64, f64)> {
            let r = unsafe { SendMessageW(h, EM_POSFROMCHAR, Some(WPARAM(i)), Some(LPARAM(0))) }.0;
            if r == -1 {
                return None;
            }
            Some(((r & 0xFFFF) as i16 as f64, ((r >> 16) & 0xFFFF) as i16 as f64))
        };
        unsafe {
            let font = HFONT(SendMessageW(h, WM_GETFONT, None, None).0 as *mut _);
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, HGDIOBJ(font.0));
            let mut tm = TEXTMETRICW::default();
            let _ = GetTextMetricsW(dc, &mut tm);
            let width = |a: usize, b: usize| -> f64 {
                let mut sz = windows::Win32::Foundation::SIZE::default();
                let _ = GetTextExtentPoint32W(dc, &units[a..b], &mut sz);
                sz.cx as f64
            };
            let mut lines: Vec<Rect> = Vec::new();
            let mut i = start;
            while i < end {
                let Some((x, y)) = pos(i) else { break };
                let mut j = i + 1;
                while j < end && pos(j).is_some_and(|(_, yj)| yj == y) {
                    j += 1;
                }
                // Width: up to where the next character starts, on the same line; the last one of a line by the font
                // (another process's font handle may not measure here: then the line's average character).
                let right = pos(j).filter(|&(_, yj)| yj == y).map(|(xj, _)| xj - x).or_else(|| {
                    let (xl, _) = pos(j - 1)?;
                    let avg = if j - 1 > i { (xl - x) / (j - 1 - i) as f64 } else { width(i, j) };
                    Some(xl - x + avg)
                });
                let px = origin.x as f64 + x * k;
                let py = origin.y as f64 + y * k;
                lines.push(logical_rect(px, py, right.unwrap_or_else(|| width(i, j)) * k, tm.tmHeight as f64 * k));
                i = j;
                // Skip the line break itself.
                while i < end && (units[i] == 13 || units[i] == 10) {
                    i += 1;
                }
            }
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
            lines
        }
    }

    pub fn caret_rect(&self) -> Option<Rect> {
        let (s, _) = self.selection()?;
        let len = self.text().map(|t| u16len(&t)).unwrap_or(0);
        let (a, z) = if s < len { (s, s + 1) } else { (s.saturating_sub(1), s) };
        self.bounds(a, z).first().map(|r| Rect { x: if s < len { r.x } else { r.x + r.w }, y: r.y, w: 1.0, h: r.h })
    }

    /// The text offset under a screen point.
    pub fn index_at(&self, x: f64, y: f64) -> Option<usize> {
        let tp = self.text_pattern()?;
        let doc = unsafe { tp.DocumentRange() }.ok()?;
        let r = unsafe { tp.RangeFromPoint(self.space.point(x, y)) }.ok()?;
        Self::offset(&doc, &r, TextPatternRangeEndpoint_Start)
    }

    pub fn probe(&self, start: usize, end: usize) -> serde_json::Value {
        let r = self.range(start, end);
        serde_json::json!({
            "range_text": r.as_ref().map(read),
            "bounds": self.bounds(start, end),
            "native_edit": self.native_edit().is_some(),
            "aria": unsafe { self.el.CurrentAriaProperties() }.map(|b| b.to_string()).ok(),
            "class": unsafe { self.el.CurrentClassName() }.map(|b| b.to_string()).ok(),
            "space": format!("{:?}", self.space),
            "framework": unsafe { self.el.CurrentFrameworkId() }.map(|b| b.to_string()).ok(),
        })
    }

    pub fn runs_info(&self) -> Vec<(usize, usize, Option<[f64; 4]>)> {
        Vec::new()
    }

    /// The page the element is on: the outermost document above it (a field in a frame belongs to the page around it)
    /// and its value, which browsers make the page's address (Chromium's ValuePattern; Firefox's through MSAA).
    /// Asks only the element's ancestors, never its value.
    pub fn page(&self) -> Page {
        let Some(a) = uia() else { return Page::Unknown };
        let Ok(w) = (unsafe { a.ControlViewWalker() }) else { return Page::Unknown };
        let Ok(root) = (unsafe { a.GetRootElement() }) else { return Page::Unknown };
        let value = |e: &IUIAutomationElement| -> Option<String> {
            let v = unsafe { e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }.ok().and_then(|p| unsafe { p.CurrentValue() }.ok());
            let l = || unsafe { e.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId) }.ok().and_then(|p| unsafe { p.CurrentValue() }.ok());
            [v, l()].into_iter().flatten().map(|b| b.to_string()).find(|u| u.contains("://"))
        };
        let mut cur = Some(self.el.clone());
        let mut doc: Option<Option<String>> = None;
        for _ in 0..80 {
            let Some(e) = cur else { break };
            if unsafe { a.CompareElements(&e, &root) }.map(|b| b.as_bool()).unwrap_or(false) {
                break;
            }
            if unsafe { e.CurrentControlType() }.ok() == Some(UIA_DocumentControlTypeId) {
                doc = Some(value(&e));
            }
            cur = unsafe { w.GetParentElement(&e) }.ok();
        }
        match doc {
            None => Page::NotWeb,
            Some(Some(u)) => Page::Url(u),
            Some(None) => Page::Unknown,
        }
    }

    /// The element's subtree, a few levels deep (diagnostics).
    pub fn tree(&self, depth: usize) -> serde_json::Value {
        fn walk(w: &IUIAutomationTreeWalker, el: &IUIAutomationElement, depth: usize) -> serde_json::Value {
            let ct = unsafe { el.CurrentControlType() }.unwrap_or_default();
            let name = unsafe { el.CurrentName() }.map(|b| b.to_string().chars().take(80).collect::<String>()).unwrap_or_default();
            let frame = unsafe { el.CurrentBoundingRectangle() }.ok().map(from_rect);
            let mut kids = Vec::new();
            if depth > 0 {
                let mut k = unsafe { w.GetFirstChildElement(el) }.ok();
                while let Some(c) = k {
                    if kids.len() >= 30 {
                        break;
                    }
                    kids.push(walk(w, &c, depth - 1));
                    k = unsafe { w.GetNextSiblingElement(&c) }.ok();
                }
            }
            serde_json::json!({ "role": control_type_name(ct), "value": name, "frame": frame.map(|r| [r.x, r.y, r.w, r.h]), "children": kids })
        }
        let Some(a) = uia() else { return serde_json::Value::Null };
        let Ok(w) = (unsafe { a.ControlViewWalker() }) else { return serde_json::Value::Null };
        walk(&w, &self.el, depth)
    }

    /// The patterns the element supports (diagnostics).
    pub fn describe(&self) -> (Vec<String>, Vec<String>) {
        let mut pats = Vec::new();
        if self.text_pattern().is_some() {
            pats.push("TextPattern".to_string());
        }
        if self.value_pattern().is_some() {
            pats.push("ValuePattern".to_string());
        }
        if self.native_edit().is_some() {
            pats.push("NativeEdit".to_string());
        }
        (pats, Vec::new())
    }

    fn same(a: &str, b: &str) -> bool {
        crate::loose(a) == crate::loose(b)
    }

    /// Replaces `[start, end)` with `with`: the range is selected through UI Automation, then replaced with the
    /// control's own message (classic edit controls) or typed over (any other app, when it has the keyboard); a
    /// settable value takes the whole new text last. Ok when the text then reads as expected.
    ///
    /// Writes only where `original` is now (found again if the text moved; refused if it's gone), and only once the
    /// range UI Automation gives for those offsets reads as `original` (providers count line breaks their own way:
    /// nearby shifts are tried). The whole value is set last, and never on a web page (it would flatten it).
    pub fn replace(&self, start: usize, end: usize, original: &str, with: &str) -> Result<(), String> {
        let Some(before) = self.text() else { return Err("no text".into()) };
        let (start, end) = crate::relocate(&before, start, end, original).ok_or("the words to fix aren't in the field anymore")?;
        self.write(before, start, end, original, with, true)
    }

    /// The same for a fix nobody asked for (nothing here uses the clipboard).
    pub fn replace_quietly(&self, start: usize, end: usize, original: &str, with: &str) -> Result<(), String> {
        let Some(before) = self.text() else { return Err("no text".into()) };
        let (start, end) = crate::relocate(&before, start, end, original).ok_or("the words to fix aren't in the field anymore")?;
        self.write(before, start, end, original, with, false)
    }

    /// Replaces the whole text, only if it is exactly `current` now (a version was written for it; anything typed
    /// since, even what the engine hasn't seen yet, refuses it).
    pub fn replace_all(&self, current: &str, with: &str) -> Result<(), String> {
        let Some(before) = self.text() else { return Err("no text".into()) };
        if before != current {
            return Err("the field's text changed".into());
        }
        let len = u16len(&before);
        self.write(before, 0, len, current, with, true)
    }

    /// Whether this element still has the keyboard focus: typing is used only then (two fields of one app share a
    /// pid).
    fn has_focus(&self) -> bool {
        let Some(a) = uia() else { return false };
        let Ok(f) = (unsafe { a.GetFocusedElement() }) else { return false };
        unsafe { a.CompareElements(&f, &self.el) }.is_ok_and(|b| b.as_bool()) && frontmost_pid() == Some(self.pid)
    }

    fn selected_is(&self, original: &str) -> bool {
        self.selected_text().is_some_and(|t| crate::loose(&t) == crate::loose(original))
    }

    /// Waits (briefly) for the app to show `original` selected; whoever writes still looks by itself.
    fn wait_selected(&self, original: &str) {
        let until = Instant::now() + Duration::from_millis(500);
        while !self.selected_is(original) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn write(&self, before: String, start: usize, end: usize, original: &str, with: &str, _by_hand: bool) -> Result<(), String> {
        let expected = splice(&before, start, end, with);
        let wait_for = |ms: u64| {
            for _ in 0..(ms / 30).max(1) {
                if self.text().is_some_and(|t| Self::same(&t, &expected)) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            false
        };
        let mut tried = Vec::new();
        let selected = crate::shifts(&before, start).into_iter().any(|d| {
            let (Some(a), Some(b)) = (start.checked_add_signed(d), end.checked_add_signed(d)) else { return false };
            self.range(a, b).is_some_and(|r| crate::loose(&read(&r)) == crate::loose(original) && unsafe { r.Select() }.is_ok())
        });
        tried.push(format!("select:{selected}"));
        if selected {
            // Chromium says yes to a selection and shows it a moment later (about 20 ms): until then it is the old one.
            self.wait_selected(original);
            crate::write_delay();
            // The last look before writing: the same text, and the words still selected. Anything else (typed, moved
            // meanwhile) stops here, without trying another way.
            if !self.text().is_some_and(|t| Self::same(&t, &before)) || !self.selected_is(original) {
                return Err("the field changed before the fix was written".into());
            }
            if let Some(h) = self.native_edit() {
                // The control's newlines (\r\n in an edit, \r in a rich edit) are what its own text uses.
                let nl = if before.contains("\r\n") { "\r\n" } else if before.contains('\r') { "\r" } else { "\r\n" };
                let w = wide(&with.replace("\r\n", "\n").replace('\n', nl));
                unsafe { SendMessageW(h, EM_REPLACESEL, Some(WPARAM(1)), Some(LPARAM(w.as_ptr() as isize))) };
                tried.push("replacesel".into());
                if wait_for(300) {
                    return Ok(());
                }
            } else if self.has_focus() {
                if with.is_empty() {
                    key(117, 0, Target::Focused);
                } else {
                    type_focused(with);
                }
                tried.push("typed".into());
                if wait_for(400 + 10 * u16len(with) as u64) {
                    return Ok(());
                }
            }
        }
        let web = unsafe { self.el.CurrentFrameworkId() }.is_ok_and(|f| f.to_string() == "Chrome");
        if !selected {
            crate::write_delay();
        }
        // The whole value, last: only over the text as it was, read right before setting it.
        if self.text().is_some_and(|t| t == before) && !web {
            if let Some(v) = self.value_pattern() {
                let set = unsafe { v.SetValue(&BSTR::from(expected.as_str())) }.is_ok();
                tried.push(format!("value:{set}"));
                if set && wait_for(300) {
                    return Ok(());
                }
            }
        }
        Err(tried.join(" "))
    }

    /// Replaces the whole text.
    /// Puts the caret back after a fix nobody asked for.
    pub fn caret_to(&self, at: usize) {
        if let Some(r) = self.range(at, at) {
            let _ = unsafe { r.Select() };
        }
    }

    /// The conversation around the field: not read on Windows yet.
    pub fn conversation(&self) -> Option<String> {
        None
    }

    pub fn set_text(&self, text: &str) -> Result<(), String> {
        let now = self.text().unwrap_or_default();
        self.replace_all(&now, text)
    }
}

fn splice(s: &str, start: usize, end: usize, with: &str) -> String {
    let u: Vec<u16> = s.encode_utf16().collect();
    let mut out: Vec<u16> = u[..start.min(u.len())].to_vec();
    out.extend(with.encode_utf16());
    out.extend(&u[end.min(u.len())..]);
    String::from_utf16_lossy(&out)
}

/// The roles at a screen point, from the element hit up to a few of its parents.
pub fn roles_at(x: f64, y: f64) -> Vec<String> {
    let Some(a) = uia() else { return Vec::new() };
    let Ok(mut el) = (unsafe { a.ElementFromPoint(physical_point(x, y)) }) else { return Vec::new() };
    let Ok(w) = (unsafe { a.ControlViewWalker() }) else { return Vec::new() };
    let mut roles = Vec::new();
    for _ in 0..4 {
        roles.push(control_type_name(unsafe { el.CurrentControlType() }.unwrap_or_default()));
        match unsafe { w.GetParentElement(&el) } {
            Ok(p) => el = p,
            Err(_) => break,
        }
    }
    roles
}

/// Whether what is at a screen point is a button, or inside one: a click there may be sending a message.
pub fn button_at(x: f64, y: f64) -> bool {
    roles_at(x, y).iter().any(|r| r == "AXButton")
}

// ---- Language and spelling ----

/// The language a text is mostly in ("en", "pt"…), on the device. None when it can't tell.
pub fn language(text: &str) -> Option<String> {
    use whatlang::Lang::*;
    let allow = vec![Eng, Por, Spa, Fra, Deu, Ita, Nld, Pol, Rus, Ukr, Tur, Jpn, Cmn, Kor, Ara, Hin, Swe, Dan, Nob, Fin, Ces, Ron, Hun, Ell, Heb, Vie, Ind, Tha];
    let info = whatlang::Detector::with_allowlist(allow).detect(text)?;
    if info.confidence() < 0.3 {
        return None;
    }
    let code = match info.lang() {
        Eng => "en", Por => "pt", Spa => "es", Fra => "fr", Deu => "de", Ita => "it", Nld => "nl", Pol => "pl", Rus => "ru",
        Ukr => "uk", Tur => "tr", Jpn => "ja", Cmn => "zh", Kor => "ko", Ara => "ar", Hin => "hi", Swe => "sv", Dan => "da",
        Nob => "nb", Fin => "fi", Ces => "cs", Ron => "ro", Hun => "hu", Ell => "el", Heb => "he", Vie => "vi", Ind => "id",
        Tha => "th", _ => return None,
    };
    Some(code.into())
}

/// A word the system's spell checker doesn't know, with its first suggestion. UTF-16 offsets.
pub struct Misspelling {
    pub start: usize,
    pub end: usize,
    pub word: String,
    pub guess: String,
}

thread_local! {
    static CHECKERS: RefCell<Vec<(String, Option<ISpellChecker>)>> = const { RefCell::new(Vec::new()) };
}

/// The Windows spell checker for a language ("en" → an installed "en-US"…), kept per thread.
fn checker(lang: &str) -> Option<ISpellChecker> {
    CHECKERS.with(|c| {
        if let Some((_, k)) = c.borrow().iter().find(|(l, _)| l == lang) {
            return k.clone();
        }
        let made = (|| unsafe {
            uia();
            let f: ISpellCheckerFactory = CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let tag = if f.IsSupported(&HSTRING::from(lang)).map(|b| b.as_bool()).unwrap_or(false) {
                lang.to_string()
            } else {
                let list = f.SupportedLanguages().ok()?;
                let mut found = None;
                loop {
                    let mut s = [PWSTR::null()];
                    let mut n = 0u32;
                    if list.Next(&mut s, Some(&mut n)).0 != 0 || n == 0 {
                        break;
                    }
                    let tag = s[0].to_string().unwrap_or_default();
                    CoTaskMemFree(Some(s[0].0 as *const _));
                    if found.is_none() && tag.to_lowercase().starts_with(&format!("{}-", lang.to_lowercase())) {
                        found = Some(tag);
                    }
                }
                found?
            };
            f.CreateSpellChecker(&HSTRING::from(tag.as_str())).ok()
        })();
        c.borrow_mut().push((lang.to_string(), made.clone()));
        made
    })
}

fn first_suggestion(k: &ISpellChecker, word: &str) -> Option<String> {
    unsafe {
        let list = k.Suggest(&HSTRING::from(word)).ok()?;
        let mut s = [PWSTR::null()];
        let mut n = 0u32;
        if list.Next(&mut s, Some(&mut n)).0 != 0 || n == 0 {
            return None;
        }
        let out = s[0].to_string().ok();
        CoTaskMemFree(Some(s[0].0 as *const _));
        out
    }
}

/// Misspelled words, by the Windows spell checker (local, the user's own dictionary included).
pub fn misspellings(text: &str, lang: &str) -> Vec<Misspelling> {
    let Some(k) = checker(lang) else { return Vec::new() };
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = Vec::new();
    let Ok(errors) = (unsafe { k.Check(&HSTRING::from(text)) }) else { return out };
    loop {
        let mut e: Option<ISpellingError> = None;
        if unsafe { errors.Next(&mut e) }.0 != 0 {
            break;
        }
        let Some(e) = e else { break };
        let (Ok(start), Ok(len), Ok(action)) = (unsafe { e.StartIndex() }, unsafe { e.Length() }, unsafe { e.CorrectiveAction() }) else { continue };
        let (start, end) = (start as usize, (start + len) as usize);
        if end > units.len() {
            continue;
        }
        let word = String::from_utf16_lossy(&units[start..end]);
        let guess = if action == CORRECTIVE_ACTION_REPLACE {
            unsafe { e.Replacement() }.ok().and_then(|p| {
                let s = unsafe { p.to_string() }.ok();
                unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
                s
            })
        } else if action == CORRECTIVE_ACTION_GET_SUGGESTIONS {
            first_suggestion(&k, &word)
        } else {
            None
        };
        if let Some(guess) = guess.filter(|g| !g.is_empty()) {
            out.push(Misspelling { start, end, word, guess });
        }
    }
    out
}

/// What this thread's DPI awareness is and what the raw APIs answer (diagnostics).
pub fn dpi_info() -> serde_json::Value {
    let before = unsafe { GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()) }.0;
    aware();
    let after = unsafe { GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()) }.0;
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    let focused = uia().and_then(|a| unsafe { a.GetFocusedElement() }.ok()).and_then(|e| unsafe { e.CurrentBoundingRectangle() }.ok());
    serde_json::json!({
        "awareness_before": before, "awareness_after": after, "cursor": [p.x, p.y],
        "monitors": monitors().iter().map(|m| [m.x, m.y, m.w, m.h, m.scale]).collect::<Vec<_>>(),
        "focused_raw": focused.map(|r| [r.left, r.top, r.right, r.bottom]),
    })
}
