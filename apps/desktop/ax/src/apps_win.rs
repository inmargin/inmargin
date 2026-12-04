// The apps on this PC, by executable (as `bundle_of` names them): for lists people choose from.
use crate::win::{exe_name, exe_path, main_window, name_at, pid_of, pid_of_window, wide};
use crate::App;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use windows::core::{Interface, BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, SIZE};
use windows::Win32::Graphics::Gdi::{DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS};
use windows::Win32::Storage::FileSystem::SearchPathW;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STGM_READ};
use windows::Win32::UI::Shell::{IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName, ShellLink, SIIGBF_ICONONLY};
use windows::Win32::UI::WindowsAndMessaging::EnumWindows;

/// Not apps people know: the frame around every Store app, and installers' leftovers.
fn hidden(exe: &str) -> bool {
    exe == "applicationframehost.exe" || exe.starts_with("unins") || !exe.ends_with(".exe")
}

fn app(exe: &str, path: &str) -> App {
    App { id: exe.into(), name: name_at(path), icon: icon(path) }
}

/// Its icon, as a 64-pixel PNG.
fn icon(path: &str) -> Option<Vec<u8>> {
    const N: usize = 64;
    let mut px = vec![0u8; N * N * 4];
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None).ok()?;
        let bmp = item.GetImage(SIZE { cx: N as i32, cy: N as i32 }, SIIGBF_ICONONLY).ok()?;
        // A negative height: the first row first.
        let header = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: N as i32, biHeight: -(N as i32), biPlanes: 1, biBitCount: 32, ..Default::default()
        };
        let mut info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let dc = GetDC(None);
        let rows = GetDIBits(dc, bmp, 0, N as u32, Some(px.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        if rows == 0 {
            return None;
        }
    }
    // Windows: blue first, colors multiplied by their opacity. PNG: red first, not multiplied.
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u32;
        let plain = |c: u8| (c as u32 * 255).checked_div(a).unwrap_or(0).min(255) as u8;
        (p[0], p[1], p[2]) = (plain(p[2]), plain(p[1]), plain(p[0]));
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, N as u32, N as u32);
    e.set_color(png::ColorType::Rgba);
    e.write_header().ok()?.write_image_data(&px).ok()?;
    Some(out)
}

/// What a shortcut opens.
fn target(lnk: &Path) -> Option<PathBuf> {
    let (mut path, mut args) = ([0u16; 1024], [0u16; 1024]);
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(PCWSTR(wide(&lnk.to_string_lossy()).as_ptr()), STGM_READ).ok()?;
        link.GetPath(&mut path, std::ptr::null_mut(), 0).ok()?;
        let _ = link.GetArguments(&mut args);
    }
    let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]);
    let path = PathBuf::from(text(&path));
    // Discord and others open through an updater: `Update.exe --processStart Discord.exe`, the app in app-<version>.
    match text(&args).split_once("--processStart ") {
        Some((_, exe)) => {
            let exe = exe.split(" --").next()?.trim().trim_matches('"').to_string();
            std::fs::read_dir(path.parent()?).ok()?.flatten().map(|e| e.path().join(&exe)).filter(|p| p.is_file()).max()
        }
        None => Some(path),
    }
}

/// The apps in the Start menu: executable → path.
fn installed() -> BTreeMap<String, String> {
    fn walk(dir: &Path, out: &mut BTreeMap<String, String>) {
        for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                if let Some(t) = target(&p) {
                    let t = t.to_string_lossy();
                    out.entry(exe_name(&t)).or_insert_with(|| t.to_string());
                }
            }
        }
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut out = BTreeMap::new();
    for root in ["ProgramData", "APPDATA"].into_iter().filter_map(std::env::var_os) {
        walk(&Path::new(&root).join("Microsoft\\Windows\\Start Menu\\Programs"), &mut out);
    }
    out
}

/// Where Windows itself finds a program ("cmd.exe").
fn on_path(exe: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    let n = unsafe { SearchPathW(PCWSTR::null(), PCWSTR(wide(exe).as_ptr()), PCWSTR::null(), Some(&mut buf), None) } as usize;
    (n > 0 && n < buf.len()).then(|| String::from_utf16_lossy(&buf[..n]))
}

/// The apps with these ids; None for one that isn't found on this PC.
pub fn find_apps(ids: &[String]) -> Vec<Option<App>> {
    let installed = installed();
    ids.iter()
        .map(|id| installed.get(id).cloned().or_else(|| pid_of(id).and_then(exe_path)).or_else(|| on_path(id)).map(|p| app(id, &p)))
        .collect()
}

/// Every app open or installed, by name.
pub fn apps() -> Vec<App> {
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        unsafe { &mut *(data.0 as *mut Vec<i32>) }.push(pid_of_window(h));
        BOOL(1)
    }
    let mut pids: Vec<i32> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut pids as *mut Vec<i32> as isize));
    }
    pids.sort_unstable();
    pids.dedup();
    let mut found = installed();
    for path in pids.into_iter().filter(|&p| main_window(p).is_some()).filter_map(exe_path) {
        found.insert(exe_name(&path), path);
    }
    crate::by_name(found.iter().filter(|(exe, _)| !hidden(exe)).map(|(exe, path)| app(exe, path)).collect())
}
