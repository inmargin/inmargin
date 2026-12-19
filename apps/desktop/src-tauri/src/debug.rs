// A dev build's test door, on 127.0.0.1:41718 only: what the app sees and draws (GET /state), and the hands to drive
// it without a mouse — sign in with tokens, type, press keys, act on an issue, take a screenshot. scripts/e2e.ts uses
// it against the lab app and real apps. Never in a release build.
use crate::{api, config, engine, oauth, Settings};
use engine::Shared;
use inmargin_ax as ax;
use serde::Deserialize;
use std::time::Duration;
use tauri::AppHandle;

pub const PORT: u16 = 41718;

/// The settings as they were before a test signed the app in.
static SAVED: std::sync::Mutex<Option<config::Config>> = std::sync::Mutex::new(None);

#[derive(Deserialize)]
struct Session {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    api_url: Option<String>,
    auth_url: Option<String>,
}

fn json(v: &impl serde::Serialize) -> tiny_http::Response<std::io::Cursor<Vec<u8>>> {
    tiny_http::Response::from_data(serde_json::to_vec(v).unwrap_or_default())
        .with_header("content-type: application/json".parse::<tiny_http::Header>().unwrap())
}

fn err(status: u16, msg: &str) -> tiny_http::Response<std::io::Cursor<Vec<u8>>> {
    json(&serde_json::json!({ "error": msg })).with_status_code(status)
}

pub fn spawn(app: AppHandle, state: Shared) {
    std::thread::spawn(move || {
        let Ok(server) = tiny_http::Server::http(("127.0.0.1", PORT)) else {
            eprintln!("debug: port {PORT} is taken");
            return;
        };
        eprintln!("debug: http://127.0.0.1:{PORT}");
        for mut req in server.incoming_requests() {
            let mut body = String::new();
            let _ = req.as_reader().read_to_string(&mut body);
            let path = req.url().split('?').next().unwrap_or("").to_string();
            let b: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
            let res = match (req.method().as_str(), path.as_str()) {
                ("GET", "/state") => {
                    use tauri::Manager;
                    let windows: serde_json::Map<String, serde_json::Value> = ["overlay", "badge", "card", "tray", "settings"]
                        .iter()
                        .map(|l| (l.to_string(), serde_json::json!(app.get_webview_window(l).and_then(|w| engine::frame_of(&w)))))
                        .collect();
                    let tray_view = crate::view(&state);
                    let s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    let cur = s.current.as_ref().map(|c| {
                        serde_json::json!({
                            "bundle": c.focus.bundle, "role": c.focus.role, "language": c.language, "frame": c.focus.frame, "selection": c.focus.selection,
                            "text": c.field.text(), "target": engine::target(c), "status": c.field.status(), "issues": c.field.issues(), "rewrite": c.field.rewrite, "tone": c.field.tone,
                            "rects": c.rects,
                        })
                    });
                    let out = serde_json::json!({
                        "trusted": s.trusted, "signed_in": s.signed_in, "paused": s.paused, "idle_reason": s.idle_reason,
                        "last_error": s.last_error, "last_check": s.last_check, "sent": s.sent, "pending": api::pending(),
                        "current": cur, "card": s.card, "notice": s.notice, "card_view": engine::card_view(&s), "paint": engine::paint_now(&s),
                        "mouse": ax::mouse(), "windows": windows, "can_post": ax::can_post(), "screens": ax::screens(), "page_errors": s.page_errors, "dictionary": s.dictionary(), "front": s.front, "tray_view": tray_view,
                    });
                    json(&out)
                }
                // Tests sign the app in as their own user: the person's session is kept aside, and /session/restore
                // puts it back (scripts/e2e.ts does, at the end).
                // The front app's focused element and the page it is on, as the capture policy would ask (whatever the
                // settings say): how a browser's support for sites is checked (RK-35).
                ("GET", "/page") => {
                    let pid = ax::frontmost_pid().unwrap_or(0);
                    let t = std::time::Instant::now();
                    let found = ax::field(pid).map(|(f, el)| (f.role, el.page()));
                    json(&serde_json::json!({
                        "bundle": ax::bundle_of(pid), "browser": config::is_browser(&ax::bundle_of(pid)),
                        "role": found.as_ref().map(|f| &f.0), "page": found.as_ref().map(|f| &f.1), "ms": t.elapsed().as_millis() as u64,
                    }))
                }
                ("POST", "/session/restore") => {
                    let kept = SAVED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
                    match kept {
                        Some(mut c) => {
                            c.adopt();
                            match config::save(&c) { Ok(()) => json(&"restored"), Err(e) => err(500, &e.to_string()) }
                        }
                        None => json(&"nothing kept"),
                    }
                }
                ("POST", "/session") => match serde_json::from_value::<Session>(b) {
                    Ok(t) => {
                        let r = config::update(|c| {
                            SAVED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_with(|| c.clone());
                            c.sign_out();
                            if let Some(u) = t.api_url { c.api_url = u; }
                            if let Some(u) = t.auth_url { c.auth_url = u; }
                            c.access_token = Some(t.access_token);
                            c.refresh_token = t.refresh_token;
                            c.expires_at = Some(chrono::Utc::now().timestamp() + t.expires_in.unwrap_or(3600));
                            c.session = Some(uuid::Uuid::new_v4().to_string());
                        });
                        match r {
                            Ok(()) => json(&tauri::async_runtime::block_on(oauth::learn_account()).map(|s| s.origin).map_err(|e| e.to_string())),
                            Err(e) => err(500, &e.to_string()),
                        }
                    }
                    Err(e) => err(400, &e.to_string()),
                },
                ("POST", "/settings") => match serde_json::from_value::<Settings>(b) {
                    Ok(s) => match crate::save(s) { Ok(()) => json(&"ok"), Err(e) => err(400, &e) },
                    Err(e) => err(400, &e.to_string()),
                },
                ("POST", "/front") if b["pid"].is_i64() => {
                    let pid = b["pid"].as_i64().unwrap_or(0) as i32;
                    if ax::bring_pid_to_front(pid) { json(&"ok") } else { err(409, "could not bring it to the front") }
                }
                ("POST", "/front") => {
                    let ok = ax::bring_to_front(b["bundle"].as_str().unwrap_or(""));
                    if ok { json(&"ok") } else { err(409, &format!("could not bring it to the front ({:?} is)", ax::frontmost_bundle())) }
                }
                // Keys straight to one app's process (CGEventPostToPid), never the system's keyboard stream: what has the
                // keyboard there can differ from what the Accessibility API calls frontmost, so a test could type into
                // someone's chat. The lab types through its own door instead; this is for apps that take it.
                ("POST", "/type") | ("POST", "/key") => match b["into"].as_str().and_then(ax::pid_of) {
                    None => err(400, "`into`: the bundle id of a running app"),
                    Some(pid) if path == "/type" => {
                        let text = b["text"].as_str().unwrap_or("").to_string();
                        ax::type_text(&text, Duration::from_millis(b["delay_ms"].as_u64().unwrap_or(25)), ax::Target::Pid(pid));
                        json(&"ok")
                    }
                    Some(pid) => {
                        let code = match b["key"].as_str().unwrap_or("") {
                            "return" => 36, "delete" => 51, "a" => 0, "escape" => 53, _ => 255,
                        };
                        let flags = if b["cmd"].as_bool().unwrap_or(false) { 1 << 20 } else { 0 };
                        if code == 255 { err(400, "unknown key") } else { ax::key(code, flags, ax::Target::Pid(pid)); json(&"ok") }
                    }
                },
                ("POST", "/action") => {
                    let n = b["n"].as_u64().unwrap_or(0) as usize;
                    match crate::act(&app, &state, n, b["action"].as_str().unwrap_or("")) { Ok(()) => json(&"ok"), Err(e) => err(400, &e) }
                }
                ("POST", "/rewrite") => match crate::use_rewrite(&app, &state) { Ok(()) => json(&"ok"), Err(e) => err(400, &e) },
                // Answers to the conversation above the field, as the card asks for them; and that conversation, as read.
                ("POST", "/reply") => match tauri::async_runtime::block_on(crate::draft(&state, b["intent"].as_str().map(String::from))) { Ok(d) => json(&d), Err(e) => err(400, &e) },
                ("GET", "/conversation") => {
                    let el = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref().map(|c| c.el.clone());
                    let t = std::time::Instant::now();
                    match el { Some(el) => json(&serde_json::json!({ "text": el.conversation(), "ms": t.elapsed().as_millis() as u64 })), None => err(404, "no field") }
                }
                ("POST", "/welcome") => { crate::show_welcome(&app); json(&"ok") }
                // A click on the icon in the menu bar.
                ("POST", "/tray") => { crate::tray::toggle(&app); json(&"ok") }
                ("POST", "/panel") => { crate::toggle_panel(&state); json(&"ok") }
                // Runs JavaScript in one of our pages (a debugging aid: what does the overlay have?).
                ("POST", "/eval") => {
                    use tauri::Manager;
                    match app.get_webview_window(b["label"].as_str().unwrap_or("")) {
                        Some(w) => match w.eval(b["js"].as_str().unwrap_or("")) { Ok(()) => json(&"ok"), Err(e) => err(500, &e.to_string()) },
                        None => err(404, "no such window"),
                    }
                }
                // Where a range of the focused field is on screen (read only).
                ("POST", "/bounds") => {
                    let (a, z) = (b["start"].as_u64().unwrap_or(0) as usize, b["end"].as_u64().unwrap_or(1) as usize);
                    let el = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref().map(|c| c.el.clone());
                    match el { Some(el) => json(&el.bounds(a, z)), None => err(404, "no field") }
                }
                ("POST", "/probe") => {
                    let el = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref().map(|c| c.el.clone());
                    let (a, z) = (b["start"].as_u64().unwrap_or(0) as usize, b["end"].as_u64().unwrap_or(1) as usize);
                    match el { Some(el) => json(&el.probe(a, z)), None => err(404, "no field") }
                }
                #[cfg(windows)]
                ("GET", "/dpi") => json(&ax::dpi_info()),
                ("POST", "/button-at") => json(&ax::button_at(b["x"].as_f64().unwrap_or(0.0), b["y"].as_f64().unwrap_or(0.0))),
                ("POST", "/roles-at") => json(&ax::roles_at(b["x"].as_f64().unwrap_or(0.0), b["y"].as_f64().unwrap_or(0.0))),
                ("POST", "/hit") => {
                    let el = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref().map(|c| c.el.clone());
                    let xs: Vec<f64> = b["xs"].as_array().map(|a| a.iter().filter_map(|v| v.as_f64()).collect()).unwrap_or_default();
                    let y = b["y"].as_f64().unwrap_or(0.0);
                    match el { Some(el) => json(&xs.iter().map(|&x| el.index_at(x, y)).collect::<Vec<_>>()), None => err(404, "no field") }
                }
                ("GET", "/runs") => {
                    let el = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref().map(|c| c.el.clone());
                    match el { Some(el) => json(&el.runs_info()), None => err(404, "no field") }
                }
                ("GET", "/tree") => {
                    let el = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref().map(|c| c.el.clone());
                    match el { Some(el) => json(&el.tree(4)), None => err(404, "no field") }
                }
                ("GET", "/describe") => {
                    let el = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref().map(|c| c.el.clone());
                    match el { Some(el) => { let (a, p) = el.describe(); json(&serde_json::json!({ "attributes": a, "parameterized": p })) } None => err(404, "no field") }
                }
                // Writes into the focused field of the app named in `into` (only that app), through Accessibility:
                // debugging a real app's field without the keyboard.
                ("POST", "/set-text") => {
                    let cur = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref().map(|c| (c.focus.bundle.clone(), c.el.clone()));
                    match cur {
                        Some((bundle, el)) if Some(bundle.as_str()) == b["into"].as_str() => match el.set_text(b["text"].as_str().unwrap_or("")) {
                            Ok(()) => json(&"ok"),
                            Err(e) => err(409, &e),
                        },
                        Some((bundle, _)) => err(409, &format!("{bundle} has the focus, not {:?}", b["into"].as_str())),
                        None => err(404, "no field"),
                    }
                }
                // A Return press, as the key watcher would see it (tests send without the keyboard).
                ("POST", "/return") => { engine::mark_return(false); json(&"ok") }
                // Versions, as the card asks for and uses them: what one is written for (`target`) must still hold.
                ("POST", "/version") => match tauri::async_runtime::block_on(crate::ask_version(&state, b["tone"].as_str().unwrap_or("formal"))) {
                    Ok(v) => json(&v),
                    Err(e) => err(409, &e),
                },
                ("POST", "/use-version") => match crate::use_text(&app, &state, b["text"].as_str().unwrap_or(""), b["target"].as_str().unwrap_or("")) {
                    Ok(()) => json(&"ok"),
                    Err(e) => err(409, &e),
                },
                // The engine stops reading fields (as while a fix is written): an edit made meanwhile stays unseen.
                ("POST", "/hold") => {
                    state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).applying = b["on"].as_bool().unwrap_or(false);
                    json(&"ok")
                }
                // A pause between selecting the words of a fix and writing them: a test changes the field meanwhile.
                ("POST", "/write-delay") => { ax::set_write_delay(b["ms"].as_u64().unwrap_or(0)); json(&"ok") }
                ("POST", "/fix-all") => match crate::fix_all(&app, &state) { Ok(n) => json(&n), Err(e) => err(400, &e) },
                ("POST", "/nav") => { engine::nav(&state, b["dir"].as_i64().unwrap_or(1) as i32); json(&"ok") }
                // What a global shortcut does: open, next, prev, primary (show answer, then apply), ignore.
                ("POST", "/shortcut") => match crate::shortcut(&app, &state, b["name"].as_str().unwrap_or("")) {
                    Ok(()) => json(&"ok"),
                    Err(e) => err(400, &e),
                },
                // What a hover over issue n does (the mouse can't be moved from here).
                ("POST", "/hover") => {
                    let n = b["n"].as_u64().unwrap_or(0) as usize;
                    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    let at = s.current.as_ref().and_then(|c| c.rects.iter().find(|(k, _)| *k == n).and_then(|(_, rs)| rs.first().copied()));
                    match at {
                        Some(r) => {
                            s.card = Some(engine::Card::issue(n, r, true));
                            json(&"ok")
                        }
                        None => err(404, "no such issue on screen"),
                    }
                }
                ("POST", "/flush") => json(&tauri::async_runtime::block_on(api::flush())),
                // Windows: the screen (or a logical rect of it) through .NET's CopyFromScreen, from this app's own
                // desktop session.
                #[cfg(windows)]
                ("POST", "/screenshot") => {
                    let out = b["path"].as_str().map(String::from).unwrap_or_else(|| std::env::temp_dir().join("inmargin-shot.png").display().to_string());
                    let r = b.get("rect").and_then(|r| r.as_array()).map(|r| r.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect::<Vec<_>>());
                    let (x, y, w, h) = match r.as_deref() {
                        Some([x, y, w, h]) => { let p = ax::to_physical(ax::Rect { x: *x, y: *y, w: *w, h: *h }); (p.x, p.y, p.w, p.h) }
                        _ => (-1.0, -1.0, -1.0, -1.0),
                    };
                    // A script file (no quoting through the command line); DPI aware, or Windows hands it a scaled-down
                    // corner of a high-DPI screen.
                    let script = format!(
                        "Add-Type -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();' -Name U -Namespace W\n\
                         [W.U]::SetProcessDPIAware() | Out-Null\n\
                         Add-Type -AssemblyName System.Windows.Forms,System.Drawing\n\
                         $b = [System.Windows.Forms.SystemInformation]::VirtualScreen\n\
                         if ({w} -gt 0) {{ $b = New-Object System.Drawing.Rectangle {x},{y},{w},{h} }}\n\
                         $i = New-Object System.Drawing.Bitmap $b.Width,$b.Height\n\
                         $g = [System.Drawing.Graphics]::FromImage($i)\n\
                         $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)\n\
                         $i.Save('{out}')\n",
                        x = x.round(), y = y.round(), w = w.round(), h = h.round(), out = out.replace('\'', "''")
                    );
                    let file = std::env::temp_dir().join("inmargin-shot.ps1");
                    let _ = std::fs::write(&file, script);
                    use std::os::windows::process::CommandExt;
                    // No console window: it would flash, and could take the keyboard.
                    match std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", &file.display().to_string()]).creation_flags(0x0800_0000).status() {
                        Ok(s) if s.success() => json(&out),
                        Ok(s) => err(500, &format!("screenshot: {s}")),
                        Err(e) => err(500, &e.to_string()),
                    }
                }
                #[cfg(not(windows))]
                ("POST", "/screenshot") => {
                    let out = b["path"].as_str().unwrap_or("/tmp/inmargin-shot.png").to_string();
                    let mut cmd = std::process::Command::new("/usr/sbin/screencapture");
                    cmd.arg("-x");
                    if let Some(r) = b.get("rect").and_then(|r| r.as_array()) {
                        let v: Vec<String> = r.iter().map(|x| x.as_f64().unwrap_or(0.0).round().to_string()).collect();
                        cmd.arg(format!("-R{}", v.join(",")));
                    }
                    match cmd.arg(&out).status() {
                        Ok(s) if s.success() => json(&out),
                        Ok(s) => err(500, &format!("screencapture: {s} (Screen Recording permission?)")),
                        Err(e) => err(500, &e.to_string()),
                    }
                }
                ("POST", "/permission") => { ax::prompt_trust(); ax::request_post(); json(&"ok") }
                ("POST", "/settings-window") => { crate::show_settings(&app); json(&"ok") }
                // The in-app update, as the menu does it: check, or install and restart (a release build run with
                // INMARGIN_DEBUG=1; dev builds don't update).
                ("POST", "/update/check") => match tauri::async_runtime::block_on(crate::update::check(&app)) {
                    Ok(_) => json(&crate::update::available()),
                    Err(e) => err(500, &e.to_string()),
                },
                ("POST", "/update/install") => {
                    let a = app.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(e) = crate::update::install(a).await { eprintln!("update: {e}"); }
                    });
                    json(&"installing")
                }
                ("POST", "/welcome") => { crate::show_welcome(&app); json(&"ok") }
                _ => err(404, "unknown"),
            };
            let _ = req.respond(res);
        }
    });
}
