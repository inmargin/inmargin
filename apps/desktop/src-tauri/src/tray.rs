// The panel under the icon in the menu bar (above it, where the bar is at the bottom): a click on the icon opens it,
// a click anywhere else, Esc or the icon again closes it. Unlike the card and the badge it takes the keyboard, which
// goes back to the app being written in. The icon's menu is on the right click.
use crate::{Shared, engine, frameless};
use inmargin_ax as ax;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const W: f64 = 344.0;
const GAP: f64 = 6.0;

/// When it closed: a click on the icon takes its focus, which closes it, before the click gets here to open it again.
static CLOSED: Mutex<Option<Instant>> = Mutex::new(None);
/// Where the icon was when it was clicked, as `engine::place` counts.
static ICON: Mutex<Option<ax::Rect>> = Mutex::new(None);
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

/// A click on the icon says where it is, in pixels of the screen it is on. On a Mac that could be a place on two
/// screens of different scales: the pointer, on the icon, says which.
pub fn icon_is_at(app: &AppHandle, rect: tauri::Rect) {
    let (at, size) = (rect.position.to_physical::<f64>(1.0), rect.size.to_physical::<f64>(1.0));
    let (mx, my) = ax::mouse();
    let found = app.available_monitors().unwrap_or_default().iter().find_map(|m| {
        let (k, o) = (m.scale_factor(), if cfg!(windows) { (m.position().x as f64, m.position().y as f64) } else { (0.0, 0.0) });
        let r = ax::Rect { x: o.0 + (at.x - o.0) / k, y: o.1 + (at.y - o.1) / k, w: size.width / k, h: size.height / k };
        (mx >= r.x - 2.0 && mx <= r.x + r.w + 2.0 && my >= r.y - 2.0 && my <= r.y + r.h + 2.0).then_some(r)
    });
    *ICON.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(found.unwrap_or(ax::Rect { x: mx, y: my, w: 1.0, h: 1.0 }));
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
    place(&w);
    // Not Tauri's show(): on Windows the first one leaves a transparent window unpainted.
    engine::reveal(&w);
    let _ = w.set_focus();
    let _ = w.emit("tray", ());
}

/// By the icon, inside the screen it is on; in the corner where the icons are, when it wasn't clicked yet.
fn place(w: &tauri::WebviewWindow) {
    let h = *HEIGHT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let icon = *ICON.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(r) = spot(icon, &ax::screens(), h, cfg!(windows)) {
        engine::place(w, r);
    }
}

/// `screens`: what is free of each (no menu bar, no taskbar), the main one first.
fn spot(icon: Option<ax::Rect>, screens: &[ax::Rect], h: f64, bar_below: bool) -> Option<ax::Rect> {
    let middle = icon.map(|i| (i.x + i.w / 2.0, i.y + i.h / 2.0));
    // The icon is in the bar, just outside what is free: the nearest screen is its own.
    let away = |s: &ax::Rect, (x, y): (f64, f64)| (s.x - x).max(x - s.x - s.w).max(0.0) + (s.y - y).max(y - s.y - s.h).max(0.0);
    let s = match middle {
        Some(p) => screens.iter().min_by(|a, b| away(a, p).total_cmp(&away(b, p)))?,
        None => screens.first()?,
    };
    let (right, bottom) = (s.x + s.w - W - GAP, s.y + s.h - h - GAP);
    let below = middle.map_or(!bar_below, |(_, y)| y < s.y + s.h / 2.0);
    let x = middle.map_or(right, |(x, _)| x - W / 2.0).min(right).max(s.x + GAP);
    let y = match icon {
        Some(i) if below => (i.y + i.h + GAP).max(s.y + GAP),
        Some(i) => (i.y - h - GAP).min(bottom),
        None if below => s.y + GAP,
        None => bottom,
    };
    Some(ax::Rect { x, y: y.max(s.y), w: W, h })
}

/// The page says how tall it is.
#[tauri::command]
pub fn tray_height(app: AppHandle, h: f64) {
    let h = h.clamp(80.0, 720.0);
    let was = std::mem::replace(&mut *HEIGHT.lock().unwrap_or_else(std::sync::PoisonError::into_inner), h);
    if was != h && let Some(w) = app.get_webview_window("tray") {
        place(&w);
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
        engine::conceal(&w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: ax::Rect = ax::Rect { x: 0.0, y: 30.0, w: 1024.0, h: 682.0 };
    const SECOND: ax::Rect = ax::Rect { x: 1024.0, y: 24.0, w: 1920.0, h: 1056.0 };

    #[test]
    fn opens_by_the_icon_inside_its_screen() {
        let icon = |x, y| Some(ax::Rect { x, y, w: 30.0, h: 24.0 });
        let at = |i, s: &[ax::Rect], win| spot(i, s, 400.0, win).map(|r| (r.x, r.y)).unwrap();
        assert_eq!(at(icon(500.0, 3.0), &[MAIN], false), (343.0, 36.0));
        assert_eq!(at(icon(990.0, 3.0), &[MAIN], false).0, 1024.0 - W - GAP);
        assert_eq!(at(icon(1100.0, 0.0), &[MAIN, SECOND], false).0, 1024.0 + GAP);
        // Windows: the bar below; and an icon among the hidden ones, not clicked yet.
        let win = ax::Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1032.0 };
        assert_eq!(at(icon(1700.0, 1040.0), &[win], true), (1543.0, 1032.0 - 400.0 - GAP));
        assert_eq!(at(None, &[win], true), (1920.0 - W - GAP, 1032.0 - 400.0 - GAP));
    }
}
