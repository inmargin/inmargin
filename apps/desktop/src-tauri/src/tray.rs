// The panel under the icon in the menu bar (above it, where the bar is at the bottom): a click on the icon opens it,
// a click anywhere else, Esc or the icon again closes it. Unlike the card and the badge it takes the keyboard, which
// goes back to the app being written in. The icon's menu is on the right click.
use crate::{Shared, frameless};
use inmargin_ax as ax;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition};

const W: f64 = 344.0;
const GAP: f64 = 6.0;

/// When it closed: a click on the icon takes its focus, which closes it, before the click gets here to open it again.
static CLOSED: Mutex<Option<Instant>> = Mutex::new(None);
/// Where the icon was when it was clicked.
static ICON: Mutex<Option<tauri::Rect>> = Mutex::new(None);
/// As tall as what is in it.
static HEIGHT: Mutex<f64> = Mutex::new(420.0);

/// Made ahead, hidden: it has to be there at the click.
pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let w = frameless(app, "tray", "tray.html", W, 420.0).build()?;
    #[cfg(target_os = "macos")]
    {
        crate::popover(&w);
        use objc2::{msg_send, runtime::AnyObject};
        const ALL_SPACES: usize = 1 << 0;
        const OVER_FULL_SCREEN: usize = 1 << 8;
        let ns = w.ns_window()?.cast::<AnyObject>();
        // SAFETY: the window's own NSWindow, on the main thread (the app's setup).
        let _: () = unsafe { msg_send![ns, setCollectionBehavior: ALL_SPACES | OVER_FULL_SCREEN] };
    }
    #[cfg(not(target_os = "macos"))]
    let _ = w;
    Ok(())
}

pub fn icon_is_at(rect: tauri::Rect) {
    *ICON.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(rect);
}

pub fn toggle(app: &AppHandle) {
    let Some(w) = app.get_webview_window("tray") else { return };
    if w.is_visible().unwrap_or(false) {
        return close(app);
    }
    if CLOSED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_some_and(|at| at.elapsed() < Duration::from_millis(250)) {
        return;
    }
    crate::clear_card(app.state::<Shared>().inner());
    place(app, &w);
    let _ = w.show();
    let _ = w.set_focus();
    let _ = w.emit("tray", ());
}

/// By the icon, inside the screen the icon is on.
fn place(app: &AppHandle, w: &tauri::WebviewWindow) {
    let h = *HEIGHT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = w.set_size(LogicalSize::new(W, h));
    let clicked = *ICON.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Not clicked yet, a Mac still says where the icon is; Windows doesn't when it is among the hidden ones.
    let icon = clicked.or_else(|| app.tray_by_id("main").filter(|_| cfg!(target_os = "macos")).and_then(|t| t.rect().ok().flatten()));
    let Some(icon) = icon else { return corner(app, w, h) };
    let (at, size) = (icon.position.to_physical::<f64>(1.0), icon.size.to_physical::<f64>(1.0));
    let (x, y) = (at.x + size.width / 2.0, at.y + size.height / 2.0);
    let on = app.available_monitors().unwrap_or_default().into_iter().find(|m| {
        let (p, s) = (m.position(), m.size());
        x >= p.x as f64 && x < p.x as f64 + s.width as f64 && y >= p.y as f64 && y < p.y as f64 + s.height as f64
    });
    let Some(m) = on.or_else(|| app.primary_monitor().ok().flatten()) else { return };
    let (k, p, s) = (m.scale_factor(), m.position(), m.size());
    let (left, top, right, bottom) = (p.x as f64, p.y as f64, p.x as f64 + s.width as f64, p.y as f64 + s.height as f64);
    let (w_, h_, gap) = (W * k, h * k, GAP * k);
    let px = (x - w_ / 2.0).clamp(left + gap, (right - w_ - gap).max(left + gap));
    let py = if y < (top + bottom) / 2.0 { at.y + size.height + gap } else { (at.y - h_ - gap).max(top + gap) };
    let _ = w.set_position(PhysicalPosition::new(px, py));
}

/// The corner where Windows has its icons.
fn corner(app: &AppHandle, w: &tauri::WebviewWindow, h: f64) {
    let Ok(Some(m)) = app.primary_monitor() else { return };
    let (k, area) = (m.scale_factor(), m.work_area());
    let (right, bottom) = (area.position.x as f64 + area.size.width as f64, area.position.y as f64 + area.size.height as f64);
    let _ = w.set_position(PhysicalPosition::new(right - (W + GAP) * k, bottom - (h + GAP) * k));
}

/// The page says how tall it is.
#[tauri::command]
pub fn tray_height(app: AppHandle, h: f64) {
    let h = h.clamp(80.0, 720.0);
    let was = std::mem::replace(&mut *HEIGHT.lock().unwrap_or_else(std::sync::PoisonError::into_inner), h);
    if was != h && let Some(w) = app.get_webview_window("tray") {
        place(&app, &w);
        #[cfg(target_os = "macos")]
        {
            let w2 = w.clone();
            // The shadow is drawn around what was painted: again, for the new shape.
            let _ = w.run_on_main_thread(move || {
                if let Ok(ns) = w2.ns_window() {
                    // SAFETY: the window's own NSWindow, on the main thread.
                    let _: () = unsafe { objc2::msg_send![ns.cast::<objc2::runtime::AnyObject>(), invalidateShadow] };
                }
            });
        }
    }
}

/// Closed by the person: the app they were in gets the keyboard back, unless our own window is open.
fn close(app: &AppHandle) {
    hide(app);
    let ours = app.get_webview_window("settings").is_some_and(|w| w.is_visible().unwrap_or(false));
    let front = app.state::<Shared>().lock().unwrap_or_else(std::sync::PoisonError::into_inner).front.as_ref().map(|f| f.0);
    if let Some(pid) = front.filter(|_| !ours) {
        ax::activate(pid);
    }
}

#[tauri::command]
pub fn close_tray(app: AppHandle) {
    close(&app);
}

pub fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("tray").filter(|w| w.is_visible().unwrap_or(false)) {
        *CLOSED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Instant::now());
        let _ = w.hide();
    }
}
