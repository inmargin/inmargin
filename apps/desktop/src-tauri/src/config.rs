// The app's settings and sign-in, in ~/Library/Application Support/inmargin/config.json (0600). A dev build
// (scripts/dev-build.sh) is "inmargin Dev", with its own folder, so it never touches the release's sign-in.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The app's name: "inmargin", or "inmargin Dev" for a dev build.
pub const APP: &str = match option_env!("INMARGIN_APP") {
    Some(a) => a,
    None => "inmargin",
};
pub const DEV: bool = option_env!("INMARGIN_APP").is_some();
/// The name people see.
pub const NAME: &str = if DEV { "InMargin Dev" } else { "InMargin" };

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
    /// The writer's first language: shapes hints and the mistakes looked for.
    pub native_language: String,
    /// The language of hints and explanations.
    pub hint_language: String,
    /// Bundle ids never read.
    pub excluded: Vec<String>,
    pub paused: bool,
    /// Old: keep what is sent in the memory (false is `memory: "off"`).
    pub remember: bool,
    /// What goes to the writing memory: "all" (every message sent), "mistakes" (only the sentences with one), "off".
    pub memory: String,
    /// The language being learned: only text in it is checked and remembered.
    pub target_language: String,
    /// This Mac lets the app see the Return key (seen once): an emptied field then counts as sent only after Return.
    pub sees_return: bool,
}

impl Config {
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
            native_language: "pt-BR".into(),
            hint_language: "en".into(),
            excluded: vec![
                "com.1password.1password".into(), "com.agilebits.onepassword7".into(), "com.bitwarden.desktop".into(),
                "com.apple.keychainaccess".into(), "com.apple.Passwords".into(), "com.apple.Terminal".into(),
                "com.googlecode.iterm2".into(), "dev.warp.Warp-Stable".into(), "com.mitchellh.ghostty".into(),
            ],
            paused: false,
            remember: true,
            memory: "all".into(),
            target_language: "en".into(),
            sees_return: false,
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
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(c: &Config) -> anyhow::Result<()> {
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
