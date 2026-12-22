// The app's settings and sign-in, in ~/Library/Application Support/inmargin/config.json (0600). A dev build
// (scripts/dev-build.sh) is "inmargin Dev", with its own folder, so it never touches the release's sign-in.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The app's name: "inmargin", or "inmargin Dev" for a dev build.
pub const APP: &str = match option_env!("INMARGIN_APP") {
    Some(a) => a,
    None => "inmargin",
};
pub const DEV: bool = option_env!("INMARGIN_APP").is_some();
/// The name people see.
pub const NAME: &str = if DEV { "InMargin Dev" } else { "InMargin" };

/// Never read to start with: password managers and terminals, on a Mac and on Windows (by executable).
const EXCLUDED: [(&str, &str); 18] = [
    ("com.1password.1password", "1Password"), ("com.agilebits.onepassword7", "1Password 7"), ("com.bitwarden.desktop", "Bitwarden"),
    ("com.apple.keychainaccess", "Keychain Access"), ("com.apple.Passwords", "Passwords"), ("com.apple.Terminal", "Terminal"),
    ("com.googlecode.iterm2", "iTerm"), ("dev.warp.Warp-Stable", "Warp"), ("com.mitchellh.ghostty", "Ghostty"),
    ("1password.exe", "1Password"), ("bitwarden.exe", "Bitwarden"), ("keepass.exe", "KeePass"), ("keepassxc.exe", "KeePassXC"),
    ("windowsterminal.exe", "Windows Terminal"), ("cmd.exe", "Command Prompt"), ("powershell.exe", "Windows PowerShell"),
    ("pwsh.exe", "PowerShell"), ("conhost.exe", "Console Window Host"),
];

/// Also never read to start with (since `defaults` 1): text and code editors, where what is typed is code or notes,
/// not writing to be corrected. Any of them can be let back in from the settings.
const EDITORS: [(&str, &str); 53] = [
    ("com.microsoft.VSCode", "Visual Studio Code"), ("com.microsoft.VSCodeInsiders", "Visual Studio Code - Insiders"),
    ("com.vscodium", "VSCodium"), ("com.todesktop.230313mzl4w4u92", "Cursor"), ("com.exafunction.windsurf", "Windsurf"),
    ("dev.zed.Zed", "Zed"), ("dev.zed.Zed-Preview", "Zed Preview"), ("com.apple.dt.Xcode", "Xcode"),
    ("com.sublimetext.4", "Sublime Text"), ("com.sublimetext.3", "Sublime Text 3"), ("com.apple.TextEdit", "TextEdit"),
    ("com.barebones.bbedit", "BBEdit"), ("com.coteditor.CotEditor", "CotEditor"), ("com.panic.Nova", "Nova"),
    ("com.macromates.TextMate", "TextMate"), ("org.vim.MacVim", "MacVim"), ("org.gnu.Emacs", "Emacs"),
    ("com.jetbrains.intellij", "IntelliJ IDEA"), ("com.jetbrains.intellij.ce", "IntelliJ IDEA CE"),
    ("com.jetbrains.pycharm", "PyCharm"), ("com.jetbrains.pycharm.ce", "PyCharm CE"), ("com.jetbrains.WebStorm", "WebStorm"),
    ("com.jetbrains.goland", "GoLand"), ("com.jetbrains.rider", "Rider"), ("com.jetbrains.CLion", "CLion"),
    ("com.jetbrains.PhpStorm", "PhpStorm"), ("com.jetbrains.rubymine", "RubyMine"), ("com.jetbrains.datagrip", "DataGrip"),
    ("com.jetbrains.rustrover", "RustRover"), ("com.google.android.studio", "Android Studio"),
    ("code.exe", "Visual Studio Code"), ("code - insiders.exe", "Visual Studio Code - Insiders"), ("vscodium.exe", "VSCodium"),
    ("cursor.exe", "Cursor"), ("windsurf.exe", "Windsurf"), ("zed.exe", "Zed"), ("devenv.exe", "Visual Studio"),
    ("sublime_text.exe", "Sublime Text"), ("notepad.exe", "Notepad"), ("notepad++.exe", "Notepad++"), ("gvim.exe", "Vim"),
    ("idea64.exe", "IntelliJ IDEA"), ("pycharm64.exe", "PyCharm"), ("webstorm64.exe", "WebStorm"), ("goland64.exe", "GoLand"),
    ("rider64.exe", "Rider"), ("clion64.exe", "CLion"), ("phpstorm64.exe", "PhpStorm"), ("rubymine64.exe", "RubyMine"),
    ("datagrip64.exe", "DataGrip"), ("rustrover64.exe", "RustRover"), ("studio64.exe", "Android Studio"),
    ("emacs.exe", "Emacs"),
];

/// Which of the lists above a settings file has been given: 0 before the editors, 1 with them.
const DEFAULTS: u32 = 1;

/// Browsers: in these, a field's page is asked for (on a Mac, the web area's AXURL; on Windows, the document's value),
/// and a site can be paused. Seen giving the top page's address, also from a field in a frame: Chrome, Safari, Firefox
/// and Edge on a Mac, Chrome on Windows. The others are Chromium, WebKit or Gecko too, taken to answer the same; one
/// that doesn't isn't read while any site is excluded (`GET /page` on the test door says what a browser gives).
const BROWSERS: [&str; 26] = [
    "com.google.Chrome", "com.google.Chrome.beta", "com.google.Chrome.dev", "com.google.Chrome.canary", "org.chromium.Chromium",
    "com.apple.Safari", "com.apple.SafariTechnologyPreview", "org.mozilla.firefox", "org.mozilla.firefoxdeveloperedition",
    "org.mozilla.nightly", "com.microsoft.edgemac", "com.microsoft.edgemac.Beta", "com.microsoft.edgemac.Dev",
    "company.thebrowser.Browser", "com.brave.Browser", "com.vivaldi.Vivaldi", "com.operasoftware.Opera", "app.zen-browser.zen",
    "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "arc.exe", "vivaldi.exe", "opera.exe", "zen.exe",
];

/// How long a pause in typing must last before a check, for a `check` setting: in the middle of a word, and after one
/// (a space, a full stop). None when asked by the shortcut.
pub fn pause_for(check: &str) -> (std::time::Duration, std::time::Duration) {
    let (word, after) = match check {
        "later" => (3000, 3000),
        "shortcut" => (0, 0),
        _ => (700, 400),
    };
    (std::time::Duration::from_millis(word), std::time::Duration::from_millis(after))
}

pub fn is_browser(id: &str) -> bool {
    BROWSERS.contains(&id)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub api_url: String,
    pub auth_url: String,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    /// Unix seconds.
    pub expires_at: Option<i64>,
    pub email: Option<String>,
    /// This sign-in: a random id made when it began, gone at sign-out. What is sent while it lasts belongs to it.
    pub session: Option<String>,
    /// Who the server says this sign-in is (`/v1/me`), learned right after it.
    pub account: Option<Account>,
    /// The writer's first language: shapes hints and the mistakes looked for.
    pub native_language: String,
    /// The language of hints and explanations.
    pub hint_language: String,
    /// Bundle ids never read.
    pub excluded: Vec<String>,
    /// Their names when they were excluded, for when the app can't be found to ask it.
    pub excluded_names: BTreeMap<String, String>,
    /// The default exclusions this file has been given (`DEFAULTS`); missing in one from before the editors.
    #[serde(default)]
    pub defaults: u32,
    /// Sites never read, in any browser, with their subdomains ("google.com"): hosts only.
    pub excluded_sites: Vec<String>,
    pub paused: bool,
    /// Old: keep what is sent in the memory (false is `memory: "off"`).
    pub remember: bool,
    /// What goes to the writing memory: "all" (every message sent), "mistakes" (only the sentences with one), "off".
    pub memory: String,
    /// The language being learned: only text in it is checked and remembered.
    pub target_language: String,
    /// This Mac lets the app see the Return key (seen once): an emptied field then counts as sent only after Return.
    pub sees_return: bool,
    /// The welcome (first run) was gone through, or set aside.
    pub onboarded: bool,
    /// Opens when the person signs in to the computer (not a dev build, unless asked).
    pub launch_at_login: bool,
    /// What happens with a mistake: "fix" (the card shows the fix), "hint" (a hint first), "auto" (fixed by itself, when
    /// it is plainly wrong).
    pub mode: String,
    /// When a field is checked: "pause" (a short pause in typing), "later" (a longer one), "shortcut" (only when asked
    /// with ⌃⌥I).
    pub check: String,
    /// Margo in the field's corner when there is something to see; without her, the count.
    pub margo: bool,
    /// The interface's language ("en", "pt", "es"); empty follows the system.
    pub ui_language: String,
    /// Apps whose conversation above the field may be read, and their names. None to start with.
    pub context_apps: BTreeMap<String, String>,
    /// Offers to draft an answer in an empty message field of those apps.
    pub reply: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub subject: String,
    pub workspace: String,
}

/// Whose a text kept for the memory is: the servers and the sign-in it was written under, and the account once the
/// server has confirmed it. The outbox sends a text only with a session of the same origin.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub auth_url: String,
    pub api_url: String,
    pub session: String,
    #[serde(default)]
    pub account: Option<Account>,
}

impl Origin {
    /// The same sign-in on the same servers (the account may have been confirmed since): what was captured under one
    /// is checked, sent and shown only under it.
    pub fn same_sign_in(&self, other: &Origin) -> bool {
        self.auth_url == other.auth_url && self.api_url == other.api_url && self.session == other.session
    }

    /// Text written under `self` may go out with `now`: the same servers, and the same sign-in or the same confirmed
    /// account (signed out and back in).
    pub fn delivers_with(&self, now: &Origin) -> bool {
        self.auth_url == now.auth_url
            && self.api_url == now.api_url
            && (self.session == now.session || (self.account.is_some() && self.account == now.account))
    }
}

impl Config {
    /// The current sign-in's origin; none when signed out.
    pub fn origin(&self) -> Option<Origin> {
        self.refresh_token.as_ref()?;
        Some(Origin { auth_url: self.auth_url.clone(), api_url: self.api_url.clone(), session: self.session.clone()?, account: self.account.clone() })
    }

    /// A sign-in from before sign-ins had an id (0.3.1 and earlier) gets one: it is the same sign-in from now on.
    pub fn adopt(&mut self) {
        if self.refresh_token.is_some() && self.session.is_none() {
            self.session = Some(uuid::Uuid::new_v4().to_string());
        }
    }

    /// Ends the sign-in: tokens, who it was, and its session id.
    pub fn sign_out(&mut self) {
        self.access_token = None;
        self.refresh_token = None;
        self.expires_at = None;
        self.email = None;
        self.session = None;
        self.account = None;
    }

    /// The web app (history, mistakes, agents): INMARGIN_WEB_URL when built with one, else beside the identity
    /// provider (auth.example.com → app.example.com; a dev server's auth port 41710 → its web port 41712).
    pub fn web_url(&self) -> String {
        if let Some(u) = option_env!("INMARGIN_WEB_URL") {
            return u.to_string();
        }
        match url::Url::parse(&self.auth_url) {
            Ok(mut u) if u.host_str().is_some_and(|h| h.starts_with("auth.")) => {
                let host = format!("app.{}", &u.host_str().unwrap()[5..]);
                let _ = u.set_host(Some(&host));
                u.origin().ascii_serialization()
            }
            Ok(mut u) if u.port() == Some(41710) => {
                let _ = u.set_port(Some(41712));
                let _ = u.set_scheme("https");
                u.origin().ascii_serialization()
            }
            Ok(u) => u.origin().ascii_serialization(),
            Err(_) => "https://app.inmargin.dev".into(),
        }
    }

    pub fn exclude(&mut self, id: &str, name: &str) {
        if !self.excluded.iter().any(|x| x == id) {
            self.excluded.push(id.into());
        }
        if !name.is_empty() {
            self.excluded_names.insert(id.into(), name.into());
        }
    }

    pub fn include(&mut self, id: &str) {
        self.excluded.retain(|x| x != id);
        self.excluded_names.remove(id);
    }

    /// Adds a site to the never-read list: what was typed or a page's host, as a host. None when it isn't one.
    pub fn exclude_site(&mut self, typed: &str) -> Option<String> {
        let site = inmargin_core::site::typed(typed)?;
        if !self.excluded_sites.contains(&site) {
            self.excluded_sites.push(site.clone());
        }
        Some(site)
    }

    pub fn include_site(&mut self, site: &str) {
        self.excluded_sites.retain(|x| x != site);
    }

    /// An excluded app's name when the app itself can't be asked: the one it had, else its id.
    pub fn excluded_name(&self, id: &str) -> String {
        let known = || EXCLUDED.iter().chain(&EDITORS).find(|(x, _)| *x == id).map(|(_, name)| name.to_string());
        self.excluded_names.get(id).cloned().or_else(known).unwrap_or_else(|| id.into())
    }

    /// Brings settings saved by an older version up to today's defaults. The editors are excluded only for someone who
    /// never changed the app list (it is still exactly the first defaults); a list someone made is left as it is.
    pub fn upgrade(&mut self) {
        if self.defaults < 1 {
            let mut had: Vec<&str> = self.excluded.iter().map(String::as_str).collect();
            let mut first: Vec<&str> = EXCLUDED.iter().map(|(id, _)| *id).collect();
            had.sort_unstable();
            first.sort_unstable();
            if had == first {
                self.excluded.extend(EDITORS.iter().map(|(id, _)| id.to_string()));
            }
        }
        self.defaults = DEFAULTS;
    }

    /// May the conversation around a field of this app be read? Never in an app that isn't read at all.
    pub fn reads_around(&self, id: &str) -> bool {
        cfg!(not(windows)) && self.context_apps.contains_key(id) && !self.excluded.iter().any(|x| x == id)
    }

    pub fn memory(&self) -> &str {
        if !self.remember { "off" } else { self.memory.as_str() }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            api_url: option_env!("INMARGIN_API_URL").unwrap_or("").into(),
            auth_url: option_env!("INMARGIN_AUTH_URL").unwrap_or("").into(),
            access_token: None,
            refresh_token: None,
            expires_at: None,
            email: None,
            session: None,
            account: None,
            native_language: "pt-BR".into(),
            hint_language: "en".into(),
            excluded: EXCLUDED.iter().chain(&EDITORS).map(|(id, _)| id.to_string()).collect(),
            excluded_names: BTreeMap::new(),
            defaults: DEFAULTS,
            excluded_sites: Vec::new(),
            paused: false,
            remember: true,
            memory: "all".into(),
            target_language: "en".into(),
            sees_return: false,
            onboarded: false,
            launch_at_login: !DEV,
            mode: "fix".into(),
            check: "pause".into(),
            margo: true,
            ui_language: String::new(),
            context_apps: BTreeMap::new(),
            reply: false,
        }
    }
}

pub fn dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join(APP)
}

fn path() -> PathBuf {
    dir().join("config.json")
}

pub fn load() -> Config {
    let mut c: Config = std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    c.upgrade();
    c
}

/// One writer at a time: a change is read, made and saved under this lock, so two changes (a token refresh and a
/// sign-out, a setting and a sign-in) never undo each other.
static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Changes the settings in place; `f` sees the latest saved ones. Returns what `f` returned.
pub fn update<R>(f: impl FnOnce(&mut Config) -> R) -> anyhow::Result<R> {
    let _g = WRITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut c = load();
    let r = f(&mut c);
    write(&c)?;
    Ok(r)
}

/// Replaces the settings wholesale (a test door's restore).
pub fn save(c: &Config) -> anyhow::Result<()> {
    let _g = WRITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    write(c)
}

fn write(c: &Config) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir())?;
    let p = path();
    std::fs::write(&p, serde_json::to_vec_pretty(c)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o(session: &str, who: Option<(&str, &str)>) -> Origin {
        Origin { auth_url: "https://auth.x".into(), api_url: "https://api.x".into(), session: session.into(),
            account: who.map(|(s, w)| Account { subject: s.into(), workspace: w.into() }) }
    }

    #[test]
    fn text_goes_out_only_with_its_own_origin() {
        let ana = o("s1", Some(("ana", "w1")));
        assert!(o("s1", None).delivers_with(&ana), "the same sign-in, before its account was confirmed");
        assert!(ana.delivers_with(&o("s2", Some(("ana", "w1")))), "the same account, signed in again");
        assert!(!ana.delivers_with(&o("s2", Some(("bia", "w2")))), "another account");
        assert!(!ana.delivers_with(&o("s2", Some(("ana", "w9")))), "another workspace");
        assert!(!o("s1", None).delivers_with(&o("s2", Some(("ana", "w1")))), "unconfirmed, from another sign-in");
        let mut elsewhere = o("s1", Some(("ana", "w1")));
        elsewhere.api_url = "https://api.other".into();
        assert!(!ana.delivers_with(&elsewhere), "another server");
    }

    #[test]
    fn excluded_apps_have_names() {
        // Settings saved before names were kept.
        let mut c: Config = serde_json::from_str(r#"{ "excluded": ["com.apple.Terminal", "com.gone.app"] }"#).unwrap();
        assert_eq!((c.excluded_name("com.apple.Terminal"), c.excluded_name("com.gone.app")), ("Terminal".into(), "com.gone.app".into()));
        c.exclude("slack.exe", "Slack");
        c.exclude("slack.exe", "Slack");
        assert_eq!(c.excluded, ["com.apple.Terminal", "com.gone.app", "slack.exe"]);
        assert_eq!(c.excluded_name("slack.exe"), "Slack");
        c.include("slack.exe");
        assert_eq!(c.excluded, ["com.apple.Terminal", "com.gone.app"]);
    }

    #[test]
    fn editors_are_excluded_unless_the_list_was_changed() {
        assert!(Config::default().excluded.iter().any(|x| x == "com.microsoft.VSCode"), "a new install");
        assert_eq!(Config::default().excluded_name("code.exe"), "Visual Studio Code");

        // Saved by 0.3.5, never touched (in another order): gets the editors, once.
        let first: Vec<&str> = EXCLUDED.iter().rev().map(|(id, _)| *id).collect();
        let mut c: Config = serde_json::from_value(serde_json::json!({ "excluded": first })).unwrap();
        assert_eq!(c.defaults, 0);
        c.upgrade();
        assert_eq!((c.excluded.len(), c.defaults), (EXCLUDED.len() + EDITORS.len(), DEFAULTS));
        c.include("com.microsoft.VSCode");
        c.upgrade();
        assert!(!c.excluded.iter().any(|x| x == "com.microsoft.VSCode"), "let back in, stays in");

        // Someone who changed the list keeps it.
        for list in [serde_json::json!(["com.apple.Terminal"]), serde_json::json!([]), serde_json::json!(["com.apple.Terminal", "slack.exe"])] {
            let mut c: Config = serde_json::from_value(serde_json::json!({ "excluded": list.clone() })).unwrap();
            c.upgrade();
            assert_eq!(serde_json::json!(c.excluded), list);
            assert_eq!(c.defaults, DEFAULTS);
        }
    }

    #[test]
    fn nothing_around_a_field_is_read_unless_its_app_was_switched_on() {
        let mut c = Config::default();
        assert!(c.context_apps.is_empty() && !c.reply && c.mode == "fix" && c.check == "pause", "a new install");
        c.context_apps.insert("slack".into(), "Slack".into());
        assert_eq!((c.reads_around("slack"), c.reads_around("mail")), (cfg!(not(windows)), false));
        c.exclude("slack", "Slack");
        assert!(!c.reads_around("slack"), "never read, whatever else is on");
    }

    #[test]
    fn signed_out_has_no_origin() {
        let mut c = Config { refresh_token: Some("r".into()), session: Some("s".into()), ..Config::default() };
        assert!(c.origin().is_some());
        c.sign_out();
        assert!(c.origin().is_none() && c.session.is_none() && c.account.is_none());
    }
}
