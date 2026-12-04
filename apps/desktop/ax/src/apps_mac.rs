// The apps on this Mac, by bundle id: for lists people choose from.
use crate::App;
use objc2::AnyThread;
use objc2_app_kit::{NSApplicationActivationPolicy, NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
use objc2_foundation::{NSBundle, NSDictionary, NSFileManager, NSPoint, NSRect, NSSize, NSString};
use std::collections::BTreeMap;

/// Safari lives in the last one.
const FOLDERS: [&str; 5] =
    ["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities", "/System/Cryptexes/App/System/Applications"];

fn app(id: &str, path: &str) -> App {
    let name = NSFileManager::defaultManager().displayNameAtPath(&NSString::from_str(path)).to_string();
    App { id: id.into(), name: name.trim_end_matches(".app").into(), icon: icon(path) }
}

/// Its icon, 32 points wide, as a PNG.
fn icon(path: &str) -> Option<Vec<u8>> {
    let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path));
    let mut r = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(32.0, 32.0));
    let cg = unsafe { image.CGImageForProposedRect_context_hints(&mut r, None, None) }?;
    let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg);
    unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }.map(|d| d.to_vec())
}

/// The apps with these ids; None for one that isn't on this Mac.
pub fn find_apps(ids: &[String]) -> Vec<Option<App>> {
    let ws = NSWorkspace::sharedWorkspace();
    ids.iter()
        .map(|id| ws.URLForApplicationWithBundleIdentifier(&NSString::from_str(id)).and_then(|u| u.path()).map(|p| app(id, &p.to_string())))
        .collect()
}

/// Every app open or installed, by name.
pub fn apps() -> Vec<App> {
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    for a in NSWorkspace::sharedWorkspace().runningApplications().iter().filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular) {
        if let (Some(id), Some(path)) = (a.bundleIdentifier(), a.bundleURL().and_then(|u| u.path())) {
            found.insert(id.to_string(), path.to_string());
        }
    }
    let home = std::env::var("HOME").map(|h| format!("{h}/Applications")).unwrap_or_default();
    for dir in FOLDERS.into_iter().chain([home.as_str()]) {
        for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "app")) {
            let path = path.to_string_lossy();
            if let Some(id) = NSBundle::bundleWithPath(&NSString::from_str(&path)).and_then(|b| b.bundleIdentifier()) {
                found.entry(id.to_string()).or_insert_with(|| path.to_string());
            }
        }
    }
    crate::by_name(found.iter().map(|(id, path)| app(id, path)).collect())
}
